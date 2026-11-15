use super::*;
use crate::keyframe_eval;
use ner_protocol::snapshot::{TimeRange, Transform as SnapshotTransform};
use ner_snapshot::{ClipType, KeyframeTrack, ProjectState, Track};

fn make_clip(details: serde_json::Value) -> Clip {
    Clip {
        id: "clip-1".to_string(),
        name: "clip-1".to_string(),
        clip_type: ClipType::ColorMatte,
        track_id: "track-1".to_string(),
        display: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        transform: SnapshotTransform {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            opacity: 1.0,
            flip_x: false,
            flip_y: false,
            anchor_x: 0.5,
            anchor_y: 0.5,
        },
        details: details.as_object().unwrap().clone().into_iter().collect(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    }
}

fn project() -> ProjectState {
    ProjectState {
        width: 320,
        height: 180,
        fps: 30.0,
        duration_ms: 1000.0,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".to_string(),
            value: "#000000".to_string(),
        },
        tracks: vec![Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec!["clip-1".to_string()],
            solo: false,
            effects: vec![],
        }],
        clips: vec![],
        transitions: vec![],
        keyframe_tracks: std::collections::HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: std::collections::HashMap::new(),
        },
        total_frames: 31,
    }
}

#[test]
fn evaluate_masks_maps_type_aliases() {
    let clip = make_clip(serde_json::json!({
        "masks": { "masks": [
            { "type": "ellipse", "x": 0.5, "y": 0.5 },
            { "type": "rect", "x": 0.5, "y": 0.5 },
            { "type": "polygon", "points": [{"x":0.2,"y":0.2},{"x":0.8,"y":0.2},{"x":0.5,"y":0.8}] },
            { "type": "nonsense" },
        ] },
    }));
    let masks = evaluate_masks(&clip, None, 0.0);
    assert_eq!(masks.len(), 3, "unknown types are dropped");
    assert_eq!(masks[0].mask_type, MaskShape::Oval, "ellipse -> Oval");
    assert_eq!(
        masks[1].mask_type,
        MaskShape::Rectangle,
        "rect -> Rectangle"
    );
    assert_eq!(masks[2].mask_type, MaskShape::Custom, "polygon -> Custom");
    assert_eq!(masks[2].points.len(), 3);
}

#[test]
fn evaluate_masks_skips_disabled() {
    let clip = make_clip(serde_json::json!({
        "masks": { "masks": [
            { "type": "rectangle", "enabled": false },
            { "type": "oval", "enabled": true },
        ] },
    }));
    let masks = evaluate_masks(&clip, None, 0.0);
    assert_eq!(masks.len(), 1, "disabled masks are skipped");
    assert_eq!(masks[0].mask_type, MaskShape::Oval);
}

#[test]
fn evaluate_masks_parses_phase8_fields() {
    let clip = make_clip(serde_json::json!({
        "masks": { "masks": [{
            "type": "rectangle",
            "x": 0.25, "y": 0.5,
            "width": 0.5, "height": 1.0,
            "rotation": 30.0,
            "inverted": true,
            "feather": 0.1,
            "cornerRadius": 0.5,
            "opacity": 0.5,
        }] },
    }));
    let masks = evaluate_masks(&clip, None, 0.0);
    assert_eq!(masks.len(), 1);
    assert_eq!(masks[0].x, 0.25);
    assert_eq!(masks[0].feather_norm, 0.1);
    assert_eq!(masks[0].corner_radius, 0.5);
    assert_eq!(masks[0].opacity, 0.5);
    assert!(masks[0].inverted);
}

#[test]
fn evaluate_masks_empty_when_absent() {
    let clip = make_clip(serde_json::json!({ "color": "#ff0000" }));
    assert!(evaluate_masks(&clip, None, 0.0).is_empty());
}

#[test]
fn evaluate_masks_resolves_reusable_mask_asset() {
    let clip = make_clip(serde_json::json!({
        "maskAssets": {
            "assets": [{
                "id": "asset-shared-1",
                "name": "Shared Custom Mask",
                "mask": {
                    "type": "custom",
                    "points": [{"x": 0.2, "y": 0.2}, {"x": 0.8, "y": 0.2}, {"x": 0.5, "y": 0.8}],
                    "feather": 0.12,
                    "expansion": 0.04,
                    "inverted": true,
                    "opacity": 0.85
                }
            }]
        },
        "masks": {
            "masks": [{
                "id": "instance-1",
                "maskAssetId": "asset-shared-1"
            }]
        }
    }));
    let masks = evaluate_masks(&clip, None, 0.0);
    assert_eq!(masks.len(), 1);
    assert_eq!(masks[0].mask_type, MaskShape::Custom);
    assert_eq!(masks[0].points.len(), 3);
    assert_eq!(masks[0].feather_norm, 0.12);
    assert_eq!(masks[0].expansion_norm, 0.04);
    assert!(masks[0].inverted);
    assert_eq!(masks[0].opacity, 0.85);
}

