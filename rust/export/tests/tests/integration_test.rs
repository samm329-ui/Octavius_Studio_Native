use std::collections::HashMap;

use ner_evaluation::{
    EvaluationEngine, FrameContext, Mask, MaskShape, PipelineStage, TechnologyFamily,
};
use ner_preflight::PreflightChecker;
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform, SNAPSHOT_VERSION,
};
use ner_snapshot::ProjectState;

fn make_test_snapshot() -> ExportSnapshot {
    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "integration-test".into(),
        name: "Integration Test".into(),
        fps: 30.0,
        width: 1920,
        height: 1080,
        duration_ms: 5000.0,
        start_frame: 0,
        end_frame: 149,
        total_frames: 150,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["clip-1".into(), "clip-text".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![
            ExportClip {
                id: "clip-1".into(),
                clip_type: "video".into(),
                track_id: "track-1".into(),
                name: "Video 1".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 5000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 5500.0,
                },
                transform: Transform {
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
                details: {
                    let mut m = HashMap::new();
                    m.insert(
                        "src".into(),
                        serde_json::Value::String("runtime://sha256:abc123".into()),
                    );
                    m.insert("width".into(), serde_json::Value::Number(1920.into()));
                    m.insert("height".into(), serde_json::Value::Number(1080.into()));
                    m
                },
                applied_effects: vec![
                    Effect {
                        id: "effect-brightness".into(),
                        kind: "brightness".into(),
                        params: {
                            let mut p = HashMap::new();
                            p.insert("brightness".into(), serde_json::json!(120.0));
                            p
                        },
                        enabled: true,
                    },
                    Effect {
                        id: "effect-contrast".into(),
                        kind: "contrast".into(),
                        params: {
                            let mut p = HashMap::new();
                            p.insert("contrast".into(), serde_json::json!(110.0));
                            p
                        },
                        enabled: true,
                    },
                ],
                keyframe_ids: vec![],
                source_fps: Some(30.0),
                source_duration: Some(10000.0),
                is_merged: Some(false),
                merged_clip_data: None,
            },
            ExportClip {
                id: "clip-text".into(),
                clip_type: "text".into(),
                track_id: "track-1".into(),
                name: "Text Overlay".into(),
                display: TimeRange {
                    from: 1000.0,
                    to: 4000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 3000.0,
                },
                transform: Transform {
                    x: 960.0,
                    y: 540.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    rotate: 0.0,
                    opacity: 1.0,
                    flip_x: false,
                    flip_y: false,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                },
                details: {
                    let mut m = HashMap::new();
                    m.insert(
                        "text".into(),
                        serde_json::Value::String("Hello World".into()),
                    );
                    m.insert(
                        "fontFamily".into(),
                        serde_json::Value::String("Arial".into()),
                    );
                    m.insert("fontSize".into(), serde_json::json!(48));
                    m.insert("color".into(), serde_json::Value::String("#ffffff".into()));
                    m
                },
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: None,
                merged_clip_data: None,
            },
        ],
        transitions: vec![ExportTransition {
            id: "trans-1".into(),
            kind: "cross-dissolve".into(),
            outgoing_clip_id: "clip-1".into(),
            incoming_clip_id: None,
            duration_ms: 500.0,
            alignment: "center".into(),
            easing: "ease-in-out".into(),
            params: HashMap::new(),
            resolved_controls: Default::default(),
            family: Default::default(),
            shader: Default::default(),
            reverse: false,
            placement: None,
        }],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

// ─── Preflight integration ───

#[test]
fn test_preflight_snapshot_project_round_trip() {
    let snapshot = make_test_snapshot();
    let project = ProjectState::from_snapshot(snapshot.clone()).expect("ProjectState conversion");
    assert_eq!(project.width, 1920);
    assert_eq!(project.height, 1080);
    assert_eq!(project.clips.len(), 2);
    assert_eq!(project.transitions.len(), 1);
}

#[test]
fn test_preflight_valid_snapshot_passes() {
    let snapshot = make_test_snapshot();
    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(report.valid, "Valid snapshot should pass preflight");
    assert!(!report.has_blocking_issues(), "No blocking issues expected");
}

#[test]
fn test_preflight_unsupported_effect_blocked() {
    let mut snapshot = make_test_snapshot();
    // A genuinely unsupported donor kind (no host kernel, no EffectKind
    // variant). `drop-shadow` is CPU-Implemented and must NOT be blocked —
    // see `tests/export_capability_parity.rs`.
    snapshot.clips[0].applied_effects.push(Effect {
        id: "bad-effect".into(),
        kind: "track-matte".into(),
        params: HashMap::new(),
        enabled: true,
    });

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(
        report.has_blocking_issues(),
        "Track Matte Key should be blocked"
    );
    assert!(!report.valid);
}

#[test]
fn test_preflight_valid_with_newly_supported_effects() {
    let mut snapshot = make_test_snapshot();
    snapshot.clips[0].applied_effects.push(Effect {
        id: "lumetri".into(),
        kind: "lumetri-color".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("exposure".into(), serde_json::json!(0.5));
            m.insert("saturation".into(), serde_json::json!(1.2));
            m
        },
        enabled: true,
    });
    snapshot.clips[0].applied_effects.push(Effect {
        id: "cdl".into(),
        kind: "asc-cdl".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("slopeR".into(), serde_json::json!(1.1));
            m
        },
        enabled: true,
    });

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(report.valid, "Lumetri and ASC-CDL should be supported");
    assert!(!report.has_blocking_issues());
}

