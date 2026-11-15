use ner_preflight::{
    analyze_project_requirements,
    capability::{
        AnimationKind, BlendModeKind, Capability, CapabilityRegistry, ClipTypeKind, EffectKind,
        MaskType, TransitionKind, TypographyFeature,
    },
    validator::validate_snapshot,
    IssueSeverity, PreflightChecker, PreflightIssue,
};
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform,
};
use std::collections::HashMap;

fn make_sample_snapshot() -> ExportSnapshot {
    ExportSnapshot {
        version: 1,
        evaluator_version: 1,
        scene_revision: 1,
        id: "test".into(),
        name: "Test Project".into(),
        fps: 30.0,
        width: 1920,
        height: 1080,
        duration_ms: 10000.0,
        start_frame: 0,
        end_frame: 299,
        total_frames: 300,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video Track".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["clip-1".into()],
            // Field added by the in-flight export-format work on this tree.
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![ExportClip {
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
                to: 5000.0,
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
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: Some(30.0),
            source_duration: Some(10000.0),
            is_merged: Some(false),
            merged_clip_data: None,
        }],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

#[test]
fn test_valid_snapshot_passes() {
    let snapshot = make_sample_snapshot();
    let result = validate_snapshot(&snapshot);
    assert!(
        result.valid,
        "Expected valid snapshot, got errors: {:?}",
        result.structural_errors
    );
    assert!(result.structural_errors.is_empty());
    assert!(result.semantic_warnings.is_empty());
}

#[test]
fn test_invalid_fps_rejected() {
    let mut snapshot = make_sample_snapshot();
    snapshot.fps = 0.0;
    let result = validate_snapshot(&snapshot);
    assert!(!result.valid);
    assert!(result
        .structural_errors
        .iter()
        .any(|e| e.to_string().contains("fps")));
}

#[test]
fn test_negative_fps_rejected() {
    let mut snapshot = make_sample_snapshot();
    snapshot.fps = -10.0;
    let result = validate_snapshot(&snapshot);
    assert!(!result.valid);
}

#[test]
fn test_zero_dimensions_rejected() {
    let mut snapshot = make_sample_snapshot();
    snapshot.width = 0;
    let result = validate_snapshot(&snapshot);
    assert!(!result.valid);
    assert!(result
        .structural_errors
        .iter()
        .any(|e| e.to_string().contains("dimensions")));
}

#[test]
fn test_empty_clips_rejected() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips.clear();
    let result = validate_snapshot(&snapshot);
    assert!(!result.valid);
    assert!(result
        .structural_errors
        .iter()
        .any(|e| e.to_string().contains("clips")));
}

#[test]
fn test_duplicate_clip_ids_rejected() {
    let mut snapshot = make_sample_snapshot();
    let clip2 = snapshot.clips[0].clone();
    snapshot.clips.push(clip2);
    let result = validate_snapshot(&snapshot);
    assert!(!result.valid);
    assert!(result
        .structural_errors
        .iter()
        .any(|e| e.to_string().contains("Duplicate")));
}

#[test]
fn test_orphaned_keyframes_rejected() {
    let mut snapshot = make_sample_snapshot();
    let mut keyframes = HashMap::new();
    let mut tracks = HashMap::new();
    tracks.insert(
        "opacity".into(),
        ner_protocol::snapshot::ExportKeyframeTrack {
            property: "opacity".into(),
            keyframes: vec![ner_protocol::snapshot::Keyframe {
                id: "kf-1".into(),
                time: 0.0,
                value: 1.0,
                interpolation: "linear".into(),
                ..Default::default()
            }],
            default_value: 1.0,
            ..Default::default()
        },
    );
    keyframes.insert("nonexistent-clip".into(), tracks);
    snapshot.keyframes_by_clip = keyframes;
    let result = validate_snapshot(&snapshot);
    assert!(!result.valid);
    assert!(result
        .structural_errors
        .iter()
        .any(|e| e.to_string().contains("Keyframe")));
}

#[test]
fn test_shape_clip_warning() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips.push(ExportClip {
        id: "clip-shape".into(),
        clip_type: "shape".into(),
        track_id: "track-1".into(),
        name: "Shape 1".into(),
        display: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: Transform::default(),
        details: HashMap::new(),
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    });
    let result = validate_snapshot(&snapshot);
    assert!(result.valid);
    assert!(result.semantic_warnings.iter().any(|w| w.contains("shape")));
}

#[test]
fn test_missing_src_warning() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips.push(ExportClip {
        id: "clip-no-src".into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: "Missing Src".into(),
        display: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: Transform::default(),
        details: HashMap::new(),
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    });
    let result = validate_snapshot(&snapshot);
    assert!(result.valid, "Missing src should be warning, not error");
    assert!(result.semantic_warnings.iter().any(|w| w.contains("src")));
}

// --- CapabilityRegistry tests ---

#[test]
fn test_default_registry_has_expected_effects() {
    let reg = CapabilityRegistry::with_currently_supported();
    assert!(reg.is_effect_supported("brightness"));
    assert!(reg.is_effect_supported("contrast"));
    assert!(reg.is_effect_supported("saturate"));
    assert!(reg.is_effect_supported("hue-rotate"));
    assert!(reg.is_effect_supported("sepia"));
    assert!(reg.is_effect_supported("grayscale"));
    assert!(reg.is_effect_supported("invert"));
    assert!(reg.is_effect_supported("blur"));
    assert!(reg.is_effect_supported("gaussian-blur"));
    assert!(reg.is_effect_supported("sharpen"));
    assert!(reg.is_effect_supported("tint"));
    assert!(reg.is_effect_supported("color-balance"));
    assert!(reg.is_effect_supported("extract"));
    assert!(reg.is_effect_supported("lumetri-color"));
    assert!(reg.is_effect_supported("asc-cdl"));
}

