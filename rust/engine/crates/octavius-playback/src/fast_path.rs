//! Native playback fast path: live video without the generic compositor.
//!
//! WHY THIS EXISTS
//! ---------------
//! The generic live path (`EvaluationEngine` → `TimelineRenderer`) is an
//! offline frame renderer: per frame it re-evaluates the scene, composites
//! pixel-by-pixel, and — worst of all — can block the render worker inside
//! `get_frame` (5 s stream wait, then a 15 s fallback decode). One slow frame
//! stalls every frame behind it, which is exactly the frozen/waiting cadence
//! of a "playing" monitor.
//!
//! A real player behaves the opposite way: decode continuously, show the
//! newest usable frame, never block, never present a frame that is already
//! late. This module is that behavior for the overwhelmingly common case —
//! one plain fullscreen video clip — while every other scene keeps the exact
//! generic path it has today.
//!
//! WHAT IT DOES (per tick, no evaluation, no compositor)
//! -----------------------------------------------------
//! 1. `compile_fast_plan` runs ONCE per snapshot revision + raster size and
//!    either produces a [`FastPathPlan`] or refuses (`None`). Refusal is the
//!    safe default: anything it does not understand stays generic.
//! 2. `render_fast` maps the target time to a source time (the same linear
//!    display→trim mapping the evaluator uses for static clips), peeks the
//!    decoder with [`FrameProvider::try_get_frame`] (never blocks), and
//!    scales the decoded frame onto the raster canvas.
//! 3. Outcomes: [`FastOutcome::Presented`] (publish), [`FastOutcome::HoldLast`]
//!    (decoder behind — publish nothing, the monitor keeps its last texture),
//!    [`FastOutcome::Fallback`] (this frame needs the generic path),
//!    [`FastOutcome::Dissolve`] (the plan is permanently wrong — drop it).
//!
//! WHAT IT NEVER DOES
//! -------------------
//! * Never blocks on decode, never runs fallback decodes, never fabricates a
//!   frame: a miss holds, it does not invent.
//! * Never presents a late frame: stale decoder fronts are discarded at the
//!   source (`try_get_frame`), so the only choice is the in-tolerance frame
//!   or nothing.
//! * Never touches export, scrub, or stills: those demand exact frames and
//!   stay on the generic path by construction (only the playing render worker
//!   calls this).
//! * Never poisons the raster cache: a peeked frame is approximate
//!   (tolerance-matched PTS), so fast frames publish to the ring but are not
//!   inserted under an exact frame key.
//! * Never decodes at raster size in ffmpeg: the persistent stream still
//!   decodes native resolution (one interpretation of the source for every
//!   consumer) and the single scale-to-raster pass replaces the composite
//!   loop it skips. Raster-sized ffmpeg output would churn stream restarts
//!   every time the governor moves the raster size — a follow-up with its own
//!   (src, size) provider keying, not this change.

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use ner_decoder::FrameProvider;
use ner_snapshot::{ClipType as SnapshotClipType, ProjectState};

/// Stage C: record one decoder request → returned-frame observation into the
/// shared `perf()` registry. The time mapping is the verified chain
/// `timeline → clip-local → source → decoder → PTS`; this records its first
/// three legs plus the returned frame's independent dimensions and PTS.
/// Gated by the sampling switch — off means one relaxed atomic read.
fn note_decode_request(
    plan: &FastPathPlan,
    timeline_ms: f64,
    source_ms: f64,
    frame: Option<&ner_decoder::VideoFrame>,
    reason: &str,
) {
    let p = ner_protocol::perf::perf();
    if !p.is_enabled() {
        return;
    }
    let hit = frame.is_some();
    let mut sample = ner_protocol::perf::DecodeSample {
        event_kind: "request".to_string(),
        provider_key: plan.provider_key.clone(),
        timeline_ms,
        display_from_ms: plan.display_from,
        trim_from_ms: plan.trim_from,
        source_ms,
        requested_pts_ms: source_ms,
        hit,
        miss_reason: if hit {
            String::new()
        } else {
            reason.to_string()
        },
        at_ms: ner_protocol::perf::now_ms(),
        ..Default::default()
    };
    if let Some(f) = frame {
        sample.returned_pts_ms = f.pts_ms;
        sample.returned_w = f.width;
        sample.returned_h = f.height;
        sample.returned_bytes = f.data.len() as u64;
    }
    p.record_decode(sample);
}