// ─── Evaluation integration ───

#[test]
fn test_evaluation_frame_production() {
    let snapshot = make_test_snapshot();
    let project = ProjectState::from_snapshot(snapshot).expect("ProjectState");
    let engine = EvaluationEngine::new();

    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    };

    let frame = engine.evaluate(&project, &ctx);
    assert_eq!(frame.frame_index, 0);
    assert_eq!(frame.time_ms, 0.0);
    assert!(
        !frame.clips.is_empty(),
        "Should have visible clips at frame 0"
    );

    // At frame 0, clip-1 should be visible (starts at 0ms)
    let clip1 = frame.clips.iter().find(|c| c.clip_id == "clip-1");
    assert!(clip1.is_some(), "clip-1 should be present");
    assert!(
        clip1.unwrap().visible,
        "clip-1 should be visible at frame 0"
    );

    // Text clip starts at 1000ms, should NOT be present at frame 0
    assert!(
        frame.clips.iter().all(|c| c.clip_id != "clip-text"),
        "Text clip should not appear at frame 0 (outside time range)"
    );
}

#[test]
fn test_evaluation_mid_frame() {
    let snapshot = make_test_snapshot();
    let project = ProjectState::from_snapshot(snapshot).expect("ProjectState");
    let engine = EvaluationEngine::new();

    let ctx = FrameContext {
        frame_index: 60, // ~2 seconds
        time_ms: 2000.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    };

    let frame = engine.evaluate(&project, &ctx);
    // At 2000ms: clip-1 visible (0-5000ms), text visible (1000-4000ms)
    assert!(frame
        .clips
        .iter()
        .any(|c| c.clip_id == "clip-1" && c.visible));
    assert!(frame
        .clips
        .iter()
        .any(|c| c.clip_id == "clip-text" && c.visible));
}

