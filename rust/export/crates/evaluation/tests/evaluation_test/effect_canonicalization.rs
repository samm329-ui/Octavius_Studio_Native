use std::collections::HashMap;

use ner_evaluation::effect_eval::evaluate_effect;
use ner_protocol::snapshot::Effect;

use super::helpers::*;

// --- Effect canonicalization (preview -> canonical params) parity layer ----

#[test]
fn test_static_time_remap_200_percent_drives_media_time() {
    use ner_evaluation::clip_eval::evaluate_clip;

    let mut clip = make_clip_with_handle("clip-static-200", 0.0, 2000.0, 0.0, 4000.0);
    clip.details.insert(
        "src".to_string(),
        serde_json::Value::String("media.mp4".to_string()),
    );
    clip.details
        .insert("width".to_string(), serde_json::Value::Number(1920.into()));
    clip.details
        .insert("height".to_string(), serde_json::Value::Number(1080.into()));
    clip.details
        .insert("timeRemap".to_string(), serde_json::json!(200.0));

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // t=1000ms display -> 200% -> source 2000ms
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).expect("clip should evaluate");
    let media = ev.media.expect("video clip should produce media");
    assert!(
        (media.local_time_ms - 2000.0).abs() < 1e-6,
        "200% at t=1000: expected 2000, got {}",
        media.local_time_ms
    );

    // t=500ms -> 1000ms
    let ctx = make_frame_context(500.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 2, false).expect("clip should evaluate");
    let media = ev.media.unwrap();
    assert!(
        (media.local_time_ms - 1000.0).abs() < 1e-6,
        "200% at t=500: expected 1000, got {}",
        media.local_time_ms
    );
}

#[test]
fn test_static_time_remap_50_percent_drives_media_time() {
    use ner_evaluation::clip_eval::evaluate_clip;

    let mut clip = make_clip_with_handle("clip-static-50", 0.0, 2000.0, 0.0, 2000.0);
    clip.details.insert(
        "src".to_string(),
        serde_json::Value::String("media.mp4".to_string()),
    );
    clip.details
        .insert("width".to_string(), serde_json::Value::Number(1920.into()));
    clip.details
        .insert("height".to_string(), serde_json::Value::Number(1080.into()));
    clip.details
        .insert("timeRemap".to_string(), serde_json::json!(50.0));

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // t=1000ms display -> 50% -> 500ms source
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).unwrap();
    let media = ev.media.unwrap();
    assert!(
        (media.local_time_ms - 500.0).abs() < 1e-6,
        "50% at t=1000: expected 500, got {}",
        media.local_time_ms
    );
}

#[test]
fn test_static_time_remap_combined_with_playback_rate() {
    use ner_evaluation::clip_eval::evaluate_clip;

    let mut clip = make_clip_with_handle("clip-combined", 0.0, 2000.0, 0.0, 6000.0);
    clip.details.insert(
        "src".to_string(),
        serde_json::Value::String("media.mp4".to_string()),
    );
    clip.details
        .insert("width".to_string(), serde_json::Value::Number(1920.into()));
    clip.details
        .insert("height".to_string(), serde_json::Value::Number(1080.into()));
    clip.details
        .insert("timeRemap".to_string(), serde_json::json!(200.0));
    clip.details
        .insert("playbackRate".to_string(), serde_json::json!(1.5));

    let project = ner_snapshot::ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 2000.0,
        total_frames: 60,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ner_snapshot::Track {
            id: "track-1".to_string(),
            track_type: "video".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip.clone()],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
    };

    // effective = 200% * 1.5 = 3.0x -> t=1000 -> 3000
    let ctx = make_frame_context(1000.0);
    let ev = evaluate_clip(&project, &clip, &ctx, 1, false).unwrap();
    let media = ev.media.unwrap();
    assert!(
        (media.local_time_ms - 3000.0).abs() < 1e-6,
        "200%+1.5x at t=1000: expected 3000, got {}",
        media.local_time_ms
    );
}