#[test]
fn evaluate_masks_applies_tracked_affine() {
    // One mask, tracked +10% of the frame width by 1000 ms.
    let clip = make_clip(serde_json::json!({
        "masks": { "masks": [{
            "id": "m1",
            "type": "oval",
            "x": 0.5, "y": 0.5, "width": 0.2, "height": 0.2,
        }] },
    }));
    let track = |prop: &str, from: f64, to: f64| {
        (
            prop.to_string(),
            ner_snapshot::KeyframeTrack {
                property: prop.to_string(),
                default_value: from,
                keyframes: vec![
                    ner_snapshot::Keyframe {
                        time: 0.0,
                        value: from,
                        interpolation: "linear".to_string(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                    ner_snapshot::Keyframe {
                        time: 1000.0,
                        value: to,
                        interpolation: "linear".to_string(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                ],
            },
        )
    };
    let tracks: std::collections::HashMap<String, ner_snapshot::KeyframeTrack> = [
        track("mask.m1.a", 1.0, 1.0),
        track("mask.m1.b", 0.0, 0.0),
        track("mask.m1.c", 0.0, 0.0),
        track("mask.m1.d", 1.0, 1.0),
        track("mask.m1.tx", 0.0, 0.1),
        track("mask.m1.ty", 0.0, 0.0),
    ]
    .into_iter()
    .collect();

    let at_start = evaluate_masks(&clip, Some(&tracks), 0.0);
    assert_eq!(at_start.len(), 1);
    assert!((at_start[0].x - 0.5).abs() < 1e-9);
    assert!((at_start[0].width - 0.2).abs() < 1e-9);

    let tracked = evaluate_masks(&clip, Some(&tracks), 1000.0);
    assert!((tracked[0].x - 0.6).abs() < 1e-9, "center follows tx");
    assert!((tracked[0].width - 0.2).abs() < 1e-9, "uniform scale 1 keeps size");

    // A uniform scale of 2 doubles the axis sizes around the transformed center.
    let mut scaled = tracks.clone();
    scaled.insert("mask.m1.a".to_string(), track("mask.m1.a", 2.0, 2.0).1);
    scaled.insert("mask.m1.d".to_string(), track("mask.m1.d", 2.0, 2.0).1);
    let scaled_masks = evaluate_masks(&clip, Some(&scaled), 0.0);
    assert!((scaled_masks[0].width - 0.4).abs() < 1e-9);
    assert!((scaled_masks[0].height - 0.4).abs() < 1e-9);
    assert!((scaled_masks[0].x - 1.0).abs() < 1e-9, "center maps through the affine");
}

#[test]
fn evaluate_shape_defaults_gray() {
    let clip = make_clip(serde_json::json!({}));
    let shape = evaluate_shape(&project(), &clip).expect("shape eval");
    assert_eq!(shape.fill, [0x80, 0x80, 0x80, 255]);
    assert_eq!(shape.border_radius_norm, 0.0);
}

#[test]
fn evaluate_shape_prefers_background_color_over_shape_fill() {
    let clip = make_clip(serde_json::json!({
        "backgroundColor": "#ff0000",
        "shapeFill": "#00ff00",
    }));
    let shape = evaluate_shape(&project(), &clip).expect("shape eval");
    assert_eq!(shape.fill, [0xff, 0x00, 0x00, 255]);
}

#[test]
fn evaluate_shape_uses_shape_fill_as_fallback() {
    let clip = make_clip(serde_json::json!({ "shapeFill": "#00ff00ff" }));
    let shape = evaluate_shape(&project(), &clip).expect("shape eval");
    assert_eq!(shape.fill, [0x00, 0xff, 0x00, 0xff]);
}

#[test]
fn evaluate_shape_border_radius_maps_to_norm() {
    // min_canvas = min(320,180) = 180. radius_px = min(600,120)*(50/100) = 60.
    // border_radius_norm = (2*60)/180 = 0.666...
    let clip = make_clip(serde_json::json!({ "borderRadius": 50 }));
    let shape = evaluate_shape(&project(), &clip).expect("shape eval");
    let expected = (2.0 * 60.0) / 180.0;
    assert!((shape.border_radius_norm - expected).abs() < 1e-9);
}

#[test]
fn evaluate_shape_clamps_border_radius() {
    let clip = make_clip(serde_json::json!({ "borderRadius": 250 }));
    let shape = evaluate_shape(&project(), &clip).expect("shape eval");
    assert!(shape.border_radius_norm <= 1.0, "radius clamps to 100%");
}

#[test]
fn evaluate_shape_falls_back_to_gray_on_bad_hex() {
    let clip = make_clip(serde_json::json!({ "backgroundColor": "not-a-color" }));
    let shape = evaluate_shape(&project(), &clip).expect("shape eval");
    assert_eq!(shape.fill, [0x80, 0x80, 0x80, 255]);
}

#[test]
fn parse_hex_color_6_and_8_digit() {
    assert_eq!(parse_hex_color("#ff0000"), Some([0xff, 0x00, 0x00, 0xff]));
    assert_eq!(parse_hex_color("#00ff0080"), Some([0x00, 0xff, 0x00, 0x80]));
    // The parser trims a leading '#' so a bare hex also works.
    assert_eq!(parse_hex_color("ff0000"), Some([0xff, 0x00, 0x00, 0xff]));
    assert_eq!(parse_hex_color("#123"), None);
    assert_eq!(parse_hex_color(""), None);
}

#[test]
fn mask_feather_coverage_falls_off_at_edge() {
    let mask = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        feather_norm: 0.1,
        opacity: 1.0,
        ..Default::default()
    };
    // Deep center: well inside (25px = 2.5σ for σ=10px) -> ~full visibility.
    assert!(
        mask.coverage_at(0.5, 0.5, 100.0, 100.0) > 0.99,
        "center near 1"
    );
    // Just outside the hard edge, within the feather band -> partial.
    let partial = mask.coverage_at(0.77, 0.5, 100.0, 100.0);
    assert!(
        partial > 0.0 && partial < 1.0,
        "feather edge is partial, got {partial}"
    );
    // Far outside the gaussian tail -> ~zero.
    assert!(
        mask.coverage_at(2.0, 0.5, 100.0, 100.0) < 0.001,
        "far outside ~0"
    );
}

#[test]
fn mask_feather_matches_erf_profile() {
    // Rectangle with an exact SDF (flat top edge at y=1.0). Feather
    // contract: σ = ½·feather, so feather_norm 0.1 over elem_w 100 =
    // a 10px transition, σ = 5px. Width 2.0 keeps x fully inside so
    // the edge is a flat line.
    let mask = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 2.0,
        height: 1.0,
        rotation: 0.0,
        inverted: false,
        feather_norm: 0.1,
        opacity: 1.0,
        ..Default::default()
    };
    // At the boundary (d=0) the soft coverage is exactly 0.5.
    assert!(
        (mask.coverage_at(0.5, 1.0, 100.0, 100.0) - 0.5).abs() < 1e-6,
        "edge s=0.5"
    );
    // At one sigma OUTSIDE (d=5px) coverage ≈ 0.1587 (1 - 0.8413).
    let at_sigma = mask.coverage_at(0.5, 1.05, 100.0, 100.0);
    assert!(
        (at_sigma - 0.1587).abs() < 1e-3,
        "one sigma outside ≈ 0.159, got {at_sigma}"
    );
    // At one sigma INSIDE (d=-5px) coverage ≈ 0.8413.
    let inside_sigma = mask.coverage_at(0.5, 0.95, 100.0, 100.0);
    assert!(
        (inside_sigma - 0.8413).abs() < 1e-3,
        "one sigma inside ≈ 0.841, got {inside_sigma}"
    );
}

#[test]
fn mask_no_feather_is_hard_edge() {
    let mask = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        feather_norm: 0.0,
        opacity: 1.0,
        ..Default::default()
    };
    assert_eq!(mask.coverage_at(0.5, 0.5, 100.0, 100.0), 1.0);
    assert_eq!(mask.coverage_at(0.76, 0.5, 100.0, 100.0), 0.0);
}

#[test]
fn mask_opacity_is_mask_strength() {
    // With opacity 0.4: inside fully visible (1.0), outside partial (1-0.4=0.6).
    let mask = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        feather_norm: 0.0,
        opacity: 0.4,
        ..Default::default()
    };
    assert_eq!(mask.coverage_at(0.5, 0.5, 100.0, 100.0), 1.0);
    assert!((mask.coverage_at(0.9, 0.5, 100.0, 100.0) - 0.6).abs() < 1e-9);
    // Inverted with opacity 0.4: inside -> 1-0.4=0.6, outside -> 1.0.
    let inv = Mask {
        inverted: true,
        ..mask
    };
    assert!((inv.coverage_at(0.5, 0.5, 100.0, 100.0) - 0.6).abs() < 1e-9);
    assert_eq!(inv.coverage_at(0.9, 0.5, 100.0, 100.0), 1.0);
}

