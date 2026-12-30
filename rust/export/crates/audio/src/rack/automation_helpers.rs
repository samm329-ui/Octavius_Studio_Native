use ner_protocol::snapshot::ExportSnapshot;

pub type KeyframeMap = std::collections::HashMap<
    String,
    std::collections::HashMap<String, ner_protocol::snapshot::ExportKeyframeTrack>,
>;

/// Track name is the canonical property: "volume" / "playbackRate".
fn track_auto(
    snapshot: &ExportSnapshot,
    clip_id: &str,
    property: &str,
    fallback: f64,
) -> Option<crate::automation::ParamAutomation> {
    let t = snapshot.keyframes_by_clip.get(clip_id)?.get(property)?;
    Some(crate::automation::ParamAutomation::from_track(
        Some(t),
        fallback,
    ))
}

/// Keyframed volume track in PERCENT (editor units); None = static.
pub fn volume_automation(
    snapshot: &ExportSnapshot,
    clip: &ner_protocol::snapshot::ExportClip,
) -> Option<crate::automation::ParamAutomation> {
    // Editor volume is 0..100; clip.details.volume may be 0..1 (native
    // convention) or 0..100 depending on producer — canonicalize: treat
    // >1 as percent.
    let fallback = clip
        .details
        .get("volume")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    track_auto(snapshot, &clip.id, "volume", fallback)
}

/// Keyframed playbackRate track; None = static.
pub fn playback_rate_automation(
    snapshot: &ExportSnapshot,
    clip: &ner_protocol::snapshot::ExportClip,
) -> Option<crate::automation::ParamAutomation> {
    let fallback = clip
        .details
        .get("playbackRate")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    track_auto(snapshot, &clip.id, "playbackRate", fallback)
}

/// Effective playback rate combining static `timeRemap` percent and
/// `playbackRate`. Mirrors the preview's `effectivePlaybackRate` in
/// `player/items/video.tsx:742` and `audio.tsx:31`:
/// `max(0.0625, (timeRemap/100) * playbackRate)`.
pub fn effective_rate(clip: &ner_protocol::snapshot::ExportClip) -> f64 {
    let time_remap_pct = clip
        .details
        .get("timeRemap")
        .and_then(|v| v.as_f64())
        .unwrap_or(100.0);
    let playback_rate = clip
        .details
        .get("playbackRate")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    ((time_remap_pct / 100.0) * playback_rate.max(0.0)).max(0.0625)
}

/// Whether the clip has a keyframed `timeRemap` track (any count).
pub fn has_time_remap_track(
    snapshot: &ExportSnapshot,
    clip: &ner_protocol::snapshot::ExportClip,
) -> bool {
    snapshot
        .keyframes_by_clip
        .get(&clip.id)
        .map(|m| m.contains_key("timeRemap"))
        .unwrap_or(false)
}

/// Keyframed `timeRemap` track in percent; None = static.
pub fn time_remap_automation(
    snapshot: &ExportSnapshot,
    clip: &ner_protocol::snapshot::ExportClip,
) -> Option<crate::automation::ParamAutomation> {
    let fallback = clip
        .details
        .get("timeRemap")
        .and_then(|v| v.as_f64())
        .unwrap_or(100.0);
    track_auto(snapshot, &clip.id, "timeRemap", fallback)
}

/// Apply the effective rate `(timeRemap/100) * playbackRate` to an
/// interleaved buffer. `static_pr` / `static_tr_pct` are the clip's
/// static values (defaults 1.0 / 100.0) — used when a track is absent.
/// Per-block evaluation mirrors preview's per-frame
/// `effectivePlaybackRate` (video.tsx:742).
pub fn apply_effective_rate(
    data: &[f32],
    channels: u16,
    static_pr: f64,
    static_tr_pct: f64,
    rate_auto: Option<&crate::automation::ParamAutomation>,
    time_remap_auto: Option<&crate::automation::ParamAutomation>,
    sr: f64,
) -> Vec<f32> {
    let has_variable = rate_auto.is_some() || time_remap_auto.is_some();
    if !has_variable {
        let eff = ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);
        return apply_playback_rate(data, channels, eff, None, sr);
    }
    let ch = channels.max(1) as usize;
    let frames = data.len() / ch;
    if frames == 0 {
        return Vec::new();
    }
    let mut out: Vec<f32> = Vec::new();
    let mut src: f64 = 0.0;
    let block = 128usize;
    let mut f = 0usize;
    while f < frames && (src as usize) < frames.saturating_sub(1) {
        let t_ms = f as f64 / sr * 1000.0;
        let pr = rate_auto
            .map(|a| a.value_at(t_ms))
            .unwrap_or(static_pr)
            .max(0.01);
        let tr_pct = time_remap_auto
            .map(|a| a.value_at(t_ms))
            .unwrap_or(static_tr_pct);
        let rate = ((tr_pct / 100.0) * pr).max(0.0625);
        let end = (f + block).min(frames);
        for _frame in f..end {
            let i0 = src.floor() as usize;
            if i0 >= frames - 1 {
                break;
            }
            let u = (src - i0 as f64) as f32;
            for c in 0..ch {
                let a = data[i0 * ch + c];
                let b = data[(i0 + 1) * ch + c];
                out.push(a + (b - a) * u);
            }
            src += rate;
        }
        f = end;
    }
    out
}

