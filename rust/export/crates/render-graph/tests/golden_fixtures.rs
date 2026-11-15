//! Phase I: golden fixture system.
//!
//! Locks the FULL deterministic chain for a fixed set of text/caption clips:
//!
//!   editor details → TextRenderIR → EvaluatedTypography (single truth)
//!     → RenderGraph (Text node carries the EvaluatedTypography VERBATIM,
//!       D4 self-validated) → CPU raster (render_text, bundled Inter)
//!     → deterministic statistics (FNV-1a raster hash + ForensicAlphaStats)
//!
//! Every fixture asserts BOTH structural invariants (graph shape, renderer-input
//! invariant, transform contract for geometry fixtures) and exact golden raster
//! fingerprints. Because the CPU path is pure (same font bytes, same layout
//! heuristic, no wall clock), these hashes are stable across runs and machines.
//! If a fixture fails, the failure message prints the newly-computed golden —
//! inspect the change, then update the constant deliberately.

use ner_evaluation::clip_eval::evaluate_clip;
use ner_evaluation::text_render_ir::build_text_render_ir;
use ner_evaluation::text_renderer::{render_text, FontStore};
use ner_evaluation::types::FrameContext;
use ner_forensic::compare::alpha_stats;
use ner_forensic::hash::{fnv1a64, hex};
use ner_protocol::snapshot::{TimeRange, Transform as SnapshotTransform};
use ner_render_graph::types::RenderNode;
use ner_render_graph::{validate, ColorSpace, RenderGraphBuilder};
use ner_snapshot::{Clip, ClipType, ProjectState, Track};
use std::collections::HashMap;

const CW: u32 = 640;
const CH: u32 = 360;

