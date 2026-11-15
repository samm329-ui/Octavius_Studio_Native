use std::collections::HashMap;

use ner_evaluation::effect_eval::evaluate_effect;
use ner_evaluation::{EffectParams, PipelineStage, TechnologyFamily};
use ner_protocol::snapshot::Effect;
use ner_snapshot::{Keyframe, KeyframeTrack};

use super::helpers::*;

// --- TechnologyFamily tests ---

#[test]
fn test_technology_family_classify_css_filters() {
    let css_filters = [
        "brightness",
        "contrast",
        "saturate",
        "saturation",
        "hue-rotate",
        "sepia",
        "grayscale",
        "invert",
        "blur",
        "gaussian-blur",
    ];
    for kind in &css_filters {
        assert_eq!(
            TechnologyFamily::classify(kind),
            TechnologyFamily::CssFilter,
            "{} should be CssFilter",
            kind
        );
    }
}

#[test]
fn test_technology_family_classify_gpu_compute() {
    let gpu_compute = [
        "sharpen",
        "unsharp-mask",
        "camera-blur",
        "directional-blur",
        "reduce-interlace-flicker",
    ];
    for kind in &gpu_compute {
        assert_eq!(
            TechnologyFamily::classify(kind),
            TechnologyFamily::GpuCompute,
            "{} should be GpuCompute",
            kind
        );
    }
}

#[test]
fn test_technology_family_classify_native() {
    let native = [
        "tint",
        "color-balance",
        "extract",
        "lumetri-color",
        "asc-cdl",
        "drop-shadow",
        "offset",
        "basic-3d",
        "flip",
    ];
    for kind in &native {
        assert_eq!(
            TechnologyFamily::classify(kind),
            TechnologyFamily::Native,
            "{} should be Native",
            kind
        );
    }
}

#[test]
fn test_technology_family_classify_unknown_defaults_to_native() {
    assert_eq!(
        TechnologyFamily::classify("unknown-effect"),
        TechnologyFamily::Native
    );
    assert_eq!(TechnologyFamily::classify(""), TechnologyFamily::Native);
}

#[test]
fn test_technology_family_debug_clone() {
    let fam = TechnologyFamily::CssFilter;
    let _ = format!("{:?}", fam);
    let cloned = fam;
    assert_eq!(cloned, TechnologyFamily::CssFilter);
}

#[test]
fn test_technology_family_partial_eq() {
    assert_eq!(TechnologyFamily::Native, TechnologyFamily::Native);
    assert_ne!(TechnologyFamily::Native, TechnologyFamily::CssFilter);
    assert_ne!(TechnologyFamily::CssFilter, TechnologyFamily::WebGl);
    assert_ne!(TechnologyFamily::GpuCompute, TechnologyFamily::Native);
}

// --- PipelineStage tests ---

#[test]
fn test_pipeline_stage_for_effect_pre_crop() {
    let pre_crop = [
        "brightness",
        "contrast",
        "saturate",
        "hue-rotate",
        "sepia",
        "grayscale",
        "invert",
        "blur",
        "gaussian-blur",
        "sharpen",
        "unsharp-mask",
        "camera-blur",
        "directional-blur",
        "tint",
        "color-balance",
        "extract",
        "lumetri-color",
        "asc-cdl",
    ];
    for kind in &pre_crop {
        assert_eq!(
            PipelineStage::for_effect(kind),
            PipelineStage::PreCrop,
            "{} should be PreCrop",
            kind
        );
    }
}

#[test]
fn test_pipeline_stage_for_effect_transform_space() {
    let transform_space = ["flip", "offset", "basic-3d"];
    for kind in &transform_space {
        assert_eq!(
            PipelineStage::for_effect(kind),
            PipelineStage::TransformSpace,
            "{} should be TransformSpace",
            kind
        );
    }
}

#[test]
fn test_pipeline_stage_for_effect_compositing() {
    assert_eq!(
        PipelineStage::for_effect("drop-shadow"),
        PipelineStage::Compositing
    );
}

#[test]
fn test_pipeline_stage_for_effect_unknown_defaults_pre_crop() {
    assert_eq!(PipelineStage::for_effect("unknown"), PipelineStage::PreCrop);
}

#[test]
fn test_pipeline_stage_ordering() {
    assert!(PipelineStage::PreCrop < PipelineStage::PostCrop);
    assert!(PipelineStage::PostCrop < PipelineStage::TransformSpace);
    assert!(PipelineStage::TransformSpace < PipelineStage::Compositing);
}

