use std::collections::HashMap;
use std::sync::Arc;

use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_preflight::{analyze_project_requirements, CapabilityRegistry};
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform, SNAPSHOT_VERSION,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

/// Build a torture snapshot for CPU testing (includes text/captions).
fn make_torture_snapshot_cpu() -> ExportSnapshot {
    let mut clips = vec![];

    // Clip 1: ColorMatte (red)
    let mut details1 = HashMap::new();
    details1.insert("color".into(), serde_json::Value::String("#FF0000".into()));
    clips.push(ExportClip {
        id: "clip-cm1".into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: "Red".into(),
        display: TimeRange {
            from: 0.0,
            to: 50.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 50.0,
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
        details: details1,
        applied_effects: vec![Effect {
            id: "eff-brightness".into(),
            kind: "brightness".into(),
            params: {
                let mut p = HashMap::new();
                p.insert("brightness".into(), serde_json::json!(150.0));
                p
            },
            enabled: true,
        }],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    });

    // Clip 2: ColorMatte (blue)
    let mut details2 = HashMap::new();
    details2.insert("color".into(), serde_json::Value::String("#0000FF".into()));
    clips.push(ExportClip {
        id: "clip-cm2".into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: "Blue".into(),
        display: TimeRange {
            from: 33.0,
            to: 100.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 67.0,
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
        details: details2,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    });

    // Clip 3: Text clip (GPU rejects, CPU supports)
    let mut details3 = HashMap::new();
    details3.insert(
        "fontFamily".into(),
        serde_json::Value::String("Arial".into()),
    );
    clips.push(ExportClip {
        id: "clip-text".into(),
        clip_type: "text".into(),
        track_id: "track-2".into(),
        name: "Overlay".into(),
        display: TimeRange {
            from: 0.0,
            to: 100.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 100.0,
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
        details: details3,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    });

    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "torture-cpu".into(),
        name: "Torture CPU".into(),
        fps: 30.0,
        width: 64,
        height: 64,
        pixel_aspect: None,
        duration_ms: 100.0,
        start_frame: 0,
        end_frame: 3,
        total_frames: 3,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![
            ExportTrack {
                id: "track-1".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Video".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-cm1".into(), "clip-cm2".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
            ExportTrack {
                id: "track-2".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Text".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-text".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
        ],
        clips,
        transitions: vec![ExportTransition {
            id: "trans-1".into(),
            kind: "cross-dissolve".into(),
            outgoing_clip_id: "clip-cm1".into(),
            incoming_clip_id: Some("clip-cm2".into()),
            duration_ms: 16.0,
            alignment: "center".into(),
            easing: "linear".into(),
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

/// Build a GPU-compatible torture snapshot (no text/captions).
fn make_torture_snapshot_gpu() -> ExportSnapshot {
    let mut snapshot = make_torture_snapshot_cpu();

    // Remove text clips
    snapshot.clips.retain(|c| c.clip_type != "text");

    // Remove text track
    snapshot.tracks.retain(|t| t.id != "track-2");

    snapshot.id = "torture-gpu".into();
    snapshot.name = "Torture GPU".into();

    snapshot
}

#[tokio::test]
async fn interaction_torture_cpu_succeeds() {
    let snapshot = make_torture_snapshot_cpu();
    let project = ProjectState::from_snapshot(snapshot.clone()).unwrap();

    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Cpu)).await;
    let eval = EvaluationEngine::new();

    // Render all 3 frames
    for frame_idx in 0..snapshot.total_frames {
        let ctx = FrameContext {
            frame_index: frame_idx as u64,
            time_ms: frame_idx as f64 * 1000.0 / snapshot.fps,
            fps: snapshot.fps,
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

        // Frame 0: should have red (clip-cm1) + text overlay
        // Frame 2: should have transition (dissolve)
        let mut pixel_sum = 0u64;
        for chunk in rendered.rgba.chunks(4) {
            pixel_sum += chunk[0] as u64 + chunk[1] as u64 + chunk[2] as u64;
        }
        assert!(
            pixel_sum > 0,
            "Frame {} should have non-zero pixels",
            frame_idx
        );
    }
    println!("[INTERACTION] torture_cpu_succeeds PASS");
}

#[tokio::test]
async fn interaction_torture_gpu_succeeds() {
    let snapshot = make_torture_snapshot_cpu();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    // Clip types are never capability-blocked (CPU rasterize + upload to GPU),
    // and the torture dissolve transition is GPU-supported — both backends accept.
    assert!(
        report.gpu_supported,
        "GPU should support torture project (text via CPU rasterize + upload)"
    );
    assert!(report.cpu_supported, "CPU should support torture project");
    println!("[INTERACTION] torture_gpu_succeeds PASS");
}

#[tokio::test]
async fn interaction_gpu_subset_succeeds() {
    let snapshot = make_torture_snapshot_gpu();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    assert!(
        report.gpu_supported,
        "GPU should support subset without text"
    );

    let project = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Gpu)).await;
    let eval = EvaluationEngine::new();

    // Render frame 0
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: snapshot.fps,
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

    // Should have red pixels (clip-cm1 at frame 0)
    let mut r_sum = 0u64;
    for chunk in rendered.rgba.chunks(4) {
        r_sum += chunk[0] as u64;
    }
    let r_avg = r_sum / (64 * 64) as u64;
    assert!(r_avg > 200, "Frame 0 should be mostly red, avg R={}", r_avg);
    println!("[INTERACTION] gpu_subset_succeeds PASS");
}

#[tokio::test]
async fn interaction_backend_selection_correct() {
    // CPU torture: preflight → both backends support (text rasterized on CPU + upload)
    let cpu_snapshot = make_torture_snapshot_cpu();
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let cpu_report = analyze_project_requirements(&cpu_snapshot, &gpu_registry, &cpu_registry);

    assert!(
        cpu_report.cpu_supported,
        "CPU should support torture project"
    );
    assert!(
        cpu_report.gpu_supported,
        "GPU should support torture project (text via CPU rasterize + upload)"
    );

    // GPU subset: preflight → both true
    let gpu_snapshot = make_torture_snapshot_gpu();
    let gpu_report = analyze_project_requirements(&gpu_snapshot, &gpu_registry, &cpu_registry);

    assert!(gpu_report.gpu_supported, "GPU should support subset");
    assert!(gpu_report.cpu_supported, "CPU should also support subset");

    println!("[INTERACTION] backend_selection_correct PASS");
}

#[tokio::test]
async fn interaction_torture_gpu_with_transition() {
    // Verify GPU handles transitions correctly for the subset
    let snapshot = make_torture_snapshot_gpu();
    let project = ProjectState::from_snapshot(snapshot.clone()).unwrap();

    let mut pipeline = RenderPipeline::with_backend(64, 64, Some(Backend::Gpu)).await;
    let eval = EvaluationEngine::new();

    // Render frame 1 (mid-transition)
    let ctx = FrameContext {
        frame_index: 1,
        time_ms: 33.333,
        fps: snapshot.fps,
        width: 64,
        height: 64,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let providers = HashMap::new();
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();

    // Should have non-zero output (transition is blending)
    let mut pixel_sum = 0u64;
    for chunk in rendered.rgba.chunks(4) {
        pixel_sum += chunk[0] as u64 + chunk[1] as u64 + chunk[2] as u64;
    }
    assert!(
        pixel_sum > 0,
        "Transition frame should have non-zero pixels"
    );
    println!("[INTERACTION] torture_gpu_with_transition PASS");
}

#[tokio::test]
async fn interaction_cpu_hsl_blend_mode_succeeds() {
    use ner_decoder::{FrameProvider, VideoFrame};
    use ner_evaluation::types::*;

    let renderer = ner_renderer::TimelineRenderer::new(2, 2);

    struct DummyProvider;
    impl FrameProvider for DummyProvider {
        fn dimensions(&self) -> (u32, u32) {
            (2, 2)
        }
        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<VideoFrame> {
            Ok(VideoFrame {
                width: 2,
                height: 2,
                data: vec![128u8; 16],
                pts_ms: 0.0,
                synthetic: false,
            })
        }
    }

    let clip = EvaluatedClip {
        clip_id: "c0".into(),
        clip_type: ClipType::Video,
        visible: true,
        z_index: 0,
        transform: EvaluatedTransform {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            anchor_x: 0.0,
            anchor_y: 0.0,
            width: 2.0,
            height: 2.0,
            flip_x: false,
            flip_y: false,
        },
        compositing: EvaluatedCompositing {
            opacity: 1.0,
            blend_mode: BlendMode::Hue,
            blend_mode_param: None,
        },
        effects: vec![],
        crop: None,
        typography: None,
        shape: None,
        media: Some(MediaRef {
            src: "dummy".into(),
            provider_key: "dummy".into(),
            local_time_ms: 0.0,
            width: 2.0,
            height: 2.0,
            frame_blend: 0.0,
            time_interpolation: Default::default(),
            speed_changed: false,
            source_reversed: false,
            trim_from_ms: 0.0,
            trim_to_ms: 0.0,
        }),
        transition_opacity: 1.0,
        additive_blend: false,
        is_adjustment: false,
        is_colormatte: false,
        colormatte_color: None,
        merged_clip_data: None,
        track_type: String::new(),
        track_order: 0,
        masks: vec![],
        transition_kind: None,
        transition_params: HashMap::new(),
        transition_pair_clip_id: None,
        transition_progress: 0.0,
        transition_is_incoming: false,
    };

    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert("dummy".into(), Arc::new(DummyProvider));

    let frame = EvaluatedFrame {
        background_color: Some([0, 0, 0, 255]),
        global_grading: Default::default(),
        frame_index: 0,
        time_ms: 0.0,
        clips: vec![clip],
    };

    let result = renderer.render_frame(&frame, &providers);
    assert!(
        result.is_ok(),
        "CPU HSL blend mode should succeed: {:?}",
        result.err()
    );
    let rendered = result.unwrap();
    assert_eq!(rendered.rgba.len(), 2 * 2 * 4, "Output should be 2x2 RGBA");
    println!("[INTERACTION] cpu_hsl_blend_mode_succeeds PASS");
}

#[tokio::test]
async fn interaction_cpu_rejects_unknown_effect() {
    use ner_evaluation::types::*;

    let renderer = ner_renderer::TimelineRenderer::new(2, 2);

    let clip = EvaluatedClip {
        clip_id: "c0".into(),
        clip_type: ClipType::Video,
        visible: true,
        z_index: 0,
        transform: EvaluatedTransform {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            anchor_x: 0.0,
            anchor_y: 0.0,
            width: 2.0,
            height: 2.0,
            flip_x: false,
            flip_y: false,
        },
        compositing: EvaluatedCompositing {
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            blend_mode_param: None,
        },
        effects: vec![EvaluatedEffect {
            effect_id: "e1".into(),
            kind: "non-existent-effect".into(),
            params: EffectParams::default(),
            text: String::new(),
            order: 0,
            technology_family: TechnologyFamily::WebGl,
            pipeline_stage: PipelineStage::PreCrop,
            masks: Vec::new(),
        }],
        crop: None,
        typography: None,
        shape: None,
        media: None,
        transition_opacity: 1.0,
        additive_blend: false,
        is_adjustment: true,
        is_colormatte: false,
        colormatte_color: None,
        merged_clip_data: None,
        track_type: String::new(),
        track_order: 0,
        masks: vec![],
        transition_kind: None,
        transition_params: HashMap::new(),
        transition_pair_clip_id: None,
        transition_progress: 0.0,
        transition_is_incoming: false,
    };

    let frame = EvaluatedFrame {
        background_color: Some([0, 0, 0, 255]),
        global_grading: Default::default(),
        frame_index: 0,
        time_ms: 0.0,
        clips: vec![clip],
    };

    let result = renderer.render_frame(&frame, &HashMap::new());
    assert!(result.is_err(), "CPU should reject unknown effect");
    let err = format!("{}", result.unwrap_err());
    assert!(
        err.contains("Unsupported effect"),
        "Error should mention effect: {}",
        err
    );
    println!("[INTERACTION] cpu_rejects_unknown_effect PASS");
}