fn text_clip(id: &str, details: serde_json::Value, transform: SnapshotTransform) -> Clip {
    Clip {
        id: id.into(),
        name: id.into(),
        clip_type: ClipType::Text,
        track_id: "t1".into(),
        display: TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 4000.0,
        },
        transform,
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

fn base_transform() -> SnapshotTransform {
    SnapshotTransform {
        x: 160.0,
        y: 90.0,
        scale_x: 1.0,
        scale_y: 1.0,
        rotate: 0.0,
        opacity: 1.0,
        flip_x: false,
        flip_y: false,
        anchor_x: 0.5,
        anchor_y: 0.5,
    }
}

fn project() -> ProjectState {
    ProjectState {
        width: CW,
        height: CH,
        fps: 30.0,
        duration_ms: 4000.0,
        background: ner_protocol::snapshot::Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![Track {
            id: "t1".into(),
            track_type: "video".into(),
            order: 0,
            muted: false,
            hidden: false,
            clip_ids: vec!["fx".into()],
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
        total_frames: 121,
    }
}

fn frame_ctx(time_ms: f64) -> FrameContext {
    FrameContext {
        frame_index: 30,
        time_ms,
        fps: 30.0,
        width: CW,
        height: CH,
        cancellation: Default::default(),
        measurer: None,
    }
}

/// Golden raster fingerprint recorded under the frozen CPU pipeline.
#[derive(Clone, Copy)]
struct Golden {
    hash: &'static str,
    nonzero_alpha: u64,
    opaque: u64,
    partial: u64,
    /// (x0, y0, x1, y1) of painted pixels; None for fully-transparent rasters.
    bbox: Option<(u32, u32, u32, u32)>,
}

#[derive(Clone)]
struct Fixture {
    name: &'static str,
    details: serde_json::Value,
    transform: Option<SnapshotTransform>,
    golden: Golden,
    /// Expected graph node count (Text [+Transform] + Composite + Output).
    nodes: usize,
    /// Structural transform assertions when the fixture carries a non-identity
    /// block transform (Phase E contract, locked into the golden suite).
    transform_check: Option<TransformCheck>,
}

#[derive(Clone, Copy)]
struct TransformCheck {
    scale_x: f64,
    scale_y: f64,
    rotate: f64,
    /// Pivot must equal anchor × UNSCALED text bounds.
    pivot_is_anchor_times_bounds: bool,
}

fn fx(name: &'static str, details: serde_json::Value, golden: Golden, nodes: usize) -> Fixture {
    Fixture {
        name,
        details,
        transform: None,
        golden,
        nodes,
        transform_check: None,
    }
}

fn fixtures() -> Vec<Fixture> {
    let words_a = serde_json::json!([
        {"word": "A", "start": 0.0, "end": 4000.0},
        {"word": "a", "start": 0.0, "end": 4000.0}
    ]);
    vec![
        // 01 — baseline plain text.
        fx(
            "01_plain",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0
            }),
            Golden {
                hash: "05b5438503a2180d",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((461, 100, 495, 122)),
            },
            3,
        ),
        // 02 — solid fill color.
        fx(
            "02_solid_red",
            serde_json::json!({
                "text": "Aa", "color": "#ff0000", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0
            }),
            Golden {
                hash: "e3d0ea29532bd301",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((461, 100, 495, 122)),
            },
            3,
        ),
        // 03 — bold + italic (synthesized through the bundled Inter fallback).
        // Re-locked after faux slant 0.22→0.30 (more visible italic).
        fx(
            "03_bold_italic",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 700, "fontStyle": "italic", "fontSize": 36.0
            }),
            Golden {
                hash: "5209673aa8420486",
                nonzero_alpha: 536,
                opaque: 255,
                partial: 281,
                bbox: Some((456, 100, 495, 122)),
            },
            3,
        ),
        // 04 — per-word fill override on word[0].
        fx(
            "04_word_color_override",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "words": [
                    {"word": "A", "start": 0.0, "end": 4000.0, "color": "#00ff00"},
                    {"word": "a", "start": 0.0, "end": 4000.0}
                ]
            }),
            Golden {
                hash: "b9812db49b2ff175",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((448, 100, 507, 122)),
            },
            3,
        ),
        // 05 — linear gradient fill (per-glyph sampled).
        fx(
            "05_gradient_fill",
            serde_json::json!({
                "text": "Aa", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "textGradient": {"enabled": true, "colorA": "#ff0000", "colorB": "#0000ff", "angle": 90}
            }),
            Golden {
                hash: "14b4044b575d6735",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((461, 100, 495, 122)),
            },
            3,
        ),
        // 06 — glyph-level text shadow (+6,+5, soft).
        // Goldens re-locked after ordered-dither compositing (banding fix):
        // soft shadow edges now dither ±0.5/255 before the u8 quantize, so
        // low-alpha halo pixels spread instead of banding (bbox +1 row).
        fx(
            "06_text_shadow",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "textShadow": {"x": 6.0, "y": 5.0, "blur": 4.0, "color": "#000000"}
            }),
            Golden {
                hash: "40b5f62e5fb30e05",
                nonzero_alpha: 1088,
                opaque: 116,
                partial: 972,
                bbox: Some((461, 100, 505, 131)),
            },
            3,
        ),
        // 07 — glyph stroke (centered dilation). Golden re-locked for the
        // dithered compositing (near-opaque stroke edge pixels round up).
        fx(
            "07_stroke",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "strokeWidth": 4.0, "strokeColor": "#0000ff"
            }),
            Golden {
                hash: "cc6fac4bcb8e5634",
                nonzero_alpha: 733,
                opaque: 565,
                partial: 168,
                bbox: Some((459, 98, 497, 124)),
            },
            3,
        ),
        // 08 — glow halo. Golden re-locked for the dithered compositing.
        fx(
            "08_glow",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "glow": {"enabled": true, "color": "#ffff00", "blur": 10.0, "opacity": 1.0}
            }),
            Golden {
                hash: "9b8a0c8990cd66bc",
                nonzero_alpha: 2124,
                opaque: 116,
                partial: 2008,
                bbox: Some((450, 89, 507, 134)),
            },
            3,
        ),
        // 09 — plain text with a clip-level background box (unified group box).
        // Goldens re-locked after the alpha-masked border ring / §5.5 corner
        // AA fixes (box edges now anti-aliased: opaque→partial at edges).
        fx(
            "09_box_basic",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "boxBackgroundEnabled": true, "boxColor": "#3366ff", "boxOpacity": 1.0,
                "boxPaddingX": 10.0, "boxPaddingY": 6.0
            }),
            Golden {
                hash: "f05e156c290ebe1d",
                nonzero_alpha: 3478,
                opaque: 3356,
                partial: 122,
                bbox: Some((449, 82, 511, 137)),
            },
            3,
        ),
        // 10 — box with asymmetric corner radii.
        fx(
            "10_box_radius",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "boxBackgroundEnabled": true, "boxColor": "#3366ff", "boxOpacity": 1.0,
                "boxPaddingX": 10.0, "boxPaddingY": 6.0,
                "boxRadiusTL": 12.0, "boxRadiusTR": 0.0, "boxRadiusBL": 0.0, "boxRadiusBR": 12.0
            }),
            Golden {
                hash: "62a5397443926c8a",
                nonzero_alpha: 3471,
                opaque: 3345,
                partial: 126,
                bbox: Some((449, 82, 511, 137)),
            },
            3,
        ),
        // 11 — box border ring.
        fx(
            "11_box_border",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "boxBackgroundEnabled": true, "boxColor": "#3366ff", "boxOpacity": 1.0,
                "boxPaddingX": 10.0, "boxPaddingY": 6.0,
                "boxBorderWidth": 3.0, "boxBorderColor": "#ffffff"
            }),
            Golden {
                hash: "6e459641d5343445",
                nonzero_alpha: 4228,
                opaque: 4094,
                partial: 134,
                bbox: Some((446, 79, 514, 140)),
            },
            3,
        ),
        // 12 — box drop shadow via the canonical box-shadow source `boxShadow2`.
        // Semantic contract: `effects.shadow` is the editor's TEXT Shadow
        // control (glyph shadow, see fixture 21) and must NEVER paint as a box
        // shadow. `boxShadow2` (modern) / `boxShadow` (legacy) are the only
        // box-shadow sources.
        fx(
            "12_box_shadow",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "boxBackgroundEnabled": true, "boxColor": "#3366ff", "boxOpacity": 1.0,
                "boxPaddingX": 10.0, "boxPaddingY": 6.0,
                "boxShadow2": {"enabled": true, "x": 8.0, "y": 8.0, "blur": 10.0, "color": "#000000"}
            }),
            Golden {
                hash: "edd1987afa4a20a9",
                nonzero_alpha: 7809,
                opaque: 4212,
                partial: 3597,
                bbox: Some((441, 74, 534, 160)),
            },
            3,
        ),
        // 13 — letter spacing shifts glyphs right-of-center.
        fx(
            "13_letter_spacing",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "letterSpacing": 8.0
            }),
            Golden {
                hash: "3459b84b29719f0d",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((453, 100, 495, 122)),
            },
            3,
        ),
        // 14 — word spacing widens the gap between words.
        fx(
            "14_word_spacing",
            serde_json::json!({
                "text": "A a", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "wordSpacing": 20.0,
                "words": words_a.clone()
            }),
            Golden {
                hash: "9c80ad5a0810d52d",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((438, 100, 517, 122)),
            },
            3,
        ),
        // 15 — uppercase transform.
        fx(
            "15_uppercase",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "textTransform": "uppercase"
            }),
            Golden {
                hash: "28353618cd2f6155",
                nonzero_alpha: 378,
                opaque: 108,
                partial: 270,
                bbox: Some((459, 100, 499, 121)),
            },
            3,
        ),
        // 16 — underline decoration.
        fx(
            "16_underline",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "textDecoration": "underline"
            }),
            Golden {
                hash: "0467c8cd632ae0f5",
                nonzero_alpha: 447,
                opaque: 202,
                partial: 245,
                bbox: Some((458, 100, 500, 132)),
            },
            3,
        ),
        // 17 — per-word time window: at t=1000ms word[0] is inactive → only
        // word[1] renders (proves time-gating is locked into the raster).
        fx(
            "17_time_window",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "words": [
                    {"word": "A", "start": 2000.0, "end": 4000.0},
                    {"word": "a", "start": 0.0, "end": 4000.0}
                ]
            }),
            Golden {
                hash: "2815e49a27b2ab2d",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((448, 100, 507, 122)),
            },
            3,
        ),
        // 18 — scale 0.5 block transform (Text raster is pre-transform; the
        // graph adds a Transform node per TRANSFORM_CONTRACT).
        Fixture {
            name: "18_scale_half",
            details: serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0
            }),
            transform: Some(SnapshotTransform {
                scale_x: 0.5,
                scale_y: 0.5,
                ..base_transform()
            }),
            golden: Golden {
                hash: "05b5438503a2180d",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((461, 100, 495, 122)),
            },
            nodes: 4,
            transform_check: Some(TransformCheck {
                scale_x: 0.5,
                scale_y: 0.5,
                rotate: 0.0,
                pivot_is_anchor_times_bounds: true,
            }),
        },
        // 19 — rotate 45° about a non-center anchor (pivot fixed point).
        Fixture {
            name: "19_rotate_anchor",
            details: serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0
            }),
            transform: Some(SnapshotTransform {
                rotate: 45.0,
                anchor_x: 0.25,
                anchor_y: 0.75,
                ..base_transform()
            }),
            golden: Golden {
                hash: "05b5438503a2180d",
                nonzero_alpha: 361,
                opaque: 116,
                partial: 245,
                bbox: Some((461, 100, 495, 122)),
            },
            nodes: 4,
            transform_check: Some(TransformCheck {
                scale_x: 1.0,
                scale_y: 1.0,
                rotate: 45.0,
                pivot_is_anchor_times_bounds: true,
            }),
        },
        // 20 — opacity folds into every painted pixel (transform-level opacity).
        Fixture {
            name: "20_opacity_half",
            details: serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0
            }),
            transform: Some(SnapshotTransform {
                opacity: 0.5,
                ..base_transform()
            }),
            golden: Golden {
                hash: "6d855cae1f3b6ca9",
                nonzero_alpha: 357,
                opaque: 0,
                partial: 357,
                bbox: Some((461, 100, 495, 122)),
            },
            nodes: 3,
            transform_check: None,
        },
        // 21 — effects.shadow is the editor's TEXT Shadow control: a glyph
        // 21 — `effects.shadow` is the editor's TEXT Shadow control (glyph
        // shadow, CSS text-shadow), NOT a box shadow (fixture 12 covers the
        // box side). Identical parameters to fixture 06's legacy
        // `textShadow` WITH an explicit layer opacity (the effects.shadow
        // path defaults a missing layer opacity to 0.5, mirroring the
        // editor's `l.opacity ?? 0.5` — so the no-opacity variant is
        // intentionally softer than legacy), keeping the pixel-identity
        // contract meaningful.
        fx(
            "21_effects_shadow_glyph",
            serde_json::json!({
                "text": "Aa", "color": "#ffffff", "fontFamily": "Arial",
                "fontWeight": 400, "fontStyle": "regular", "fontSize": 36.0,
                "effects": {"shadow": {"enabled": true, "layers": [
                    {"x": 6.0, "y": 5.0, "blur": 4.0, "color": "#000000", "opacity": 1.0}
                ]}}
            }),
            Golden {
                hash: "40b5f62e5fb30e05",
                nonzero_alpha: 1088,
                opaque: 116,
                partial: 972,
                bbox: Some((461, 100, 505, 131)),
            },
            3,
        ),
    ]
}