#[test]
fn test_default_registry_rejects_unsupported_effects() {
    let reg = CapabilityRegistry::with_currently_supported();
    // Genuinely unsupported: donor kinds with no host kernel and no
    // `EffectKind` variant, so no backend can render them. (`drop-shadow` and
    // `basic-3d` moved to CPU-Implemented once their vendor kernels landed —
    // see Batch 3 and `tests/export_capability_parity.rs`.)
    assert!(!reg.is_effect_supported("warp-stabilizer"));
    assert!(!reg.is_effect_supported("track-matte"));
    assert!(!reg.is_effect_supported("auto-reframe"));
    // posterize-time joined the CPU registry in Phase 6 (vendor/temporal.rs);
    // `flip` remains a GPU-transform (no CPU kernel).
    assert!(reg.is_effect_supported("posterize-time"));
    assert!(reg.is_effect_supported("echo"));
    assert!(!reg.is_effect_supported("flip"));
    // Blur/sharpen family gained CPU kernels + GPU pipelines: now supported.
    assert!(reg.is_effect_supported("camera-blur"));
    assert!(reg.is_effect_supported("directional-blur"));
    assert!(reg.is_effect_supported("reduce-interlace-flicker"));
    assert!(reg.is_effect_supported("unsharp-mask"));
    // CPU-Implemented donor ports must be reported supported, not rejected:
    // the live export preflight uses this registry and a missing kind aborts
    // the export (`runtime/src/job.rs` Phase 0).
    assert!(reg.is_effect_supported("drop-shadow"));
    assert!(reg.is_effect_supported("basic-3d"));
    assert!(reg.is_effect_supported("offset"));
    // Batch-6 gpufx adoptions (vendor/adopted.rs): CPU vendored kernels.
    assert!(reg.is_effect_supported("crop"));
    assert!(reg.is_effect_supported("edge-feather"));
    assert!(reg.is_effect_supported("leave-color"));
    assert!(reg.is_effect_supported("change-to-color"));
    assert!(reg.is_effect_supported("transform"));
    assert!(!reg.is_effect_supported("nonexistent-effect"));
}

#[test]
fn test_registry_blend_modes() {
    let reg = CapabilityRegistry::with_currently_supported();
    assert!(reg.is_blend_mode_supported("normal"));
    assert!(reg.is_blend_mode_supported("multiply"));
    assert!(reg.is_blend_mode_supported("screen"));
    assert!(reg.is_blend_mode_supported("overlay"));
    assert!(reg.is_blend_mode_supported("darken"));
    assert!(reg.is_blend_mode_supported("lighten"));
    assert!(reg.is_blend_mode_supported("color-dodge"));
    assert!(reg.is_blend_mode_supported("difference"));
}

#[test]
fn test_registry_transitions() {
    let reg = CapabilityRegistry::with_currently_supported();
    assert!(reg.is_transition_supported("cross-dissolve"));
    assert!(reg.is_transition_supported("additive-dissolve"));
    assert!(reg.is_transition_supported("fade"));
    assert!(reg.is_transition_supported("push"));
    assert!(reg.is_transition_supported("dip-to-black"));
    assert!(reg.is_transition_supported("wipe"));
    assert!(reg.is_transition_supported("slide"));
}

#[test]
fn test_registry_string_variants() {
    let reg = CapabilityRegistry::with_currently_supported();
    assert!(
        reg.is_effect_supported("saturation"),
        "saturation should map to Saturate"
    );
    assert!(reg.is_blend_mode_supported("normal"));
}

#[test]
fn test_registry_capability_enum() {
    let reg = CapabilityRegistry::with_currently_supported();
    assert!(reg.is_supported(&Capability::Effect(EffectKind::Brightness)));
    assert!(reg.is_supported(&Capability::BlendMode(BlendModeKind::Normal)));
    assert!(reg.is_supported(&Capability::Transition(TransitionKind::CrossDissolve)));
    assert!(reg.is_supported(&Capability::BlendMode(BlendModeKind::Multiply)));
    assert!(reg.is_supported(&Capability::Transition(TransitionKind::Wipe)));
    // CPU-Implemented donor ports are supported on the live registry.
    assert!(reg.is_supported(&Capability::Effect(EffectKind::DropShadow)));
    assert!(reg.is_supported(&Capability::Effect(EffectKind::Vignette)));
    assert!(reg.is_supported(&Capability::Effect(EffectKind::AutoAlign)));
}

#[test]
fn test_registry_register_effects() {
    let mut reg = CapabilityRegistry::new();
    assert!(!reg.is_effect_supported("brightness"));
    reg.register_effect(EffectKind::Brightness);
    assert!(reg.is_effect_supported("brightness"));
}

