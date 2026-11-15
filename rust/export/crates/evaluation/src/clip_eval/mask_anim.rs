use std::collections::HashMap;

use ner_snapshot::KeyframeTrack;

use crate::keyframe_eval;
use crate::types::{Mask, MaskShape};

/// Sample and apply any animated keyframes or tracking affines targeting this mask.
///
/// Supported channels under `mask.{id}.<channel>` (or fallback `mask.{asset_id}.<channel>`):
/// - `feather` / `feather_norm`: feather radius
/// - `expansion` / `expansion_norm`: dilation / erosion
/// - `opacity`: mask alpha multiplier
/// - `rotation`: rotation in degrees
/// - `cornerRadius` / `corner_radius`: rectangle corner radius
/// - `positionX` / `x`: normalized center X
/// - `positionY` / `y`: normalized center Y
/// - `scaleX` / `width`: width / scale X
/// - `scaleY` / `height`: height / scale Y
/// - `a`, `b`, `c`, `d`, `tx`, `ty`: seed->frame tracking affine (element-fraction space)
pub fn apply_mask_keyframes(
    mask: &mut Mask,
    mask_id: Option<&str>,
    asset_id: Option<&str>,
    keyframes: Option<&HashMap<String, KeyframeTrack>>,
    time_ms: f64,
) {
    if !mask.path_keyframes.is_empty() {
        apply_path_keyframes(mask, time_ms);
    }

    let Some(tracks) = keyframes else {
        return;
    };

    let sample_prop = |prop: &str, alt: Option<&str>, default: f64| -> f64 {
        let check = |target_id: &str| {
            if let Some(t) = tracks.get(&format!("mask.{target_id}.{prop}")) {
                return Some(keyframe_eval::sample_track(t, time_ms));
            }
            if let Some(alt_name) = alt {
                if let Some(t) = tracks.get(&format!("mask.{target_id}.{alt_name}")) {
                    return Some(keyframe_eval::sample_track(t, time_ms));
                }
            }
            None
        };

        if let Some(id) = mask_id {
            if let Some(v) = check(id) {
                return v;
            }
        }
        if let Some(aid) = asset_id {
            if let Some(v) = check(aid) {
                return v;
            }
        }
        default
    };

    mask.feather_norm = sample_prop("feather", Some("feather_norm"), mask.feather_norm);
    mask.expansion_norm = sample_prop("expansion", Some("expansion_norm"), mask.expansion_norm);
    mask.opacity = sample_prop("opacity", None, mask.opacity);
    mask.rotation = sample_prop("rotation", None, mask.rotation);
    mask.corner_radius = sample_prop("cornerRadius", Some("corner_radius"), mask.corner_radius);
    mask.x = sample_prop("positionX", Some("x"), mask.x);
    mask.y = sample_prop("positionY", Some("y"), mask.y);
    mask.width = sample_prop("scaleX", Some("width"), mask.width);
    mask.height = sample_prop("scaleY", Some("height"), mask.height);

    // Defensive normalization for values that arrive in editor units (px / percent)
    if mask.opacity > 1.0 {
        mask.opacity /= 100.0;
    }
    mask.opacity = mask.opacity.clamp(0.0, 1.0);
    if mask.feather_norm > 1.0 {
        mask.feather_norm = (mask.feather_norm / 1920.0).clamp(0.0, 1.0);
    }
    if mask.expansion_norm > 1.0 || mask.expansion_norm < -1.0 {
        mask.expansion_norm = (mask.expansion_norm / 1920.0).clamp(-1.0, 1.0);
    }

    // Matte frames are already tracked; applying the geometry affine would
    // move a shape that is not sampled.
    if mask.matte.is_none() {
        let mut applied = false;
        if let Some(id) = mask_id {
            applied = apply_tracked_affine(mask, id, keyframes, time_ms);
        }
        if !applied {
            if let Some(aid) = asset_id {
                apply_tracked_affine(mask, aid, keyframes, time_ms);
            }
        }
    }
}

