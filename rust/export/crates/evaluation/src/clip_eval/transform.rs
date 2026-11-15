use std::collections::HashMap;

use ner_snapshot::{Clip, KeyframeTrack, ProjectState};
use tracing::debug;

use crate::keyframe_eval;
use crate::types::*;

pub fn get_keyframe_value(
    keyframe_data: Option<&HashMap<String, KeyframeTrack>>,
    property: &str,
    time_ms: f64,
    default: f64,
    clip_id: &str,
    frame_idx: u64,
    is_representative: bool,
) -> f64 {
    match keyframe_data {
        Some(tracks) => match tracks.get(property) {
            Some(track) => {
                let resolved = keyframe_eval::sample_track(track, time_ms);
                if is_representative {
                    debug!(
                        "[KEYFRAME] frame={} clip={} property={} time_ms={:.2} num_keyframes={} default={} resolved={}",
                        frame_idx, clip_id, property, time_ms, track.keyframes.len(), track.default_value, resolved
                    );
                }
                resolved
            }
            None => {
                if is_representative {
                    debug!(
                        "[KEYFRAME] frame={} clip={} property={} time_ms={:.2} NO_TRACK default={}",
                        frame_idx, clip_id, property, time_ms, default
                    );
                }
                default
            }
        },
        None => default,
    }
}

/// Structured keyframe interpolation moved to `keyframe_eval::sample_track`.
///
/// This module used to carry its own `interpolate_keyframes_structured`, a
/// near-copy of the sampler. It was NOT identical, and the differences were
/// real bugs rather than style:
///
///   - degenerate segment (two keyframes at the same time): this copy divided by
///     `(b.time - a.time).max(1e-9)`, which yields a huge `u`, so the eased
///     result was garbage; `sample_track` returns `b.value`, matching the
///     "later keyframe wins" rule the tuple API's NaN guard approximates.
///   - `hold`/`step`: this copy special-cased them, `sample_track` relies on
///     `segment_progress` returning the 0 sentinel — both land on `a.value`,
///     so that one was harmless duplication.
///   - the non-finite guard: this copy fell back to the linear `u`;
///     `sample_track` does not need it because the catalog never returns
///     non-finite for a known id.
///
/// With two samplers, a transform property and an effect property could resolve
/// the SAME keyframe differently. Hard rule §1.15 puts the math in exactly one
/// place, so this module now calls `keyframe_eval::sample_track` like every
/// other consumer.

pub fn evaluate_transform(
    _project: &ProjectState,
    clip: &Clip,
    _ctx: &FrameContext,
    keyframe_data: Option<&HashMap<String, KeyframeTrack>>,
    frame_idx: u64,
    is_representative: bool,
    clip_time_ms: f64,
) -> EvaluatedTransform {
    let base = &clip.transform;

    let x = get_keyframe_value(
        keyframe_data,
        "x",
        clip_time_ms,
        base.x,
        &clip.id,
        frame_idx,
        is_representative,
    );
    let y = get_keyframe_value(
        keyframe_data,
        "y",
        clip_time_ms,
        base.y,
        &clip.id,
        frame_idx,
        is_representative,
    );
    let scale_x = get_keyframe_value(
        keyframe_data,
        "scaleX",
        clip_time_ms,
        base.scale_x,
        &clip.id,
        frame_idx,
        is_representative,
    );
    let scale_y = get_keyframe_value(
        keyframe_data,
        "scaleY",
        clip_time_ms,
        base.scale_y,
        &clip.id,
        frame_idx,
        is_representative,
    );
    let rotate = get_keyframe_value(
        keyframe_data,
        "rotate",
        clip_time_ms,
        base.rotate,
        &clip.id,
        frame_idx,
        is_representative,
    );
    let anchor_x = get_keyframe_value(
        keyframe_data,
        "anchorX",
        clip_time_ms,
        base.anchor_x,
        &clip.id,
        frame_idx,
        is_representative,
    );
    let anchor_y = get_keyframe_value(
        keyframe_data,
        "anchorY",
        clip_time_ms,
        base.anchor_y,
        &clip.id,
        frame_idx,
        is_representative,
    );

    let width = clip
        .details
        .get("width")
        .and_then(|v| v.as_f64())
        .filter(|v| *v > 0.0)
        .unwrap_or(0.0);
    let height = clip
        .details
        .get("height")
        .and_then(|v| v.as_f64())
        .filter(|v| *v > 0.0)
        .unwrap_or(0.0);

    EvaluatedTransform {
        x,
        y,
        scale_x,
        scale_y,
        rotate,
        anchor_x,
        anchor_y,
        width,
        height,
        flip_x: base.flip_x,
        flip_y: base.flip_y,
    }
}
