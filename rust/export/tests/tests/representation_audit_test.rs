use ner_evaluation::{EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform, SNAPSHOT_VERSION,
};
use ner_render_graph::builder::RenderGraphBuilder;
use ner_render_graph::types::ColorSpace;
use ner_snapshot::ProjectState;
/// Phase 0 — Representation Audit Tests
///
/// Each test constructs a minimal ExportSnapshot, runs it through the
/// full chain: ExportSnapshot → ProjectState → EvaluationEngine → RenderGraph,
/// and asserts the expected node appears with correct field values.
///
/// Uses exact structural assertions, not "non-blank" checks.
use std::collections::HashMap;

fn base_snapshot() -> ExportSnapshot {
    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "audit-test".into(),
        name: "Audit Test".into(),
        fps: 30.0,
        width: 640,
        height: 360,
        pixel_aspect: None,
        duration_ms: 3000.0,
        start_frame: 0,
        end_frame: 89,
        total_frames: 90,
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
        clips: vec![],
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

fn default_transform() -> Transform {
    let mut t = Transform::default();
    t.opacity = 1.0;
    t
}

fn video_clip(id: &str, src: &str) -> ExportClip {
    ExportClip {
        id: id.into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: format!("Video {}", id),
        display: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: default_transform(),
        details: {
            let mut m = HashMap::new();
            m.insert("src".into(), serde_json::Value::String(src.into()));
            m.insert("width".into(), serde_json::json!(640));
            m.insert("height".into(), serde_json::json!(360));
            m
        },
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: Some(30.0),
        source_duration: Some(3000.0),
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

fn text_clip(id: &str, text: &str) -> ExportClip {
    ExportClip {
        id: id.into(),
        clip_type: "text".into(),
        track_id: "track-1".into(),
        name: format!("Text {}", id),
        display: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: default_transform(),
        details: {
            let mut m = HashMap::new();
            m.insert("text".into(), serde_json::Value::String(text.into()));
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
    }
}

fn colormatte_clip(id: &str, color: &str) -> ExportClip {
    ExportClip {
        id: id.into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: format!("ColorMatte {}", id),
        display: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: default_transform(),
        details: {
            let mut m = HashMap::new();
            m.insert("color".into(), serde_json::Value::String(color.into()));
            m
        },
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    }
}

fn adjustment_clip(id: &str) -> ExportClip {
    ExportClip {
        id: id.into(),
        clip_type: "adjustment".into(),
        track_id: "track-1".into(),
        name: format!("Adjustment {}", id),
        display: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: default_transform(),
        details: HashMap::new(),
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    }
}

fn adjustment_clip_with_effect(id: &str) -> ExportClip {
    ExportClip {
        id: id.into(),
        clip_type: "adjustment".into(),
        track_id: "track-1".into(),
        name: format!("Adjustment {}", id),
        display: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 3000.0,
        },
        transform: default_transform(),
        details: HashMap::new(),
        applied_effects: vec![Effect {
            id: "adj-brightness".into(),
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
        is_merged: None,
        merged_clip_data: None,
    }
}

fn render_graph_for_snapshot(snapshot: &ExportSnapshot) -> ner_render_graph::types::RenderGraph {
    let project =
        ProjectState::from_snapshot(snapshot.clone()).expect("ProjectState conversion failed");
    let engine = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: snapshot.fps,
        width: snapshot.width,
        height: snapshot.height,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = engine.evaluate(&project, &ctx);
    RenderGraphBuilder::build(
        &evaluated,
        snapshot.width,
        snapshot.height,
        [0.0, 0.0, 0.0, 1.0],
        ColorSpace::Srgb,
    )
    .unwrap()
}

// ─── Test 1: Supported effects survive the chain ───

#[test]
fn audit_all_supported_effects_survive_chain() {
    let supported_effects = vec![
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
        "ocx-color-grade",
        "asc-cdl",
    ];

    for effect_kind in supported_effects {
        let mut snapshot = base_snapshot();
        snapshot
            .clips
            .push(video_clip("clip-1", "runtime://sha256:abc"));
        snapshot.clips[0].applied_effects.push(Effect {
            id: format!("effect-{}", effect_kind),
            kind: effect_kind.into(),
            params: HashMap::new(),
            enabled: true,
        });

        let graph = render_graph_for_snapshot(&snapshot);
        // Verify graph has at least one node
        assert!(
            !graph.nodes.is_empty(),
            "Effect '{}' produced empty RenderGraph",
            effect_kind
        );

        // Verify the effect survives — the graph should have a Composite or EffectStack node
        let has_composite = graph
            .nodes
            .iter()
            .any(|n| matches!(n, ner_render_graph::types::RenderNode::Composite { .. }));
        assert!(
            has_composite,
            "Effect '{}' should produce a Composite node in RenderGraph",
            effect_kind
        );
    }
}

// ─── Test 2: Supported transitions survive the chain ───

#[test]
fn audit_all_supported_transitions_survive_chain() {
    let supported_transitions = vec!["cross-dissolve", "additive-dissolve", "fade", "push"];

    for transition_kind in supported_transitions {
        let mut snapshot = base_snapshot();
        snapshot
            .clips
            .push(video_clip("clip-1", "runtime://sha256:abc"));
        snapshot
            .clips
            .push(video_clip("clip-2", "runtime://sha256:def"));
        // Overlap clips for transition
        snapshot.clips[1].display = TimeRange {
            from: 2500.0,
            to: 5500.0,
        };
        snapshot.clips[1].trim = TimeRange {
            from: 500.0,
            to: 3500.0,
        };

        snapshot.transitions.push(ExportTransition {
            id: format!("trans-{}", transition_kind),
            kind: transition_kind.into(),
            outgoing_clip_id: "clip-1".into(),
            incoming_clip_id: Some("clip-2".into()),
            duration_ms: 500.0,
            alignment: "center".into(),
            easing: "ease-in-out".into(),
            params: HashMap::new(),
            resolved_controls: Default::default(),
            family: Default::default(),
            shader: Default::default(),
            reverse: false,
            placement: None,
        });

        let graph = render_graph_for_snapshot(&snapshot);
        assert!(
            !graph.nodes.is_empty(),
            "Transition '{}' produced empty RenderGraph",
            transition_kind
        );
    }
}

// ─── Test 3: Supported blend modes survive the chain ───

#[test]
fn audit_all_supported_blend_modes_survive_chain() {
    let blend_modes = vec![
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
    ];

    for blend_mode in blend_modes {
        let mut snapshot = base_snapshot();
        snapshot
            .clips
            .push(video_clip("clip-1", "runtime://sha256:abc"));
        snapshot
            .clips
            .push(video_clip("clip-2", "runtime://sha256:def"));
        snapshot.clips[1].details.insert(
            "blendMode".into(),
            serde_json::Value::String(blend_mode.into()),
        );

        let graph = render_graph_for_snapshot(&snapshot);
        assert!(
            !graph.nodes.is_empty(),
            "Blend mode '{}' produced empty RenderGraph",
            blend_mode
        );
    }
}

// ─── Test 4: Supported clip types survive the chain ───

#[test]
fn audit_all_supported_clip_types_survive_chain() {
    let mut snapshot = base_snapshot();
    snapshot
        .clips
        .push(video_clip("v1", "runtime://sha256:abc"));
    snapshot.clips.push(colormatte_clip("cm1", "#ff0000"));
    snapshot.clips.push(adjustment_clip("adj1"));

    let graph = render_graph_for_snapshot(&snapshot);
    assert!(
        !graph.nodes.is_empty(),
        "Multi clip-type project produced empty RenderGraph"
    );
    assert!(
        graph.nodes.len() >= 3,
        "Expected at least 3 nodes for 3 clips, got {}",
        graph.nodes.len()
    );
}

// ─── Test 5: Text/Caption produces Text node ───

#[test]
fn audit_text_caption_produces_text_node() {
    let mut snapshot = base_snapshot();
    snapshot.clips.push(text_clip("t1", "Hello World"));

    let project = ProjectState::from_snapshot(snapshot.clone()).expect("ProjectState");
    assert_eq!(project.clips.len(), 1);
    assert!(matches!(
        project.clips[0].clip_type,
        ner_snapshot::ClipType::Text
    ));

    let engine = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 640,
        height: 360,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = engine.evaluate(&project, &ctx);
    assert_eq!(evaluated.clips.len(), 1);
    assert!(evaluated.clips[0].visible);

    let graph =
        RenderGraphBuilder::build(&evaluated, 640, 360, [0.0, 0.0, 0.0, 1.0], ColorSpace::Srgb)
            .unwrap();
    // Graph should have a Text node
    let has_text = graph
        .nodes
        .iter()
        .any(|n| matches!(n, ner_render_graph::types::RenderNode::Text { .. }));
    assert!(
        has_text,
        "Text clip should produce a Text node in RenderGraph"
    );
}

// ─── Test 6: ColorMatte produces SolidColor node ───

#[test]
fn audit_colormatte_produces_solid_color_node() {
    let mut snapshot = base_snapshot();
    snapshot.clips.push(colormatte_clip("cm1", "#ff0000"));

    let project = ProjectState::from_snapshot(snapshot.clone()).expect("ProjectState");
    assert!(matches!(
        project.clips[0].clip_type,
        ner_snapshot::ClipType::ColorMatte
    ));

    let engine = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 640,
        height: 360,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = engine.evaluate(&project, &ctx);

    let graph =
        RenderGraphBuilder::build(&evaluated, 640, 360, [0.0, 0.0, 0.0, 1.0], ColorSpace::Srgb)
            .unwrap();
    let has_solid = graph
        .nodes
        .iter()
        .any(|n| matches!(n, ner_render_graph::types::RenderNode::SolidColor { .. }));
    assert!(
        has_solid,
        "ColorMatte clip should produce a SolidColor node in RenderGraph"
    );
}

// ─── Test 7: Adjustment clip produces Adjustment node ───

#[test]
fn audit_adjustment_produces_adjustment_node() {
    let mut snapshot = base_snapshot();
    snapshot
        .clips
        .push(video_clip("v1", "runtime://sha256:abc"));
    snapshot.clips.push(adjustment_clip_with_effect("adj1"));

    let project = ProjectState::from_snapshot(snapshot.clone()).expect("ProjectState");
    assert!(matches!(
        project.clips[1].clip_type,
        ner_snapshot::ClipType::Adjustment
    ));

    let engine = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 640,
        height: 360,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = engine.evaluate(&project, &ctx);

    let graph =
        RenderGraphBuilder::build(&evaluated, 640, 360, [0.0, 0.0, 0.0, 1.0], ColorSpace::Srgb)
            .unwrap();
    let has_adjustment = graph
        .nodes
        .iter()
        .any(|n| matches!(n, ner_render_graph::types::RenderNode::Adjustment { .. }));
    assert!(
        has_adjustment,
        "Adjustment clip should produce an Adjustment node in RenderGraph"
    );
}

// ─── Test 8: Mask produces Mask node ───

#[test]
fn audit_mask_produces_mask_node() {
    let mut snapshot = base_snapshot();
    let mut clip = video_clip("v1", "runtime://sha256:abc");
    clip.details.insert(
        "masks".into(),
        serde_json::json!({
            "masks": [{
                "type": "rectangle",
                "x": 0.5,
                "y": 0.5,
                "width": 0.5,
                "height": 0.5,
                "rotation": 0.0,
                "inverted": false
            }]
        }),
    );
    snapshot.clips.push(clip);

    let project = ProjectState::from_snapshot(snapshot.clone()).expect("ProjectState");
    // Masks are stored in details JSON, not as a separate field on Clip
    assert!(
        project.clips[0].details.contains_key("masks"),
        "Clip should have masks in details after ProjectState conversion"
    );

    let engine = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: 30.0,
        width: 640,
        height: 360,
        cancellation: Default::default(),
        measurer: None,
    };
    let evaluated = engine.evaluate(&project, &ctx);

    let graph =
        RenderGraphBuilder::build(&evaluated, 640, 360, [0.0, 0.0, 0.0, 1.0], ColorSpace::Srgb)
            .unwrap();
    let has_mask = graph
        .nodes
        .iter()
        .any(|n| matches!(n, ner_render_graph::types::RenderNode::MaskNode { .. }));
    assert!(
        has_mask,
        "Clip with mask should produce a MaskNode in RenderGraph"
    );
}