/// Consecutive peek misses that dissolve the plan: ~1 s at 30 fps of a
/// decoder producing nothing means the source is broken (or gone), not slow —
/// stop holding and let the generic path do its loud failure accounting
/// (skip lists, diagnostics) instead of freezing forever.
pub const FAST_PATH_MAX_MISSES: u32 = 30;

/// A compiled simple-video playback plan: everything the per-tick path needs,
/// nothing it must rediscover.
#[derive(Debug, Clone)]
pub struct FastPathPlan {
    /// Provider map key (`details.src` verbatim).
    pub src: String,
    /// The CLIP-SPECIFIC provider key (`provider_key_for(src, clip_id)`).
    ///
    /// This names the decoder CURSOR this clip reads from. The bare `src`
    /// names the source's PRIMARY cursor, which is a DIFFERENT cursor
    /// whenever this clip conflicts with another clip of the same file (an
    /// overlapping clip, or one joined to it by a transition). Resolving by
    /// `src` alone would hand both clips the primary cursor — the shared
    /// cursor whose whole failure mode is serving one clip the other clip's
    /// source timestamp.
    pub provider_key: String,
    /// Timeline window where the clip is visible (mirrors the evaluator's
    /// `time >= display.from && time < display.to`).
    pub display_from: f64,
    pub display_to: f64,
    /// Source window for the linear display→trim mapping.
    pub trim_from: f64,
    pub trim_to: f64,
    /// Raster canvas this plan was compiled for.
    pub raster_w: u32,
    pub raster_h: u32,
}

/// Per-tick outcome. The caller (render worker) maps these onto publish /
/// hold / generic-fallback / plan-drop; the mapping lives there so this
/// module stays a pure function of (plan, providers, time).
#[derive(Debug)]
pub enum FastOutcome {
    /// A raster-sized RGBA frame for the target. Publish to the ring (never
    /// to the exact-frame raster cache — the PTS is tolerance-matched).
    Presented {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    /// Decoder has nothing usable yet (or again). Publish nothing: the
    /// monitor keeps its last texture. Black/waiting is correct only when no
    /// frame was ever produced, which the caller knows and this module
    /// cannot.
    HoldLast,
    /// This frame needs the generic path (outside the clip window, provider
    /// momentarily absent). The plan stays cached.
    Fallback,
    /// The plan is permanently wrong for this scene (decoded aspect does not
    /// match the canvas — the generic path owns letterboxing). Drop it.
    Dissolve,
}

fn is_identity_fullscreen(
    t: &ner_protocol::snapshot::Transform,
    canvas_w: u32,
    canvas_h: u32,
    details: &HashMap<String, serde_json::Value>,
) -> bool {
    let layout_w = details.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let layout_h = details
        .get("height")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    t.x == 0.0
        && t.y == 0.0
        && t.scale_x == 1.0
        && t.scale_y == 1.0
        && t.rotate == 0.0
        && t.opacity == 1.0
        && !t.flip_x
        && !t.flip_y
        && t.anchor_x == 0.0
        && t.anchor_y == 0.0
        && layout_w == canvas_w as f64
        && layout_h == canvas_h as f64
}

fn static_rate_factor(details: &HashMap<String, serde_json::Value>) -> Option<f64> {
    // Mirrors the evaluator's static branch (`clip_eval.rs`): no multi-key
    // timeRemap LUT here (any keyframes disqualify the clip below), so the
    // rate is the deferred-passthrough product, and only 1.0 is fast-path
    // eligible.
    let time_remap_pct = details
        .get("timeRemap")
        .and_then(|v| v.as_f64())
        .unwrap_or(100.0);
    let playback_rate = details
        .get("playbackRate")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    let effective = (time_remap_pct / 100.0) * playback_rate.max(0.0);
    (effective == 1.0).then_some(1.0)
}

/// Masks reach the evaluator through `details.masks` (canonicalized to
/// `{ masks: [...] }` at the snapshot boundary) and effect-level masks through
/// the effect params — the latter are already disqualified by the non-empty
/// clip `effects` check. A non-empty clip-mask array is pixel-affecting state
/// this path cannot honour, so it refuses. A present-but-unparseable bag is
/// refused too: guessing is not an option on the safety-contract path.
fn has_live_clip_masks(details: &std::collections::HashMap<String, serde_json::Value>) -> bool {
    let Some(masks) = details.get("masks") else {
        return false;
    };
    match masks.get("masks").and_then(|v| v.as_array()) {
        Some(arr) => !arr.is_empty(),
        None => true,
    }
}

/// Matte-backed masks resolve through a frame provider; the fast path presents
/// decoded source pixels and has no access to it.
fn has_mask_assets(details: &std::collections::HashMap<String, serde_json::Value>) -> bool {
    details.get("maskAssets").is_some()
}

/// Crops are canonicalized to fractions (`cropTop` etc.) at the snapshot
/// boundary; an all-zero crop is identity and stays eligible.
fn has_nonzero_crop(details: &std::collections::HashMap<String, serde_json::Value>) -> bool {
    ["cropTop", "cropRight", "cropBottom", "cropLeft"]
        .iter()
        .any(|k| {
            details
                .get(*k)
                .and_then(|v| v.as_f64())
                .is_some_and(|v| v.abs() > f64::EPSILON)
        })
        // Legacy `crop` object — the snapshot boundary converts it, so its
        // presence means a shape this check did not model: refuse.
        || details.get("crop").is_some()
}

/// Blend mode normalizes to `normal` (case-insensitively here; the evaluator
/// is case-sensitive but warns and falls back to Normal for anything
/// unrecognized — i.e. an unknown value still paints as Normal).
fn has_non_normal_blend(details: &std::collections::HashMap<String, serde_json::Value>) -> bool {
    details
        .get("blendMode")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().eq_ignore_ascii_case("normal"))
}