#[test]
fn test_registry_register_custom() {
    let mut reg = CapabilityRegistry::new();
    reg.register_effect(EffectKind::DropShadow);
    reg.register_blend_mode(BlendModeKind::Screen);
    reg.register_transition(TransitionKind::Wipe);
    reg.register_mask(MaskType::Custom);
    reg.register_typography(TypographyFeature::TextShadow);
    reg.register_animation(AnimationKind::FadeIn);
    reg.register_clip_type(ClipTypeKind::Shape);

    assert!(reg.is_effect_supported("drop-shadow"));
    assert!(reg.is_blend_mode_supported("screen"));
    assert!(reg.is_transition_supported("wipe"));
    assert!(reg.is_supported(&Capability::Mask(MaskType::Custom)));
    assert!(reg.is_supported(&Capability::Typography(TypographyFeature::TextShadow)));
    assert!(reg.is_supported(&Capability::Animation(AnimationKind::FadeIn)));
    assert!(reg.is_supported(&Capability::ClipType(ClipTypeKind::Shape)));
}

#[test]
fn test_supported_lists() {
    let reg = CapabilityRegistry::with_currently_supported();
    let effects = reg.supported_effect_kinds();
    assert!(effects.contains(&"brightness"));
    assert!(effects.contains(&"extract"));
    assert!(effects.contains(&"lumetri-color"));
    assert!(effects.contains(&"asc-cdl"));
    // CPU-Implemented donor ports are part of the live list.
    assert!(effects.contains(&"drop-shadow"));
    assert!(effects.contains(&"mosaic"));
    assert!(effects.contains(&"vignette"));
    // Genuinely unsupported kinds stay out.
    assert!(!effects.contains(&"warp-stabilizer"));
    assert!(!effects.contains(&"track-matte"));

    let blends = reg.supported_blend_modes();
    assert!(blends.len() >= 12);
    assert!(blends.contains(&"normal"));
    assert!(blends.contains(&"multiply"));
    assert!(blends.contains(&"screen"));
    assert!(blends.contains(&"overlay"));

    let transitions = reg.supported_transitions();
    assert!(transitions.contains(&"cross-dissolve"));
    assert!(transitions.contains(&"additive-dissolve"));
    assert!(transitions.contains(&"fade"));
    assert!(transitions.contains(&"push"));
}

// --- MaskType tests ---

#[test]
fn test_mask_type_from_str() {
    assert_eq!(MaskType::from_str("oval"), Some(MaskType::Oval));
    assert_eq!(MaskType::from_str("ellipse"), Some(MaskType::Oval));
    assert_eq!(MaskType::from_str("rectangle"), Some(MaskType::Rectangle));
    assert_eq!(MaskType::from_str("rect"), Some(MaskType::Rectangle));
    assert_eq!(MaskType::from_str("custom"), Some(MaskType::Custom));
    assert_eq!(MaskType::from_str("polygon"), Some(MaskType::Custom));
    assert_eq!(MaskType::from_str("star"), None);
}

#[test]
fn test_mask_type_as_str() {
    assert_eq!(MaskType::Oval.as_str(), "oval");
    assert_eq!(MaskType::Rectangle.as_str(), "rectangle");
    assert_eq!(MaskType::Custom.as_str(), "custom");
}

// --- ClipTypeKind tests ---

#[test]
fn test_clip_type_from_str() {
    assert_eq!(ClipTypeKind::from_str("video"), Some(ClipTypeKind::Video));
    assert_eq!(ClipTypeKind::from_str("image"), Some(ClipTypeKind::Image));
    assert_eq!(ClipTypeKind::from_str("text"), Some(ClipTypeKind::Text));
    assert_eq!(
        ClipTypeKind::from_str("caption"),
        Some(ClipTypeKind::Caption)
    );
    assert_eq!(ClipTypeKind::from_str("audio"), Some(ClipTypeKind::Audio));
    assert_eq!(
        ClipTypeKind::from_str("adjustment"),
        Some(ClipTypeKind::Adjustment)
    );
    assert_eq!(
        ClipTypeKind::from_str("colormatte"),
        Some(ClipTypeKind::ColorMatte)
    );
    assert_eq!(
        ClipTypeKind::from_str("color-matte"),
        Some(ClipTypeKind::ColorMatte)
    );
    assert_eq!(ClipTypeKind::from_str("merged"), Some(ClipTypeKind::Merged));
    assert_eq!(ClipTypeKind::from_str("shape"), Some(ClipTypeKind::Shape));
    assert_eq!(
        ClipTypeKind::from_str("motion-graphic"),
        Some(ClipTypeKind::MotionGraphic)
    );
    assert_eq!(ClipTypeKind::from_str("unknown"), None);
}

// --- PreflightChecker tests ---

#[test]
fn test_check_snapshot_unsupported_effect() {
    let mut snapshot = make_sample_snapshot();
    // A genuinely unsupported donor kind: no host kernel, no `EffectKind`
    // variant, so no backend can render it. (`drop-shadow` is CPU-Implemented
    // and must NOT be blocked — see `export_capability_parity.rs`.)
    snapshot.clips[0].applied_effects.push(Effect {
        id: "effect-1".into(),
        kind: "warp-stabilizer".into(),
        params: HashMap::new(),
        enabled: true,
    });

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(report.has_blocking_issues());
    let blocking = report.blocking_summary();
    assert!(blocking.iter().any(|b| b.contains("warp-stabilizer")));
}