#[test]
fn test_pipeline_stage_debug_clone() {
    let stage = PipelineStage::PreCrop;
    let _ = format!("{:?}", stage);
    let cloned = stage;
    assert_eq!(cloned, PipelineStage::PreCrop);
}

// --- evaluate_effect tests ---

#[test]
fn test_evaluate_effect_sets_technology_family() {
    let effect = make_effect("e1", "brightness", vec![("brightness", 150.0)]);
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.technology_family, TechnologyFamily::CssFilter);
}

#[test]
fn test_evaluate_effect_sets_pipeline_stage() {
    let effect = make_effect("e1", "drop-shadow", vec![("distance", 5.0)]);
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.pipeline_stage, PipelineStage::Compositing);
}

#[test]
fn test_evaluate_effect_preserves_params() {
    let effect = make_effect("e1", "contrast", vec![("contrast", 150.0)]);
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.params.contrast, 1.5, "contrast 150% ? factor 1.5");
}

#[test]
fn test_evaluate_effect_sets_order() {
    let effect = make_effect("e1", "blur", vec![("radius", 2.0)]);
    let result = evaluate_effect(&effect, 5, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.order, 5);
}

#[test]
fn test_evaluate_effect_sets_effect_id() {
    let effect = make_effect("my-effect-42", "invert", vec![("invertAmount", 100.0)]);
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.effect_id, "my-effect-42");
}

#[test]
fn test_evaluate_effect_sets_kind() {
    let effect = make_effect("e1", "gaussian-blur", vec![("bluriness", 3.0)]);
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.kind, "gaussian-blur");
}

#[test]
fn test_evaluate_effect_empty_params() {
    // Kinds not handled by from_browser normalize to the canonical identity default.
    let effect = make_effect("e1", "glow", vec![]);
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(result.params, EffectParams::default());
}

#[test]
fn test_evaluate_effect_skips_non_numeric_params() {
    let mut p = HashMap::new();
    p.insert("brightness".to_string(), serde_json::json!(150.0));
    p.insert("name".to_string(), serde_json::json!("test"));
    p.insert("enabled".to_string(), serde_json::json!(true));
    let effect = Effect {
        id: "e1".to_string(),
        kind: "brightness".to_string(),
        params: p,
        enabled: true,
    };
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    assert_eq!(
        result.params.brightness, 1.5,
        "brightness 150% ? factor 1.5"
    );
    assert_eq!(
        result.params,
        EffectParams {
            brightness: 1.5,
            ..Default::default()
        },
        "Non-numeric browser params (name/enabled) must be dropped"
    );
}

// --- TechnologyFamily + PipelineStage in EvaluatedEffect struct ---

#[test]
fn test_evaluated_effect_debug() {
    let effect = make_effect("e1", "blur", vec![("radius", 2.0)]);
    let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
    let _ = format!("{:?}", result.pipeline_stage);
}