/// Apply volume (static or keyframed). Keyframed values are percent
/// (0..100) per the editor's UI units; static fallback is linear 0..1.
pub fn apply_volume(
    l: Vec<f32>,
    r: Vec<f32>,
    static_volume: f64,
    auto: Option<&crate::automation::ParamAutomation>,
    sr: f64,
) -> (Vec<f32>, Vec<f32>) {
    let mut l = l;
    let mut r = r;
    match auto {
        None => {
            if (static_volume - 1.0).abs() > 1e-9 {
                let g = if static_volume > 1.0 {
                    static_volume / 100.0
                } else {
                    static_volume
                };
                let g = g as f32;
                for v in l.iter_mut() {
                    *v *= g;
                }
                for v in r.iter_mut() {
                    *v *= g;
                }
            }
        }
        Some(a) => {
            for (block_start, chunk) in l.chunks_mut(128).enumerate() {
                let t_ms = (block_start * 128) as f64 / sr * 1000.0;
                let g = (a.value_at(t_ms) / 100.0).max(0.0) as f32;
                for s in chunk.iter_mut() {
                    *s *= g;
                }
            }
            for (block_start, chunk) in r.chunks_mut(128).enumerate() {
                let t_ms = (block_start * 128) as f64 / sr * 1000.0;
                let g = (a.value_at(t_ms) / 100.0).max(0.0) as f32;
                for s in chunk.iter_mut() {
                    *s *= g;
                }
            }
        }
    }
    (l, r)
}

/// Apply a static stereo balance in `[-1, 1]` (0 = center, negative = left,
/// positive = right) using linear stereo balance. The nearer channel stays
/// at unity and the opposite channel is attenuated continuously from center.
pub fn apply_pan(l: &mut [f32], r: &mut [f32], pan: f64) {
    let p = pan.clamp(-1.0, 1.0);
    let lg = (1.0 - p.max(0.0)) as f32;
    let rg = (1.0 + p.min(0.0)) as f32;
    for v in l.iter_mut() {
        *v *= lg;
    }
    for v in r.iter_mut() {
        *v *= rg;
    }
}

/// Apply playbackRate: constant rate via naive decimation/interpolation
/// resample; keyframed rate via per-block variable-speed linear read.
pub fn apply_playback_rate(
    data: &[f32],
    channels: u16,
    static_rate: f64,
    auto: Option<&crate::automation::ParamAutomation>,
    sr: f64,
) -> Vec<f32> {
    let ch = channels.max(1) as usize;
    let frames = data.len() / ch;
    if frames == 0 {
        return Vec::new();
    }
    let mut out: Vec<f32> = Vec::new();
    match auto {
        None => {
            if (static_rate - 1.0).abs() < 1e-9 {
                return data.to_vec();
            }
            let out_frames = ((frames as f64) / static_rate).floor() as usize;
            out.reserve(out_frames * ch);
            for f in 0..out_frames {
                let src = f as f64 * static_rate;
                let i0 = src.floor() as usize;
                let i1 = (i0 + 1).min(frames - 1);
                let u = (src - i0 as f64) as f32;
                for c in 0..ch {
                    let a = data[i0 * ch + c];
                    let b = data[i1 * ch + c];
                    out.push(a + (b - a) * u);
                }
            }
        }
        Some(rate_track) => {
            // Per-block rate evaluation; walk the source read cursor.
            let mut src: f64 = 0.0;
            let block = 128usize;
            let mut f = 0usize;
            while f < frames && (src as usize) < frames.saturating_sub(1) {
                let t_ms = f as f64 / sr * 1000.0;
                let rate = rate_track.value_at(t_ms).max(0.01);
                let end = (f + block).min(frames);
                for _frame in f..end {
                    let i0 = src.floor() as usize;
                    if i0 >= frames - 1 {
                        break;
                    }
                    let u = (src - i0 as f64) as f32;
                    for c in 0..ch {
                        let a = data[i0 * ch + c];
                        let b = data[(i0 + 1) * ch + c];
                        out.push(a + (b - a) * u);
                    }
                    src += rate;
                }
                f = end;
            }
        }
    }
    out
}