/// Run one fixture through the full chain and return (graph, raster).
fn run(fx: &Fixture, time_ms: f64) -> (ner_render_graph::types::RenderGraph, Vec<u8>) {
    let proj = project();
    let clip = text_clip(
        "fx",
        fx.details.clone(),
        fx.transform.clone().unwrap_or_else(base_transform),
    );
    let ctx = frame_ctx(time_ms);

    // IR is built and validated even though evaluation derives from the same
    // source — the contract must hold for every fixture.
    let ir = build_text_render_ir(&clip);
    assert!(
        ner_evaluation::text_render_ir::validate_text_render_ir(&ir).is_empty(),
        "fixture {} must satisfy the TextRenderIR contract",
        fx.name
    );

    let evaluated = evaluate_clip(&proj, &clip, &ctx, 30, true)
        .unwrap_or_else(|| panic!("fixture {}: clip must evaluate", fx.name));
    let typo = evaluated
        .typography
        .clone()
        .unwrap_or_else(|| panic!("fixture {}: typography expected", fx.name));
    let clip_opacity = evaluated.compositing.opacity;

    let frame = ner_evaluation::types::EvaluatedFrame {
        global_grading: Default::default(),
        time_ms,
        frame_index: 30,
        clips: vec![evaluated],
        background_color: Some([0, 0, 0, 255]),
    };
    let graph =
        RenderGraphBuilder::build(&frame, CW, CH, [0.0, 0.0, 0.0, 1.0], ColorSpace::Srgb).unwrap();

    // D4 renderer-input invariant: the Text node's typography is the
    // EvaluatedTypography itself, verbatim — no secondary parser anywhere.
    validate::validate_renderer_input(&graph.nodes, &frame)
        .unwrap_or_else(|e| panic!("fixture {}: renderer-input drift: {:?}", fx.name, e));
    validate::validate(&graph)
        .unwrap_or_else(|e| panic!("fixture {}: graph validation failed: {:?}", fx.name, e));

    // Graph shape is part of the golden contract.
    let text_nodes: Vec<&RenderNode> = graph
        .nodes
        .iter()
        .filter(|n| matches!(n, RenderNode::Text { .. }))
        .collect();
    assert_eq!(text_nodes.len(), 1, "fixture {}: one text node", fx.name);
    assert_eq!(
        graph.nodes.len(),
        fx.nodes,
        "fixture {}: node count",
        fx.name
    );

    if let Some(tc) = &fx.transform_check {
        let text_bounds = match text_nodes[0] {
            RenderNode::Text { bounds, .. } => *bounds,
            _ => unreachable!(),
        };
        let (bw, bh) = (text_bounds.2 - text_bounds.0, text_bounds.3 - text_bounds.1);
        match graph
            .nodes
            .iter()
            .find(|n| matches!(n, RenderNode::Transform { .. }))
        {
            None => panic!("fixture {}: expected a Transform node", fx.name),
            Some(node) => {
                if let RenderNode::Transform {
                    input,
                    x,
                    y,
                    scale_x,
                    scale_y,
                    rotate,
                    anchor_x,
                    anchor_y,
                    ..
                } = node
                {
                    match text_nodes[0] {
                        RenderNode::Text { node_id, .. } => {
                            assert_eq!(
                                &input.node_id, node_id,
                                "Transform must consume the Text node"
                            );
                        }
                        _ => unreachable!(),
                    }
                    assert!((*scale_x - tc.scale_x).abs() < 1e-9, "scale_x");
                    assert!((*scale_y - tc.scale_y).abs() < 1e-9, "scale_y");
                    assert!((*rotate - tc.rotate).abs() < 1e-9, "rotate");
                    if tc.pivot_is_anchor_times_bounds {
                        // Output-window = content-corner AABB (DOM parity):
                        // pivot in OUTPUT px = -min where min is the
                        // pivot-relative AABB left/top. Recompute the same
                        // corner map the builder uses.
                        let px = anchor_x * bw;
                        let py = anchor_y * bh;
                        let rad = rotate.to_radians();
                        let (rc, rs) = (rad.cos(), rad.sin());
                        let sx = scale_x.abs();
                        let sy = scale_y.abs();
                        let corners = [(0.0, 0.0), (bw, 0.0), (0.0, bh), (bw, bh)];
                        let (mut min_x, mut min_y) = (f64::MAX, f64::MAX);
                        for &(cx_, cy_) in &corners {
                            let rx_ = (cx_ - px) * sx;
                            let ry_ = (cy_ - py) * sy;
                            min_x = min_x.min(rx_ * rc - ry_ * rs);
                            min_y = min_y.min(rx_ * rs + ry_ * rc);
                        }
                        let exp_x = -min_x;
                        let exp_y = -min_y;
                        assert!((*x - exp_x).abs() < 1e-6,
                            "pivot.x {} must equal -min_x {} (anchor×bbox {} shifted into AABB window)", x, exp_x, anchor_x * bw);
                        assert!((*y - exp_y).abs() < 1e-6,
                            "pivot.y {} must equal -min_y {} (anchor×bbox {} shifted into AABB window)", y, exp_y, anchor_y * bh);
                    }
                }
            }
        }
    }

    // Deterministic CPU raster of the verbatim renderer input.
    let font_store = FontStore::new();
    let mut canvas = vec![0u8; (CW * CH * 4) as usize];
    render_text(
        &mut canvas,
        CW,
        CH,
        &typo,
        clip_opacity,
        &font_store,
        30,
        true,
        "fx",
    );
    (graph, canvas)
}

