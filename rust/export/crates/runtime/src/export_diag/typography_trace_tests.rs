use super::*;
use ner_evaluation::types::{
    AnimationKind, BlendMode, Bounds4, BoxShadow, ClipType as EvalClipType, EvaluatedClip,
    EvaluatedCompositing, EvaluatedFrame, EvaluatedTransform, EvaluatedTypography, Glow,
    LayoutResult, LineMetric, Point2D, Stroke, TextGradient, WordAnimation, WordBox, WordLayout,
    LAYOUT_VERSION,
};
use ner_protocol::snapshot::{
    Background, Font, GlobalGrading, TimeRange, Transform as SnapshotTransform,
};
use ner_render_graph::types::RenderNode;
use ner_render_graph::{ColorSpace, RenderGraphBuilder};
use ner_snapshot::{Clip, ClipType as SnapshotClipType, ProjectState, Track};
use std::collections::HashMap;

/// snake_case segment â†’ camelCase (`font_family` â†’ `fontFamily`).
fn seg_to_camel(seg: &str) -> String {
    let mut out = String::new();
    for (i, part) in seg.split('_').enumerate() {
        if part.is_empty() {
            continue;
        }
        if i == 0 {
            out.push_str(part);
        } else {
            out.push_str(&part[..1].to_uppercase());
            out.push_str(&part[1..]);
        }
    }
    out
}