/// The shipped CPU-Implemented effects must never be blocked by the live
/// export preflight. This is the regression guard for the defect where
/// `with_currently_supported()` lagged behind `cpu_supported()` and the
/// renderer dispatch, aborting real exports at Phase 0.
#[test]
fn test_check_snapshot_cpu_implemented_effects_are_not_blocked() {
    for kind in [
        "drop-shadow",
        "mosaic",
        "vignette",
        "rounded-crop",
        "auto-align",
        "clone",
        "noise",
        "corner-pin",
    ] {
        let mut snapshot = make_sample_snapshot();
        snapshot.clips[0].applied_effects.push(Effect {
            id: "effect-1".into(),
            kind: kind.into(),
            params: HashMap::new(),
            enabled: true,
        });
        let checker = PreflightChecker::with_default_registry();
        let report = checker.check_snapshot(&snapshot);
        assert!(
            !report.has_blocking_issues(),
            "'{kind}' renders on CPU but preflight blocked it: {:?}",
            report.blocking_summary()
        );
    }
}

#[test]
fn test_check_snapshot_disabled_effect_allowed() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips[0].applied_effects.push(Effect {
        id: "effect-1".into(),
        kind: "drop-shadow".into(),
        params: HashMap::new(),
        enabled: false,
    });

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(
        !report.has_blocking_issues(),
        "Disabled effects should be allowed"
    );
}

#[test]
fn test_check_snapshot_unsupported_blend_mode() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips[0].details.insert(
        "blendMode".into(),
        serde_json::Value::String("unknown-blend".into()),
    );

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(report.has_blocking_issues());
    let blocking = report.blocking_summary();
    assert!(blocking.iter().any(|b| b.contains("unknown-blend")));
}

#[test]
fn test_check_snapshot_supported_blend_mode_allowed() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips[0].details.insert(
        "blendMode".into(),
        serde_json::Value::String("normal".into()),
    );

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(!report.has_blocking_issues());
}

#[test]
fn test_check_snapshot_unsupported_transition_blocks_export() {
    // BEHAVIOUR CHANGE (CYCLE-23, NO-FAKE-PARITY): this test previously
    // asserted that an unsupported transition does NOT block the export and
    // is silently degraded to cross-dissolve. That is precisely the
    // "replace a transition with a different transition" failure mode the
    // remediation forbids: the export would report success while writing a
    // file that does not contain the transition the user chose.
    //
    // The contract is now: an unrenderable transition BLOCKS, and the message
    // names the kind so the user can act on it.
    let mut snapshot = make_sample_snapshot();
    snapshot.transitions.push(ExportTransition {
        id: "trans-1".into(),
        // A genuinely unknown kind: not in the registry (which is derived
        // from the authoritative SUPPORTED/VERIFIED kind lists). Known panel
        // kinds like `checkerboard` are now registered and produce no
        // issue — this test targets the unknown-kind path.
        kind: "totally-unknown-transition".into(),
        outgoing_clip_id: "clip-1".into(),
        incoming_clip_id: None,
        duration_ms: 500.0,
        alignment: "center".into(),
        easing: "linear".into(),
        params: HashMap::new(),
        resolved_controls: HashMap::new(),
        family: String::new(),
        shader: String::new(),
        reverse: false,
        placement: None,
    });

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    // An unrenderable transition must block, not be swapped for another one.
    assert!(
        report.has_blocking_issues(),
        "an unsupported transition must block the export, got issues: {:?}",
        report.warning_summary()
    );
    let blocking = report.blocking_summary();
    assert!(
        blocking
            .iter()
            .any(|m| m.contains("totally-unknown-transition")),
        "blocking summary must name the offending kind, got: {:?}",
        blocking
    );
    // And it must NOT promise a silent cross-dissolve substitution.
    assert!(
        !blocking.iter().any(|m| m.contains("cross-dissolve")),
        "the gate must not advertise a silent cross-dissolve substitution: {:?}",
        blocking
    );
}

#[test]
fn test_check_snapshot_supported_transition_allowed() {
    let mut snapshot = make_sample_snapshot();
    snapshot.transitions.push(ExportTransition {
        id: "trans-1".into(),
        kind: "cross-dissolve".into(),
        outgoing_clip_id: "clip-1".into(),
        incoming_clip_id: None,
        duration_ms: 500.0,
        alignment: "center".into(),
        easing: "linear".into(),
        params: HashMap::new(),
        resolved_controls: HashMap::new(),
        family: String::new(),
        shader: String::new(),
        reverse: false,
        placement: None,
    });

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(!report.has_blocking_issues());
}

/// TS parity for the 15 kinds the Transitions panel greys out
/// (`video-transitions.ts:600-614`, `DISABLED_TRANSITION_CATEGORIES` =
/// smart-tools + transformers). TS keeps renderer support for them so old
/// projects keep rendering AND exporting ("Renderer support remains so old
/// projects keep rendering and exporting"). The native gate must therefore
/// accept them — greying out is a PANEL concern, not a renderer one.
#[test]
fn test_disabled_but_rendered_transition_kinds_still_export() {
    for kind in [
        "fi-motion-camera",
        "fi-motion-tween",
        "fi-shape-flow",
        "fi-3d-roll",
        "fi-3d-spin",
        "fi-film-roll",
        "fi-louver",
        "fi-mirror-impact",
        "fi-page-peel-impact",
        "fi-panel-wipe",
        "fi-plateau-wipe",
        "fi-slice",
        "fi-split-impact",
        "fi-stretch-wipe",
        "fi-wave-impact",
    ] {
        let mut snapshot = make_sample_snapshot();
        snapshot.transitions.push(ExportTransition {
            id: format!("trans-{kind}"),
            kind: kind.into(),
            outgoing_clip_id: "clip-1".into(),
            incoming_clip_id: None,
            duration_ms: 500.0,
            alignment: "center".into(),
            easing: "linear".into(),
            params: HashMap::new(),
            resolved_controls: HashMap::new(),
            family: String::new(),
            shader: String::new(),
            reverse: false,
            placement: None,
        });
        let checker = PreflightChecker::with_default_registry();
        let report = checker.check_snapshot(&snapshot);
        assert!(
            !report.has_blocking_issues(),
            "panel-disabled kind '{kind}' must still export (TS keeps renderer support), blocking: {:?}",
            report.blocking_summary()
        );
    }
}

