use std::collections::HashMap;

use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_preflight::{analyze_project_requirements, CapabilityRegistry};
use ner_protocol::snapshot::{
    Background, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform, SNAPSHOT_VERSION,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

/// Build a minimal color-matte snapshot (red, 2 frames at 30fps).
fn make_colormatte_snapshot() -> ExportSnapshot {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String("#FF0000".into()));

    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "e2e-test".into(),
        name: "E2E ColorMatte".into(),
        fps: 30.0,
        width: 64,
        height: 64,
        pixel_aspect: None,
        duration_ms: 66.0,
        start_frame: 0,
        end_frame: 1,
        total_frames: 2,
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
            clip_ids: vec!["clip-1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![ExportClip {
            id: "clip-1".into(),
            clip_type: "colormatte".into(),
            track_id: "track-1".into(),
            name: "Red".into(),
            display: TimeRange {
                from: 0.0,
                to: 66.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 66.0,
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
            details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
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

#[tokio::test]
async fn test_end_to_end_colormatte() {
    let snapshot = make_colormatte_snapshot();
    let project = ProjectState::from_snapshot(snapshot).unwrap();

    // Create render pipeline (auto-detect backend)
    let mut pipeline = RenderPipeline::with_backend(64, 64, None).await;

    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 64,
        height: 64,
        cancellation: CancellationToken::new(),
        measurer: None,
    };

    let evaluated = eval.evaluate(&project, &ctx);
    assert!(!evaluated.clips.is_empty(), "Should have at least one clip");

    let providers = HashMap::new();
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();

    assert_eq!(rendered.width, 64);
    assert_eq!(rendered.height, 64);
    assert_eq!(rendered.rgba.len(), 64 * 64 * 4);

    // All pixels should be red (R=255, G=0, B=0, A=255)
    for chunk in rendered.rgba.chunks(4) {
        assert_eq!(chunk[0], 255, "R should be 255");
        assert_eq!(chunk[1], 0, "G should be 0");
        assert_eq!(chunk[2], 0, "B should be 0");
        assert_eq!(chunk[3], 255, "A should be 255");
    }
}

#[tokio::test]
async fn color_matte_selected_blue_survives_snapshot_reload_and_renders_pixels() {
    let mut snapshot = make_colormatte_snapshot();
    snapshot.clips[0]
        .details
        .insert("color".into(), serde_json::json!("#3B82F6"));
    let saved = serde_json::to_vec(&snapshot).expect("serialize project snapshot");
    let reopened: ExportSnapshot = serde_json::from_slice(&saved).expect("reopen project snapshot");
    let project = ProjectState::from_snapshot(reopened).expect("valid matte project");
    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 64,
        height: 64,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Cpu)).await;
    let rendered = pipeline.render_frame(&evaluated, &HashMap::new()).expect("render matte");
    for pixel in rendered.rgba.chunks_exact(4) {
        for (actual, expected) in pixel.iter().zip([59_u8, 130, 246, 255]) {
            assert!(actual.abs_diff(expected) <= 1, "matte pixel {:?} differs from #3B82F6", pixel);
        }
    }
}

#[tokio::test]
async fn test_end_to_end_colormatte_gpu() {
    let snapshot = make_colormatte_snapshot();
    let project = ProjectState::from_snapshot(snapshot).unwrap();

    // Force GPU backend
    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Gpu)).await;

    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 64,
        height: 64,
        cancellation: CancellationToken::new(),
        measurer: None,
    };

    let evaluated = eval.evaluate(&project, &ctx);
    let providers = HashMap::new();
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();

    assert_eq!(rendered.width, 64);
    assert_eq!(rendered.height, 64);

    // All pixels should be red
    for chunk in rendered.rgba.chunks(4) {
        assert_eq!(chunk[0], 255, "R should be 255");
        assert_eq!(chunk[1], 0, "G should be 0");
        assert_eq!(chunk[2], 0, "B should be 0");
        assert_eq!(chunk[3], 255, "A should be 255");
    }
}

#[tokio::test]
async fn test_gpu_allows_effects() {
    let mut snapshot = make_colormatte_snapshot();
    // Add a brightness effect
    snapshot.clips[0]
        .applied_effects
        .push(ner_protocol::snapshot::Effect {
            id: "effect-brightness".into(),
            kind: "brightness".into(),
            params: {
                let mut p = std::collections::HashMap::new();
                p.insert("brightness".into(), serde_json::json!(150.0));
                p
            },
            enabled: true,
        });

    // Verify GPU is sufficient using the analyzer
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);
    assert!(
        report.gpu_supported,
        "GPU should be sufficient for project with effects (WGSL implementation exists)"
    );

    let project = ProjectState::from_snapshot(snapshot).unwrap();

    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Gpu)).await;
    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 64,
        height: 64,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let providers = HashMap::new();
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();

    assert_eq!(rendered.width, 64);
    assert_eq!(rendered.height, 64);
    // With brightness 0.5 on red (1.0, 0.0, 0.0), result should have R > 128
    let mut r_sum = 0u64;
    for chunk in rendered.rgba.chunks(4) {
        r_sum += chunk[0] as u64;
    }
    let r_avg = r_sum / (64 * 64) as u64;
    assert!(
        r_avg > 128,
        "Brightness 0.5 on red should brighten, avg R was {}",
        r_avg
    );
}