/// Sample the `mask.{id}.a|b|c|d|tx|ty` tracks and map the mask geometry.
///
/// The affine lives in element-fraction space, matching the canonical mask
/// build. Oval/rect only consume the similarity's center + axis scale;
/// custom paths consume the full affine, which is why freeform tracking
/// (including rotation) stays exact.
pub fn apply_tracked_affine(
    mask: &mut Mask,
    mask_id: &str,
    keyframes: Option<&HashMap<String, KeyframeTrack>>,
    time_ms: f64,
) -> bool {
    let Some(tracks) = keyframes else {
        return false;
    };
    let prefix = format!("mask.{mask_id}.");
    if !tracks.contains_key(&format!("{prefix}a")) {
        return false;
    }
    let sample = |suffix: &str, default: f64| -> f64 {
        tracks
            .get(&format!("{prefix}{suffix}"))
            .map(|t| keyframe_eval::sample_track(t, time_ms))
            .unwrap_or(default)
    };
    let (a, b, c, d) = (sample("a", 1.0), sample("b", 0.0), sample("c", 0.0), sample("d", 1.0));
    let (tx, ty) = (sample("tx", 0.0), sample("ty", 0.0));
    let is_identity = (a - 1.0).abs() < 1e-9
        && b.abs() < 1e-9
        && c.abs() < 1e-9
        && (d - 1.0).abs() < 1e-9
        && tx.abs() < 1e-9
        && ty.abs() < 1e-9;
    if is_identity {
        return true;
    }

    let (cx, cy) = (mask.x, mask.y);
    let ncx = a * cx + c * cy + tx;
    let ncy = b * cx + d * cy + ty;

    match mask.mask_type {
        MaskShape::Custom => {
            for p in mask.points.iter_mut() {
                *p = (a * p.0 + c * p.1 + tx, b * p.0 + d * p.1 + ty);
            }
            if let Some(ref bp) = mask.bezier_path {
                mask.bezier_path = Some(bp.transform_affine(a, b, c, d, tx, ty));
            }
            mask.x = ncx;
            mask.y = ncy;
        }
        _ => {
            // Column norms = the transformed axis lengths (uniform scale for
            // the tracker's similarity steps, degenerate-safe via max()).
            mask.width *= (a * a + b * b).sqrt().max(1e-9);
            mask.height *= (c * c + d * d).sqrt().max(1e-9);
            mask.x = ncx;
            mask.y = ncy;
        }
    }
    true
}