#[test]
fn test_check_snapshot_unsupported_and_supported_combined() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips[0].applied_effects.push(Effect {
        id: "effect-ok".into(),
        kind: "brightness".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("amount".into(), serde_json::json!(0.5));
            m
        },
        enabled: true,
    });
    snapshot.clips.push(ExportClip {
        id: "clip-2".into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: "Video 2".into(),
        display: TimeRange {
            from: 5000.0,
            to: 10000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 5000.0,
        },
        transform: Transform::default(),
        details: {
            let mut m = HashMap::new();
            m.insert(
                "src".into(),
                serde_json::Value::String("runtime://sha256:def456".into()),
            );
            m
        },
        applied_effects: vec![Effect {
            id: "effect-bad".into(),
            kind: "flip".into(),
            params: HashMap::new(),
            enabled: true,
        }],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    });

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(report.has_blocking_issues());
    let blocking = report.blocking_summary();
    assert!(blocking.iter().any(|b| b.contains("flip")));
    assert!(!blocking.iter().any(|b| b.contains("brightness")));
}

#[test]
fn test_check_snapshot_global_grading_supported() {
    let mut snapshot = make_sample_snapshot();
    snapshot.global_grading.enabled = true;

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(!report.has_blocking_issues());
}

#[test]
fn test_check_snapshot_global_grading_disabled_allowed() {
    let mut snapshot = make_sample_snapshot();
    snapshot.global_grading.enabled = false;

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(!report.has_blocking_issues());
}

#[test]
fn test_check_snapshot_mask_known_type_allowed() {
    let mut snapshot = make_sample_snapshot();
    let mut mask_obj = serde_json::Map::new();
    mask_obj.insert(
        "masks".into(),
        serde_json::json!([
            {"type": "polygon", "x": 0.5, "y": 0.5}
        ]),
    );
    snapshot.clips[0]
        .details
        .insert("masks".into(), serde_json::Value::Object(mask_obj));

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(
        !report.has_blocking_issues(),
        "Known mask type 'polygon' should not block"
    );
    assert!(
        report.blocking_summary().is_empty(),
        "No blocking issues expected"
    );
}

#[test]
fn test_check_snapshot_mask_unknown_type_blocking() {
    let mut snapshot = make_sample_snapshot();
    let mut mask_obj = serde_json::Map::new();
    mask_obj.insert(
        "masks".into(),
        serde_json::json!([
            {"type": "star", "x": 0.5, "y": 0.5}
        ]),
    );
    snapshot.clips[0]
        .details
        .insert("masks".into(), serde_json::Value::Object(mask_obj));

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(
        report.has_blocking_issues(),
        "Unrecognized mask type 'star' should be blocking"
    );
    let blocking = report.blocking_summary();
    assert!(
        blocking.iter().any(|b| b.contains("star")),
        "Blocking summary should mention 'star': {:?}",
        blocking
    );
}

#[test]
fn test_check_snapshot_no_false_typography_warning() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips[0].details.insert(
        "fontFamily".into(),
        serde_json::Value::String("Arial".into()),
    );
    // Exercise advanced-but-supported features; none should produce a false
    // "basic fill only" warning (the capability registry lists them as supported).
    snapshot.clips[0]
        .details
        .insert("boxShadow".into(), serde_json::json!({"enabled": true}));
    snapshot.clips[0]
        .details
        .insert("glow".into(), serde_json::json!({"enabled": true}));

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(
        !report.has_blocking_issues(),
        "Typography should be warning, not blocking"
    );
    let warnings = report.warning_summary();
    assert!(
        !warnings.iter().any(|w| w.contains("Arial")),
        "no false 'basic fill only' warning for font: {:?}",
        warnings
    );
    assert!(
        !warnings.iter().any(|w| w.contains("basic fill")),
        "no false 'basic fill only' warning: {:?}",
        warnings
    );
}

#[test]
fn test_check_snapshot_pass_with_supported_effects() {
    let mut snapshot = make_sample_snapshot();
    for effect_kind in &[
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
        "lumetri-color",
        "asc-cdl",
    ] {
        snapshot.clips[0].applied_effects.push(Effect {
            id: format!("effect-{}", effect_kind),
            kind: effect_kind.to_string(),
            params: HashMap::new(),
            enabled: true,
        });
    }

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(
        !report.has_blocking_issues(),
        "All supported effects should pass"
    );
    assert_eq!(report.blocking_summary().len(), 0);
}

#[test]
fn test_preflight_report_blocking_summary_empty_when_valid() {
    let snapshot = make_sample_snapshot();
    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(report.blocking_summary().is_empty());
}