#[test]
fn test_evaluation_effect_technology_and_stage() {
    let snapshot = make_test_snapshot();
    let project = ProjectState::from_snapshot(snapshot).expect("ProjectState");
    let engine = EvaluationEngine::new();

    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    };

    let frame = engine.evaluate(&project, &ctx);
    let clip1 = frame.clips.iter().find(|c| c.clip_id == "clip-1").unwrap();

    assert_eq!(clip1.effects.len(), 2, "Should have 2 effects");
    let brightness = &clip1.effects[0];
    assert_eq!(brightness.kind, "brightness");
    assert_eq!(brightness.technology_family, TechnologyFamily::CssFilter);
    assert_eq!(brightness.pipeline_stage, PipelineStage::PreCrop);
    assert_eq!(
        brightness.params.brightness, 1.2,
        "brightness 120% → factor 1.2"
    );

    let contrast = &clip1.effects[1];
    assert_eq!(contrast.kind, "contrast");
    assert_eq!(contrast.technology_family, TechnologyFamily::CssFilter);
    assert_eq!(contrast.pipeline_stage, PipelineStage::PreCrop);
}

#[test]
fn test_evaluation_transition_applies_easing() {
    let mut snapshot = make_test_snapshot();
    // Add an incoming clip for the transition
    snapshot.clips.push(ExportClip {
        id: "clip-incoming".into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: "Incoming".into(),
        display: TimeRange {
            from: 4500.0,
            to: 9500.0,
        },
        trim: TimeRange {
            from: 500.0,
            to: 5500.0,
        },
        transform: Transform::default(),
        details: {
            let mut m = HashMap::new();
            m.insert(
                "src".into(),
                serde_json::Value::String("runtime://sha256:def456".into()),
            );
            m.insert("width".into(), serde_json::Value::Number(1920.into()));
            m.insert("height".into(), serde_json::Value::Number(1080.into()));
            m
        },
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: Some(30.0),
        source_duration: Some(10000.0),
        is_merged: None,
        merged_clip_data: None,
    });
    // Add the transition between outgoing and incoming
    snapshot.transitions.push(ExportTransition {
        id: "trans-overlap".into(),
        kind: "cross-dissolve".into(),
        outgoing_clip_id: "clip-1".into(),
        incoming_clip_id: Some("clip-incoming".into()),
        duration_ms: 1000.0,
        alignment: "center".into(),
        easing: "ease-out".into(),
        params: HashMap::new(),
        resolved_controls: Default::default(),
        family: Default::default(),
        shader: Default::default(),
        reverse: false,
        placement: None,
    });

    let project = ProjectState::from_snapshot(snapshot).expect("ProjectState");
    let engine = EvaluationEngine::new();

    // Test at midpoint of transition
    let ctx = FrameContext {
        frame_index: 150,
        time_ms: 5000.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    };

    let frame = engine.evaluate(&project, &ctx);
    let outgoing = frame.clips.iter().find(|c| c.clip_id == "clip-1").unwrap();
    let incoming = frame
        .clips
        .iter()
        .find(|c| c.clip_id == "clip-incoming")
        .unwrap();

    // Ease-out means progress > 0.5 at raw midpoint
    // So outgoing opacity = 1 - eased_progress < 0.5
    assert!(
        outgoing.transition_opacity < 0.5,
        "Ease-out outgoing should have opacity < 0.5, got {}",
        outgoing.transition_opacity
    );
    assert!(
        incoming.transition_opacity > 0.5,
        "Ease-out incoming should have opacity > 0.5, got {}",
        incoming.transition_opacity
    );

    // Verify they sum to approximately 1.0 (normalized cross-fade)
    let sum = outgoing.transition_opacity + incoming.transition_opacity;
    assert!(
        (sum - 1.0).abs() < 0.001,
        "Transition opacities should sum to 1.0, got {}",
        sum
    );
}

// ─── Mask integration ───

#[test]
fn test_mask_is_pixel_inside_various_shapes() {
    let rect = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        ..Default::default()
    };
    assert!(rect.is_pixel_inside(0.5, 0.5));
    assert!(!rect.is_pixel_inside(0.9, 0.5));

    let oval = Mask {
        mask_type: MaskShape::Oval,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: false,
        ..Default::default()
    };
    assert!(oval.is_pixel_inside(0.5, 0.5));
    assert!(!oval.is_pixel_inside(0.5, 0.0));

    let inverted = Mask {
        mask_type: MaskShape::Rectangle,
        x: 0.5,
        y: 0.5,
        width: 0.5,
        height: 0.5,
        rotation: 0.0,
        inverted: true,
        ..Default::default()
    };
    assert!(!inverted.is_pixel_inside(0.5, 0.5));
    assert!(inverted.is_pixel_inside(0.9, 0.9));
}