#[test]
fn mask_union_is_max_visibility() {
    let a = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.3,
        y: 0.5,
        width: 0.3,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        feather_norm: 0.0,
        opacity: 1.0,
        ..Default::default()
    };
    let b = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.7,
        y: 0.5,
        width: 0.3,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        feather_norm: 0.0,
        opacity: 1.0,
        ..Default::default()
    };
    // Between the two rects (x=0.5) neither covers -> union = 0.
    assert_eq!(
        Mask::combined_coverage(&[a.clone(), b.clone()], 0.5, 0.5, 100.0, 100.0),
        0.0
    );
    // At x=0.35 inside A only -> 1.
    assert_eq!(
        Mask::combined_coverage(&[a, b], 0.35, 0.5, 100.0, 100.0),
        1.0
    );
}

#[test]
fn mask_oval_sdf_soft_edge() {
    let mask = Mask {
        mask_type: MaskShape::Oval,
        x: 0.5,
        y: 0.5,
        width: 0.4,
        height: 0.4,
        rotation: 0.0,
        inverted: false,
        feather_norm: 0.05,
        opacity: 1.0,
        ..Default::default()
    };
    // Center inside -> 1.0.
    assert_eq!(mask.coverage_at(0.5, 0.5, 100.0, 100.0), 1.0);
    // Outside the ellipse -> partial gaussian falloff, not hard.
    let out = mask.coverage_at(0.9, 0.5, 100.0, 100.0);
    assert!(out > 0.0 && out < 1.0, "oval feather partial, got {out}");
}

#[test]
fn mask_corner_radius_removes_corner() {
    let square = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        corner_radius: 0.0,
        ..Default::default()
    };
    let rounded = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        corner_radius: 1.0,
        ..Default::default()
    };
    // The exact corner is inside the square but outside the rounded rect.
    let corner = (0.745, 0.255);
    assert!(square.is_pixel_inside(corner.0, corner.1));
    assert!(!rounded.is_pixel_inside(corner.0, corner.1));
    // Center stays inside either way.
    assert!(rounded.is_pixel_inside(0.5, 0.5));
}

#[test]
fn combined_coverage_is_union_max() {
    let a = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.25,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        opacity: 0.3,
        ..Default::default()
    };
    let b = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        opacity: 0.9,
        ..Default::default()
    };
    // Visibility semantics: inside a mask -> 1.0 (opacity only dims the
    // outside gray-out); outside a mask -> 1 - opacity. Union = max.
    // Point in both -> both fully visible -> 1.0.
    let cov = Mask::combined_coverage(&[a.clone(), b.clone()], 0.4, 0.5, 100.0, 100.0);
    assert_eq!(cov, 1.0);
    // Point only in b -> b's 1.0 beats a's outside 0.7.
    let cov_b = Mask::combined_coverage(&[a.clone(), b.clone()], 0.6, 0.5, 100.0, 100.0);
    assert_eq!(cov_b, 1.0);
    // Point outside both -> the lighter gray-out wins: max(0.7, 0.1) = 0.7.
    let cov_none = Mask::combined_coverage(&[a, b], 0.9, 0.5, 100.0, 100.0);
    assert!(
        (cov_none - 0.7).abs() < 1e-9,
        "outside both = max(1-op), got {cov_none}"
    );
}

