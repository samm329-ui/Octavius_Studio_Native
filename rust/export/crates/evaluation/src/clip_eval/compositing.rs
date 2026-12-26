use std::collections::HashMap;

use ner_snapshot::{Clip, ClipType as SnapshotClipType, KeyframeTrack, ProjectState};

use super::transform::get_keyframe_value;
use crate::types::*;

pub fn compute_z_index(project: &ProjectState, clip: &Clip) -> i32 {
    let track_order = project
        .tracks
        .iter()
        .find(|t| t.id == clip.track_id)
        .map(|t| t.order)
        .unwrap_or(0);
    compute_z_index_for_order(clip, track_order)
}

pub(crate) fn compute_z_index_for_order(clip: &Clip, track_order: u32) -> i32 {
    let track_order = track_order as i32;
    let is_adjustment = clip.clip_type == SnapshotClipType::Adjustment;
    if is_adjustment {
        track_order * 1000 + 500
    } else {
        track_order * 1000
    }
}

pub fn evaluate_compositing(
    _project: &ProjectState,
    clip: &Clip,
    _ctx: &FrameContext,
    keyframe_data: Option<&HashMap<String, KeyframeTrack>>,
    frame_idx: u64,
    is_representative: bool,
    clip_time_ms: f64,
) -> EvaluatedCompositing {
    let base = &clip.transform;

    let opacity = get_keyframe_value(
        keyframe_data,
        "opacity",
        clip_time_ms,
        base.opacity,
        &clip.id,
        frame_idx,
        is_representative,
    );

    let blend_mode_str = clip
        .details
        .get("blendMode")
        .and_then(|v| v.as_str())
        .unwrap_or("normal");
    let blend_mode = match blend_mode_str {
        "dissolve" => BlendMode::Dissolve,
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "color-dodge" => BlendMode::ColorDodge,
        "color-burn" => BlendMode::ColorBurn,
        "hard-light" => BlendMode::HardLight,
        "soft-light" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "hue" => BlendMode::Hue,
        "saturation" => BlendMode::Saturation,
        "color" => BlendMode::Color,
        "luminosity" => BlendMode::Luminosity,
        "linear-burn" => BlendMode::LinearBurn,
        "darker-color" => BlendMode::DarkerColor,
        "linear-dodge" => BlendMode::LinearDodge,
        "lighter-color" => BlendMode::LighterColor,
        "vivid-light" => BlendMode::VividLight,
        "linear-light" => BlendMode::LinearLight,
        "pin-light" => BlendMode::PinLight,
        "hard-mix" => BlendMode::HardMix,
        "subtract" => BlendMode::Subtract,
        "divide" => BlendMode::Divide,
        "linear-dodge-add" => BlendMode::LinearDodge, // alias from Premiere "Linear Dodge (Add)"
        _ => {
            if blend_mode_str != "normal" {
                tracing::warn!(
                    "[EVAL] unknown blendMode '{}' → Normal fallback (clip={})",
                    blend_mode_str,
                    clip.id
                );
            }
            BlendMode::Normal
        }
    };

    // Blend-mode param: HSL modes use 0.5 as neutral; Dissolve carries a
    // per-clip stable hash seed (0..1) so per-pixel dithering is deterministic
    // and temporally stable. Filled here so CPU and GPU see the same seed
    // through EvaluatedCompositing/CompositeLayer.
    let blend_mode_param = if matches!(
        blend_mode,
        BlendMode::Hue | BlendMode::Saturation | BlendMode::Color | BlendMode::Luminosity
    ) {
        Some(0.5_f64)
    } else if matches!(blend_mode, BlendMode::Dissolve) {
        // FNV-1a hash of clip id → 0..1
        let mut h: u64 = 14695981039346656037;
        for b in clip.id.bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(1099511628211);
        }
        // Mix in frame index for uniqueness across evaluations while staying
        // frame-stable within one render (seed doesn't vary per frame).
        let seed = (h % 1000000) as f64 / 1000000.0;
        Some(seed)
    } else {
        None
    };

    EvaluatedCompositing {
        opacity,
        blend_mode,
        blend_mode_param,
    }
}
