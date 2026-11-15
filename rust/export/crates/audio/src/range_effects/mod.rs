//! Time-windowed ("range") audio effects.
//!
//! A range effect is an ordinary effect instance attached to ONE window of ONE
//! clip instance — non-destructively, without touching the rest of the clip.
//! Range effects are stored on the clip's `details` under `rangeEffects`
//! (JSON array written by the editor); they are never attached to the shared
//! media asset, so two timeline instances of the same source file are
//! processed independently.
//!
//! Rendering contract (both the whole-timeline export mixer and the session's
//! per-clip render path call [`apply_range_effects`]):
//!
//!   * Range effects run AFTER the clip's main effect rack and BEFORE clip
//!     volume / fades — the same placement a clip-level effect has.
//!   * Each range effect processes the window `[start_ms, end_ms)` of the
//!     trimmed, rate-converted, rack-processed buffer, in declaration order.
//!   * Window edges are equal-power crossfaded against the pre-range signal
//!     so the splice cannot click. The ramp length is `min(window/4, 256)`
//!     frames at the working sample rate.
//!   * Automation inside a range effect is evaluated at clip-local time,
//!     origin = window start frame — identical semantics to the main rack.
//!   * An unsupported kind is an ERROR (mirrors the main rack's hard-fail
//!     rule): export of something different from what the user edited must
//!     be impossible.
//!
//! The optional `spectral_low_hz` / `spectral_high_hz` band recorded by the
//! editor's spectrogram selection is preserved verbatim in [`RangeEffect`]
//! for round-trip fidelity. The current native stages do not consume it; the
//! window is therefore always the full band.

use ner_protocol::snapshot::{Effect, ExportClip, ExportSnapshot};
use serde_json::Value;
use std::collections::HashMap;

use crate::rack::{self, EffectAutomation, StereoBuf};

/// One time-windowed effect attachment as serialized in `clip.details`.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeEffect {
    pub id: String,
    pub kind: String,
    pub params: HashMap<String, Value>,
    pub enabled: bool,
    /// Clip-local window start, milliseconds (0 = visible clip start).
    pub start_ms: f64,
    /// Clip-local window end, milliseconds. Always `> start_ms` post-parse.
    pub end_ms: f64,
    pub spectral_low_hz: Option<f64>,
    pub spectral_high_hz: Option<f64>,
}

/// Parse the `rangeEffects` array from a clip's details. Malformed entries
/// (missing/invalid id, kind, or inverted window) are dropped — they carry no
/// musical meaning and silently guessing a window would be worse.
pub fn parse_range_effects(clip: &ExportClip) -> Vec<RangeEffect> {
    let Some(Value::Array(items)) = clip.details.get("rangeEffects") else {
        return Vec::new();
    };
    items.iter().filter_map(parse_one).collect()
}

fn parse_one(v: &Value) -> Option<RangeEffect> {
    let obj = v.as_object()?;
    let id = obj.get("id")?.as_str()?.trim().to_string();
    let kind = obj.get("kind")?.as_str()?.trim().to_string();
    if id.is_empty() || kind.is_empty() {
        return None;
    }
    let params = obj
        .get("params")
        .and_then(|p| p.as_object())
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default();
    let enabled = obj.get("enabled").and_then(|e| e.as_bool()).unwrap_or(true);
    let start_ms = obj.get("startMs").and_then(|n| n.as_f64())?;
    let end_ms = obj.get("endMs").and_then(|n| n.as_f64())?;
    if !start_ms.is_finite() || !end_ms.is_finite() {
        return None;
    }
    let start_ms = start_ms.max(0.0);
    let end_ms = end_ms.max(0.0);
    if end_ms <= start_ms {
        return None;
    }
    let finite_hz = |key: &str| obj.get(key).and_then(|n| n.as_f64()).filter(|n| n.is_finite() && *n >= 0.0);
    Some(RangeEffect {
        id,
        kind,
        params,
        enabled,
        start_ms,
        end_ms,
        spectral_low_hz: finite_hz("spectralLowHz"),
        spectral_high_hz: finite_hz("spectralHighHz"),
    })
}

/// True when the clip carries at least one ENABLED range effect. Used to
/// keep such clips off the live rack path (the fallback render applies the
/// windowing, so live eligibility must be false).
pub fn clip_has_enabled_range_effects(clip: &ExportClip) -> bool {
    parse_range_effects(clip).iter().any(|r| r.enabled)
}

