use super::*;
use crate::clip_eval::evaluate_clip;
use crate::types::FrameContext;
use ner_protocol::snapshot::{TimeRange, Transform as SnapshotTransform};
use ner_snapshot::{Clip, ClipType, ProjectState, Track};
use serde_json::json;

fn clip_with(details: serde_json::Value) -> Clip {
    Clip {
        id: "c1".into(),
        name: "c1".into(),
        clip_type: ClipType::Text,
        track_id: "t1".into(),
        display: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        transform: SnapshotTransform::default(),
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

#[test]
fn explicit_bold_italic_is_preserved_no_inference() {
    // P0: Bold/Italic must arrive explicitly. The contract returns the exact
    // values; it must NOT collapse to Regular/400 when present.
    let clip = clip_with(json!({
        "text": "Hi",
        "color": "#ffffff",
        "fontFamily": "Bangers",
        "fontWeight": 700,
        "fontStyle": "italic"
    }));
    let ir = build_text_render_ir(&clip);
    assert_eq!(ir.font.weight, Some(700), "Bold weight must be explicit");
    assert_eq!(
        ir.font.style,
        Some(FontStyleIR::Italic),
        "Italic must be explicit"
    );
    assert!(
        validate_text_render_ir(&ir).is_empty(),
        "fully-specified clip must validate clean"
    );
}

#[test]
fn missing_font_weight_is_error_not_regular() {
    // P0: an editor that forgets fontWeight MUST surface as a validation
    // error (so the export diagnostic fails) — never as silent Regular 400.
    let clip = clip_with(json!({
        "text": "Hi",
        "color": "#ffffff",
        "fontFamily": "Bangers",
        "fontStyle": "regular"
    }));
    let ir = build_text_render_ir(&clip);
    assert_eq!(
        ir.font.weight, None,
        "absent weight must be None, never 400"
    );
    let errs = validate_text_render_ir(&ir);
    assert!(
        errs.iter().any(|e| e.property == "font.weight"),
        "missing weight must error"
    );
}

#[test]
fn missing_color_is_error_not_yellow_fallback() {
    // P0: Caption default white→yellow is a fallback bug. Absent color must
    // error, never default to #FFD700.
    let clip = clip_with(json!({
        "text": "Hi",
        "fontFamily": "Bangers",
        "fontWeight": 400,
        "fontStyle": "regular"
    }));
    let ir = build_text_render_ir(&clip);
    assert!(ir.fill.is_none(), "absent fill must be None");
    let errs = validate_text_render_ir(&ir);
    assert!(
        errs.iter().any(|e| e.property == "fill"),
        "missing fill must error"
    );
}

#[test]
fn box_without_padding_is_error() {
    let clip = clip_with(json!({
        "text": "Hi",
        "color": "#ffffff",
        "fontFamily": "Bangers",
        "fontWeight": 400,
        "fontStyle": "regular",
        "boxBackgroundEnabled": true,
        "boxColor": "#ff0000"
    }));
    let ir = build_text_render_ir(&clip);
    assert!(ir.r#box.enabled, "box must be enabled");
    assert!(
        ir.r#box.padding_x.is_none(),
        "emitted box without padding must be None"
    );
    let errs = validate_text_render_ir(&ir);
    assert!(
        errs.iter().any(|e| e.property == "box.padding"),
        "boxed clip without padding must error"
    );
}

#[test]
fn per_word_override_is_explicit_not_reconstructed() {
    let clip = clip_with(json!({
        "text": "New Text",
        "color": "#ffffff",
        "fontFamily": "Bangers",
        "fontWeight": 400,
        "fontStyle": "regular",
        "words": [
            {"word": "New", "start": 0.0, "end": 2000.0, "color": "#ff0000"},
            {"word": "Text", "start": 0.0, "end": 2000.0}
        ]
    }));
    let ir = build_text_render_ir(&clip);
    assert_eq!(ir.words.len(), 2);
    assert_eq!(
        ir.words[0].fill,
        Some(FillIR::Solid(RgbaIR(255, 0, 0, 255))),
        "word override must be explicit"
    );
    assert!(
        ir.words[1].fill.is_none(),
        "word without override must NOT carry a reconstructed fill"
    );
}

#[test]
fn parity_flags_lost_weight() {
    let clip = clip_with(json!({
        "text": "Hi",
        "color": "#ffffff",
        "fontFamily": "Bangers",
        "fontWeight": 700,
        "fontStyle": "italic"
    }));
    let ir = build_text_render_ir(&clip);
    let rows = parity_rows(&ir, None, None, false, false, false, None, None, None, None);
    let w = rows.iter().find(|r| r.property == "font.weight").unwrap();
    assert_eq!(
        w.status,
        ParityStatus::Lost,
        "IR weight 700 vs eval None must be Lost (propagation bug)"
    );
}

// ── Phase 2.5 harness: run the REAL evaluate_clip pipeline and emit the
// full property parity matrix. This classifies every failing feature as
// PROPAGATION (Lost/Drift/Inferred) vs RENDERER FIDELITY (Match). ──

fn text_clip(details: serde_json::Value) -> Clip {
    Clip {
        id: "c1".into(),
        name: "c1".into(),
        clip_type: ClipType::Text,
        track_id: "t1".into(),
        display: TimeRange {
            from: 0.0,
            to: 2000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 2000.0,
        },
        transform: SnapshotTransform {
            x: 100.0,
            y: 200.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 19.0,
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

fn test_project() -> ProjectState {
    ProjectState {
        width: 320,
        height: 180,
        fps: 30.0,
        duration_ms: 1000.0,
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
            clip_ids: vec!["c1".into()],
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

fn frame_ctx() -> FrameContext {
    FrameContext {
        frame_index: 0,
        time_ms: 1000.0,
        fps: 30.0,
        width: 1920,
        height: 1080,
        cancellation: Default::default(),
        measurer: None,
    }
}

#[test]
fn phase25_parity_matrix_full() {
    let clip = text_clip(json!({
        "text": "New Text",
        "color": "#ffffff",
        "fontFamily": "Bangers",
        "fontWeight": 700,
        "fontStyle": "italic",
        "fontSize": 64.0,
        "textAlign": "center",
        "textDecoration": "underline line-through",
        "strokeWidth": 6.0,
        "strokeColor": "#ff0000",
        "glow": {"enabled": true, "color": "#00ffff", "blur": 8.0, "opacity": 1.0},
        "textShadow": {"x": 2.0, "y": 2.0, "blur": 4.0, "color": "#000000"},
        "textGradient": {"enabled": true, "colorA": "#ff0000", "colorB": "#0000ff", "angle": 90},
        "boxBackgroundEnabled": true,
        "boxColor": "#123456",
        "boxOpacity": 0.8,
        "boxPaddingX": 16.0,
        "boxPaddingY": 8.0,
        "boxRadiusTL": 4.0,
        "boxRadiusTR": 6.0,
        "boxRadiusBL": 4.0,
        "boxRadiusBR": 6.0,
        "boxBorderWidth": 3.0,
        "boxBorderColor": "#abcdef",
        "boxShadow": {"x": 2.0, "y": 2.0, "blur": 4.0, "color": "#000000"},
        "words": [
            {"word": "New", "start": 0.0, "end": 2000.0, "color": "#ff0000", "fontWeight": 900},
            {"word": "Text", "start": 0.0, "end": 2000.0}
        ]
    }));
    let ir = build_text_render_ir(&clip);
    let evaluated = evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    let rows = parity_matrix(&ir, &typo, &ir.transform, &evaluated.transform);
    let report = format_parity_matrix(&clip.id, &rows);
    eprintln!("\n{}\n", report);

    // Informational verdict for the key "broken feature" properties. The test
    // does NOT hard-fail here on purpose: the matrix is the deliverable, and a
    // non-Match status IS the discovery (propagation bug vs renderer fidelity).
    let get = |p: &str| {
        rows.iter()
            .find(|r| r.property == p)
            .unwrap()
            .status
            .clone()
    };
    eprintln!(
        "font.weight  = {:?}  ({} -> {})",
        get("font.weight"),
        rows.iter()
            .find(|r| r.property == "font.weight")
            .unwrap()
            .ir_value,
        rows.iter()
            .find(|r| r.property == "font.weight")
            .unwrap()
            .downstream_value
    );
    eprintln!("font.style   = {:?}", get("font.style"));
    eprintln!(
        "fill.color   = {:?}  ({} -> {})",
        get("fill.color"),
        rows.iter()
            .find(|r| r.property == "fill.color")
            .unwrap()
            .ir_value,
        rows.iter()
            .find(|r| r.property == "fill.color")
            .unwrap()
            .downstream_value
    );
    eprintln!("stroke       = {:?}", get("stroke"));
    eprintln!("glow         = {:?}", get("glow"));
    eprintln!("textShadow   = {:?}", get("textShadow"));
    eprintln!("box.enabled  = {:?}", get("box.enabled"));
    eprintln!("box.paddingX = {:?}", get("box.paddingX"));
    eprintln!("box.radiusTL = {:?}", get("box.radiusTL"));
    eprintln!("box.border   = {:?}", get("box.border"));
    eprintln!("transform.rotation = {:?}", get("transform.rotation"));
    eprintln!("word[0].fill = {:?}", get("word[0].fill"));
    eprintln!("word[0].weight = {:?}", get("word[0].weight"));

    // Structural guarantee: the matrix must cover the full feature set.
    let covered = [
        "font.weight",
        "font.style",
        "fill.color",
        "stroke",
        "glow",
        "textShadow",
        "outline",
        "fill.gradient",
        "box.enabled",
        "box.paddingX",
        "box.radiusTL",
        "box.border",
        "transform.rotation",
        "word[0].fill",
        "word[0].weight",
    ];
    for p in covered {
        assert!(
            rows.iter().any(|r| r.property == p),
            "matrix must contain property {}",
            p
        );
    }
}

#[test]
fn full_box_style_resolves_opacity_border_radii_shadow() {
    // Regression for the real-export audit: a fully-specified box (opacity,
    // border, four distinct radii, drop shadow) must survive Snapshot -> Eval
    // so the box is actually visible and styled. This guards the exact
    // fields that were previously silently zeroed/null (opacity=0, border=null).
    //
    // CONTRACT (post-fix): the BOX shadow comes from `boxShadow2` (editor's
    // Background > Shadow control). `effects.shadow` is the editor's TEXT
    // Shadow control — Preview renders it as a glyph text-shadow, never as
    // a box shadow. Both are asserted here.
    let clip = text_clip(json!({
        "text": "New Text",
        "color": "#ffffff",
        "boxBackgroundEnabled": true,
        "boxColor": "#ff0000",
        "boxOpacity": 1.0,
        "boxPaddingX": 16.0,
        "boxPaddingY": 8.0,
        "boxRadiusTL": 12.0,
        "boxRadiusTR": 24.0,
        "boxRadiusBL": 36.0,
        "boxRadiusBR": 48.0,
        "boxBorderWidth": 3.0,
        "boxBorderColor": "#00ff00",
        "boxShadow2": {"enabled": true, "x": 18.0, "y": 18.0, "blur": 29.0, "color": "#000000"},
        "effects": {
            "shadow": {"enabled": true, "layers": [
                {"x": 5.0, "y": 6.0, "blur": 7.0, "color": "#333333"}
            ]}
        }
    }));
    let evaluated = evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    let gb = typo
        .caption_group_box
        .as_ref()
        .expect("caption_group_box must be present for a boxed clip");

    assert!(
        (gb.opacity - 1.0).abs() < 1e-6,
        "box opacity must equal editor boxOpacity (got {})",
        gb.opacity
    );
    let border = gb
        .border
        .as_ref()
        .expect("border must be present when boxBorderWidth > 0");
    assert!(
        (border.width - 3.0).abs() < 1e-6,
        "border width must equal boxBorderWidth (got {})",
        border.width
    );
    assert_eq!(gb.radius_tl, 12.0, "radiusTL");
    assert_eq!(gb.radius_tr, 24.0, "radiusTR");
    assert_eq!(gb.radius_bl, 36.0, "radiusBL");
    assert_eq!(gb.radius_br, 48.0, "radiusBR");
    let shadow = gb
        .shadow
        .as_ref()
        .expect("box shadow must resolve from boxShadow2");
    assert!(
        (shadow.blur - 29.0).abs() < 1e-6,
        "shadow blur (got {})",
        shadow.blur
    );
    assert!(
        (shadow.x - 18.0).abs() < 1e-6,
        "shadow x (got {})",
        shadow.x
    );

    // effects.shadow is the TEXT Shadow control: it must land on the
    // per-word glyph shadow (word_shadow), NOT on the box.
    let ws = typo
        .words
        .first()
        .expect("words")
        .word_shadow
        .as_ref()
        .expect("effects.shadow must produce a glyph word_shadow");
    assert!((ws.x - 5.0).abs() < 1e-6, "glyph shadow x (got {})", ws.x);
    assert!((ws.y - 6.0).abs() < 1e-6, "glyph shadow y (got {})", ws.y);
    assert!(
        (ws.blur - 7.0).abs() < 1e-6,
        "glyph shadow blur (got {})",
        ws.blur
    );

    // The parity matrix must cover every material box field so this can never
    // regress silently (the original blind spot).
    let ir = build_text_render_ir(&clip);
    let rows = parity_matrix(
        &ir,
        &typo,
        &ir.transform,
        &eval_transform_from_ir(&ir.transform),
    );
    for p in [
        "box.opacity",
        "box.border",
        "box.shadow",
        "box.radiusTL",
        "box.radiusTR",
        "box.radiusBL",
        "box.radiusBR",
    ] {
        assert!(
            rows.iter().any(|r| r.property == p),
            "matrix must cover {}",
            p
        );
    }
}

#[test]
fn consumption_matrix_classifies_dead_and_consumed() {
    // A clip that exercises every feature so the matrix is fully populated.
    // (Field parsing is not under test here — the verdict column is a static
    // map cross-checked against the `consumption_probe` raster-diff tests.)
    let clip = text_clip(json!({
        "text": "New Text",
        "color": "#ffffff",
        "boxBackgroundEnabled": true,
        "boxColor": "#ff0000",
        "boxOpacity": 0.9,
        "boxPaddingX": 16.0,
        "boxPaddingY": 8.0,
        "boxRadiusTL": 12.0,
        "boxRadiusTR": 0.0,
        "boxRadiusBL": 0.0,
        "boxRadiusBR": 48.0,
        "boxBorderWidth": 5.0,
        "boxBorderColor": "#ffffff",
        "letterSpacing": 10.0,
        "wordSpacing": 10.0,
        "strokeWidth": 6.0,
        "strokeColor": "#0000ff",
        "glow": {"enabled": true, "color": "#ffff00", "blur": 20.0, "opacity": 1.0},
        "stroke": {"enabled": true, "color": "#0000ff", "width": 6.0},
        "textShadow": {"enabled": true, "color": "#000000", "x": 10.0, "y": 10.0, "blur": 5.0},
        "boxShadow2": {"enabled": true, "x": 20.0, "y": 20.0, "blur": 12.0, "color": "#000000"},
        "effects": {"shadow": {"enabled": true, "layers": [{"x": 20.0, "y": 20.0, "blur": 12.0, "color": "#000000"}]}},
        "textGradient": {"kind": "linear", "angle": 0.0, "stops": [{"pos": 0.0, "color": "#ff0000"}, {"pos": 1.0, "color": "#0000ff"}]}
    }));
    let evaluated = evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    let ir = build_text_render_ir(&clip);
    let rows = consumption_matrix(
        &ir,
        &typo,
        &ir.transform,
        &eval_transform_from_ir(&ir.transform),
    );
    let verdict = |p: &str| rows.iter().find(|r| r.property == p).expect("row").verdict;

    // P1 (done): formerly-dead paths are now read by render_text, so they
    // are Consumed. Proven by the consumption_probe raster-diff tests
    // (OFF/ON now render to DIFFERENT rasters).
    assert_eq!(
        verdict("letter_spacing"),
        ConsumptionVerdict::Consumed,
        "letter_spacing"
    );
    assert_eq!(
        verdict("word_spacing"),
        ConsumptionVerdict::Consumed,
        "word_spacing"
    );
    assert_eq!(verdict("skew_x"), ConsumptionVerdict::Consumed, "skew_x");
    assert_eq!(verdict("skew_y"), ConsumptionVerdict::Consumed, "skew_y");
    assert_eq!(
        verdict("color_override"),
        ConsumptionVerdict::Consumed,
        "color_override"
    );
    assert_eq!(
        verdict("font_weight_override"),
        ConsumptionVerdict::Consumed,
        "font_weight_override"
    );
    assert_eq!(
        verdict("font_size_override"),
        ConsumptionVerdict::Consumed,
        "font_size_override"
    );
    assert_eq!(
        verdict("font_family_override"),
        ConsumptionVerdict::Consumed,
        "font_family_override"
    );
    assert_eq!(
        verdict("background_color_override"),
        ConsumptionVerdict::Consumed,
        "background_color_override"
    );

    // Degraded algorithms — consumed but with a documented non-Preview
    // approximation (Phase H evidence: ring-stamp halo / centered
    // dilation / per-glyph gradient sampling).
    assert_eq!(verdict("stroke"), ConsumptionVerdict::Degraded, "stroke");
    assert_eq!(verdict("glow"), ConsumptionVerdict::Degraded, "glow");
    assert_eq!(
        verdict("textShadow"),
        ConsumptionVerdict::Degraded,
        "textShadow"
    );
    assert_eq!(
        verdict("fill.gradient"),
        ConsumptionVerdict::Degraded,
        "gradient"
    );

    // Phase H-verified geometry — proven correct (SDF per-corner radius,
    // sigma = blur/2, TRANSFORM_CONTRACT pivot), so these are Consumed,
    // no longer GeometryMismatch.
    assert_eq!(
        verdict("box.shadow"),
        ConsumptionVerdict::Consumed,
        "box.shadow"
    );
    assert_eq!(
        verdict("transform.rotation"),
        ConsumptionVerdict::Consumed,
        "rotation"
    );

    // Plain consumed.
    assert_eq!(
        verdict("box.opacity"),
        ConsumptionVerdict::Consumed,
        "box.opacity"
    );
    assert_eq!(
        verdict("box.border"),
        ConsumptionVerdict::Consumed,
        "box.border"
    );

    // Phase G closure columns: the combined verdict must agree with the
    // propagation + consumption + fidelity probes per row.
    let closure = |p: &str| rows.iter().find(|r| r.property == p).expect("row").closure;
    assert_eq!(
        closure("letter_spacing"),
        ClosureStatus::Pass,
        "letter_spacing closure"
    );
    assert_eq!(
        closure("stroke"),
        ClosureStatus::Algorithm,
        "stroke closure (degraded algorithm)"
    );
    assert_eq!(
        closure("box.shadow"),
        ClosureStatus::Pass,
        "box.shadow closure"
    );
    let box_shadow = rows
        .iter()
        .find(|r| r.property == "box.shadow")
        .expect("box.shadow row");
    assert!(box_shadow.renders, "box.shadow Renders?");
    assert!(box_shadow.matches_preview, "box.shadow Matches Preview?");

    // Formerly-dead features must still appear in the matrix (observability
    // — they cannot silently regress out of view).
    for p in [
        "letter_spacing",
        "word_spacing",
        "skew_x",
        "skew_y",
        "color_override",
        "font_weight_override",
        "font_size_override",
        "font_family_override",
        "background_color_override",
    ] {
        assert!(
            rows.iter().any(|r| r.property == p),
            "matrix must cover path {}",
            p
        );
    }

    // Sanity: the rendered table is non-empty and still summarizes verdicts.
    let report = format_consumption_matrix("test", &rows);
    assert!(
        report.contains("CLOSURE SUMMARY"),
        "report must summarize closure verdicts:\n{}",
        report
    );
}

#[test]
fn box_opacity_default_is_identical_across_ir_and_eval_no_silent_conversion() {
    // Regression for the box-opacity divergence: a clip-level box with NO
    // explicit `boxOpacity` was resolved to 1.0 by the IR (`resolve_box`)
    // but to 0.8 by the evaluator's `caption_group_box` (which mirrors the
    // editor UI default). That 1.0 -> 0.8 silent conversion broke the
    // "Snapshot = IR = Eval = RendererInput" contract and is exactly the
    // kind of multi-truth state that makes the export disagree with Preview.
    //
    // Acceptance: the SAME field, read by the IR and by the evaluator, MUST
    // resolve to the same opacity with no normalization/fallback.
    let clip = text_clip(json!({
        "text": "New Text",
        "color": "#ffffff",
        "boxBackgroundEnabled": true,
        "boxColor": "#ff0000"
        // NOTE: deliberately no boxOpacity / backgroundOpacity.
    }));

    let ir = build_text_render_ir(&clip);
    assert!(
        ir.r#box.enabled,
        "box must be enabled when boxColor present"
    );
    assert_eq!(
        ir.r#box.opacity, 0.8,
        "IR box opacity default must be 0.8 (editor default), not 1.0"
    );

    let evaluated = evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    let gb = typo
        .caption_group_box
        .as_ref()
        .expect("caption_group_box must be present for a boxed clip");
    assert_eq!(
        gb.opacity, 0.8,
        "evaluator caption_group_box opacity default must be 0.8 (editor default)"
    );

    // The two resolvers of the SAME field MUST agree — no silent 1.0 -> 0.8.
    assert_eq!(
        ir.r#box.opacity, gb.opacity,
        "IR box.opacity and Eval caption_group_box.opacity MUST be identical"
    );

    // And the parity matrix must report the two as matching (Consumed), so a
    // future divergence is caught by the existing parity check.
    let rows = parity_matrix(
        &ir,
        &typo,
        &ir.transform,
        &eval_transform_from_ir(&ir.transform),
    );
    let row = rows
        .iter()
        .find(|r| r.property == "box.opacity")
        .expect("matrix must cover box.opacity");
    assert_eq!(
        row.status,
        crate::text_render_ir::ParityStatus::Match,
        "box.opacity parity must be a Match, got {:?}",
        row.status
    );
}

#[test]
fn probe_padding_and_effects_diagnostics() {
    use crate::text_renderer::{render_text, FontStore};

    // ── Box padding X end-to-end (resolve → render → pixels): increasing
    // boxPaddingX by 40 must widen the painted box by exactly 80 (both
    // sides) while height stays put. Guards the whole chain against
    // silent drops (panel key → snapshot → WordBox → render_box_at).
    let painted_bbox = |px: f64| {
        let clip = text_clip(json!({
            "text": "Hi", "color": "#ffffff", "fontSize": 40.0,
            "boxBackgroundEnabled": true, "boxColor": "#ff0000",
            "boxOpacity": 1.0, "boxPaddingX": px, "boxPaddingY": 6.0,
            "boxRadius": 0.0
        }));
        let evaluated =
            evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
        let typo = evaluated.typography.expect("typo");
        let gb = typo.caption_group_box.as_ref().expect("group box");
        assert_eq!(
            gb.padding_x, px,
            "resolved group-box padding_x must equal the editor value"
        );
        let font_store = FontStore::new();
        let mut canvas = vec![0u8; 640 * 320 * 4];
        let mut typo_r = typo.clone();
        for w in &mut typo_r.words {
            w.x = 320.0;
            w.y = 160.0;
        }
        render_text(
            &mut canvas,
            640,
            320,
            &typo_r,
            1.0,
            &font_store,
            0,
            true,
            "probe",
        );
        let mut minx = i64::MAX;
        let mut maxx = i64::MIN;
        let mut miny = i64::MAX;
        let mut maxy = i64::MIN;
        for yy in 0..320i64 {
            for xx in 0..640i64 {
                if canvas[((yy * 640 + xx) * 4) as usize + 3] > 0 {
                    minx = minx.min(xx);
                    maxx = maxx.max(xx);
                    miny = miny.min(yy);
                    maxy = maxy.max(yy);
                }
            }
        }
        (maxx - minx + 1, maxy - miny + 1)
    };
    let (w10, h10) = painted_bbox(10.0);
    let (w50, h50) = painted_bbox(50.0);
    assert_eq!(w50 - w10, 80, "paddingX +40 must widen the box by 2x40");
    assert_eq!(h10, h50, "paddingX must not change the box height");

    // ── Glyph shadow offset direction: +x must paint shadow pixels RIGHT
    // of the fill silhouette (CSS text-shadow convention).
    {
        let clip = text_clip(json!({
            "text": "Hi", "color": "#ffffff", "fontSize": 40.0,
            "effects": { "shadow": { "enabled": true, "layers": [
                {"x": 30.0, "y": 0.0, "blur": 0.0, "color": "#00ff00", "opacity": 1.0}
            ]}}
        }));
        let evaluated =
            evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
        let typo = evaluated.typography.expect("typo");
        let font_store = FontStore::new();
        let mut canvas = vec![0u8; 640 * 320 * 4];
        let mut typo_r = typo.clone();
        for w in &mut typo_r.words {
            w.x = 260.0;
            w.y = 160.0;
        }
        render_text(
            &mut canvas,
            640,
            320,
            &typo_r,
            1.0,
            &font_store,
            0,
            true,
            "probe",
        );
        let mut g_minx = i64::MAX;
        let mut w_maxx = i64::MIN;
        for yy in 0..320i64 {
            for xx in 0..640i64 {
                let i = ((yy * 640 + xx) * 4) as usize;
                if canvas[i + 3] > 100 {
                    if canvas[i + 1] > 200 && canvas[i] < 60 && canvas[i + 2] < 60 {
                        g_minx = g_minx.min(xx);
                    } else if canvas[i] > 200 && canvas[i + 1] > 200 {
                        w_maxx = w_maxx.max(xx);
                    }
                }
            }
        }
        assert!(g_minx < i64::MAX, "shadow must paint green pixels");
        assert!(
                g_minx >= w_maxx - 2,
                "a +30px shadow on a ~14px word must lie right of the fill (green starts at {}, fill ends at {})",
                g_minx,
                w_maxx
            );
    }

    // ── Modern glow emits Preview's dual-shadow stack per layer.
    {
        let clip = text_clip(json!({
            "text": "Hi", "color": "#ffffff", "fontSize": 40.0,
            "effects": { "glow": { "enabled": true, "layers": [
                {"blur": 20.0, "intensity": 1.0, "color": "#ff0000", "opacity": 1.0},
                {"blur": 4.0, "intensity": 1.0, "color": "#0000ff", "opacity": 1.0}
            ]}}
        }));
        let ir = build_text_render_ir(&clip);
        // Text clip: no clamp, second pass x0.5 → 4 entries from 2 layers.
        assert_eq!(ir.glow_layers.len(), 4);
        assert_eq!(
            (ir.glow_layers[0].radius, ir.glow_layers[1].radius),
            (20.0, 10.0)
        );
    }
}

#[test]
fn probe_preset_export_color() {
    use crate::text_renderer::{render_text, FontStore};

    // Every TEXT_PRESETS entry (video-editor text-preset-picker.tsx),
    // shaped EXACTLY as applyPreset writes it. Each must resolve its text
    // color through evaluation AND paint glyphs in that hue.
    let presets: Vec<(&str, serde_json::Value)> = vec![
        (
            "clean",
            json!({"backgroundColor":"#000","color":"#fff","borderRadius":20,"borderWidth":0,"borderColor":"transparent"}),
        ),
        (
            "inverse",
            json!({"backgroundColor":"#fff","color":"#000","borderRadius":20,"borderWidth":0,"borderColor":"transparent"}),
        ),
        (
            "black-stroke",
            json!({"borderWidth":12,"borderColor":"#000","borderRadius":0,"backgroundColor":"transparent","color":"#fff"}),
        ),
        (
            "mint-block",
            json!({"backgroundColor":"#000","color":"#6af1af","borderRadius":20,"borderWidth":0,"borderColor":"transparent"}),
        ),
        (
            "blue-pop",
            json!({"backgroundColor":"transparent","color":"#5ba2eb","borderRadius":10,"borderWidth":12,"borderColor":"#ffffff"}),
        ),
    ];
    for (name, preset) in presets {
        let mut details = preset.as_object().unwrap().clone();
        details.insert("text".into(), json!("Hello"));
        details.insert("fontSize".into(), json!(40.0));
        // Keys applyPreset always writes:
        details.insert("boxOpacity".into(), json!(1.0));
        details.insert("boxStyle".into(), json!("solid"));
        let r = details.get("borderRadius").cloned().unwrap_or(json!(0));
        details.insert("boxRadiusLinked".into(), json!(true));
        details.insert("boxRadiusTL".into(), r.clone());
        details.insert("boxRadiusTR".into(), r.clone());
        details.insert("boxRadiusBL".into(), r.clone());
        details.insert("boxRadiusBR".into(), r);
        let bw = details
            .get("borderWidth")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let bc = details
            .get("borderColor")
            .and_then(|v| v.as_str())
            .unwrap_or("#000000")
            .to_string();
        let stroke_json = if bw > 0.0 {
            json!({ "enabled": true, "layers": [{ "color": bc, "width": bw, "opacity": 1 }] })
        } else {
            json!({ "enabled": false, "layers": [] })
        };
        details.insert(
            "effects".into(),
            json!({
                "stroke": stroke_json,
                "shadow": { "enabled": false, "layers": [] },
                "glow": { "enabled": false, "layers": [] }
            }),
        );
        details.insert("backgroundColor".into(), json!("transparent"));
        details.insert("borderWidth".into(), json!(0));
        details.insert("borderColor".into(), json!("transparent"));

        let clip = text_clip(serde_json::Value::Object(details));
        let want = crate::typography_eval::parse_css_color(
            clip.details
                .get("color")
                .and_then(|v| v.as_str())
                .unwrap_or("#ffffff"),
        );
        let evaluated =
            evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
        let typo = evaluated.typography.expect("typo");
        for w in &typo.words {
            // Compare PARSED channels: the editor stores preset colors
            // verbatim ("#fff" stays 3-digit), and that exact string must
            // survive evaluation AND the renderer's own parser (the
            // renderer's parse_color historically rejected shorthand
            // hex, falling back to white — preset text colors then
            // diverged from Preview only in exports).
            assert_eq!(
                crate::text_renderer::parse_color(&w.color).map(|c| [c[0], c[1], c[2]]),
                Some([want[0], want[1], want[2]]),
                "[{}] word fill must equal the preset color",
                name
            );
        }
        let font_store = FontStore::new();
        let mut canvas = vec![0u8; 640 * 320 * 4];
        let mut typo_r = typo.clone();
        for w in &mut typo_r.words {
            w.x = 320.0;
            w.y = 160.0;
        }
        render_text(
            &mut canvas,
            640,
            320,
            &typo_r,
            1.0,
            &font_store,
            0,
            true,
            "preset",
        );
        // Count pixels within a small distance of the wanted fill hue.
        let mut near = 0usize;
        for i in (0..canvas.len()).step_by(4) {
            let (dr, dg, db) = (
                canvas[i].abs_diff(want[0]) as i32,
                canvas[i + 1].abs_diff(want[1]) as i32,
                canvas[i + 2].abs_diff(want[2]) as i32,
            );
            if canvas[i + 3] > 200 && dr < 48 && dg < 48 && db < 48 {
                near += 1;
            }
        }
        assert!(
            near > 50,
            "[{}] preset text color must actually paint ({} near px)",
            name,
            near
        );
    }
}

#[test]
fn caption_panel_full_stack_exports_like_preview() {
    use crate::text_renderer::{render_text, FontStore};

    // The subtitle panel's full control surface, exercised through the
    // CAPTION path: clip-level box model (Path A group box), glyph
    // effects, per-word overrides (wordColors / wordBackgrounds /
    // wordGlows), and shorthand hex colors. Everything must resolve and
    // paint identically to Preview because captions share the text
    // renderer — this test pins that contract.
    let clip = {
        let mut c = text_clip(json!({
            "text": "alpha beta",
            "fontSize": 36.0,
            "color": "#fff",
            "wordBehavior": { "mode": "plain" },
            "boxBackgroundEnabled": true,
            "boxColor": "#000000",
            "boxOpacity": 1.0,
            "boxStyle": "solid",
            "boxRadius": 12.0,
            "boxPaddingX": 24.0,
            "boxPaddingY": 10.0,
            "effects": {
                "shadow": { "enabled": true, "layers": [
                    { "x": 3.0, "y": 4.0, "blur": 6.0, "color": "#ff00ff", "opacity": 1 }
                ] },
                "glow": { "enabled": true, "layers": [
                    { "blur": 20.0, "intensity": 1.0, "color": "#ffd700", "opacity": 1 }
                ] },
                "stroke": { "enabled": false, "layers": [] },
                "outline": { "enabled": false, "layers": [] }
            },
            "wordColors": { "0": "#f00" },
            "wordBackgrounds": { "1": { "boxBackgroundEnabled": true, "boxColor": "#0f0", "boxOpacity": 1.0 } },
            "wordGlows": { "1": [{ "blur": 8.0, "intensity": 1.0, "color": "#00ffff", "opacity": 1 }] }
        }));
        c.clip_type = ClipType::Caption;
        c
    };

    let evaluated = evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typo");

    // 1. Per-word background override SUPPRESSES the unified group box
    //    (documented contract; Preview keeps the word-highlight instead).
    assert!(
        typo.caption_group_box.is_none(),
        "per-word bg must suppress the group box"
    );

    // 2. Word colors: word 0 = per-word "#f00" (shorthand!), word 1 =
    //    clip-level "#fff" (shorthand) unless the per-word glow override
    //    changed only glow, not fill.
    assert_eq!(
        crate::text_renderer::parse_color(&typo.words[0].color),
        Some([255, 0, 0, 255]),
        "per-word shorthand hex must parse"
    );
    // 2b. Clip-level shorthand fill must survive on non-overridden words.
    //     The active word may legitimately resolve through the karaoke
    //     ladder to the default activeColor (#FFD700) — same as Preview's
    //     getWordColor plain-mode ladder — so accept both states.
    let c1 = crate::text_renderer::parse_color(&typo.words[1].color);
    assert!(
        c1 == Some([255, 255, 255, 255]) || c1 == Some([255, 215, 0, 255]),
        "word 1 fill must be the preset color or the karaoke active color, got {:?}",
        typo.words[1].color
    );
    // 3. Per-word box override on word 1.
    assert!(
        typo.words[1].word_box.is_some(),
        "wordBackgrounds entry must resolve a per-word box"
    );
    // 3. Per-word box override on word 1 (green); word 0 falls back to
    //    the clip-level box values (black).
    assert!(
        typo.words[1].word_box.is_some(),
        "wordBackgrounds entry must resolve a per-word box"
    );
    let wb1 = typo.words[1].word_box.as_ref().unwrap();
    assert_eq!(wb1.color, [0, 255, 0, 255], "override box must be green");
    assert!(
        typo.words[0].word_box.as_ref().map(|b| b.color) == Some([0, 0, 0, 255]),
        "non-overridden words fall back to the clip-level box"
    );
    // 4. Per-word glow lands.
    assert!(
        typo.words[1].word_glow.is_some(),
        "wordGlows entry must land"
    );

    // 4b. WITHOUT per-word overrides the same clip resolves a group box
    //     carrying the BackgroundSection values.
    let mut base = clip.clone();
    let d = base
        .details
        .iter()
        .map(|(k, v)| {
            if k == "wordColors" || k == "wordBackgrounds" || k == "wordGlows" {
                (k.clone(), serde_json::json!({}))
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect();
    base.details = d;
    let typo_base = evaluate_clip(&test_project(), &base, &frame_ctx(), 0, true)
        .expect("evaluate")
        .typography
        .expect("typo");
    let gb = typo_base
        .caption_group_box
        .as_ref()
        .expect("caption group box");
    assert_eq!(gb.padding_x, 24.0);
    assert_eq!(gb.radius_tl, 12.0);
    assert!(
        typo_base.words.iter().all(|w| w.word_box.is_none()),
        "unified path suppresses per-word boxes"
    );

    // 5. Pixels: render and verify all hues appear.
    let font_store = FontStore::new();
    let mut canvas = vec![0u8; 800 * 400 * 4];
    let mut typo_r = typo.clone();
    for w in &mut typo_r.words {
        w.x = if w.index == 0 { 220.0 } else { 520.0 };
        w.y = 200.0;
    }
    render_text(
        &mut canvas,
        800,
        400,
        &typo_r,
        1.0,
        &font_store,
        0,
        true,
        "capfx",
    );

    let near = |r: u8, g: u8, b: u8, tol: i32| -> usize {
        let mut n = 0usize;
        for i in (0..canvas.len()).step_by(4) {
            if canvas[i + 3] > 200
                && (canvas[i] as i32 - r as i32).abs() < tol
                && (canvas[i + 1] as i32 - g as i32).abs() < tol
                && (canvas[i + 2] as i32 - b as i32).abs() < tol
            {
                n += 1;
            }
        }
        n
    };
    assert!(near(255, 0, 0, 40) > 30, "word 0 red fill must paint");
    // Word 1 paints either its clip fill (white) or the karaoke active
    // color (gold) — whichever state the ladder resolved.
    assert!(
        near(255, 255, 255, 40) > 30 || near(255, 215, 0, 40) > 30,
        "word 1 fill must paint (white or active gold)"
    );

    // 6. Glyph shadow layer reached the renderer (magenta shadow hue).
    assert!(
        typo.glyph_shadow_layers
            .iter()
            .any(|s| s.color[0] == 255 && s.color[2] == 255),
        "effects.shadow magenta layer must be materialized"
    );
}

#[test]
fn removing_background_disables_box_even_with_leftover_color_keys() {
    // Bucket 2 stale-state regression: BackgroundSection removal writes
    // `boxBackgroundEnabled:false` and LEAVES `boxColor`/`boxOpacity` in
    // details (settings must survive re-enable). Preview hides the box;
    // the export evaluator used to resurrect it from the leftover color
    // (`resolve_box` presence-OR + `resolve_word_box`'s
    // `|| bg_fallback.0.is_some()`), so removed backgrounds persisted in
    // exports and new effects stacked on top of them.
    let clip = text_clip(json!({
        "text": "Hello World",
        "color": "#ffffff",
        "boxBackgroundEnabled": false,
        "boxColor": "#ff0000",
        "boxOpacity": 0.8,
        "boxPaddingX": 16.0,
        "boxPaddingY": 8.0,
        "boxRadius": 8.0
    }));

    let ir = build_text_render_ir(&clip);
    assert!(
        !ir.r#box.enabled,
        "leftover boxColor must not re-enable a removed box"
    );
    assert!(
        ir.background_color.is_none(),
        "leftover boxColor must not leak into the inherited word background_color"
    );

    let evaluated = evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    assert!(
        typo.caption_group_box.is_none(),
        "removed background must not produce a caption group box"
    );
    for w in &typo.words {
        assert!(
            w.background_color.is_none() && w.word_box.is_none(),
            "word '{}' must not carry a stale background after removal",
            w.text
        );
    }
}

#[test]
fn appearance_bg_toggle_roundtrip_uses_background_color_value_as_state() {
    // The Text panel AppearanceSection BG toggle stores its state directly
    // in `backgroundColor` (apply → "#000000", remove → "transparent").
    // Apply must render; remove must not — even though both states have a
    // present string value.
    let applied = text_clip(json!({
        "text": "Hello",
        "color": "#ffffff",
        "backgroundColor": "#000000"
    }));
    let ir_on = build_text_render_ir(&applied);
    assert!(
        ir_on.r#box.enabled,
        "non-transparent legacy backgroundColor enables the box"
    );
    assert_eq!(ir_on.background_color.as_deref(), Some("#000000"));

    let removed = text_clip(json!({
        "text": "Hello",
        "color": "#ffffff",
        "backgroundColor": "transparent"
    }));
    let ir_off = build_text_render_ir(&removed);
    assert!(
        !ir_off.r#box.enabled,
        "'transparent' legacy backgroundColor is removal"
    );
    assert!(ir_off.background_color.is_none());
}

#[test]
fn per_word_background_survives_clip_level_removal() {
    // Removing the clip-level background must not erase explicit per-word
    // overrides (wordBackgrounds entries carry their own enable state).
    let clip = text_clip(json!({
        "text": "Hello World",
        "color": "#ffffff",
        "boxBackgroundEnabled": false,
        "boxColor": "#ff0000",
        "wordBackgrounds": { "0": { "boxBackgroundEnabled": true, "boxColor": "#00ff00" } }
    }));

    let evaluated = evaluate_clip(&test_project(), &clip, &frame_ctx(), 0, true).expect("evaluate");
    let typo = evaluated.typography.expect("typography present");
    assert!(
        typo.words[0].word_box.is_some(),
        "explicit per-word override stays on"
    );
    assert!(typo.words[1].word_box.is_none(), "other words stay off");
}

#[test]
fn face_identity_family_italic_with_normal_style_resolves_italic() {
    // face-identity inference: family encodes italic, style is normal/explicit
    let clip = text_clip(serde_json::json!({
        "text": "Hi",
        "fontFamily": "AnonymousPro-Italic",
        "fontStyle": "normal",
        "color": "#ffffff"
    }));
    let ir = build_text_render_ir(&clip);
    assert_eq!(
        ir.font.style,
        Some(FontStyleIR::Italic),
        "family X-Italic with style normal must resolve italic via face-identity"
    );
}

#[test]
fn face_identity_regular_family_with_italic_style_resolves_italic() {
    let clip = text_clip(serde_json::json!({
        "text": "Hi",
        "fontFamily": "AnonymousPro-Regular",
        "fontStyle": "italic",
        "color": "#ffffff"
    }));
    let ir = build_text_render_ir(&clip);
    assert_eq!(
        ir.font.style,
        Some(FontStyleIR::Italic),
        "explicit italic must win even when family says Regular"
    );
}

#[test]
fn caption_and_text_same_details_resolve_same_font_identity() {
    // Text and Caption must share the same canonical contract
    let details = serde_json::json!({
        "text": "Hello",
        "fontFamily": "InstrumentSerifItalic",
        "fontStyle": "normal",
        "color": "#ffffff"
    });
    let tclip = text_clip(details.clone());
    let mut cclip = {
        let mut c = text_clip(details.clone());
        c.clip_type = ClipType::Caption;
        c
    };
    cclip.details.insert(
        "words".into(),
        serde_json::json!([{"word":"Hello","start":0,"end":1000}]),
    );
    let tir = build_text_render_ir(&tclip);
    let cir = build_text_render_ir(&cclip);
    assert_eq!(
        tir.font.style, cir.font.style,
        "Text and Caption must resolve identical face identity"
    );
    assert_eq!(tir.font.family, cir.font.family);
}