/// Compile the fast-path plan for a snapshot state, or refuse (`None`).
///
/// Refusal is the safe default — anything not exactly "one plain fullscreen
/// video" stays on the generic path with pixels identical to today. The
/// checks mirror the evaluator's static semantics field by field, so a
/// compiled plan renders what the generic path would have rendered.
pub fn compile_fast_plan(
    state: &ProjectState,
    raster_w: u32,
    raster_h: u32,
) -> Option<FastPathPlan> {
    if !state.transitions.is_empty() || state.global_grading.enabled {
        return None;
    }
    // An adjustment-layer clip paints nothing directly, but its effects apply
    // to EVERYTHING below it (the evaluator/compositor run them against the
    // accumulated composite). This path presents raw decoded pixels, so any
    // adjustment clip in the project silently drops that whole class of
    // effects — refuse whenever one exists, even if it is not visible right
    // now (visibility is time-dependent; the plan is not).
    if state
        .clips
        .iter()
        .any(|c| matches!(c.clip_type, SnapshotClipType::Adjustment))
    {
        return None;
    }
    let canvas_w = state.width.max(1);
    let canvas_h = state.height.max(1);
    // Pixel clips only: audio never paints. Adjustment clips were already
    // refused above; anything else painting here means composition — refuse
    // even if only one is visible right now (visibility is time-dependent;
    // the plan is not).
    let pixel_clips: Vec<_> = state
        .clips
        .iter()
        .filter(|c| !matches!(c.clip_type, SnapshotClipType::Audio))
        .collect();
    if pixel_clips.len() != 1 {
        return None;
    }
    let clip = pixel_clips[0];
    if !matches!(clip.clip_type, SnapshotClipType::Video) || clip.is_merged {
        return None;
    }
    if !clip.effects.is_empty() || !clip.keyframe_ids.is_empty() {
        return None;
    }
    // Static clip masks / matte-backed masks / static crops / non-normal
    // blend modes are all pixel-affecting state the evaluator honours and
    // this path cannot: an unmasked, uncropped, normal-mask blend is the
    // only eligible shape.
    if has_live_clip_masks(&clip.details)
        || has_mask_assets(&clip.details)
        || has_nonzero_crop(&clip.details)
        || has_non_normal_blend(&clip.details)
    {
        return None;
    }
    // A hidden video track paints nothing; the generic path owns that.
    let track_hidden = state
        .tracks
        .iter()
        .find(|t| t.id == clip.track_id)
        .is_some_and(|t| t.hidden);
    if track_hidden {
        return None;
    }
    if !is_identity_fullscreen(&clip.transform, canvas_w, canvas_h, &clip.details) {
        return None;
    }
    static_rate_factor(&clip.details)?;
    // `details.reverse` is evaluated by mirroring source time in the
    // evaluator (`clip_eval.rs` static branch reverse mirror); the linear
    // mapping below would play such a clip forward, so it must take the
    // generic path. Refuse rather than reimplement the mirror.
    let reversed = clip
        .details
        .get("reverse")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if reversed {
        return None;
    }
    // A screen recording is composited by the generic path only: the cursor, the
    // camera zoom and the frame box all live in the evaluation and the CPU
    // overlay pass, and this path presents the raw decoded frame. The authored
    // transform above is still identity for a zoomed recording (the camera folds
    // into the EVALUATED transform), so identity does not prove inertness here.
    if ner_evaluation::recordly::details_requests_recording(&clip.details) {
        return None;
    }
    let src = clip.details.get("src")?.as_str()?;
    if src.trim().is_empty() {
        return None;
    }
    Some(FastPathPlan {
        src: src.to_string(),
        provider_key: ner_evaluation::provider_key_for(src, &clip.id),
        display_from: clip.display.from,
        display_to: clip.display.to,
        trim_from: clip.trim.from,
        trim_to: clip.trim.to,
        raster_w,
        raster_h,
    })
}