#[tokio::test]
async fn test_gpu_allows_transitions() {
    use ner_protocol::snapshot::*;

    let mut snapshot = make_colormatte_snapshot();
    // Add a second color-matte clip and a transition
    snapshot.clips.push(ExportClip {
        id: "clip-2".into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: "Blue".into(),
        display: TimeRange {
            from: 33.0,
            to: 66.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 33.0,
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
            let mut d = std::collections::HashMap::new();
            d.insert("color".into(), serde_json::Value::String("#0000FF".into()));
            d
        },
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    });
    snapshot.transitions.push(ExportTransition {
        id: "trans-1".into(),
        kind: "cross-dissolve".into(),
        outgoing_clip_id: "clip-1".into(),
        incoming_clip_id: Some("clip-2".into()),
        duration_ms: 16.0,
        alignment: "center".into(),
        easing: "linear".into(),
        params: std::collections::HashMap::new(),
        resolved_controls: Default::default(),
        family: Default::default(),
        shader: Default::default(),
        reverse: false,
        placement: None,
    });
    snapshot.total_frames = 3;
    snapshot.end_frame = 2;
    snapshot.duration_ms = 100.0;

    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);
    assert!(
        report.gpu_supported,
        "GPU should be sufficient for project with transitions (WGSL dissolve shader exists)"
    );

    let project = ProjectState::from_snapshot(snapshot).unwrap();

    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Gpu)).await;
    let eval = EvaluationEngine::new();

    // Frame 2 at 66ms — squarely in clip-2's exclusive range (33-66), after any transition
    let providers = HashMap::new();

    // Before transition: frame 0 should be red (clip-1 alone)
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 64,
        height: 64,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();
    assert_eq!(rendered.width, 64);
    let mut r_sum = 0u64;
    for chunk in rendered.rgba.chunks(4) {
        r_sum += chunk[0] as u64;
    }
    let r_avg = r_sum / (64 * 64) as u64;
    assert!(r_avg > 200, "Frame 0 should be mostly red, avg R={}", r_avg);
}

// ═══════════════════════════════════════════════════════════════
// Phase 3E — Backend Selection Tests
// Verify preflight-based backend selection works correctly.
// ═══════════════════════════════════════════════════════════════