#[test]
fn test_preflight_report_blocking_summary_lists_issues() {
    let mut snapshot = make_sample_snapshot();
    // A genuinely unsupported kind (`drop-shadow` is CPU-Implemented and must
    // pass) plus an unknown blend mode, so both issue families are exercised.
    snapshot.clips[0].applied_effects.push(Effect {
        id: "bad".into(),
        kind: "track-matte".into(),
        params: HashMap::new(),
        enabled: true,
    });
    snapshot.clips[0].details.insert(
        "blendMode".into(),
        serde_json::Value::String("unknown-blend".into()),
    );

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    let blocking = report.blocking_summary();
    assert_eq!(blocking.len(), 2);
    assert!(blocking.iter().all(|b| b.starts_with("[UNSUPPORTED]")));
}

#[test]
fn test_default_impl() {
    let reg: CapabilityRegistry = Default::default();
    assert!(reg.is_effect_supported("brightness"));
}

#[test]
fn test_empty_registry_rejects_everything() {
    let reg = CapabilityRegistry::new();
    assert!(!reg.is_effect_supported("brightness"));
    assert!(!reg.is_blend_mode_supported("normal"));
    assert!(!reg.is_transition_supported("cross-dissolve"));
    assert!(!reg.is_supported(&Capability::Effect(EffectKind::Brightness)));
}

#[test]
fn test_capability_family() {
    assert_eq!(
        Capability::Effect(EffectKind::Brightness).family(),
        "effect"
    );
    assert_eq!(
        Capability::BlendMode(BlendModeKind::Normal).family(),
        "blend_mode"
    );
    assert_eq!(
        Capability::Transition(TransitionKind::Fade).family(),
        "transition"
    );
    assert_eq!(Capability::Mask(MaskType::Oval).family(), "mask");
    assert_eq!(
        Capability::Typography(TypographyFeature::ColorFill).family(),
        "typography"
    );
    assert_eq!(
        Capability::Animation(AnimationKind::FadeIn).family(),
        "animation"
    );
    assert_eq!(
        Capability::ClipType(ClipTypeKind::Video).family(),
        "clip_type"
    );
}

#[test]
fn test_capability_name() {
    assert_eq!(Capability::Effect(EffectKind::Blur).name(), "blur");
    assert_eq!(
        Capability::BlendMode(BlendModeKind::Normal).name(),
        "normal"
    );
    assert_eq!(
        Capability::Transition(TransitionKind::CrossDissolve).name(),
        "cross-dissolve"
    );
}

// --- EffectKind round-trip tests ---

#[test]
fn test_effect_kind_round_trip() {
    for kind in &[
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
        "lumetri-color",
        "asc-cdl",
        "camera-blur",
        "directional-blur",
        "reduce-interlace-flicker",
        "unsharp-mask",
        "basic-3d",
        "offset",
    ] {
        let parsed = EffectKind::from_str(kind);
        assert!(parsed.is_some(), "Failed to parse effect kind: {}", kind);
        assert_eq!(parsed.unwrap().as_str(), *kind);
    }
}

#[test]
fn test_blend_mode_round_trip() {
    for kind in &[
        "normal",
        "multiply",
        "screen",
        "overlay",
        "darken",
        "lighten",
        "color-dodge",
        "color-burn",
        "hard-light",
        "soft-light",
        "difference",
        "exclusion",
        "hue",
        "saturation",
        "color",
        "luminosity",
    ] {
        let parsed = BlendModeKind::from_str(kind);
        assert!(parsed.is_some(), "Failed to parse blend mode: {}", kind);
        assert_eq!(parsed.unwrap().as_str(), *kind);
    }
}

#[test]
fn test_transition_round_trip() {
    for kind in &[
        "cross-dissolve",
        "additive-dissolve",
        "fade",
        "dip-to-black",
        "dip-to-white",
        "film-dissolve",
        "non-additive-dissolve",
        "wipe",
        "random-wipe",
        "slide",
        "band-slide",
        "push",
        "clock-wipe",
        "flip",
        "star",
        "circle",
        "rectangle",
    ] {
        let parsed = TransitionKind::from_str(kind);
        assert!(parsed.is_some(), "Failed to parse transition: {}", kind);
        assert_eq!(parsed.unwrap().as_str(), *kind);
    }
}

#[test]
fn test_animation_as_str() {
    assert_eq!(AnimationKind::FadeIn.as_str(), "fade_in");
    assert_eq!(AnimationKind::FadeOut.as_str(), "fade_out");
    assert_eq!(AnimationKind::SlideUp.as_str(), "slide_up");
    assert_eq!(AnimationKind::SlideDown.as_str(), "slide_down");
    assert_eq!(AnimationKind::ScaleIn.as_str(), "scale_in");
    assert_eq!(AnimationKind::Typewriter.as_str(), "typewriter");
    assert_eq!(AnimationKind::Bounce.as_str(), "bounce");
    assert_eq!(AnimationKind::Handwriting.as_str(), "handwriting");
    assert_eq!(AnimationKind::PerWordStagger.as_str(), "per_word_stagger");
    assert_eq!(
        AnimationKind::GalleryAnimation.as_str(),
        "gallery_animation"
    );
}

