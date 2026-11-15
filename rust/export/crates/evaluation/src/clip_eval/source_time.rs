//! Source-media time resolution for video/image clips.
//!
//! This is the single implementation of the display-relative → source-time
//! mapping (static rate, keyframed speed LUT, reverse mirror and endpoint
//! clamp). It is used both by the media seek path and by matte evaluation, so
//! a matte indexed in the `source` domain resolves at exactly the frame the
//! decoder is asked for. Never duplicate this math elsewhere.

use std::collections::HashMap;

use ner_snapshot::{Clip, KeyframeTrack};

use crate::keyframe_eval;

pub(crate) struct SourceTime {
    /// Source-media time in ms after trim/speed/reverse, clamped to the trim
    /// window (the same value handed to the media provider).
    pub local_ms: f64,
    /// Trim in-point actually used (transition-aware).
    pub trim_from: f64,
    pub is_reversed: bool,
}

pub(crate) fn resolve_source_time(
    clip: &Clip,
    keyframe_data: Option<&HashMap<String, KeyframeTrack>>,
    ctx_time_ms: f64,
    in_transition_window: bool,
    effective_display_from: f64,
    effective_trim_from: f64,
) -> SourceTime {
    let trim_from = if in_transition_window && effective_display_from != clip.display.from {
        effective_trim_from
    } else {
        clip.trim.from
    };
    let mut display_relative_ms = if in_transition_window && effective_display_from != clip.display.from
    {
        ctx_time_ms - effective_display_from
    } else {
        ctx_time_ms - clip.display.from
    };
    // Freeze guard: hold the first frame while the transition window precedes
    // the clip's display.from.
    if in_transition_window && display_relative_ms < 0.0 {
        display_relative_ms = 0.0;
    }

    let raw_local = match keyframe_data.and_then(|kf| kf.get("timeRemap")) {
        Some(track) if track.keyframes.len() > 1 => {
            let kfs: Vec<ner_curves::CurveKeyframe> = track
                .keyframes
                .iter()
                .map(|k| ner_curves::CurveKeyframe {
                    time: k.time,
                    value: k.value,
                    // project_state already resolved outgoing_interpolation into
                    // this field — structured segments carry per-segment easing.
                    interpolation: k.interpolation.clone(),
                    out_handle: k.out_handle,
                    in_handle: k.in_handle,
                    preset_id: k.preset_id.clone(),
                    preset_params: k.preset_params.clone(),
                })
                .collect();
            trim_from
                + keyframe_eval::compute_source_time_at_frame_structured(
                    &kfs,
                    track.default_value,
                    display_relative_ms,
                    16,
                )
        }
        _ => {
            // Static timeRemap / playbackRate fallback — mirrors
            // video.tsx `effectivePlaybackRate = max(0.0625,
            // (timeRemap/100)*playbackRate)` and audio.tsx.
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
            let effective = (time_remap_pct / 100.0) * playback_rate.max(0.0);
            let factor = effective.max(0.0625);
            trim_from + display_relative_ms * factor
        }
    };

    // Reverse playback mirrors the forward source-time mapping inside the
    // trim window: source = trim.to − (forward − trim.from).
    let is_reversed = clip.details.get("reverse").and_then(|v| v.as_bool()) == Some(true)
        && clip.trim.to > clip.trim.from;
    let raw_local = if is_reversed {
        let mirrored = clip.trim.to - (raw_local - trim_from);
        if mirrored >= clip.trim.to {
            // 0.5 ms sits inside any real frame while staying on the last
            // valid source frame.
            clip.trim.to - 0.5
        } else {
            mirrored
        }
    } else {
        raw_local
    };

    // Preview parity clamp: the browser clamps the outgoing source time to
    // [trimFrom, trimTo] so transitions hold the last real frame instead of
    // seeking into the decoder dead-zone.
    let local_ms = if clip.trim.to > clip.trim.from {
        raw_local.max(clip.trim.from).min(clip.trim.to)
    } else if clip.trim.to > 0.0 {
        raw_local.max(clip.trim.from).min(clip.trim.to)
    } else {
        raw_local.max(clip.trim.from)
    };

    SourceTime {
        local_ms,
        trim_from,
        is_reversed,
    }
}