/// Render one live tick: map target→source time, peek the decoder, scale to
/// the raster canvas. Never blocks, never evaluates, never composites.
pub fn render_fast(
    plan: &FastPathPlan,
    providers: &HashMap<String, Arc<dyn FrameProvider>>,
    target_ms: f64,
    cancel: &Arc<AtomicBool>,
) -> FastOutcome {
    // Evaluator visibility verbatim: outside the window the generic path owns
    // the gap (fades, black, whatever the scene says).
    if !(target_ms >= plan.display_from && target_ms < plan.display_to) {
        return FastOutcome::Fallback;
    }
    // Linear static mapping (`clip_eval.rs` static branch with factor 1.0),
    // clamped exactly like the preview parity clamp.
    let raw = plan.trim_from + (target_ms - plan.display_from);
    let local_ms = if plan.trim_to > plan.trim_from {
        raw.clamp(plan.trim_from, plan.trim_to)
    } else {
        raw.max(plan.trim_from)
    };
    // Resolve the CLIP-SPECIFIC provider first — the key names the decoder
    // CURSOR this clip reads from. The bare `src` is the source's PRIMARY
    // cursor and is accepted only as a fallback, for callers that register
    // one provider per file.
    let provider = match providers.get(&plan.provider_key) {
        Some(provider) => provider,
        None => match providers.get(&plan.src) {
            Some(provider) => provider,
            None => return FastOutcome::Fallback,
        },
    };
    // The consumer-aware peek: only the window OWNED by this clip's cursor
    // may answer the request (a provider can hold one source window per
    // clip of the same file).
    let frame = match provider.try_get_frame_for(&plan.provider_key, local_ms) {
        Some(frame) => frame,
        None => {
            note_decode_request(plan, target_ms, local_ms, None, "peek-hold-last");
            return FastOutcome::HoldLast;
        }
    };
    if !ner_decoder::is_usable_frame(&frame) {
        // Degenerate, malformed, or fabricated frames all hold the last valid
        // frame — a failed decode must never present near-black. The check is
        // transport metadata (shape + byte count) plus the producer's
        // explicit synthetic flag, never the pixel pattern.
        note_decode_request(plan, target_ms, local_ms, None, "unusable-frame");
        return FastOutcome::HoldLast;
    }
    // Stage C: request → returned frame with the verified PTS time mapping.
    note_decode_request(plan, target_ms, local_ms, Some(&frame), "");
    // Aspect guard: the generic path owns letterboxing. Cross-multiplied so
    // no float division is involved; exact for integer dims.
    let aspect_ok = (frame.width as u64 * plan.raster_h as u64)
        .abs_diff(frame.height as u64 * plan.raster_w as u64)
        <= (plan.raster_w as u64).max(plan.raster_h as u64);
    if !aspect_ok {
        return FastOutcome::Dissolve;
    }
    if frame.width == plan.raster_w && frame.height == plan.raster_h {
        return FastOutcome::Presented {
            width: plan.raster_w,
            height: plan.raster_h,
            rgba: frame.data,
        };
    }
    match super::scene::scale_rgba_to(
        &frame.data,
        frame.width,
        frame.height,
        plan.raster_w,
        plan.raster_h,
        cancel,
    ) {
        Some(rgba) => FastOutcome::Presented {
            width: plan.raster_w,
            height: plan.raster_h,
            rgba,
        },
        None => FastOutcome::HoldLast,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_protocol::snapshot::TimeRange;
    use ner_snapshot::{Clip, Track};

    fn track(id: &str, hidden: bool) -> Track {
        Track {
            id: id.to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }
    }

    fn video_clip(id: &str, track_id: &str) -> Clip {
        let mut details = HashMap::new();
        details.insert(
            "src".to_string(),
            serde_json::Value::String("test://clip.mp4".to_string()),
        );
        details.insert("width".to_string(), serde_json::Value::from(720.0));
        details.insert("height".to_string(), serde_json::Value::from(1280.0));
        Clip {
            id: id.to_string(),
            name: id.to_string(),
            clip_type: SnapshotClipType::Video,
            track_id: track_id.to_string(),
            display: TimeRange {
                from: 0.0,
                to: 10_000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 10_000.0,
            },
            transform: ner_protocol::snapshot::Transform {
                x: 0.0,
                y: 0.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 0.0,
                opacity: 1.0,
                flip_x: false,
                flip_y: false,
                anchor_x: 0.0,
                anchor_y: 0.0,
            },
            details,
            effects: Vec::new(),
            keyframe_ids: Vec::new(),
            source_fps: None,
            source_duration: None,
            is_merged: false,
            merged_clip_data: Vec::new(),
            colormatte_color: None,
        }
    }

    fn audio_clip(id: &str, track_id: &str) -> Clip {
        let mut clip = video_clip(id, track_id);
        clip.clip_type = SnapshotClipType::Audio;
        clip
    }

    fn state_with(clips: Vec<Clip>, tracks: Vec<Track>) -> ProjectState {
        ProjectState {
            width: 720,
            height: 1280,
            fps: 30.0,
            duration_ms: 10_000.0,
            background: ner_protocol::snapshot::Background::default(),
            tracks,
            clips,
            transitions: Vec::new(),
            keyframe_tracks: HashMap::new(),
            fonts: Vec::new(),
            global_grading: ner_protocol::snapshot::GlobalGrading::default(),
            total_frames: 300,
        }
    }

    #[test]
    fn single_plain_video_compiles() {
        let state = state_with(vec![video_clip("v1", "t1")], vec![track("t1", false)]);
        let plan = compile_fast_plan(&state, 360, 640).expect("must compile");
        assert_eq!(plan.src, "test://clip.mp4");
        assert_eq!((plan.raster_w, plan.raster_h), (360, 640));
    }

    #[test]
    fn a_screen_recording_refuses_the_fast_path() {
        // `details.recordly` may paint a cursor, a click effect and a zoom the
        // raw decoded frame does not carry, and its camera folds into the
        // EVALUATED transform, so the identity check above proves nothing.
        let mut recording = video_clip("v1", "t1");
        recording.details.insert(
            "recordly".to_string(),
            serde_json::json!({ "enabled": true }),
        );
        let state = state_with(vec![recording], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        // `enabled: false` is the one state the pass paints nothing for.
        let mut disabled = video_clip("v1", "t1");
        disabled.details.insert(
            "recordly".to_string(),
            serde_json::json!({ "enabled": false }),
        );
        let state = state_with(vec![disabled], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_some());
    }

    #[test]
    fn audio_companions_do_not_disqualify() {
        let state = state_with(
            vec![video_clip("v1", "t1"), audio_clip("a1", "t2")],
            vec![track("t1", false), track("t2", false)],
        );
        assert!(compile_fast_plan(&state, 360, 640).is_some());
    }

    #[test]
    fn adjustment_clip_companions_refuse() {
        let mut adjustment = video_clip("adj1", "t2");
        adjustment.clip_type = SnapshotClipType::Adjustment;
        let state = state_with(
            vec![video_clip("v1", "t1"), adjustment],
            vec![track("t1", false), track("t2", false)],
        );
        // The adjustment clip applies its effects to everything below it —
        // including the fullscreen video — so this path cannot honor the scene.
        assert!(compile_fast_plan(&state, 360, 640).is_none());
    }

    #[test]
    fn static_clip_masks_refuse() {
        let mut masked = video_clip("v1", "t1");
        masked.details.insert(
            "masks".to_string(),
            serde_json::json!({ "masks": [{ "maskType": "ellipse", "x": 0.5, "y": 0.5 }] }),
        );
        let state = state_with(vec![masked], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        // An empty mask array paints nothing — identity stays eligible.
        let mut empty = video_clip("v1", "t1");
        empty.details.insert(
            "masks".to_string(),
            serde_json::json!({ "masks": [] }),
        );
        let state = state_with(vec![empty], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_some());
    }

    #[test]
    fn matte_backed_masks_refuse() {
        let mut masked = video_clip("v1", "t1");
        masked.details.insert(
            "maskAssets".to_string(),
            serde_json::json!([{ "id": "matte1", "src": "matte.png" }]),
        );
        let state = state_with(vec![masked], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());
    }

    #[test]
    fn nonzero_crop_refuses_and_zero_crop_stays_eligible() {
        let mut cropped = video_clip("v1", "t1");
        cropped.details.insert("cropLeft".to_string(), serde_json::Value::from(0.25));
        let state = state_with(vec![cropped], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        let mut zero = video_clip("v1", "t1");
        zero.details.insert("cropTop".to_string(), serde_json::Value::from(0.0));
        zero.details.insert("cropBottom".to_string(), serde_json::Value::from(0.0));
        let state = state_with(vec![zero], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_some());
    }

    #[test]
    fn non_normal_blend_mode_refuses() {
        let mut blended = video_clip("v1", "t1");
        blended.details.insert(
            "blendMode".to_string(),
            serde_json::Value::String("screen".to_string()),
        );
        let state = state_with(vec![blended], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        let mut normal = video_clip("v1", "t1");
        normal.details.insert(
            "blendMode".to_string(),
            serde_json::Value::String("normal".to_string()),
        );
        let state = state_with(vec![normal], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_some());
    }

    #[test]
    fn composition_refuses() {
        // Second pixel clip anywhere refuses, even with audio present.
        let mut second = video_clip("v2", "t1");
        second.display = TimeRange {
            from: 20_000.0,
            to: 30_000.0,
        };
        let state = state_with(
            vec![video_clip("v1", "t1"), second, audio_clip("a1", "t2")],
            vec![track("t1", false), track("t2", false)],
        );
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        // Effects, keyframes, rate changes, hidden tracks, moved transforms.
        let mut fx = video_clip("v1", "t1");
        fx.effects.push(ner_protocol::snapshot::Effect {
            id: "fx1".to_string(),
            kind: "blur".to_string(),
            params: HashMap::new(),
            enabled: true,
        });
        let state = state_with(vec![fx], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        let mut kf = video_clip("v1", "t1");
        kf.keyframe_ids.push("k1".to_string());
        let state = state_with(vec![kf], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        let mut moved = video_clip("v1", "t1");
        moved.transform.x = 10.0;
        let state = state_with(vec![moved], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        let state = state_with(vec![video_clip("v1", "t1")], vec![track("t1", true)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        let mut rated = video_clip("v1", "t1");
        rated
            .details
            .insert("playbackRate".to_string(), serde_json::Value::from(2.0));
        let state = state_with(vec![rated], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        // A reversed plain video plays forward under the linear mapping, so
        // it must be refused: the generic path mirrors source time.
        let mut reversed_clip = video_clip("v1", "t1");
        reversed_clip
            .details
            .insert("reverse".to_string(), serde_json::Value::from(true));
        let state = state_with(vec![reversed_clip], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());

        // timeRemap alone at 1.0 effective rate stays eligible (the static
        // branch factor is exactly 1.0 — the mapping is a no-op mirror of it).
        let mut remapped = video_clip("v1", "t1");
        remapped
            .details
            .insert("timeRemap".to_string(), serde_json::Value::from(100.0));
        let state = state_with(vec![remapped], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_some());

        // timeRemap × rate ≠ 1.0 refuses (already impossible via
        // static_rate_factor; pinned here alongside reverse).
        let mut remap_x_rate = video_clip("v1", "t1");
        remap_x_rate
            .details
            .insert("timeRemap".to_string(), serde_json::Value::from(50.0));
        remap_x_rate
            .details
            .insert("reverse".to_string(), serde_json::Value::from(false));
        let state = state_with(vec![remap_x_rate], vec![track("t1", false)]);
        assert!(compile_fast_plan(&state, 360, 640).is_none());
    }

    #[test]
    fn outside_the_window_falls_back() {
        let state = state_with(vec![video_clip("v1", "t1")], vec![track("t1", false)]);
        let plan = compile_fast_plan(&state, 360, 640).expect("plan");
        let cancel = Arc::new(AtomicBool::new(false));
        let providers = HashMap::new();
        assert!(matches!(
            render_fast(&plan, &providers, -1.0, &cancel),
            FastOutcome::Fallback
        ));
        assert!(matches!(
            render_fast(&plan, &providers, 10_000.0, &cancel),
            FastOutcome::Fallback
        ));
        // Inside the window with no provider: fallback (generic owns the
        // loud missing-source accounting), never hold-black.
        assert!(matches!(
            render_fast(&plan, &providers, 100.0, &cancel),
            FastOutcome::Fallback
        ));
    }

    /// Stub source: a solid frame whose peek answers without decode.
    struct SolidProvider {
        width: u32,
        height: u32,
        rgba: [u8; 4],
        /// Marks the frame as a synthetic placeholder (the producer states it;
        /// the pixel pattern is never inspected).
        synthetic: bool,
    }

    impl FrameProvider for SolidProvider {
        fn dimensions(&self) -> (u32, u32) {
            (self.width, self.height)
        }

        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            Ok(ner_decoder::VideoFrame {
                width: self.width,
                height: self.height,
                data: self.rgba.repeat((self.width * self.height) as usize),
                pts_ms: 0.0,
                synthetic: self.synthetic,
            })
        }

        fn try_get_frame(&self, _time_ms: f64) -> Option<ner_decoder::VideoFrame> {
            self.get_frame(0.0).ok()
        }
    }

    fn providers_with(provider: SolidProvider) -> HashMap<String, Arc<dyn FrameProvider>> {
        let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
        providers.insert(
            "test://clip.mp4".to_string(),
            Arc::new(provider) as Arc<dyn FrameProvider>,
        );
        providers
    }

    #[test]
    fn presented_frame_is_raster_sized_and_pixel_exact() {
        let state = state_with(vec![video_clip("v1", "t1")], vec![track("t1", false)]);
        let plan = compile_fast_plan(&state, 360, 640).expect("plan");
        let cancel = Arc::new(AtomicBool::new(false));
        // Decoded 720×1280 solid red → nearest-neighbor raster 360×640.
        let providers = providers_with(SolidProvider {
            width: 720,
            height: 1280,
            rgba: [200, 10, 10, 255],
            synthetic: false,
        });
        match render_fast(&plan, &providers, 100.0, &cancel) {
            FastOutcome::Presented {
                width,
                height,
                rgba,
            } => {
                assert_eq!((width, height), (360, 640));
                assert_eq!(rgba.len(), 360 * 640 * 4);
                assert!(rgba.chunks_exact(4).all(|px| px == [200, 10, 10, 255]));
            }
            other => panic!("expected Presented, got {other:?}"),
        }
        // Raster-sized source copies through untouched.
        let providers = providers_with(SolidProvider {
            width: 360,
            height: 640,
            rgba: [10, 200, 10, 255],
            synthetic: false,
        });
        match render_fast(&plan, &providers, 100.0, &cancel) {
            FastOutcome::Presented { rgba, .. } => {
                assert!(rgba.chunks_exact(4).all(|px| px == [10, 200, 10, 255]));
            }
            other => panic!("expected Presented, got {other:?}"),
        }
    }

    #[test]
    fn aspect_mismatch_dissolves_the_plan() {
        let state = state_with(vec![video_clip("v1", "t1")], vec![track("t1", false)]);
        // 16:9 source on a 9:16 canvas: letterboxing belongs to the generic
        // path, so the plan must dissolve rather than stretch.
        let plan = compile_fast_plan(&state, 360, 640).expect("plan");
        let cancel = Arc::new(AtomicBool::new(false));
        let providers = providers_with(SolidProvider {
            width: 640,
            height: 360,
            rgba: [10, 10, 200, 255],
            synthetic: false,
        });
        assert!(matches!(
            render_fast(&plan, &providers, 100.0, &cancel),
            FastOutcome::Dissolve
        ));
    }

    #[test]
    fn decoder_miss_holds_without_touching_the_plan() {
        let state = state_with(vec![video_clip("v1", "t1")], vec![track("t1", false)]);
        let plan = compile_fast_plan(&state, 360, 640).expect("plan");
        let cancel = Arc::new(AtomicBool::new(false));
        // Provider whose peek always misses: hold, never fallback (which
        // would block) and never dissolve (the scene is still fast-eligible).
        struct Starved;
        impl FrameProvider for Starved {
            fn dimensions(&self) -> (u32, u32) {
                (720, 1280)
            }

            fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
                anyhow::bail!("starved")
            }
        }
        let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
        providers.insert("test://clip.mp4".to_string(), Arc::new(Starved));
        assert!(matches!(
            render_fast(&plan, &providers, 100.0, &cancel),
            FastOutcome::HoldLast
        ));
    }

    #[test]
    fn synthetic_fallback_frame_holds_without_presenting() {
        // A frame the producer DECLARES synthetic must hold the last valid
        // frame — presenting it would flash a placeholder on every failed
        // decode during playback. The signal is the explicit flag, never the
        // pixel pattern: a legitimately flat frame is a valid frame.
        let state = state_with(vec![video_clip("v1", "t1")], vec![track("t1", false)]);
        let plan = compile_fast_plan(&state, 360, 640).expect("plan");
        let cancel = Arc::new(AtomicBool::new(false));
        let providers = providers_with(SolidProvider {
            width: 720,
            height: 1280,
            rgba: [16, 16, 16, 16],
            synthetic: true,
        });
        assert!(matches!(
            render_fast(&plan, &providers, 100.0, &cancel),
            FastOutcome::HoldLast
        ));

        // The SAME pixels without the flag are a valid frame and must be
        // presented: the fast path must not sniff pixel content.
        let providers = providers_with(SolidProvider {
            width: 720,
            height: 1280,
            rgba: [16, 16, 16, 16],
            synthetic: false,
        });
        assert!(
            matches!(
                render_fast(&plan, &providers, 100.0, &cancel),
                FastOutcome::Presented { .. }
            ),
            "a flat frame without the synthetic flag is a valid frame",
        );
    }
}