/// Apply every enabled range effect to `l`/`r` in place.
///
/// `is_video` clips are limited to audio kinds exactly like the main rack.
/// Returns `Err` on rack faults (unsupported kind, non-finite output) —
/// callers propagate or fail-closed exactly as they do for the main rack.
pub fn apply_range_effects(
    l: &mut Vec<f32>,
    r: &mut Vec<f32>,
    clip: &ExportClip,
    snapshot: &ExportSnapshot,
    sr: f64,
    is_video: bool,
) -> Result<(), String> {
    let ranges = parse_range_effects(clip);
    for range in ranges.into_iter().filter(|re| re.enabled) {
        if is_video && !rack::is_supported_kind(&range.kind) {
            // Mirror the main rack's video-clip filter: visual kinds on a
            // video clip never reach the audio rack; a range attachment of
            // such a kind is inert, not an error.
            continue;
        }
        apply_one(l, r, clip, snapshot, sr, &range)?;
    }
    Ok(())
}

fn apply_one(
    l: &mut Vec<f32>,
    r: &mut Vec<f32>,
    clip: &ExportClip,
    snapshot: &ExportSnapshot,
    sr: f64,
    range: &RangeEffect,
) -> Result<(), String> {
    let frames = l.len().min(r.len());
    if frames == 0 {
        return Ok(());
    }
    // Clip-local ms -> buffer frames. For playbackRate == 1 the buffer is the
    // 1:1 post-trim timeline; for rate-altered clips the window is interpreted
    // against the rate-converted buffer (documented, deterministic).
    let start_frame = ((range.start_ms / 1000.0) * sr).floor() as usize;
    let end_frame = ((range.end_ms / 1000.0) * sr).round() as usize;
    let start_frame = start_frame.min(frames);
    let end_frame = end_frame.min(frames);
    if end_frame <= start_frame {
        return Ok(());
    }

    let effect = Effect {
        id: range.id.clone(),
        kind: range.kind.clone(),
        params: range.params.clone(),
        enabled: true,
    };
    // Automation is evaluated with the WINDOW as origin only for building the
    // rack; the actual time base enters through `process_block`'s
    // `origin_frames`, so keyframes align with clip-local milliseconds.
    let mut rack = rack::build_rack(
        std::slice::from_ref(&effect),
        &clip.id,
        &|e: &Effect| {
            EffectAutomation::collect(
                Some(&snapshot.keyframes_by_clip),
                &clip.id,
                &e.id,
                &e.params,
            )
        },
    )?;

    let wl = l[start_frame..end_frame].to_vec();
    let wr = r[start_frame..end_frame].to_vec();
    let window_frames = wl.len() as u64;
    let mut buf = StereoBuf { l: wl, r: wr };
    rack.process_block(&mut buf, sr, start_frame as u64)?;

    // Equal-power edge crossfades against the pre-range signal requested by
    // the "no clicks at boundaries" contract. Ramp length bounded to a
    // quarter of the window (short windows fade less) and to 256 frames.
    let ramp = (window_frames as usize / 4).min(256);
    if ramp > 0 {
        let total = buf.l.len();
        for i in 0..ramp {
            let t = (i + 1) as f32 / (ramp + 1) as f32;
            let sin_t = (t * std::f32::consts::FRAC_PI_2).sin();
            // Wet-only at the edges; the dry side is blended in the splice.
            buf.l[i] = buf.l[i] * sin_t;
            buf.r[i] = buf.r[i] * sin_t;
            let j = total - 1 - i;
            buf.l[j] = buf.l[j] * sin_t;
            buf.r[j] = buf.r[j] * sin_t;
        }
    }

    // Splice with equal-power complementary ramps at both edges.
    if ramp > 0 {
        let total = buf.l.len();
        for i in 0..ramp {
            let t = (i + 1) as f32 / (ramp + 1) as f32;
            let w = (t * std::f32::consts::FRAC_PI_2).cos(); // 1 -> 0
            let j = i;
            l[start_frame + j] = l[start_frame + j] * w + buf.l[j];
            r[start_frame + j] = r[start_frame + j] * w + buf.r[j];
            let j = total - 1 - i;
            l[start_frame + j] = l[start_frame + j] * w + buf.l[j];
            r[start_frame + j] = r[start_frame + j] * w + buf.r[j];
        }
        for j in ramp..(total - ramp) {
            l[start_frame + j] = buf.l[j];
            r[start_frame + j] = buf.r[j];
        }
    } else {
        for j in 0..buf.l.len() {
            l[start_frame + j] = buf.l[j];
            r[start_frame + j] = buf.r[j];
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