/// Compute the actual golden fingerprint for one fixture.
fn actual_golden(fx: &Fixture, time_ms: f64) -> (Golden, String) {
    let (_graph, canvas) = run(fx, time_ms);
    let hash = hex(fnv1a64(&canvas));
    let stats = alpha_stats(&canvas, CW, CH).expect("raster size valid");
    (
        Golden {
            hash: "",
            nonzero_alpha: stats.nonzero_alpha_pixels,
            opaque: stats.opaque_pixels,
            partial: stats.partial_alpha_pixels,
            bbox: stats.bbox,
        },
        hash,
    )
}

fn time_for(fx: &Fixture) -> f64 {
    if fx.name == "17_time_window" {
        1000.0
    } else {
        1000.0
    }
}
#[test]
fn golden_fixtures_lock_the_full_chain() {
    let all = fixtures();
    assert!(
        all.len() >= 15,
        "golden suite must lock at least 15 deterministic fixtures"
    );
    let mut failures = Vec::new();

    for fx in &all {
        let time = time_for(fx);
        let (actual, hash) = actual_golden(fx, time);

        let mut bad = false;
        if fx.golden.hash.is_empty() {
            failures.push(format!(
                "  {}: UNSET golden — computed: Golden {{ hash: \"{}\", nonzero_alpha: {}, opaque: {}, partial: {}, bbox: {:?} }}",
                fx.name, hash, actual.nonzero_alpha, actual.opaque, actual.partial, actual.bbox
            ));
            continue;
        }
        if hash != fx.golden.hash {
            bad = true;
        }
        if actual.nonzero_alpha != fx.golden.nonzero_alpha {
            bad = true;
        }
        if actual.opaque != fx.golden.opaque {
            bad = true;
        }
        if actual.partial != fx.golden.partial {
            bad = true;
        }
        if actual.bbox != fx.golden.bbox {
            bad = true;
        }

        if bad {
            failures.push(format!(
                "  {}: hash={} nonzero={} opaque={} partial={} bbox={:?} (expected hash={} nonzero={} opaque={} partial={} bbox={:?})",
                fx.name, hash, actual.nonzero_alpha, actual.opaque, actual.partial, actual.bbox,
                fx.golden.hash, fx.golden.nonzero_alpha, fx.golden.opaque, fx.golden.partial, fx.golden.bbox
            ));
        }
    }

    if !failures.is_empty() {
        panic!(
            "GOLDEN FIXTURE DRIFT ({} fixture(s)) — if the change is intended, \
             review and update the Golden constants:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }
}

#[test]
fn golden_fixtures_are_deterministic_across_runs() {
    // The CPU pipeline is pure: two full chain runs of the same fixture set
    // must produce byte-identical rasters (hash + stats), proving the goldens
    // cannot depend on wall clock, ordering, or thread scheduling.
    for fx in fixtures().iter().take(6) {
        let (_, a) = run(fx, 1000.0);
        let (_, b) = run(fx, 1000.0);
        assert_eq!(
            fnv1a64(&a),
            fnv1a64(&b),
            "fixture {} raster must be deterministic",
            fx.name
        );
    }
}

#[test]
fn golden_fixtures_detect_single_field_edits() {
    // Sensitivity guard: flipping ONE editor field (color) must change the
    // golden hash — otherwise the fixtures are not locking the output.
    let mut a = fixtures()[0].clone();
    let mut b = a.clone();
    b.details["color"] = serde_json::json!("#ff0000");
    let (_, ra) = run(&a, 1000.0);
    let (_, rb) = run(&b, 1000.0);
    assert_ne!(
        fnv1a64(&ra),
        fnv1a64(&rb),
        "fixture hash must depend on the editor details"
    );
    a.golden.hash = ""; // silence the unused-field lint pattern if any
}