// ─── Blend mode integration ───

#[test]
fn test_blend_mode_variants() {
    use ner_evaluation::BlendMode;
    // Verify all blend mode variants are constructible
    let modes = vec![
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
    ];
    assert_eq!(modes.len(), 16);
    // Verify PartialEq works
    assert_eq!(modes[0], BlendMode::Normal);
    assert_ne!(modes[0], modes[1]);
}

// ─── TechnologyFamily + PipelineStage integration ───

#[test]
fn test_all_effect_kinds_have_consistent_classification() {
    let kinds = [
        (
            "brightness",
            TechnologyFamily::CssFilter,
            PipelineStage::PreCrop,
        ),
        (
            "contrast",
            TechnologyFamily::CssFilter,
            PipelineStage::PreCrop,
        ),
        (
            "saturate",
            TechnologyFamily::CssFilter,
            PipelineStage::PreCrop,
        ),
        (
            "hue-rotate",
            TechnologyFamily::CssFilter,
            PipelineStage::PreCrop,
        ),
        ("sepia", TechnologyFamily::CssFilter, PipelineStage::PreCrop),
        (
            "grayscale",
            TechnologyFamily::CssFilter,
            PipelineStage::PreCrop,
        ),
        (
            "invert",
            TechnologyFamily::CssFilter,
            PipelineStage::PreCrop,
        ),
        ("blur", TechnologyFamily::CssFilter, PipelineStage::PreCrop),
        (
            "gaussian-blur",
            TechnologyFamily::CssFilter,
            PipelineStage::PreCrop,
        ),
        (
            "sharpen",
            TechnologyFamily::GpuCompute,
            PipelineStage::PreCrop,
        ),
        ("tint", TechnologyFamily::Native, PipelineStage::PreCrop),
        (
            "color-balance",
            TechnologyFamily::Native,
            PipelineStage::PreCrop,
        ),
        ("extract", TechnologyFamily::Native, PipelineStage::PreCrop),
        (
            "lumetri-color",
            TechnologyFamily::Native,
            PipelineStage::PreCrop,
        ),
        ("asc-cdl", TechnologyFamily::Native, PipelineStage::PreCrop),
        (
            "drop-shadow",
            TechnologyFamily::Native,
            PipelineStage::Compositing,
        ),
        (
            "flip",
            TechnologyFamily::Native,
            PipelineStage::TransformSpace,
        ),
        (
            "offset",
            TechnologyFamily::Native,
            PipelineStage::TransformSpace,
        ),
        (
            "camera-blur",
            TechnologyFamily::GpuCompute,
            PipelineStage::PreCrop,
        ),
        (
            "directional-blur",
            TechnologyFamily::GpuCompute,
            PipelineStage::PreCrop,
        ),
        (
            "unsharp-mask",
            TechnologyFamily::GpuCompute,
            PipelineStage::PreCrop,
        ),
        (
            "basic-3d",
            TechnologyFamily::Native,
            PipelineStage::TransformSpace,
        ),
        (
            "reduce-interlace-flicker",
            TechnologyFamily::GpuCompute,
            PipelineStage::PreCrop,
        ),
    ];

    for (kind, expected_family, expected_stage) in &kinds {
        assert_eq!(
            &TechnologyFamily::classify(kind),
            expected_family,
            "TechnologyFamily mismatch for {}",
            kind
        );
        assert_eq!(
            &PipelineStage::for_effect(kind),
            expected_stage,
            "PipelineStage mismatch for {}",
            kind
        );
    }
}