#[test]
fn test_from_browser_color_balance_normalizes_percent() {
    // Browser sliders are -100..100; canonical offsets must be -1..1 so the
    // same additive math works in 0..1 shader/CPU space.
    let effect = make_effect(
        "e1",
        "color-balance",
        vec![
            ("shadowRed", 50.0),
            ("shadowGreen", -25.0),
            ("shadowBlue", 0.0),
            ("midtoneRed", 100.0),
            ("midtoneGreen", 0.0),
            ("midtoneBlue", -100.0),
            ("highlightRed", 0.0),
            ("highlightGreen", 12.5),
            ("highlightBlue", -7.0),
        ],
    );
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.params.shadows, [0.5, -0.25, 0.0]);
    assert_eq!(result.params.midtones, [1.0, 0.0, -1.0]);
    assert_eq!(result.params.highlights, [0.0, 0.125, -0.07]);
}

#[test]
fn test_evaluate_effect_tint_hex_decoded_to_duotone() {
    let mut p = HashMap::new();
    p.insert("mapBlack".to_string(), serde_json::json!("#ff8000"));
    p.insert("mapWhite".to_string(), serde_json::json!("#00ff00"));
    p.insert("tintAmount".to_string(), serde_json::json!(50.0));
    let effect = Effect {
        id: "e1".to_string(),
        kind: "tint".to_string(),
        params: p,
        enabled: true,
    };
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(
        result.params.tint_black,
        [255.0, 128.0, 0.0],
        "mapBlack hex to RGB"
    );
    assert_eq!(
        result.params.tint_white,
        [0.0, 255.0, 0.0],
        "mapWhite hex to RGB"
    );
    assert_eq!(result.params.tint_amount, 0.5);
}

#[test]
fn test_evaluate_effect_lumetri_nested_params_flattened() {
    // LumetriColorPanel deep-merges NESTED objects; the canonical parser must
    // navigate them (legacy flat keys stay supported as fallback).
    let mut p = HashMap::new();
    p.insert(
        "basicCorrection".to_string(),
        serde_json::json!({
            "whiteBalance": { "temperature": -40.0, "tint": 20.0, "saturation": 150.0 },
            "light": {
                "exposure": 1.5, "contrast": 30.0, "highlights": -50.0,
                "shadows": 25.0, "whites": 10.0, "blacks": -5.0
            }
        }),
    );
    let effect = Effect {
        id: "e1".to_string(),
        kind: "lumetri-color".to_string(),
        params: p,
        enabled: true,
    };
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.params.lumetri_temperature, -40.0);
    assert_eq!(result.params.lumetri_tint, 20.0);
    assert_eq!(result.params.lumetri[0], 1.5, "exposure");
    assert_eq!(result.params.lumetri[1], 30.0, "contrast (raw slider)");
    assert_eq!(result.params.lumetri[2], -50.0, "highlights");
    assert_eq!(result.params.lumetri[3], 25.0, "shadows");
    assert_eq!(result.params.lumetri[4], 10.0, "whites");
    assert_eq!(result.params.lumetri[5], -5.0, "blacks");
    assert_eq!(
        result.params.lumetri[6], 1.5,
        "saturation 150% to factor 1.5"
    );
}

#[test]
fn test_evaluate_effect_gaussian_dimensions_and_repeat_edge() {
    let mut p = HashMap::new();
    p.insert("bluriness".to_string(), serde_json::json!(20.0));
    p.insert("dimensions".to_string(), serde_json::json!("horizontal"));
    p.insert("repeatEdgePixels".to_string(), serde_json::json!(false));
    let effect = Effect {
        id: "e1".to_string(),
        kind: "gaussian-blur".to_string(),
        params: p,
        enabled: true,
    };
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.params.blur_radius, 20.0);
    assert_eq!(result.params.gaussian_dimensions, 1.0, "horizontal = 1");
    assert!(
        !result.params.gaussian_repeat_edge,
        "repeatEdgePixels false"
    );
}

#[test]
fn test_evaluate_effect_lighting_hex_color_and_type() {
    let mut p = HashMap::new();
    p.insert("intensity".to_string(), serde_json::json!(120.0));
    p.insert("ambientLight".to_string(), serde_json::json!(40.0));
    p.insert("lightType".to_string(), serde_json::json!("omni"));
    p.insert("lightColor".to_string(), serde_json::json!("#102030"));
    let effect = Effect {
        id: "e1".to_string(),
        kind: "lighting-effects".to_string(),
        params: p,
        enabled: true,
    };
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.params.lighting_intensity, 1.2);
    assert_eq!(result.params.lighting_ambient, 0.4);
    assert_eq!(result.params.lighting_light_type, 2, "omni = 2");
    assert_eq!(result.params.lighting_light_color, [16.0, 32.0, 48.0]);
}