/// Block-origin variant of [`apply_volume`]: applies gain to a slice of
/// clip-local frames starting at `origin_frames`. Static-volume and keyframed
/// paths reproduce `apply_volume` exactly; keyframed values are read at the
/// absolute frame index so a streaming block renderer samples the lane at the
/// same times the whole-buffer render does.
#[allow(clippy::too_many_arguments)]
pub fn apply_volume_block(
    l: &mut [f32],
    r: &mut [f32],
    origin_frames: u64,
    static_volume: f64,
    auto: Option<&crate::automation::ParamAutomation>,
    sr: f64,
) {
    match auto {
        None => {
            if (static_volume - 1.0).abs() > 1e-9 {
                let g = if static_volume > 1.0 {
                    static_volume / 100.0
                } else {
                    static_volume
                };
                let g = g as f32;
                for v in l.iter_mut() {
                    *v *= g;
                }
                for v in r.iter_mut() {
                    *v *= g;
                }
            }
        }
        Some(a) => {
            // Chunk on ABSOLUTE 128-frame boundaries (identical t grid to
            // `apply_volume` on origin==0 whole buffers), intersected with
            // this slice.
            let apply = |data: &mut [f32]| {
                let mut abs = (origin_frames / 128) * 128;
                while abs < origin_frames + data.len() as u64 {
                    let t_ms = abs as f64 / sr * 1000.0;
                    let g = (a.value_at(t_ms) / 100.0).max(0.0) as f32;
                    let lo = abs.max(origin_frames) - origin_frames;
                    let hi = (abs + 128).min(origin_frames + data.len() as u64) - origin_frames;
                    for s in data[lo as usize..hi as usize].iter_mut() {
                        *s *= g;
                    }
                    abs += 128;
                }
            };
            apply(l);
            apply(r);
        }
    }
}