#[test]
fn test_typography_as_str() {
    assert_eq!(TypographyFeature::ColorFill.as_str(), "color_fill");
    assert_eq!(TypographyFeature::FontFamily.as_str(), "font_family");
    assert_eq!(TypographyFeature::FontWeight.as_str(), "font_weight");
    assert_eq!(TypographyFeature::FontStyle.as_str(), "font_style");
    assert_eq!(TypographyFeature::TextAlign.as_str(), "text_align");
    assert_eq!(TypographyFeature::LineHeight.as_str(), "line_height");
    assert_eq!(TypographyFeature::LetterSpacing.as_str(), "letter_spacing");
    assert_eq!(TypographyFeature::TextShadow.as_str(), "text_shadow");
    assert_eq!(TypographyFeature::TextStroke.as_str(), "text_stroke");
    assert_eq!(TypographyFeature::GradientFill.as_str(), "gradient_fill");
    assert_eq!(TypographyFeature::BoxBackground.as_str(), "box_background");
    assert_eq!(
        TypographyFeature::BackgroundBlur.as_str(),
        "background_blur"
    );
    assert_eq!(TypographyFeature::BoxBorder.as_str(), "box_border");
    assert_eq!(TypographyFeature::PerWordLayout.as_str(), "per_word_layout");
    assert_eq!(TypographyFeature::WordAnimation.as_str(), "word_animation");
}

// --- PreflightIssue struct tests ---

#[test]
fn test_preflight_issue_debug_clone() {
    let issue = PreflightIssue {
        clip_id: "clip-1".into(),
        operation: "effect:blur".into(),
        family: "effect".into(),
        severity: IssueSeverity::Unsupported,
        detail: "Not supported".into(),
    };
    let _ = format!("{:?}", issue);
    let cloned = issue.clone();
    assert_eq!(cloned.clip_id, "clip-1");
}

// --- Multiple issues in one snapshot ---

#[test]
fn test_multiple_unsupported_effects_all_reported() {
    let mut snapshot = make_sample_snapshot();
    // Genuinely unsupported: donor kinds with no host kernel and no
    // `EffectKind` variant. (`drop-shadow`, `basic-3d` and the distort/FI
    // family are CPU-Implemented now — see `export_capability_parity.rs`.)
    for (i, kind) in ["warp-stabilizer", "track-matte", "auto-reframe"]
        .iter()
        .enumerate()
    {
        snapshot.clips[0].applied_effects.push(Effect {
            id: format!("effect-{}", i),
            kind: kind.to_string(),
            params: HashMap::new(),
            enabled: true,
        });
    }

    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert_eq!(report.blocking_summary().len(), 3);
}

#[test]
fn test_snapshot_with_no_issues_passes() {
    let snapshot = make_sample_snapshot();
    let checker = PreflightChecker::with_default_registry();
    let report = checker.check_snapshot(&snapshot);
    assert!(report.valid);
    assert!(!report.has_blocking_issues());
}

// --- Export guard: never silently drop non-goal clip types ---