/// canonical snake_case dotted path â†’ camelCase dotted path, preserving
/// array indexes (`words[0].animation.kind` â†’ `words[0].animation.kind`).
fn path_to_camel(path: &str) -> String {
    path.split('.')
        .map(|seg| match seg.find('[') {
            Some(idx) => format!("{}[{}]", seg_to_camel(&seg[..idx]), &seg[idx..]),
            None => seg_to_camel(seg),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// Full canonical caption typography (style extras + per-word overrides +
/// per-word animation). Shared by the snapshot details, the evaluated
/// frame, and (via the builder) the render graph.
fn caption_typo() -> EvaluatedTypography {
    EvaluatedTypography {
        font_family: "Kalam".to_string(),
        font_size: 56.0,
        font_weight: 700.0,
        color: "#ffee00".to_string(),
        text_align: "left".to_string(),
        background_color: Some("#101418".to_string()),
        background_opacity: 0.85,
        border_radius: 6.0,
        padding: 12.0,
        box_shadow: Some(BoxShadow {
            x: 3.0,
            y: 4.0,
            blur: 8.0,
            color: [0, 0, 0, 128],
        }),
        stroke: Some(Stroke {
            width: 2.5,
            color: [255, 0, 0, 255],
        }),
        text_gradient: Some(TextGradient {
            kind: "linear".to_string(),
            angle: 45.0,
            stops: vec![(-1.0, [0, 255, 0, 255]), (1.0, [255, 0, 255, 255])],
        }),
        glow: Some(Glow {
            amount: 0.8,
            radius: 12.0,
            color: [255, 255, 0, 255],
        }),
        letter_spacing: 1.5,
        line_height: 72.0,
        font_style: "normal".to_string(),
        text_transform: "uppercase".to_string(),
        text_decoration: "none".to_string(),
        word_spacing: 2.0,
        word_break: "normal".to_string(),
        writing_mode: "horizontal-tb".to_string(),
        max_width: 1800.0,
        stroke_layers: vec![],
        glow_layers: vec![],
        shadow_layers: vec![],
        glyph_shadow_layers: vec![],
        outline_layers: vec![],
        background_gradient: None,
        words: vec![WordLayout {
            text: "Hello".to_string(),
            x: 100.0,
            y: 880.0,
            width: 140.0,
            height: 64.0,
            is_active: true,
            color: "#ffee00".to_string(),
            opacity: 1.0,
            font_size: 56.0,
            font_weight: 700.0,
            font_family: "Kalam".to_string(),
            background_color: Some("#101418".to_string()),
            background_opacity: 0.85,
            color_override: Some([255, 0, 255, 255]),
            opacity_override: Some(0.5),
            font_size_override: Some(72.0),
            font_weight_override: Some(300.0),
            font_family_override: Some("Inter".to_string()),
            background_color_override: Some("#0000ff".to_string()),
            background_opacity_override: Some(0.25),
            animation: Some(WordAnimation {
                kind: AnimationKind::Karaoke,
                delay_ms: 100.0,
                duration_ms: 500.0,
                order: 2,
            }),
            anim_opacity: 0.6,
            anim_offset_x: 10.0,
            anim_offset_y: -5.0,
            anim_scale: 1.1,
            anim_rotation: 0.0,
            font_style: "normal".to_string(),
            rotation: 0.0,
            scale: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            skew_x_deg: 0.0,
            skew_y_deg: 0.0,
            anchor_x: 0.5,
            anchor_y: 0.5,
            blur: 0.0,
            word_box: Some(WordBox {
                enabled: true,
                color: [16, 20, 24, 217],
                opacity: 0.85,
                padding_x: 12.0,
                padding_y: 12.0,
                radius_tl: 6.0,
                radius_tr: 6.0,
                radius_bl: 6.0,
                radius_br: 6.0,
                blur: 0.0,
                border: None,
                shadow: None,
                gradient: None,
            }),
            underline: false,
            strikethrough: false,
            word_shadow: None,
            word_glow: None,
            word_stroke: None,
            outline: None,
            word_gradient: None,
            decoration_override: None,
            index: 0,
            line_index: 0,
            position_in_line: 0,
            line_word_count: 1,
            start_ms: 0.0,
            end_ms: f64::MAX,
            is_appeared: true,
            is_keyword: false,
            is_power: false,
            text_align: "center".into(),
            anim_blur: 0.0,
        }],
        canonical_words: None,
        dynamic: None,
        layout: LayoutResult {
            version: LAYOUT_VERSION,
            box_width: 140.0,
            box_height: 64.0,
            baseline: 51.2,
            content_bounds: Bounds4 {
                x0: 100.0,
                y0: 880.0,
                x1: 240.0,
                y1: 944.0,
            },
            pivot: Point2D { x: 170.0, y: 912.0 },
            line_metrics: vec![LineMetric {
                line_index: 0,
                height: 64.0,
                width: 140.0,
                start_x: 0.0,
                start_y: 0.0,
                word_count: 1,
            }],
            line_count: 1,
            word_count: 1,
            word_behavior: "plain".to_string(),
            layout_hash: String::new(),
        },
        caption_group_box: None,
    }
}

/// Snapshot `details` derived from the canonical rows so the raw keys
/// normalize back onto the canonical namespace (healthy-path round trip).
fn caption_details(typo: &EvaluatedTypography) -> HashMap<String, serde_json::Value> {
    let mut details = HashMap::new();
    for (k, v) in ner_evaluation::diag::typography_rows(typo) {
        details.insert(path_to_camel(&k), serde_json::Value::String(v));
    }
    details
}

fn caption_project(typo: &EvaluatedTypography) -> ProjectState {
    let clip = Clip {
        id: "caption_1".to_string(),
        name: "caption_1".to_string(),
        clip_type: SnapshotClipType::Caption,
        track_id: "t1".to_string(),
        display: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        transform: SnapshotTransform {
            // Mirrors a real parsed snapshot: serde defaults missing
            // anchorX/anchorY to 0.5 (Rust `Default` would give 0.0).
            anchor_x: 0.5,
            anchor_y: 0.5,
            ..SnapshotTransform::default()
        },
        details: caption_details(typo),
        effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: false,
        merged_clip_data: vec![],
        colormatte_color: None,
    };
    ProjectState {
        width: 1920,
        height: 1080,
        fps: 30.0,
        duration_ms: 1000.0,
        background: Background {
            bg_type: "solid".to_string(),
            value: "#000000".to_string(),
        },
        tracks: vec![Track {
            id: "t1".to_string(),
            track_type: "caption".to_string(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec!["caption_1".to_string()],
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip],
        transitions: vec![],
        keyframe_tracks: HashMap::new(),
        fonts: vec![Font {
            name: "Kalam".to_string(),
            post_script_name: "Kalam".to_string(),
            url: None,
        }],
        global_grading: GlobalGrading::default(),
        total_frames: 30,
    }
}

fn caption_frame(typo: &EvaluatedTypography) -> EvaluatedFrame {
    EvaluatedFrame {
        global_grading: Default::default(),
        time_ms: 1000.0,
        frame_index: 30,
        clips: vec![EvaluatedClip {
            clip_id: "caption_1".to_string(),
            clip_type: EvalClipType::Caption,
            visible: true,
            z_index: 3000,
            transform: EvaluatedTransform {
                x: 960.0,
                y: 900.0,
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 0.0,
                anchor_x: 0.5,
                anchor_y: 0.5,
                width: 0.0,
                height: 0.0,
                flip_x: false,
                flip_y: false,
            },
            compositing: EvaluatedCompositing {
                opacity: 0.9,
                blend_mode: BlendMode::Normal,
                blend_mode_param: None,
            },
            effects: vec![],
            crop: None,
            typography: Some(typo.clone()),
            shape: None,
            media: None,
            transition_opacity: 1.0,
            additive_blend: false,
            is_adjustment: false,
            is_colormatte: false,
            colormatte_color: None,
            merged_clip_data: None,
            track_type: "caption".to_string(),
            track_order: 1,
            masks: vec![],
            transition_kind: None,
            transition_params: HashMap::new(),
            transition_pair_clip_id: None,
            transition_progress: 0.0,
            transition_is_incoming: false,
            recordly: None,
        }],
        background_color: Some([0, 0, 0, 255]),
    }
}

fn build_graph(frame: &EvaluatedFrame) -> ner_render_graph::RenderGraph {
    RenderGraphBuilder::build(frame, 1920, 1080, [0.0, 0.0, 0.0, 1.0], ColorSpace::Srgb).unwrap()
}

/// Mutate the graph's caption text node (simulates a lossy stage) and
/// return the mutated graph.
fn drop_word_animation(mut graph: ner_render_graph::RenderGraph) -> ner_render_graph::RenderGraph {
    for node in &mut graph.nodes {
        if let RenderNode::Text { typography, .. } = node {
            for w in typography.words.iter_mut() {
                w.animation = None;
            }
        }
    }
    graph
}

fn drift_word_opacity(mut graph: ner_render_graph::RenderGraph) -> ner_render_graph::RenderGraph {
    for node in &mut graph.nodes {
        if let RenderNode::Text { typography, .. } = node {
            for w in typography.words.iter_mut() {
                w.opacity = 0.5;
            }
        }
    }
    graph
}

#[test]
fn trace_healthy_caption_has_no_problems() {
    let typo = caption_typo();
    let project = caption_project(&typo);
    let frame = caption_frame(&typo);
    let graph = build_graph(&frame);

    let msg = typography_trace_message(0, &project, &frame, &graph);

    // The caption clip is traced and its canonical properties enumerated.
    assert!(
        msg.contains("caption_1"),
        "trace must cover the caption clip"
    );
    assert!(
        msg.contains("words[0].animation.kind"),
        "word animation must be enumerated"
    );
    assert!(
        msg.contains("box_shadow.x"),
        "style extras must be enumerated"
    );
    assert!(
        msg.contains("color_override"),
        "per-word overrides must be enumerated"
    );
    assert!(
        msg.contains("-> 0 property problem(s)"),
        "healthy caption must have zero problems:\n{}",
        msg
    );
    assert!(
        !msg.contains("âŒ"),
        "no loss/drift flags expected on a healthy caption:\n{}",
        msg
    );
}

#[test]
fn trace_geometry_reports_per_stage_spaces() {
    let typo = caption_typo();
    let project = caption_project(&typo);
    let frame = caption_frame(&typo);
    let graph = build_graph(&frame);

    let msg = typography_trace_message(0, &project, &frame, &graph);

    // The geometry block must exist and carry, per stage: coordinate
    // space + origin/center/pivot/bbox.
    assert!(
        msg.contains("[GEOMETRY]"),
        "geometry block must be emitted:\n{}",
        msg
    );
    assert!(
        msg.contains("RuntimeSnapshot space=CanvasAbsolute"),
        "runtime-snapshot line missing:\n{}",
        msg
    );
    assert!(
        msg.contains("Evaluator   space=CanvasAbsolute"),
        "evaluator line missing:\n{}",
        msg
    );
    assert!(
        msg.contains("RenderGraph space=CanvasAbsolute"),
        "graph line missing:\n{}",
        msg
    );

    // RuntimeSnapshot: default transform (0,0,anchor 0.5) on a 1920x1080
    // canvas, no width/height in details -> box falls back to full canvas.
    // v4 contract: transform.x/y IS the box top-left, so the full-canvas
    // box must land at (0,0) — no half-canvas displacement.
    assert!(
        msg.contains("rawTransform=(x=0.0,y=0.0) box=(0.0,0.0,1920.0,1080.0)"),
        "snapshot must report transform.x/y as the box top-left (v4 contract):\n{}",
        msg,
    );
    assert!(
        msg.contains("center=(960.0,540.0) pivot=(960.0,540.0)"),
        "snapshot center/pivot (default transform, full-canvas box):\n{}",
        msg,
    );

    // Evaluator: word block bbox (word centered at 100,880, 140x64),
    // clip transform never fed into layout.
    assert!(
        msg.contains("wordsBBox=(30.0,848.0,170.0,912.0) center=(100.0,880.0)"),
        "evaluator must report the canvas-space word block bbox:\n{}",
        msg,
    );
    assert!(
        msg.contains("implicitPivot=(x+boxW*anchorX=960.0,y+boxH*anchorY=900.0)"),
        "evaluator must report its implicit pivot:\n{}",
        msg,
    );

    // RenderGraph: node placement rect; position derives from clip.transform.
    assert!(
        msg.contains("position=(x=960.0,y=900.0)") && msg.contains("dest=(x="),
        "graph must report the text node placement rect:\n{}",
        msg,
    );
}

#[test]
fn trace_detects_word_animation_loss() {
    let typo = caption_typo();
    let project = caption_project(&typo);
    let frame = caption_frame(&typo);
    let graph = drop_word_animation(build_graph(&frame));

    let msg = typography_trace_message(0, &project, &frame, &graph);

    assert!(
        msg.contains("âŒ LOST IN RenderGraph") && msg.contains("words[0].animation.kind"),
        "dropping the animation must be flagged as lost at the RenderGraph stage:\n{}",
        msg,
    );
    assert!(
        !msg.contains("-> 0 property problem(s)"),
        "problems must be reported:\n{}",
        msg
    );
}

#[test]
fn trace_detects_value_drift() {
    let typo = caption_typo();
    let project = caption_project(&typo);
    let frame = caption_frame(&typo);
    let graph = drift_word_opacity(build_graph(&frame));

    let msg = typography_trace_message(0, &project, &frame, &graph);

    assert!(
        msg.contains("âŒ VALUE CHANGED IN RenderGraph") && msg.contains("words[0].opacity"),
        "a drifted word opacity must be flagged:\n{}",
        msg,
    );
    assert!(
        !msg.contains("-> 0 property problem(s)"),
        "problems must be reported:\n{}",
        msg
    );
}

#[test]
fn trace_caption_canonical_words_survive_render_graph() {
    // A caption with a resolved canonical word bundle: the bundle must be
    // carried verbatim onto RenderNode::Text and traced present at the
    // RenderGraph stage (no more "LOST IN RenderGraph" for canonical_words).
    let mut typo = caption_typo();
    typo.canonical_words = Some(vec![ner_evaluation::canonical::CanonicalWord::from_input(
        ner_evaluation::canonical::CanonicalWordInput::default(),
    )]);
    let project = caption_project(&typo);
    let frame = caption_frame(&typo);
    let graph = build_graph(&frame);

    let msg = typography_trace_message(0, &project, &frame, &graph);

    // The canonical words are present at every stage — no loss flags.
    assert!(
        msg.contains("canonical_words[0].index") && msg.contains("canonical_words[0].text"),
        "canonical word keys must be enumerated:\n{}",
        msg,
    );
    assert!(
        msg.contains("-> 0 property problem(s)"),
        "healthy caption with canonical words must have zero problems:\n{}",
        msg,
    );
}

#[test]
fn caption_group_box_survives_render_graph() {
    // Boxed caption mode (splitBlocks) with a clip-level container box: the
    // group box must flow from the evaluator onto RenderNode::Text and be
    // drawn by the renderer. This is the Phase 4 -> Phase 5 pipeline fix:
    // the executor previously hardcoded caption_group_box: None, silently
    // dropping the container background from real exports.
    let mut typo = caption_typo();
    typo.layout.word_behavior = "splitBlocks".to_string();
    typo.caption_group_box = Some(WordBox {
        enabled: true,
        color: [0, 128, 255, 255],
        opacity: 1.0,
        padding_x: 20.0,
        padding_y: 10.0,
        radius_tl: 0.0,
        radius_tr: 0.0,
        radius_bl: 0.0,
        radius_br: 0.0,
        blur: 0.0,
        border: None,
        shadow: None,
        gradient: None,
    });

    let project = caption_project(&typo);
    let frame = caption_frame(&typo);
    let graph = build_graph(&frame);

    let node_box = graph
        .nodes
        .iter()
        .find_map(|n| match n {
            RenderNode::Text { typography, .. } => typography.caption_group_box.clone(),
            _ => None,
        })
        .expect("caption_group_box must reach RenderNode::Text");
    assert_eq!(
        node_box.color,
        [0, 128, 255, 255],
        "group box color must survive"
    );
    assert_eq!(node_box.padding_x, 20.0, "group box padding must survive");

    // The property trace must enumerate it and must not flag it lost/drifted.
    let msg = typography_trace_message(0, &project, &frame, &graph);
    assert!(
        msg.contains("caption_group_box.enabled"),
        "group box must be enumerated in the trace:\n{}",
        msg
    );
    assert!(
        !msg.contains("LOST IN RenderGraph"),
        "group box must not be flagged lost:\n{}",
        msg
    );
}