/// Square custom mask (element 100x100): x in 30..70, y in 30..70.
fn square_custom_mask(expansion_norm: f64) -> Mask {
    Mask {
        mask_type: MaskShape::Custom,
        x: 0.5,
        y: 0.5,
        width: 0.0,
        height: 0.0,
        rotation: 0.0,
        inverted: false,
        combine: Default::default(),
        feather_norm: 0.0,
        corner_radius: 0.0,
        opacity: 1.0,
        expansion_norm,
        points: vec![(0.3, 0.3), (0.7, 0.3), (0.7, 0.7), (0.3, 0.7)],
        matte: None,
        bezier_path: None,
        path_keyframes: Vec::new(),
    }
}

#[test]
fn mask_polygon_expansion_dilates_boundary() {
    // +10px expansion: a point 10px outside the original edge (x=80)
    // becomes the new 50% boundary (hard edge -> inside).
    let mask = square_custom_mask(0.1);
    assert_eq!(
        mask.coverage_at(0.80, 0.5, 100.0, 100.0),
        1.0,
        "10px outside the original edge is inside after +10px dilation"
    );
    assert_eq!(
        mask.coverage_at(0.85, 0.5, 100.0, 100.0),
        0.0,
        "15px outside the original edge stays outside"
    );
    // The original edge (x=70) is now deep inside.
    assert_eq!(mask.coverage_at(0.70, 0.5, 100.0, 100.0), 1.0);
}

#[test]
fn mask_polygon_expansion_erodes_boundary() {
    // -10px expansion: a point 8px inside the original edge (x=62) is
    // 2px OUTSIDE the eroded boundary. (Exactly at |e| inside — x=60 —
    // the point sits ON the eroded boundary, which is inclusive: d=0.)
    let mask = square_custom_mask(-0.1);
    assert_eq!(
        mask.coverage_at(0.62, 0.5, 100.0, 100.0),
        0.0,
        "8px inside the original edge is outside after -10px erosion"
    );
    assert_eq!(
        mask.coverage_at(0.55, 0.5, 100.0, 100.0),
        1.0,
        "deep interior stays inside"
    );
    assert_eq!(
        mask.coverage_at(0.60, 0.5, 100.0, 100.0),
        1.0,
        "on the eroded boundary -> inclusive inside"
    );
}

#[test]
fn mask_polygon_expansion_zero_matches_plain_polygon() {
    let plain = square_custom_mask(0.0);
    assert_eq!(plain.coverage_at(0.5, 0.5, 100.0, 100.0), 1.0);
    assert_eq!(plain.coverage_at(0.75, 0.5, 100.0, 100.0), 0.0);
    // Boundary behavior identical to the unshifted SDF: just outside is out.
    assert_eq!(plain.coverage_at(0.71, 0.5, 100.0, 100.0), 0.0);
}

#[test]
fn mask_polygon_expansion_composes_with_feather() {
    // With feather, the 50% coverage point must sit exactly at the
    // EXPANDED boundary (d - expansion = 0), not the original one.
    let mask = Mask {
        mask_type: MaskShape::Custom,
        x: 0.5,
        y: 0.5,
        width: 0.0,
        height: 0.0,
        rotation: 0.0,
        inverted: false,
        combine: Default::default(),
        feather_norm: 0.1, // 10px transition, σ = 5px
        corner_radius: 0.0,
        opacity: 1.0,
        expansion_norm: 0.1, // +10px dilation
        points: vec![(0.3, 0.3), (0.7, 0.3), (0.7, 0.7), (0.3, 0.7)],
        matte: None,
        bezier_path: None,
        path_keyframes: Vec::new(),
    };
    let s = mask.coverage_at(0.80, 0.5, 100.0, 100.0);
    assert!(
        (s - 0.5).abs() < 1e-6,
        "coverage at the dilated boundary = 0.5, got {s}"
    );
}

#[test]
fn mask_bezier_path_evaluates_adaptive_sdf() {
    let circle_path = ner_mask_intel::BezierPath::ellipse([0.5, 0.5], [0.2, 0.2]);
    let mask = Mask {
        mask_type: MaskShape::Custom,
        x: 0.5,
        y: 0.5,
        width: 0.0,
        height: 0.0,
        rotation: 0.0,
        inverted: false,
        combine: Default::default(),
        feather_norm: 0.0,
        corner_radius: 0.0,
        opacity: 1.0,
        expansion_norm: 0.0,
        points: Vec::new(),
        matte: None,
        bezier_path: Some(circle_path),
        path_keyframes: Vec::new(),
    };
    assert!(mask.is_pixel_inside(0.5, 0.5));
    assert_eq!(mask.coverage_at(0.5, 0.5, 100.0, 100.0), 1.0);
    assert!(!mask.is_pixel_inside(0.9, 0.9));
    assert_eq!(mask.coverage_at(0.9, 0.9, 100.0, 100.0), 0.0);
}