/// Block-origin variant of [`apply_fades`]: applies the same fade curves as
/// `apply_fades` (non-overlapping fast path and overlapping attack*release)
/// to a slice whose first sample is clip-local frame `origin_frames`, where
/// `len_frames` is the FULL clip length those fades were authored against.
/// Gains are bit-identical to `apply_fades` for the same absolute indices.
pub fn apply_fades_block(
    l: &mut [f32],
    r: &mut [f32],
    origin_frames: u64,
    len_frames: u64,
    fade_in_ms: f64,
    fade_out_ms: f64,
    sr: f64,
) {
    if (fade_in_ms <= 0.0 && fade_out_ms <= 0.0) || sr <= 0.0 {
        return;
    }
    if len_frames == 0 {
        return;
    }
    let len = len_frames as usize;
    let duration_ms = (len as f64 / sr) * 1000.0;
    let fade_in_samples = if fade_in_ms > 0.0 {
        ((fade_in_ms / 1000.0) * sr).round() as usize
    } else {
        0
    };
    let fade_out_samples = if fade_out_ms > 0.0 {
        ((fade_out_ms / 1000.0) * sr).round() as usize
    } else {
        0
    };

    let gain_at = |i: u64| -> f32 {
        let i_usize = i as usize;
        if fade_in_samples + fade_out_samples <= len {
            let mut g = 1.0f32;
            if fade_in_samples > 0 && i_usize < fade_in_samples {
                g = (i_usize as f32) / (fade_in_samples as f32);
            }
            if fade_out_samples > 0 {
                let start = len.saturating_sub(fade_out_samples);
                if i_usize >= start {
                    let remain = (len - 1 - i_usize) as f32;
                    g *= (remain / (fade_out_samples as f32)).clamp(0.0, 1.0);
                }
            }
            g
        } else {
            let pos_ms = (i_usize as f64 / sr) * 1000.0;
            let attack = if fade_in_ms > 0.0 {
                (pos_ms / fade_in_ms).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let remain = duration_ms - pos_ms;
            let release = if fade_out_ms > 0.0 {
                (remain / fade_out_ms).clamp(0.0, 1.0)
            } else {
                1.0
            };
            (attack * release) as f32
        }
    };

    for (k, s) in l.iter_mut().enumerate() {
        *s *= gain_at(origin_frames + k as u64);
    }
    for (k, s) in r.iter_mut().enumerate() {
        *s *= gain_at(origin_frames + k as u64);
    }
}

/// Apply linear fade-in and fade-out to planar stereo audio buffers.
///
/// Fades are specified in milliseconds and ramp linear gain from 0.0 to 1.0
/// over `fade_in_ms`, and from 1.0 to 0.0 over the last `fade_out_ms` of the
/// clip's duration. Overlapping fades scale gracefully via attack * release.
pub fn apply_fades(l: &mut [f32], r: &mut [f32], fade_in_ms: f64, fade_out_ms: f64, sr: f64) {
    if (fade_in_ms <= 0.0 && fade_out_ms <= 0.0) || sr <= 0.0 {
        return;
    }
    let len = l.len().min(r.len());
    if len == 0 {
        return;
    }
    let duration_ms = (len as f64 / sr) * 1000.0;
    let fade_in_samples = if fade_in_ms > 0.0 {
        ((fade_in_ms / 1000.0) * sr).round() as usize
    } else {
        0
    };
    let fade_out_samples = if fade_out_ms > 0.0 {
        ((fade_out_ms / 1000.0) * sr).round() as usize
    } else {
        0
    };

    if fade_in_samples + fade_out_samples <= len {
        // Fast path: non-overlapping fades. Middle samples remain untouched (gain 1.0).
        if fade_in_samples > 0 {
            for i in 0..fade_in_samples.min(len) {
                let g = (i as f32) / (fade_in_samples as f32);
                l[i] *= g;
                r[i] *= g;
            }
        }
        if fade_out_samples > 0 {
            let start = len.saturating_sub(fade_out_samples);
            for i in start..len {
                let remain = (len - 1 - i) as f32;
                let g = (remain / (fade_out_samples as f32)).clamp(0.0, 1.0);
                l[i] *= g;
                r[i] *= g;
            }
        }
    } else {
        // Overlapping fades: attack * release curve
        for i in 0..len {
            let pos_ms = (i as f64 / sr) * 1000.0;
            let attack = if fade_in_ms > 0.0 {
                (pos_ms / fade_in_ms).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let remain = duration_ms - pos_ms;
            let release = if fade_out_ms > 0.0 {
                (remain / fade_out_ms).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let g = (attack * release) as f32;
            l[i] *= g;
            r[i] *= g;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_balance_is_continuous_at_center() {
        for pan in [-1.0, -0.001, 0.0, 0.001, 1.0] {
            let (mut left, mut right) = ([1.0], [1.0]);
            apply_pan(&mut left, &mut right, pan);
            assert!((left[0] as f64 - (1.0 - pan.max(0.0))).abs() < 1e-6);
            assert!((right[0] as f64 - (1.0 + pan.min(0.0))).abs() < 1e-6);
        }
    }
    use ner_protocol::snapshot::{ExportKeyframeTrack, Keyframe};

    #[test]
    fn audio_n6_volume_ramp_has_no_100x_discontinuity_around_1_percent() {
        let track = ExportKeyframeTrack {
            property: "volume".into(),
            default_value: 100.0,
            value_type_name: None,
            keyframes: vec![
                Keyframe {
                    id: "k1".into(),
                    time: 0.0,
                    value: 0.5,
                    interpolation: "linear".into(),
                    handles: None,
                    incoming_interpolation: None,
                    outgoing_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                    typed_value: None,
                    extra: Default::default(),
                },
                Keyframe {
                    id: "k2".into(),
                    time: 100.0,
                    value: 1.5,
                    interpolation: "linear".into(),
                    handles: None,
                    incoming_interpolation: None,
                    outgoing_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                    typed_value: None,
                    extra: Default::default(),
                },
            ],
        };
        let auto = crate::automation::ParamAutomation::from_track(Some(&track), 100.0);
        let sr = 48_000.0;
        let len = 4_800; // 100ms
        let l = vec![1.0f32; len];
        let r = vec![1.0f32; len];
        let (out_l, _) = apply_volume(l, r, 1.0, Some(&auto), sr);
        // Must be monotonically increasing from ~0.005 to ~0.015 (never jumping to 1.0!)
        for w in out_l.windows(2) {
            assert!(
                w[1] + 1e-6 >= w[0] && w[1] < 0.02,
                "AUDIO-N6 discontinuity: {} -> {}",
                w[0],
                w[1]
            );
        }
    }
}