fn make_non_renderable_clip(type_: &str) -> ExportClip {
    ExportClip {
        id: format!("clip-{}", type_),
        clip_type: type_.into(),
        track_id: "track-1".into(),
        name: type_.into(),
        display: TimeRange {
            from: 0.0,
            to: 5000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 5000.0,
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
        details: HashMap::new(),
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

#[test]
fn test_motion_graphic_clip_in_range_blocks_export() {
    for type_ in ["motion-graphic", "illustration", "overlay"] {
        let mut snapshot = make_sample_snapshot();
        snapshot.clips.push(make_non_renderable_clip(type_));
        let result = validate_snapshot(&snapshot);
        assert!(!result.valid, "type '{}' should block export", type_);
        assert!(
            result
                .structural_errors
                .iter()
                .any(|e| e.to_string().contains("cannot be rendered")),
            "type '{}' should report UnsupportedClipType",
            type_
        );
    }
}

#[test]
fn test_non_renderable_clip_outside_range_is_skipped() {
    let mut snapshot = make_sample_snapshot();
    let mut clip = make_non_renderable_clip("overlay");
    clip.display = TimeRange {
        from: 100000.0,
        to: 200000.0,
    };
    snapshot.clips.push(clip);
    let result = validate_snapshot(&snapshot);
    assert!(
        result.valid,
        "out-of-range non-goal clip must not block export"
    );
}

#[test]
fn test_non_renderable_clip_on_hidden_track_is_skipped() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips.push(make_non_renderable_clip("overlay"));
    snapshot.tracks[0].hidden = true;
    let result = validate_snapshot(&snapshot);
    assert!(
        result.valid,
        "hidden-track non-goal clip must not block export"
    );
}

#[test]
fn test_shape_clip_is_only_a_warning() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips.push(make_non_renderable_clip("shape"));
    let result = validate_snapshot(&snapshot);
    assert!(result.valid, "shape is partially supported — warn only");
    assert!(!result.semantic_warnings.is_empty());
}

#[test]
fn test_batch_bc_kinds_force_cpu_backend_explicitly() {
    // The Batch B/C + Wave 1 kinds are CPU-Implemented / GPU-Unsupported: the
    // analyzer must report GPU unable, CPU able, and prefer CPU — the same
    // branch job.rs uses to force `Backend::Cpu`. No silent GPU substitution.
    let kinds = [
        "bokeh-blur",
        "channel-blur",
        "compound-blur",
        "focus-blur",
        "ultra-key",
        "color-key",
        "luma-key",
        "black-white",
        "color-pass",
        "gamma-correction",
        "channel-mix",
        "color-replace",
        "alpha-adjust",
        "horizontal-flip",
        "vertical-flip",
        "logo-cutout",
    ];
    let cpu = CapabilityRegistry::cpu_supported();
    let gpu = CapabilityRegistry::gpu_supported();
    for kind in kinds {
        assert!(
            cpu.is_effect_supported(kind),
            "{kind} must be CPU-supported"
        );
        assert!(
            !gpu.is_effect_supported(kind),
            "{kind} must NOT claim GPU support"
        );
    }
    let mut snapshot = make_sample_snapshot();
    for kind in kinds {
        snapshot.clips[0].applied_effects.push(Effect {
            id: format!("effect-{kind}"),
            kind: kind.to_string(),
            params: HashMap::new(),
            enabled: true,
        });
    }
    let report = analyze_project_requirements(&snapshot, &gpu, &cpu);
    assert!(!report.gpu_supported, "GPU must be insufficient");
    assert!(report.cpu_supported, "CPU must cover all seven kinds");
    assert_eq!(report.preferred_backend(), Some("cpu"));
    assert_eq!(report.gpu_unsupported.len(), kinds.len());
    assert!(report.cpu_unsupported.is_empty());
}

#[test]
fn test_wave3_stylize_kinds_force_cpu_backend_explicitly() {
    // The Wave 3 stylize + stroke kinds are CPU-Implemented /
    // GPU-Unsupported (vendor/stylize.rs): same forcing contract as
    // Batch B/C. No silent GPU substitution.
    let kinds = [
        "brush-strokes",
        "color-emboss",
        "roughen-edges",
        "mosaic",
        "find-edges",
        "strobe",
        "stroke",
    ];
    let cpu = CapabilityRegistry::cpu_supported();
    let gpu = CapabilityRegistry::gpu_supported();
    for kind in kinds {
        assert!(
            cpu.is_effect_supported(kind),
            "{kind} must be CPU-supported"
        );
        assert!(
            !gpu.is_effect_supported(kind),
            "{kind} must NOT claim GPU support"
        );
    }
}

#[test]
fn test_wave3_lights_kinds_force_cpu_backend_explicitly() {
    // The Wave 3 lights kinds are CPU-Implemented / GPU-Unsupported
    // (vendor/lights.rs): same forcing contract. No silent substitution.
    let kinds = [
        "echo-glow",
        "edge-glow",
        "glint",
        "light-leaks",
        "rgb-split",
        "volumetric-rays",
        "wonder-glow",
        "lens-flare",
    ];
    let cpu = CapabilityRegistry::cpu_supported();
    let gpu = CapabilityRegistry::gpu_supported();
    for kind in kinds {
        assert!(
            cpu.is_effect_supported(kind),
            "{kind} must be CPU-supported"
        );
        assert!(
            !gpu.is_effect_supported(kind),
            "{kind} must NOT claim GPU support"
        );
    }
}

#[test]
fn test_wave3_generate_perspective_kinds_force_cpu_backend_explicitly() {
    // Batch 3: new generate/perspective kinds plus DropShadow + Basic3d,
    // whose kinds pre-existed without any backend — now CPU-Implemented /
    // GPU-Unsupported. No silent substitution.
    let kinds = [
        "gradient",
        "four-color-gradient",
        "long-shadow",
        "drop-shadow",
        "basic-3d",
    ];
    let cpu = CapabilityRegistry::cpu_supported();
    let gpu = CapabilityRegistry::gpu_supported();
    for kind in kinds {
        assert!(
            cpu.is_effect_supported(kind),
            "{kind} must be CPU-supported"
        );
        assert!(
            !gpu.is_effect_supported(kind),
            "{kind} must NOT claim GPU support"
        );
    }
}

#[test]
fn test_wave3_batch4_kinds_force_cpu_backend_explicitly() {
    // Batch 4: vendor/color.rs (vignette, cineon-converter, noise) plus
    // vendor/rounded_crop.rs, vendor/clone.rs and vendor/auto_align.rs —
    // CPU-Implemented / GPU-Unsupported. No silent GPU substitution.
    let kinds = [
        "vignette",
        "cineon-converter",
        "noise",
        "rounded-crop",
        "clone",
        "auto-align",
    ];
    let cpu = CapabilityRegistry::cpu_supported();
    let gpu = CapabilityRegistry::gpu_supported();
    for kind in kinds {
        assert!(
            cpu.is_effect_supported(kind),
            "{kind} must be CPU-supported"
        );
        assert!(
            !gpu.is_effect_supported(kind),
            "{kind} must NOT claim GPU support"
        );
    }
    // The registry round-trips every kind through EffectKind.
    for kind in kinds {
        assert_eq!(
            EffectKind::from_str(kind).map(|k| k.as_str()),
            Some(kind),
            "{kind} must round-trip through EffectKind"
        );
    }
}

#[test]
fn test_matte_masks_do_not_trigger_mask_type_gates() {
    let mut snapshot = make_sample_snapshot();
    snapshot.clips[0].details.insert(
        "masks".into(),
        serde_json::json!({
            "masks": [{
                "id": "roto-set-a",
                "type": "matte",
                "matteSetId": "set-a",
                "matteTimeDomain": "source",
                "matteWidth": 64,
                "matteHeight": 48,
                "matteFormat": "r8",
                "matteAlpha": "coverage",
                "missingMatte": "fail",
                "combine": "lighten",
                "opacity": 1.0,
                "inverted": false,
                "points": []
            }]
        }),
    );
    let checker = PreflightChecker::new(CapabilityRegistry::with_currently_supported());
    let report = checker.check_snapshot(&snapshot);
    assert!(
        !report.has_blocking_issues(),
        "matte mask must not be gated as an unknown mask type: {:?}",
        report.blocking_summary()
    );
    let _ = analyze_project_requirements(
        &snapshot,
        &CapabilityRegistry::gpu_supported(),
        &CapabilityRegistry::cpu_supported(),
    );
}