#[test]
fn plain_text_clip_level_box_unifies_group_box_and_suppresses_per_word() {
    // Regression (Round 6): a plain-text clip with a clip-level box must
    // produce ONE unified `caption_group_box` and suppress per-word
    // `word_box` entries. The per-word-override latch must key off the
    // `wordBoxes`/`wordBackgrounds` detail objects, NOT `word.background_color`
    // (which `build_layout` inherits from the clip-level `boxColor` via
    // `style.background_color`). Keying off `word.background_color` made every
    // clip-level box look like a per-word override, suppressing the unified
    // group box entirely (export fell back to two separate word boxes).
    let clip = Clip {
        id: "clip-1".to_string(),
        name: "clip-1".to_string(),
        clip_type: SnapshotClipType::Text,
        track_id: "track-1".to_string(),
        display: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        trim: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        transform: ner_protocol::snapshot::Transform::default(),
        details: serde_json::json!({
            "text": "New Text",
            "words": [
                {"word": "New", "start": 0.0, "end": 2000.0},
                {"word": "Text", "start": 0.0, "end": 2000.0}
            ],
            "wordBehavior": {"mode": "plain"},
            "fontSize": 48.0,
            "boxBackgroundEnabled": true,
            "boxColor": "#ff0000",
            "boxOpacity": 1.0,
            "boxPaddingX": 24.0,
            "boxPaddingY": 12.0,
            "boxRadius": 8.0
        })
        .as_object()
        .unwrap()
        .clone()
        .into_iter()
        .collect(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    };
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 1000.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = evaluate_clip(&project(), &clip, &ctx, 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    assert!(
        typo.caption_group_box.is_some(),
        "plain text clip-level box must yield a unified caption_group_box (got None)"
    );
    assert!(
        typo.words.iter().all(|w| w.word_box.is_none()),
        "per-word boxes must be suppressed when a unified group box exists"
    );
    // Padding from the clip-level boxPaddingX/Y must survive into the unified
    // group box. This pins the native mapping: `boxPaddingX` -> `caption_group_box.
    // padding_x`. If the export snapshot ever omits `boxPaddingX`/`boxPaddingY`
    // (only `boxColor`/`boxRadius`/`boxBorderWidth` are emitted), this asserts and
    // points at the upstream snapshot-emission gap rather than the evaluator.
    let gb_pad = typo.caption_group_box.as_ref().unwrap();
    assert_eq!(
        gb_pad.padding_x, 24.0,
        "clip-level boxPaddingX must reach the group box"
    );
    assert_eq!(
        gb_pad.padding_y, 12.0,
        "clip-level boxPaddingY must reach the group box"
    );

    // Sanity: with a genuine per-word override the group box is suppressed
    // and the per-word box is kept.
    let per_word = Clip {
        id: "clip-2".to_string(),
        name: "clip-2".to_string(),
        clip_type: SnapshotClipType::Text,
        track_id: "track-1".to_string(),
        display: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        trim: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        transform: ner_protocol::snapshot::Transform::default(),
        details: serde_json::json!({
            "text": "New Text",
            "words": [
                {"word": "New", "start": 0.0, "end": 2000.0},
                {"word": "Text", "start": 0.0, "end": 2000.0}
            ],
            "wordBehavior": {"mode": "plain"},
            "fontSize": 48.0,
            "boxBackgroundEnabled": true,
            "boxColor": "#ff0000",
            "wordBoxes": { "0": { "boxBackgroundEnabled": true, "boxColor": "#00ff00" } }
        })
        .as_object()
        .unwrap()
        .clone()
        .into_iter()
        .collect(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    };
    let evaluated_pw = evaluate_clip(&project(), &per_word, &ctx, 0, true).expect("evaluate");
    let typo_pw = evaluated_pw.typography.expect("typography present");
    assert!(
        typo_pw.caption_group_box.is_none(),
        "per-word background override must suppress the unified group box"
    );
    assert!(
        typo_pw.words.iter().any(|w| w.word_box.is_some()),
        "per-word background override must keep the per-word box"
    );
}

#[test]
fn plain_text_no_word_behavior_suppresses_per_word_boxes() {
    // Hard contract test (Render Contract §2): a plain Text clip (NO
    // `wordBehavior`, which would route through the caption TS-parity
    // layout) must STILL unify onto the single clip-level group box and set
    // every `WordLayout.word_box = None`. This is the exact contradiction the
    // export diagnostic reported: `caption_group_box.enabled=true` while
    // `words[].word_box.enabled=true`. The plain path (`layout_with_style_full`)
    // unconditionally resolves a per-word box from the inherited `boxColor`;
    // the centralized suppression in `evaluate_clip` must null it.
    let clip = Clip {
        id: "clip-plain".to_string(),
        name: "clip-plain".to_string(),
        clip_type: SnapshotClipType::Text,
        track_id: "track-1".to_string(),
        display: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        trim: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        transform: ner_protocol::snapshot::Transform::default(),
        details: serde_json::json!({
            "text": "New Text",
            "fontSize": 48.0,
            "boxBackgroundEnabled": true,
            "boxColor": "#ff0000",
            "boxPaddingX": 24.0,
            "boxPaddingY": 12.0,
            "boxRadius": 8.0
        })
        .as_object()
        .unwrap()
        .clone()
        .into_iter()
        .collect(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    };
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 1000.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = evaluate_clip(&project(), &clip, &ctx, 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    assert!(
        typo.caption_group_box.is_some(),
        "plain text clip-level box must yield a unified caption_group_box"
    );
    assert!(
        typo.words.iter().all(|w| w.word_box.is_none()),
        "plain text MUST NOT carry inherited per-word boxes when a group box exists \
             (contradiction: caption_group_box + word_box both enabled)"
    );
    let gb_pad = typo.caption_group_box.as_ref().unwrap();
    assert_eq!(
        gb_pad.padding_x, 24.0,
        "clip-level boxPaddingX must reach the group box"
    );
    assert_eq!(
        gb_pad.padding_y, 12.0,
        "clip-level boxPaddingY must reach the group box"
    );
}

#[test]
fn plain_text_clip_level_box_attaches_shadow_to_group_box() {
    // Regression (Round 7 + semantic fix): a clip-level unified group box
    // carries its drop shadow from the editor's BOX-shadow sources
    // (`boxShadow2` modern / legacy `boxShadow`). The editor's
    // `effects.shadow` is the TEXT Shadow control — Preview renders it as
    // a glyph `text-shadow`, never on the box. Asserting both halves here
    // locks the split so neither side leaks into the other again.
    let clip = Clip {
            id: "clip-shadow".to_string(),
            name: "clip-shadow".to_string(),
            clip_type: SnapshotClipType::Text,
            track_id: "track-1".to_string(),
            display: ner_protocol::snapshot::TimeRange { from: 0.0, to: 4000.0 },
            trim: ner_protocol::snapshot::TimeRange { from: 0.0, to: 4000.0 },
            transform: ner_protocol::snapshot::Transform::default(),
            details: serde_json::json!({
                "text": "New Text",
                "words": [
                    {"word": "New", "start": 0.0, "end": 2000.0},
                    {"word": "Text", "start": 0.0, "end": 2000.0}
                ],
                "wordBehavior": {"mode": "plain"},
                "fontSize": 48.0,
                "boxBackgroundEnabled": true,
                "boxColor": "#ff0000",
                "boxPaddingX": 24.0,
                "boxRadius": 8.0,
                "boxShadow2": { "enabled": true, "x": 18.0, "y": 2.0, "blur": 26.0, "color": "#000000" },
                "effects": { "shadow": { "enabled": true, "layers": [ { "x": 4.0, "y": 5.0, "blur": 6.0, "color": "#222222" } ] } }
            })
            .as_object()
            .unwrap()
            .clone()
            .into_iter()
            .collect(),
            effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: false,
            merged_clip_data: vec![],
            colormatte_color: None,
        };
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 1000.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = evaluate_clip(&project(), &clip, &ctx, 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    let gb = typo.caption_group_box.expect("caption_group_box present");
    let shadow = gb
        .shadow
        .expect("clip-level group box must carry the boxShadow2 drop shadow");
    assert_eq!(shadow.x, 18.0, "shadow.x must match boxShadow2.x");
    assert_eq!(shadow.y, 2.0, "shadow.y must match boxShadow2.y");
    assert_eq!(shadow.blur, 26.0, "shadow.blur must match boxShadow2.blur");

    // effects.shadow is the TEXT Shadow control: lands on every word's
    // glyph shadow, NOT on the group box (box carries boxShadow2 values).
    for w in &typo.words {
        let ws = w
            .word_shadow
            .as_ref()
            .expect("effects.shadow must produce a glyph word_shadow");
        assert_eq!(
            ws.x, 4.0,
            "glyph shadow.x must match effects.shadow layer x"
        );
        assert_eq!(
            ws.y, 5.0,
            "glyph shadow.y must match effects.shadow layer y"
        );
        assert_eq!(
            ws.blur, 6.0,
            "glyph shadow.blur must match effects.shadow layer blur"
        );
    }

    // Sanity: legacy `boxShadow` object also attaches to the group box.
    let legacy = Clip {
        id: "clip-shadow-legacy".to_string(),
        name: "clip-shadow-legacy".to_string(),
        clip_type: SnapshotClipType::Text,
        track_id: "track-1".to_string(),
        display: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        trim: ner_protocol::snapshot::TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        transform: ner_protocol::snapshot::Transform::default(),
        details: serde_json::json!({
            "text": "New Text",
            "words": [ {"word": "New", "start": 0.0, "end": 2000.0} ],
            "wordBehavior": {"mode": "plain"},
            "fontSize": 48.0,
            "boxBackgroundEnabled": true,
            "boxColor": "#ff0000",
            "boxShadow": { "x": 5.0, "y": 6.0, "blur": 7.0, "color": "#111111" }
        })
        .as_object()
        .unwrap()
        .clone()
        .into_iter()
        .collect(),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    };
    let ev_l = evaluate_clip(&project(), &legacy, &ctx, 0, true).expect("evaluate");
    let typo_l = ev_l.typography.expect("typography present");
    let gb_l = typo_l.caption_group_box.expect("caption_group_box present");
    let sh_l = gb_l
        .shadow
        .expect("legacy boxShadow must attach to group box");
    assert_eq!(sh_l.blur, 7.0, "legacy boxShadow.blur must attach");
}

// ── B2: rendered transform values resolve through the shared sampler ────
//
// The keyframe_eval tests pin the SAMPLER. These pin the RENDER VALUE, i.e.
// that `evaluate_clip` actually routes a transform property through it. The
// two together are what makes "a preset renders as a curve, not a line" a
// verified property of the pipeline rather than of one function.

fn ctx_at(time_ms: f64) -> FrameContext {
    FrameContext {
        frame_index: (time_ms / 1000.0 * 30.0) as u64,
        time_ms,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    }
}

/// A keyframe with only the fields these tests care about set.
///
/// NOTE the two `Keyframe` types in this crate: the snapshot's
/// `ner_snapshot::Keyframe` (which `KeyframeTrack` holds, and which
/// `sample_track` reads) is the smaller one — `time`/`value`/
/// `interpolation`/`out_handle`/`in_handle`/`preset_id`/`preset_params`.
/// `ner_protocol::snapshot::Keyframe` is the WIRE type and carries extra
/// `id`/`handles`/`outgoing_interpolation` fields. Using the wrong one is a
/// compile error, not a silent one, which is why this helper exists.
fn kf(
    time: f64,
    value: f64,
    interpolation: &str,
    preset_id: Option<&str>,
) -> ner_snapshot::Keyframe {
    ner_snapshot::Keyframe {
        time,
        value,
        interpolation: interpolation.to_string(),
        out_handle: None,
        in_handle: None,
        preset_id: preset_id.map(|s| s.to_string()),
        preset_params: None,
    }
}

/// A `x` track with the given preset on the outgoing segment.
fn x_track(preset_id: &str) -> KeyframeTrack {
    KeyframeTrack {
        property: "x".to_string(),
        default_value: 0.0,
        keyframes: vec![
            kf(0.0, 0.0, "preset", Some(preset_id)),
            kf(1000.0, 100.0, "preset", None),
        ],
    }
}

/// The same track with `hold` on the outgoing segment.
fn x_track_with_hold() -> KeyframeTrack {
    KeyframeTrack {
        property: "x".to_string(),
        default_value: 0.0,
        keyframes: vec![kf(0.0, 0.0, "hold", None), kf(1000.0, 100.0, "hold", None)],
    }
}

fn project_with_x_track(preset_id: &str, time_ms: f64) -> ProjectState {
    let mut p = project();
    p.clips = vec![make_clip(serde_json::json!({}))];
    p.duration_ms = 1000.0;
    p.total_frames = 31;
    let mut tracks = std::collections::HashMap::new();
    tracks.insert("x".to_string(), x_track(preset_id));
    p.keyframe_tracks.insert("clip-1".to_string(), tracks);
    let _ = time_ms;
    p
}

#[test]
fn a_transform_preset_renders_its_curve_not_a_line() {
    // The rendered `transform.x` at 500 ms must be the circOut value
    // (86.6025), not the linear 50.0. This is the transform half of the
    // regression: the effect half is covered in effect_eval and
    // keyframe_eval.
    let p = project_with_x_track("circOut", 500.0);
    let clip = p.clips[0].clone();
    let evaluated = evaluate_clip(&p, &clip, &ctx_at(500.0), 15, true).expect("clip evaluates");
    assert!(
        (evaluated.transform.x - 86.602540378).abs() < 1e-5,
        "transform.x must follow circOut, got {}",
        evaluated.transform.x
    );
}

#[test]
fn a_transform_linear_preset_renders_the_line() {
    // Negative control: same endpoints, `linear` preset, so the midpoint IS
    // the ramp. Without this the test above could pass for any reason.
    let p = project_with_x_track("linear", 500.0);
    let clip = p.clips[0].clone();
    let evaluated = evaluate_clip(&p, &clip, &ctx_at(500.0), 15, true).expect("clip evaluates");
    assert!(
        (evaluated.transform.x - 50.0).abs() < 1e-9,
        "linear preset must render the ramp, got {}",
        evaluated.transform.x
    );
}

#[test]
fn a_transform_hold_segment_holds_then_jumps() {
    // `hold`/`step` must not interpolate: the value stays at the segment
    // start right up to (but not at) the next keyframe.
    let track = x_track_with_hold();
    let mut p = project();
    p.clips = vec![make_clip(serde_json::json!({}))];
    let mut tracks = std::collections::HashMap::new();
    tracks.insert("x".to_string(), track);
    p.keyframe_tracks.insert("clip-1".to_string(), tracks);
    let clip = p.clips[0].clone();

    for t in [100.0, 500.0, 999.0] {
        let evaluated = evaluate_clip(&p, &clip, &ctx_at(t), 0, true).expect("evaluates");
        assert!(
            evaluated.transform.x.abs() < 1e-9,
            "hold must stay at the start value at {t}, got {}",
            evaluated.transform.x
        );
    }
    // The display window is [from, to) — `evaluate_clip` returns None at
    // exactly `to`, so probe just inside it. The hold releases only at the
    // final keyframe, which this build cannot observe through the rendered
    // path; `sample_track` covers that endpoint directly.
    let end = evaluate_clip(&p, &clip, &ctx_at(999.999), 30, true).expect("evaluates");
    assert!(
        end.transform.x.abs() < 1e-9,
        "hold must still be holding just before the last keyframe, got {}",
        end.transform.x
    );
    // Direct sampler check for the release itself.
    let direct = keyframe_eval::sample_track(&x_track_with_hold(), 1000.0);
    assert!(
        (direct - 100.0).abs() < 1e-9,
        "hold releases at the last keyframe, got {direct}"
    );
}

#[test]
fn a_degenerate_transform_segment_renders_finite() {
    // Two keyframes at the same time fed through the rendered path must not
    // produce NaN/inf. This is the divergence that the de-duplicated sampler
    // fixes: the old local copy divided by `max(span, 1e-9)`.
    let mut track = x_track("linear");
    track.keyframes = vec![
        kf(0.0, 10.0, "linear", None),
        kf(0.0, 20.0, "linear", None),
        kf(1000.0, 30.0, "linear", None),
    ];
    let mut p = project();
    p.clips = vec![make_clip(serde_json::json!({}))];
    let mut tracks = std::collections::HashMap::new();
    tracks.insert("x".to_string(), track);
    p.keyframe_tracks.insert("clip-1".to_string(), tracks);
    let clip = p.clips[0].clone();

    let evaluated = evaluate_clip(&p, &clip, &ctx_at(500.0), 15, true).expect("evaluates");
    assert!(
        evaluated.transform.x.is_finite(),
        "a degenerate segment must render a finite value, got {}",
        evaluated.transform.x
    );
    // With the duplicate gone, the shared sampler returns the later
    // same-timestamp value (20) and ramps it to 30 across the real segment.
    assert!(
        evaluated.transform.x >= 20.0 && evaluated.transform.x <= 30.0,
        "expected a value on the 20->30 ramp, got {}",
        evaluated.transform.x
    );
}

#[test]
fn transform_and_effect_samplers_agree_on_the_same_track() {
    // The explicit anti-duplication guard: one track, sampled through the
    // clip path (transform) and directly (effect path), must agree exactly.
    // While `clip_eval` carried its own copy this could drift.
    let track = x_track("circOut");
    let direct = keyframe_eval::sample_track(&track, 500.0);

    let mut p = project();
    p.clips = vec![make_clip(serde_json::json!({}))];
    let mut tracks = std::collections::HashMap::new();
    tracks.insert("x".to_string(), track);
    p.keyframe_tracks.insert("clip-1".to_string(), tracks);
    let clip = p.clips[0].clone();
    let rendered = evaluate_clip(&p, &clip, &ctx_at(500.0), 15, true).expect("evaluates");

    assert_eq!(
        rendered.transform.x, direct,
        "the transform path and the shared sampler must produce the same value"
    );
}

#[test]
fn mask_asset_scope_guarantees_nested_and_concurrent_safety() {
    use crate::effect_eval::context::{clip_mask_assets, MaskAssetScope};
    use std::sync::{Arc, Barrier};
    use std::thread;

    // 1. Initial state is None
    assert_eq!(clip_mask_assets(), None);

    // 2. Outer scope
    let outer_asset = serde_json::json!([{ "id": "mask-outer", "type": "rect" }]);
    {
        let _outer_scope = MaskAssetScope::enter(Some(outer_asset.clone()));
        assert_eq!(clip_mask_assets(), Some(outer_asset.clone()));

        // 3. Nested inner scope
        let inner_asset = serde_json::json!([{ "id": "mask-inner", "type": "ellipse" }]);
        {
            let _inner_scope = MaskAssetScope::enter(Some(inner_asset.clone()));
            assert_eq!(clip_mask_assets(), Some(inner_asset.clone()));
        }

        // 4. Inner scope dropped -> Outer scope restored
        assert_eq!(clip_mask_assets(), Some(outer_asset.clone()));
    }

    // 5. Outer scope dropped -> Restored to None
    assert_eq!(clip_mask_assets(), None);

    // 6. Concurrency / Parallel isolation test across threads
    let barrier = Arc::new(Barrier::new(4));
    let mut handles = vec![];

    for i in 0..4 {
        let b = Arc::clone(&barrier);
        handles.push(thread::spawn(move || {
            let thread_asset = serde_json::json!([{ "id": format!("thread-{}", i), "val": i }]);
            {
                let _scope = MaskAssetScope::enter(Some(thread_asset.clone()));
                b.wait(); // sync threads
                assert_eq!(clip_mask_assets(), Some(thread_asset.clone()));
            }
            assert_eq!(clip_mask_assets(), None);
        }));
    }

    for h in handles {
        h.join().unwrap();
    }
}

#[test]
fn multiple_effects_resolve_the_same_reusable_mask_asset() {
    let shared_asset = serde_json::json!([
        {
            "id": "shared-asset-1",
            "type": "rectangle",
            "x": 0.25,
            "y": 0.25,
            "width": 0.5,
            "height": 0.5,
            "feather": 12.0
        }
    ]);

    let mut clip = make_clip(serde_json::json!({
        "maskAssets": shared_asset
    }));

    clip.effects = vec![
        ner_protocol::snapshot::Effect {
            id: "fx-brightness".to_string(),
            kind: "brightness".to_string(),
            enabled: true,
            params: [
                ("brightness".to_string(), serde_json::json!(0.5)),
                ("effectMasks".to_string(), serde_json::json!({
                    "masks": [{ "maskAssetId": "shared-asset-1" }]
                })),
            ].into_iter().collect(),
        },
        ner_protocol::snapshot::Effect {
            id: "fx-blur".to_string(),
            kind: "gaussian-blur".to_string(),
            enabled: true,
            params: [
                ("radius".to_string(), serde_json::json!(10.0)),
                ("effectMasks".to_string(), serde_json::json!({
                    "masks": [{ "maskAssetId": "shared-asset-1" }]
                })),
            ].into_iter().collect(),
        },
    ];

    let mut p = project();
    p.clips = vec![clip.clone()];
    let evaluated = evaluate_clip(&p, &clip, &ctx_at(0.0), 0, false).expect("evaluates");

    assert_eq!(evaluated.effects.len(), 2);
    // Both effects resolved the shared asset
    assert_eq!(evaluated.effects[0].masks.len(), 1);
    assert_eq!(evaluated.effects[1].masks.len(), 1);
    assert!(evaluated.effects[0].masks[0].feather_norm > 0.0);
    assert!(evaluated.effects[1].masks[0].feather_norm > 0.0);
    assert_eq!(evaluated.effects[0].masks[0].mask_type, MaskShape::Rectangle);
    assert_eq!(evaluated.effects[1].masks[0].mask_type, MaskShape::Rectangle);
}