#[test]
fn test_evaluate_effect_with_keyframe_data() {
    let effect = make_effect("e1", "brightness", vec![("brightness", 0.0)]);
    let mut keyframe_tracks = HashMap::new();
    let track = KeyframeTrack {
        property: "effect.e1.brightness".to_string(),
        keyframes: vec![
            Keyframe {
                time: 0.0,
                value: 0.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
            Keyframe {
                time: 1000.0,
                value: 100.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
        ],
        default_value: 0.0,
    };
    keyframe_tracks.insert("effect.e1.brightness".to_string(), track);

    let result = evaluate_effect(
        &effect,
        0,
        Some(&keyframe_tracks),
        500.0,
        "clip-1",
        0,
        false,
    );
    assert_eq!(
        result.params.brightness, 0.5,
        "Keyframe interpolation at midpoint (50%) should yield factor 0.5"
    );
}

#[test]
fn test_evaluate_effect_keyframe_at_start() {
    let effect = make_effect("e1", "contrast", vec![("contrast", 0.0)]);
    let mut keyframe_tracks = HashMap::new();
    let track = KeyframeTrack {
        property: "effect.e1.contrast".to_string(),
        keyframes: vec![
            Keyframe {
                time: 100.0,
                value: 50.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
            Keyframe {
                time: 500.0,
                value: 100.0,
                interpolation: "linear".to_string(),
                out_handle: None,
                in_handle: None,
                preset_id: None,
                preset_params: None,
            },
        ],
        default_value: 0.0,
    };
    keyframe_tracks.insert("effect.e1.contrast".to_string(), track);

    let result = evaluate_effect(&effect, 0, Some(&keyframe_tracks), 50.0, "clip-1", 0, false);
    assert_eq!(
        result.params.contrast, 0.5,
        "Before first keyframe should return first keyframe value (50% ? 0.5)"
    );
}

#[test]
fn test_evaluate_effect_no_keyframe_track_uses_static_param() {
    let effect = make_effect("e1", "saturate", vec![("saturation", 130.0)]);
    let empty_tracks: HashMap<String, KeyframeTrack> = HashMap::new();
    let result = evaluate_effect(&effect, 0, Some(&empty_tracks), 500.0, "clip-1", 0, false);
    assert_eq!(
        result.params.saturation, 1.3,
        "Without keyframe track, static param should be preserved (130% ? 1.3)"
    );
}

#[test]
fn test_evaluate_effect_keyframe_no_effect_prefix_not_sampled() {
    let effect = make_effect("e1", "tint", vec![("tintAmount", 50.0)]);
    let mut keyframe_tracks = HashMap::new();
    let track = KeyframeTrack {
        property: "amount".to_string(),
        keyframes: vec![Keyframe {
            time: 0.0,
            value: 1.0,
            interpolation: "linear".to_string(),
            out_handle: None,
            in_handle: None,
            preset_id: None,
            preset_params: None,
        }],
        default_value: 0.0,
    };
    keyframe_tracks.insert("amount".to_string(), track);

    let result = evaluate_effect(
        &effect,
        0,
        Some(&keyframe_tracks),
        500.0,
        "clip-1",
        0,
        false,
    );
    assert_eq!(
        result.params.tint_amount, 0.5,
        "Without effect prefix, static param should be preserved (50% ? 0.5)"
    );
}

#[test]
fn test_classify_and_stage_consistency() {
    let kinds = [
        "brightness",
        "contrast",
        "saturate",
        "hue-rotate",
        "sepia",
        "grayscale",
        "invert",
        "blur",
        "gaussian-blur",
        "sharpen",
        "tint",
        "color-balance",
        "extract",
        "drop-shadow",
        "flip",
        "camera-blur",
        "directional-blur",
        "unsharp-mask",
        "basic-3d",
        "offset",
        "reduce-interlace-flicker",
        "lumetri-color",
        "asc-cdl",
    ];
    for kind in &kinds {
        let effect = make_effect("e1", kind, vec![]);
        let result = evaluate_effect(&effect, 0, None, 0.0, "clip-1", 0, false);
        assert_eq!(result.kind, *kind, "kind should match input");
        assert_eq!(
            result.technology_family,
            TechnologyFamily::classify(kind),
            "TechnologyFamily mismatch for {}",
            kind
        );
        assert_eq!(
            result.pipeline_stage,
            PipelineStage::for_effect(kind),
            "PipelineStage mismatch for {}",
            kind
        );
    }
}

// --- Phase 10: Blend-mode default parity -----------------------------------------

#[test]
fn test_hsl_blend_modes_default_param_is_half() {
    use ner_evaluation::clip_eval::evaluate_clip;

    // HSL blend modes (Hue, Saturation, Color, Luminosity) must default
    // blend_mode_param to 0.5, matching the GPU shader and browser behavior.
    let hsl_modes = ["hue", "saturation", "color", "luminosity"];
    for mode in &hsl_modes {
        let mut project = ner_snapshot::ProjectState {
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
                id: "track-1".into(),
                track_type: "video".into(),
                order: 0,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                solo: false,
                effects: vec![],
            }],
            clips: vec![],
            transitions: vec![],
            keyframe_tracks: HashMap::new(),
            fonts: vec![],
            global_grading: ner_protocol::snapshot::GlobalGrading {
                enabled: false,
                params: HashMap::new(),
            },
        };

        let mut clip = make_clip("clip-hsl", 0.0, 2000.0);
        clip.details.insert(
            "blendMode".to_string(),
            serde_json::Value::String(mode.to_string()),
        );
        project.clips.push(clip);

        let ctx = make_frame_context(1000.0);
        let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
        assert_eq!(
            ev.compositing.blend_mode_param,
            Some(0.5),
            "blend mode '{}' should default blend_mode_param to 0.5, got {:?}",
            mode,
            ev.compositing.blend_mode_param
        );
    }
}

#[test]
fn test_non_hsl_blend_modes_default_param_is_none() {
    use ner_evaluation::clip_eval::evaluate_clip;

    // Non-HSL blend modes (Normal, Multiply, Screen, etc.) must have
    // blend_mode_param = None (no parameter needed).
    let non_hsl_modes = [
        "normal", "multiply", "screen", "overlay", "darken", "lighten",
    ];
    for mode in &non_hsl_modes {
        let mut project = ner_snapshot::ProjectState {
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
                id: "track-1".into(),
                track_type: "video".into(),
                order: 0,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                solo: false,
                effects: vec![],
            }],
            clips: vec![],
            transitions: vec![],
            keyframe_tracks: HashMap::new(),
            fonts: vec![],
            global_grading: ner_protocol::snapshot::GlobalGrading {
                enabled: false,
                params: HashMap::new(),
            },
        };

        let mut clip = make_clip("clip-non-hsl", 0.0, 2000.0);
        clip.details.insert(
            "blendMode".to_string(),
            serde_json::Value::String(mode.to_string()),
        );
        project.clips.push(clip);

        let ctx = make_frame_context(1000.0);
        let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
        assert_eq!(
            ev.compositing.blend_mode_param, None,
            "blend mode '{}' should have blend_mode_param=None, got {:?}",
            mode, ev.compositing.blend_mode_param
        );
    }
}