/// Evaluate keyframed Bézier path geometry at `time_ms` using topology-safe interpolation.
pub fn apply_path_keyframes(mask: &mut Mask, time_ms: f64) {
    let kfs = &mask.path_keyframes;
    if kfs.is_empty() {
        return;
    }
    let path = if kfs.len() == 1 || time_ms <= kfs[0].time_ms {
        kfs[0].path.clone()
    } else if time_ms >= kfs[kfs.len() - 1].time_ms {
        kfs[kfs.len() - 1].path.clone()
    } else {
        let mut idx = 0;
        for i in 0..kfs.len() - 1 {
            if time_ms >= kfs[i].time_ms && time_ms <= kfs[i + 1].time_ms {
                idx = i;
                break;
            }
        }
        let dt = kfs[idx + 1].time_ms - kfs[idx].time_ms;
        let t = if dt > 1e-6 {
            (time_ms - kfs[idx].time_ms) / dt
        } else {
            0.0
        };
        // Honor the path keyframe's interpolation for the easing of the vertex
        // lerp (2026-11-13). The LEFT keyframe's mode governs, matching the
        // track-segment semantics. Unsupported / absent easing stays linear;
        // "preset" cannot resolve without an id and stays linear (documented).
        let eased = match kfs[idx].interpolation.as_deref().unwrap_or("linear") {
            "hold" | "step" => 0.0,
            "linear" => t,
            "ease-in" => ner_curves::easing::evaluate_preset("ease-in", None, t),
            "ease-out" => ner_curves::easing::evaluate_preset("ease-out", None, t),
            "ease-in-out" => ner_curves::easing::evaluate_preset("ease-in-out", None, t),
            _ => t,
        };
        kfs[idx].path.interpolate(&kfs[idx + 1].path, eased)
    };

    let flattened = path.flatten(0.005);
    mask.points = flattened.into_iter().map(|p| (p[0], p[1])).collect();
    mask.bezier_path = Some(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_mask_intel::{BezierPath, PathVertex};
    use ner_snapshot::Keyframe;

    #[test]
    fn test_mask_path_keyframe_evaluation() {
        let p0 = BezierPath {
            closed: true,
            vertices: vec![
                PathVertex::corner_with_id("pt_0", [0.0, 0.0]),
                PathVertex::corner_with_id("pt_1", [1.0, 0.0]),
                PathVertex::corner_with_id("pt_2", [1.0, 1.0]),
            ],
        };
        let p1 = BezierPath {
            closed: true,
            vertices: vec![
                PathVertex::corner_with_id("pt_0", [0.2, 0.2]),
                PathVertex::corner_with_id("pt_1", [1.2, 0.4]),
                PathVertex::corner_with_id("pt_2", [0.8, 1.6]),
            ],
        };

        let mut mask = Mask {
            mask_type: MaskShape::Custom,
            path_keyframes: vec![
                crate::types::PathKeyframe {
                    id: "kf0".into(),
                    time_ms: 0.0,
                    path: p0,
                    interpolation: Some("linear".into()),
                },
                crate::types::PathKeyframe {
                    id: "kf1".into(),
                    time_ms: 1000.0,
                    path: p1,
                    interpolation: Some("linear".into()),
                },
            ],
            ..Default::default()
        };

        // At t=0
        apply_mask_keyframes(&mut mask, Some("m1"), None, None, 0.0);
        assert!((mask.bezier_path.as_ref().unwrap().vertices[0].p[0] - 0.0).abs() < 1e-6);

        // At t=500 (midpoint interpolation)
        apply_mask_keyframes(&mut mask, Some("m1"), None, None, 500.0);
        let mid_v0 = mask.bezier_path.as_ref().unwrap().vertices[0].p;
        assert!((mid_v0[0] - 0.1).abs() < 1e-6, "expected 0.1, got {}", mid_v0[0]);
        assert!((mid_v0[1] - 0.1).abs() < 1e-6, "expected 0.1, got {}", mid_v0[1]);
        assert!(!mask.points.is_empty(), "points must be flattened from interpolated path");

        // At t=1000
        apply_mask_keyframes(&mut mask, Some("m1"), None, None, 1000.0);
        assert!((mask.bezier_path.as_ref().unwrap().vertices[0].p[0] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn test_mask_property_keyframe_sampling() {
        let mut tracks = HashMap::new();
        // Feather animated from 0.0 at t=0 to 0.5 at t=1000
        tracks.insert(
            "mask.m1.feather".to_string(),
            KeyframeTrack {
                property: "mask.m1.feather".to_string(),
                default_value: 0.0,
                keyframes: vec![
                    Keyframe {
                        time: 0.0,
                        value: 0.0,
                        interpolation: "linear".into(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                    Keyframe {
                        time: 1000.0,
                        value: 0.5,
                        interpolation: "linear".into(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                ],
            },
        );

        // PositionX animated from 0.2 at t=0 to 0.8 at t=1000
        tracks.insert(
            "mask.m1.positionX".to_string(),
            KeyframeTrack {
                property: "mask.m1.positionX".to_string(),
                default_value: 0.5,
                keyframes: vec![
                    Keyframe {
                        time: 0.0,
                        value: 0.2,
                        interpolation: "linear".into(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                    Keyframe {
                        time: 1000.0,
                        value: 0.8,
                        interpolation: "linear".into(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                ],
            },
        );

        let mut mask = Mask {
            mask_type: MaskShape::Rectangle,
            x: 0.0,
            y: 0.5,
            width: 0.4,
            height: 0.4,
            rotation: 0.0,
            inverted: false,
            combine: ner_mask_intel::CombineMode::Lighten,
            feather_norm: 0.0,
            corner_radius: 0.0,
            opacity: 1.0,
            expansion_norm: 0.0,
            points: vec![],
            matte: None,
            bezier_path: None,
            path_keyframes: Vec::new(),
        };

        apply_mask_keyframes(&mut mask, Some("m1"), None, Some(&tracks), 500.0);

        assert!((mask.feather_norm - 0.25).abs() < 1e-4, "feather should interpolate to 0.25 at t=500, got {}", mask.feather_norm);
        assert!((mask.x - 0.5).abs() < 1e-4, "x should interpolate to 0.5 at t=500, got {}", mask.x);
    }
}