/// Helper to build a snapshot with text clips.
fn make_snapshot_with_text() -> ExportSnapshot {
    let mut snapshot = make_colormatte_snapshot();
    // Add a text clip
    let mut details = HashMap::new();
    details.insert(
        "fontFamily".into(),
        serde_json::Value::String("Arial".into()),
    );
    snapshot.clips.push(ExportClip {
        id: "clip-text".into(),
        clip_type: "text".into(),
        track_id: "track-1".into(),
        name: "Text Overlay".into(),
        display: TimeRange {
            from: 0.0,
            to: 66.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 66.0,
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
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    });
    snapshot
}

/// Helper to build a snapshot with global grading enabled.
fn make_snapshot_with_grading() -> ExportSnapshot {
    let mut snapshot = make_colormatte_snapshot();
    snapshot.global_grading = GlobalGrading {
        enabled: true,
        params: HashMap::new(),
    };
    snapshot
}

/// Helper to build a snapshot with an unsupported transition.
fn make_snapshot_with_unsupported_transition() -> ExportSnapshot {
    let mut snapshot = make_colormatte_snapshot();
    // Add second clip and unsupported transition
    snapshot.clips.push(ExportClip {
        id: "clip-2".into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: "Blue".into(),
        display: TimeRange {
            from: 33.0,
            to: 66.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 33.0,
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
            let mut d = HashMap::new();
            d.insert("color".into(), serde_json::Value::String("#0000FF".into()));
            d
        },
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    });
    snapshot.transitions.push(ExportTransition {
        id: "trans-1".into(),
        kind: "totally-unknown-transition".into(), // Unknown to every registry
        outgoing_clip_id: "clip-1".into(),
        incoming_clip_id: Some("clip-2".into()),
        duration_ms: 16.0,
        alignment: "center".into(),
        easing: "linear".into(),
        params: HashMap::new(),
        resolved_controls: Default::default(),
        family: Default::default(),
        shader: Default::default(),
        reverse: false,
        placement: None,
    });
    snapshot.total_frames = 3;
    snapshot.end_frame = 2;
    snapshot.duration_ms = 100.0;
    snapshot
}

/// Helper to build a snapshot with an unsupported effect.
fn make_snapshot_with_unsupported_effect() -> ExportSnapshot {
    let mut snapshot = make_colormatte_snapshot();
    snapshot.clips[0]
        .applied_effects
        .push(ner_protocol::snapshot::Effect {
            id: "effect-unknown".into(),
            kind: "non-existent-effect".into(),
            params: HashMap::new(),
            enabled: true,
        });
    snapshot
}

#[tokio::test]
async fn test_backend_allows_gpu_for_text() {
    let snapshot = make_snapshot_with_text();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    // Clip types are never capability-blocked: executors rasterize text on CPU
    // and upload to GPU, so both backends accept text/caption clips.
    assert!(
        report.gpu_supported,
        "GPU should support text (CPU rasterize + upload)"
    );
    assert!(report.cpu_supported, "CPU should support project with text");
}

#[tokio::test]
async fn test_backend_supports_global_grading() {
    let snapshot = make_snapshot_with_grading();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    // Global grading supported by both backends
    assert!(
        report.gpu_supported,
        "GPU should support project with global grading"
    );
    assert!(
        report.cpu_supported,
        "CPU should support project with global grading"
    );
    assert!(report.any_backend_supported());
}

#[tokio::test]
async fn test_backend_forces_cpu_for_unsupported_transition() {
    let snapshot = make_snapshot_with_unsupported_transition();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    // Transitions NEVER block a backend: both backends degrade an unknown
    // transition kind to cross-dissolve (timing/overlap preserved) in the
    // render-graph builder, so even a totally unknown kind keeps the project
    // exportable on GPU. The old behavior — GPU rejection forcing CPU —
    // hard-failed real exports whose only "problem" was a registry gap
    // (e.g. center-split before the registries were derived from the
    // authoritative kind lists). Never-fail rule: unsupported transition
    // → fallback + diagnostic, never an export abort.
    assert!(
        report.gpu_supported,
        "GPU must not reject a project over a transition kind (cross-dissolve fallback)"
    );
    assert!(
        report.cpu_supported,
        "CPU must not reject a project over a transition kind (cross-dissolve fallback)"
    );
    // And no transition capability may appear in either unsupported list.
    let transition_in_gpu = report.gpu_unsupported.iter().any(|u| {
        matches!(
            u.feature,
            ner_preflight::capability::Capability::Transition(_)
        )
    });
    let transition_in_cpu = report.cpu_unsupported.iter().any(|u| {
        matches!(
            u.feature,
            ner_preflight::capability::Capability::Transition(_)
        )
    });
    assert!(
        !transition_in_gpu,
        "transitions must never appear in GPU unsupported list"
    );
    assert!(
        !transition_in_cpu,
        "transitions must never appear in CPU unsupported list"
    );
}

#[tokio::test]
async fn test_backend_forces_cpu_for_unsupported_effect() {
    let snapshot = make_snapshot_with_unsupported_effect();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    // GPU should reject due to unsupported effect
    assert!(
        !report.gpu_supported,
        "GPU should reject project with unsupported effect"
    );

    // Verify the reason mentions the effect
    let effect_unsupported = report
        .gpu_unsupported
        .iter()
        .any(|u| matches!(u.feature, ner_preflight::capability::Capability::Effect(_)));
    assert!(effect_unsupported, "GPU rejection should cite effect");
}

#[tokio::test]
async fn test_backend_allows_gpu_for_supported_project() {
    let snapshot = make_colormatte_snapshot();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    // Both backends should support a simple colormatte project
    assert!(
        report.gpu_supported,
        "GPU should support simple colormatte project"
    );
    assert!(
        report.cpu_supported,
        "CPU should support simple colormatte project"
    );

    // GPU is preferred
    assert_eq!(report.preferred_backend(), Some("gpu"));

    // Verify it actually renders on GPU
    let project = ProjectState::from_snapshot(snapshot).unwrap();
    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Gpu)).await;
    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 64,
        height: 64,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let providers = HashMap::new();
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();

    // Should render red pixels
    let mut r_sum = 0u64;
    for chunk in rendered.rgba.chunks(4) {
        r_sum += chunk[0] as u64;
    }
    let r_avg = r_sum / (64 * 64) as u64;
    assert!(r_avg > 200, "GPU should render red, avg R={}", r_avg);
}

#[tokio::test]
async fn test_no_backend_rejects_project() {
    // Project with an unknown effect that neither backend supports
    let mut snapshot = make_snapshot_with_text();
    if let Some(clip) = snapshot.clips.first_mut() {
        clip.applied_effects.push(ner_protocol::snapshot::Effect {
            id: "e1".into(),
            kind: "mystery-unsupported-effect".into(),
            params: HashMap::new(),
            enabled: true,
        });
    }

    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    // Neither backend can handle the project
    assert!(!report.gpu_supported, "GPU should reject");
    assert!(!report.cpu_supported, "CPU should reject");
    assert!(
        !report.any_backend_supported(),
        "No backend should support this project"
    );
    assert_eq!(report.preferred_backend(), None);

    // Verify both reasons are captured
    assert!(
        !report.gpu_reasons.is_empty(),
        "GPU reasons should be non-empty"
    );
    assert!(
        !report.cpu_reasons.is_empty(),
        "CPU reasons should be non-empty"
    );
}