// --- PREVIEW_FIX Phase 1.4: effect-domain regression tests ------------------

/// PREVIEW_FIX 1.2/1.4: audio-DSP kinds on a video clip must never reach the
/// video pixel-effect list. `compressor` + `pitch-shift` stay in the
/// project/audio snapshot for the mixer; only `blur` evaluates for pixels.
#[test]
fn test_audio_effects_excluded_from_video_eval() {
    use ner_evaluation::clip_eval::evaluate_clip;
    let mut clip = make_clip_with_handle("av", 0.0, 1000.0, 0.0, 1000.0);
    clip.details
        .insert("src".to_string(), serde_json::json!("video.mp4"));
    clip.effects = vec![
        make_effect_json("blur", serde_json::json!({}).as_object().unwrap().clone()),
        make_effect_json(
            "compressor",
            serde_json::json!({}).as_object().unwrap().clone(),
        ),
        make_effect_json(
            "pitch-shift",
            serde_json::json!({}).as_object().unwrap().clone(),
        ),
    ];
    let project = minimal_video_project(clip);
    let ctx = make_frame_context(100.0);
    let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let kinds: Vec<&str> = ev.effects.iter().map(|e| e.kind.as_str()).collect();
    assert!(
        kinds.contains(&"blur"),
        "video effect must evaluate, got {kinds:?}"
    );
    assert!(
        !kinds.contains(&"compressor") && !kinds.contains(&"pitch-shift"),
        "audio kinds must not reach pixels, got {kinds:?}"
    );
}

/// PREVIEW_FIX 1.4: unknown kinds are not video-pixel effects either — they
/// must be reported at validation, not dispatched to pixels.
#[test]
fn test_unknown_effect_excluded_from_video_eval() {
    use ner_evaluation::clip_eval::evaluate_clip;
    use ner_evaluation::effect_domain::{effect_domain, EffectDomain};
    assert_eq!(effect_domain("not-a-real-effect"), EffectDomain::Unknown);
    let mut clip = make_clip_with_handle("u", 0.0, 1000.0, 0.0, 1000.0);
    clip.details
        .insert("src".to_string(), serde_json::json!("video.mp4"));
    clip.effects = vec![make_effect_json(
        "not-a-real-effect",
        serde_json::json!({}).as_object().unwrap().clone(),
    )];
    let project = minimal_video_project(clip);
    let ctx = make_frame_context(100.0);
    let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    assert!(
        ev.effects.is_empty(),
        "unknown kind must not reach pixels, got {:?}",
        ev.effects.iter().map(|e| &e.kind).collect::<Vec<_>>()
    );
}

/// PREVIEW_FIX 5.1: forward playback carries no reversal flag and the full
/// trim interval for neighbour clamping.
#[test]
fn test_forward_media_carries_trim_and_direction() {
    use ner_evaluation::clip_eval::evaluate_clip;
    let mut clip = make_clip_with_handle("fwd2", 0.0, 1000.0, 200.0, 1200.0);
    clip.details
        .insert("src".to_string(), serde_json::json!("video.mp4"));
    let project = minimal_video_project(clip);
    let ctx = make_frame_context(100.0);
    let ev = evaluate_clip(&project, &project.clips[0], &ctx, 0, false).unwrap();
    let media = ev.media.as_ref().unwrap();
    assert!(!media.source_reversed);
    assert!((media.trim_from_ms - 200.0).abs() < 1e-6);
    assert!((media.trim_to_ms - 1200.0).abs() < 1e-6);
    assert!((media.local_time_ms - 300.0).abs() < 1e-6);
}
