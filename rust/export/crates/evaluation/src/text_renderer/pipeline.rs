use super::*;
use crate::types::*;

pub(crate) struct CachedDirect {
    pub(crate) word: WordLayout,
    pub(crate) opacity: f64,
    pub(crate) off_x: f64,
    pub(crate) off_y: f64,
    pub(crate) scale: f64,
    pub(crate) bbox: (f64, f64, f64, f64),
    pub(crate) reveal: Option<f64>,
    pub(crate) skip_deco: bool,
    pub(crate) strokes: Vec<Stroke>,
    pub(crate) outlines: Vec<Stroke>,
    pub(crate) _glows: Vec<Glow>,
    pub(crate) _shadows: Vec<BoxShadow>,
    pub(crate) gradient: Option<TextGradient>,
    pub(crate) synthetic_bold: bool,
    pub(crate) _synthetic_italic: bool,
    pub(crate) run: WordRun,
}

/// Render a text/caption layer onto the canvas using actual font glyphs.
#[allow(clippy::too_many_arguments)]
pub fn render_text(
    canvas: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    typography: &EvaluatedTypography,
    clip_opacity: f64,
    font_store: &FontStore,
    frame_idx: u64,
    is_representative: bool,
    clip_id: &str,
) {
    ner_forensic::begin_glyph_frame();

    ROUTE_GROUP_CALLS.with(|c| c.set(0));
    ROUTE_WORD_CALLS.with(|c| c.set(0));
    if route_diagnostics_enabled() {
        let gb = typography.caption_group_box.as_ref();
        let gb_str = match gb {
            Some(b) => format!(
                "Some opacity={:.2} color=[{},{},{},{}] border_w={:.1} radius=({:.1},{:.1},{:.1},{:.1})",
                b.opacity,
                b.color[0], b.color[1], b.color[2], b.color[3],
                b.border.map_or(-1.0, |x| x.width),
                b.radius_tl, b.radius_tr, b.radius_bl, b.radius_br,
            ),
            None => "None".to_string(),
        };
        let words_str: Vec<String> = typography
            .words
            .iter()
            .enumerate()
            .map(|(i, w)| {
                format!(
                    "  word[{}]: background_color={:?} background_opacity={:.2}",
                    i, w.background_color, w.background_opacity
                )
            })
            .collect();
        emit_route(format!(
            "[TEXT_RENDER_ROUTE] clip_id={}\n  caption_group_box={}\n{}",
            clip_id,
            gb_str,
            words_str.join("\n")
        ));
    }

    if typography.words.is_empty() {
        return;
    }

    // Text block bounding box (used for textGradient axis projection).
    let (bx0, by0, bx1, by1) = typography.words.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(x0, y0, x1, y1), w| {
            (
                x0.min(w.x - w.width * 0.5),
                y0.min(w.y - w.height * 0.5),
                x1.max(w.x + w.width * 0.5),
                y1.max(w.y + w.height * 0.5),
            )
        },
    );

    // Caption group background (splitBlocks / stackedLines / doubleLine): one
    // container/line box behind the words, drawn before the per-word pass
    // (per-word backgrounds are suppressed for these modes).
    if let Some(group_box) = &typography.caption_group_box {
        draw_caption_group_background(
            canvas,
            canvas_w,
            canvas_h,
            typography,
            group_box,
            clip_opacity,
        );
    }

    // Skia typography backend (production default since adoption decision).
    // Set NER_TEXT_BACKEND=legacy to fall back to the legacy painter below.
    // Test builds keep the legacy default so legacy-path unit tests pin
    // legacy behavior; explicit env values override in both modes.
    #[cfg(feature = "skia-paint")]
    {
        static SKIA_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let on = *SKIA_ON.get_or_init(|| {
            match std::env::var("NER_TEXT_BACKEND").as_deref() {
                Ok("legacy") | Ok("off") | Ok("0") => false,
                Ok("skia") => true,
                _ => !cfg!(test),
            }
        });
        if on
            && !crate::text_renderer::skia_paint::requires_legacy_painter(typography)
        {
            crate::text_renderer::skia_paint::render_words_skia(
                canvas,
                canvas_w,
                canvas_h,
                typography,
                clip_opacity,
                font_store,
            );
            return;
        }
    }

    // Line-continuous style-level decoration (DOM parity): group consecutive
    // visible words of the same line into runs and draw ONE line across each
    // run after the word pass. Only the STYLE-level decoration is consolidated
    // — explicit per-word decoration (caption `wordDecorations`, carried in
    // `decoration_override`) stays per-word (render_word_block), matching
    // Preview where per-word decoration lives on the word span itself.
    //
    // The evaluator propagates style-level textDecoration into every word's
    // diagnostic `underline`/`strikethrough` flags, so those flags must NOT
    // gate consolidation — only an explicit per-word override may.
    let style_deco = typography.text_decoration.to_ascii_lowercase();
    let consolidate_style_deco = style_deco != "none"
        && typography
            .words
            .iter()
            .all(|w| w.decoration_override.is_none());
    // Per word slot: Some((word, off_x, off_y)) when the word took the direct
    // write path, None when skipped (hidden/reveal) or composited.
    let mut deco_words: Vec<Option<(WordLayout, f64, f64)>> = vec![None; typography.words.len()];
    let skip_style_decoration = consolidate_style_deco;

    // two-pass clip-wide shadow underlay (R2 fix) - collect prepared words so PASS 1 and PASS 2 share geometry
    struct Prepared {
        word: WordLayout,
        opacity: f64,
        off_x: f64,
        off_y: f64,
        scale: f64,
        rotation: f64,
        blur: f64,
        reveal: Option<f64>,
        is_direct: bool,
        _visible: bool,
    }
    let mut prepared: Vec<Option<Prepared>> = (0..typography.words.len()).map(|_| None).collect();
    for (word_pos, word) in typography.words.iter().enumerate() {
        let mut eff = word.clone();
        if let Some(c) = word.color_override {
            eff.color = format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3]);
        }
        if let Some(w) = word.font_weight_override {
            eff.font_weight = w;
        }
        if let Some(s) = word.font_size_override {
            eff.font_size = s;
        }
        if let Some(f) = &word.font_family_override {
            eff.font_family = f.clone();
        }
        if let Some(b) = &word.background_color_override {
            eff.background_color = Some(b.clone());
        }
        if let Some(o) = word.opacity_override {
            eff.opacity = o;
        }
        let mut opacity = clip_opacity * eff.opacity * eff.anim_opacity;
        if opacity <= 0.0 {
            continue;
        }
        let mut off_x = eff.anim_offset_x + eff.offset_x;
        let mut off_y = eff.anim_offset_y + eff.offset_y;
        let mut scale = if eff.anim_scale > 0.0 {
            eff.anim_scale
        } else {
            1.0
        } * eff.scale;
        let mut rotation = eff.rotation + eff.anim_rotation;
        let blur = eff.blur + eff.anim_blur;
        let mut dyn_reveal_cut: Option<f64> = None;
        let mut visible = true;
        if let Some(dyn_state) = &typography.dynamic {
            let ws = dyn_state.words.get(word_pos).copied().unwrap_or_default();
            if !ws.visible {
                visible = false;
            } else {
                let pivot = ((bx0 + bx1) * 0.5, (by0 + by1) * 0.5);
                let rad = dyn_state.container_rotation_deg.to_radians();
                let (cos_r, sin_r) = (rad.cos(), rad.sin());
                let dx = eff.x - pivot.0;
                let dy = eff.y - pivot.1;
                let mapped_cx = pivot.0
                    + (dx * cos_r - dy * sin_r) * dyn_state.container_scale
                    + dyn_state.container_translate_x;
                let mapped_cy = pivot.1
                    + (dx * sin_r + dy * cos_r) * dyn_state.container_scale
                    + dyn_state.container_translate_y;
                off_x += mapped_cx - eff.x;
                off_y += mapped_cy - eff.y;
                scale *= ws.scale * dyn_state.container_scale;
                rotation += ws.rotation_deg + dyn_state.container_rotation_deg;
                opacity *= ws.opacity * dyn_state.container_opacity;
                if let Some(cut) = ws.reveal_x {
                    let left = eff.x - eff.width * 0.5;
                    let right = eff.x + eff.width * 0.5;
                    if cut <= left {
                        visible = false;
                    } else if cut < right {
                        dyn_reveal_cut = Some(cut);
                    }
                }
                if opacity <= 0.0 {
                    visible = false;
                }
            }
        }
        if !visible {
            continue;
        }
        if ner_forensic::glyph_level_enabled() {
            tracing::debug!("[RENDERER_WORD] idx={} text=\"{}\" x={:.1} y={:.1} w={:.1} h={:.1} off_x={:.1} off_y={:.1} scale={:.2} opacity={:.2} font_size={:.1}", eff.index, eff.text, eff.x, eff.y, eff.width, eff.height, off_x, off_y, scale, opacity, eff.font_size);
        }
        let is_direct = rotation == 0.0 && blur <= 0.0;
        prepared[word_pos] = Some(Prepared {
            word: eff,
            opacity,
            off_x,
            off_y,
            scale,
            rotation,
            blur,
            reveal: dyn_reveal_cut,
            is_direct,
            _visible: true,
        });
    }
    let mut direct_cache: Vec<Option<CachedDirect>> =
        (0..typography.words.len()).map(|_| None).collect();
    // PASS 1: clip-wide behind - per-word boxes + glow + glyph shadows for all direct words.
    for (word_pos, slot) in prepared.iter().enumerate() {
        let Some(p) = slot else {
            continue;
        };
        if !p.is_direct {
            continue;
        }
        let box_shadows: Vec<BoxShadow> = typography
            .shadow_layers
            .iter()
            .copied()
            .chain(
                p.word
                    .word_box
                    .as_ref()
                    .and_then(|b| b.shadow)
                    .iter()
                    .copied(),
            )
            .collect();
        if typography.caption_group_box.is_none() {
            if let Some(box_) = &p.word.word_box {
                if box_.enabled && box_.opacity > 0.0 {
                    for shadow in &box_shadows {
                        render_word_shadow(
                            canvas, canvas_w, canvas_h, &p.word, *shadow, p.off_x, p.off_y,
                        );
                    }
                    render_word_background(
                        canvas,
                        canvas_w,
                        canvas_h,
                        &p.word,
                        box_,
                        clip_opacity,
                        p.off_x,
                        p.off_y,
                    );
                }
            } else if let Some(ref bg) = p.word.background_color {
                if p.word.background_opacity > 0.0 {
                    if let Some(color) = parse_color(bg) {
                        let bx = WordBox {
                            enabled: true,
                            color,
                            opacity: p.word.background_opacity,
                            padding_x: 4.0,
                            padding_y: 2.0,
                            radius_tl: 0.0,
                            radius_tr: 0.0,
                            radius_bl: 0.0,
                            radius_br: 0.0,
                            blur: 0.0,
                            border: None,
                            shadow: None,
                            gradient: None,
                        };
                        for shadow in &box_shadows {
                            render_word_shadow(
                                canvas, canvas_w, canvas_h, &p.word, *shadow, p.off_x, p.off_y,
                            );
                        }
                        ROUTE_WORD_CALLS.with(|c| c.set(c.get() + 1));
                        render_box_at(
                            canvas,
                            canvas_w,
                            canvas_h,
                            &bx,
                            p.word.x + p.off_x + 4.0,
                            p.word.y + p.off_y + 2.0,
                            p.word.width,
                            p.word.height,
                            clip_opacity,
                        );
                    }
                }
            }
        }
        let weight = p.word.font_weight as u16;
        let font = match font_store.get_font(&p.word.font_family, weight, &p.word.font_style) {
            Some(f) => f,
            None => continue,
        };
        let matched = font_store.get_font_key(&p.word.font_family, weight, &p.word.font_style);
        let synthetic_bold = weight >= 700 && matched.as_ref().map(|k| k.weight) < Some(700);
        let synthetic_italic = p.word.font_style == "italic"
            && matched.as_ref().map(|k| k.style.as_str()) != Some("italic");
        let mut strokes: Vec<Stroke> = match p.word.word_stroke {
            Some(s) => vec![s],
            None if !typography.stroke_layers.is_empty() => typography.stroke_layers.clone(),
            None => typography.stroke.into_iter().collect(),
        };
        // TXT-032B Option A: widest-first paint order (see word_run.rs).
        sort_strokes_for_paint(&mut strokes);
        let outlines: Vec<Stroke> = match p.word.outline {
            Some(o) => vec![o],
            None if !typography.outline_layers.is_empty() => typography.outline_layers.clone(),
            None => Vec::new(),
        };
        let glows: Vec<Glow> = match p.word.word_glow {
            Some(g) => vec![
                g,
                Glow {
                    radius: g.radius * 0.4,
                    ..g
                },
            ],
            None if !typography.glow_layers.is_empty() => typography.glow_layers.clone(),
            None => typography.glow.into_iter().collect(),
        };
        let style_first = typography.glyph_shadow_layers.first();
        let per_word_override = match (&p.word.word_shadow, style_first) {
            (Some(w), Some(s0)) => (w.x, w.y, w.blur, w.color) != (s0.x, s0.y, s0.blur, s0.color),
            (Some(_), None) => true,
            _ => false,
        };
        let glyph_shadows: Vec<BoxShadow> = if per_word_override {
            p.word.word_shadow.iter().copied().collect()
        } else if !typography.glyph_shadow_layers.is_empty() {
            typography.glyph_shadow_layers.clone()
        } else {
            Vec::new()
        };
        let gradient = p
            .word
            .word_gradient
            .clone()
            .or_else(|| typography.text_gradient.clone());
        let max_glow = glows
            .iter()
            .map(|g| g.radius * p.scale)
            .fold(0.0f64, f64::max);
        let max_shadow = glyph_shadows
            .iter()
            .map(|s| s.blur * p.scale * 1.5 + s.x.abs().max(s.y.abs()) * p.scale)
            .fold(0.0f64, f64::max);
        let max_stroke = strokes.iter().map(|s| s.width * 0.5).fold(0.0f64, f64::max);
        let max_outline = outlines
            .iter()
            .map(|o| o.width * 0.5)
            .fold(0.0f64, f64::max);
        let pad = (max_glow.max(max_shadow).max(max_stroke).max(max_outline)).ceil() as i64 + 2;
        let Some(run) = build_word_run(
            &p.word,
            font,
            p.scale,
            p.off_x,
            p.off_y,
            synthetic_italic,
            typography.letter_spacing,
            typography.word_spacing,
            p.reveal,
            (bx0, by0, bx1, by1),
            canvas_w,
            canvas_h,
            pad,
        ) else {
            continue;
        };
        if !run.placed.is_empty() {
            for gl in &glows {
                let sigma = (gl.radius * p.scale) / 2.0;
                if sigma < 0.3 {
                    continue;
                }
                let mut m = run.base_mask.clone();
                blur_alpha_mask_f32(&mut m, run.rw, run.rh, sigma);
                composite_colorized_mask_at(
                    canvas,
                    canvas_w,
                    canvas_h,
                    &m,
                    run.rw,
                    run.rh,
                    run.rx0,
                    run.ry0,
                    gl.color,
                    (gl.amount * p.opacity).clamp(0.0, 1.0),
                    p.reveal,
                );
            }
            for sh in &glyph_shadows {
                let sa = (sh.color[3] as f64 / 255.0) * p.opacity;
                if sa <= 0.0 {
                    continue;
                }
                let sox = (sh.x * p.scale).round() as i64;
                let soy = (sh.y * p.scale).round() as i64;
                let mut m = run.base_mask.clone();
                if sh.blur > 0.0 {
                    let sigma = (sh.blur * p.scale) / 2.0;
                    if sigma >= 0.3 {
                        blur_alpha_mask_f32(&mut m, run.rw, run.rh, sigma);
                    }
                }
                let solid = [sh.color[0], sh.color[1], sh.color[2], 255u8];
                composite_colorized_mask_at(
                    canvas,
                    canvas_w,
                    canvas_h,
                    &m,
                    run.rw,
                    run.rh,
                    run.rx0 + sox,
                    run.ry0 + soy,
                    solid,
                    sa,
                    p.reveal,
                );
            }
        }
        direct_cache[word_pos] = Some(CachedDirect {
            word: p.word.clone(),
            opacity: p.opacity,
            off_x: p.off_x,
            off_y: p.off_y,
            scale: p.scale,
            bbox: (bx0, by0, bx1, by1),
            reveal: p.reveal,
            skip_deco: skip_style_decoration,
            strokes,
            outlines,
            _glows: Vec::new(),
            _shadows: Vec::new(),
            gradient,
            synthetic_bold,
            _synthetic_italic: synthetic_italic,
            run,
        });
        crate::diag::trace_raster(clip_id, 0.0, 0.0);
    }
    // PASS 2: clip-wide front - strokes/outlines/fills in original order, composited words atomic.
    for (word_pos, slot) in prepared.iter().enumerate() {
        let Some(p) = slot else {
            continue;
        };
        if p.is_direct {
            let Some(cached) = direct_cache[word_pos].take() else {
                continue;
            };
            let run = &cached.run;
            if !run.placed.is_empty() {
                for st in &cached.strokes {
                    if st.width > 0.0 {
                        let w = (st.width * cached.scale * 0.5).max(0.5);
                        let mut m = run.base_mask.clone();
                        stamp_dilated(
                            &mut m,
                            run.rw,
                            run.rh,
                            &run.placed,
                            run.rx0 as f64,
                            run.ry0 as f64,
                            w,
                            cached.reveal,
                        );
                        composite_colorized_mask_at(
                            canvas,
                            canvas_w,
                            canvas_h,
                            &m,
                            run.rw,
                            run.rh,
                            run.rx0,
                            run.ry0,
                            st.color,
                            cached.opacity,
                            cached.reveal,
                        );
                    }
                }
                for ol in &cached.outlines {
                    if ol.width > 0.0 {
                        let w = (ol.width * cached.scale * 0.5).max(0.5);
                        let mut m = run.base_mask.clone();
                        stamp_dilated(
                            &mut m,
                            run.rw,
                            run.rh,
                            &run.placed,
                            run.rx0 as f64,
                            run.ry0 as f64,
                            w,
                            cached.reveal,
                        );
                        composite_colorized_mask_at(
                            canvas,
                            canvas_w,
                            canvas_h,
                            &m,
                            run.rw,
                            run.rh,
                            run.rx0,
                            run.ry0,
                            ol.color,
                            cached.opacity,
                            cached.reveal,
                        );
                    }
                }
                for (outline, sx, sy) in &run.placed {
                    let bounds = outline.px_bounds();
                    let color = match &cached.gradient {
                        Some(g) => {
                            let gc_x2 = run.cx
                                + ((*sx + bounds.width() as f64 * 0.5) - run.cx) * cached.scale;
                            let gc_y2 = run.cy
                                + ((*sy + bounds.height() as f64 * 0.5) - run.cy) * cached.scale;
                            gradient_color_at(g, gc_x2, gc_y2, cached.bbox)
                        }
                        None => parse_color(&cached.word.color).unwrap_or([255, 255, 255, 255]),
                    };
                    let bold_off = if cached.synthetic_bold {
                        (cached.word.font_size * 0.04).max(1.0) * cached.scale
                    } else {
                        0.0
                    };
                    composite_glyph(
                        canvas,
                        canvas_w,
                        canvas_h,
                        outline,
                        *sx,
                        *sy,
                        color,
                        cached.opacity,
                        cached.reveal,
                    );
                    if bold_off > 0.0 {
                        composite_glyph(
                            canvas,
                            canvas_w,
                            canvas_h,
                            outline,
                            sx + bold_off,
                            *sy,
                            color,
                            cached.opacity,
                            cached.reveal,
                        );
                        composite_glyph(
                            canvas,
                            canvas_w,
                            canvas_h,
                            outline,
                            sx - bold_off,
                            *sy,
                            color,
                            cached.opacity,
                            cached.reveal,
                        );
                    }
                }
            }
            if !cached.skip_deco {
                let word_deco = cached
                    .word
                    .decoration_override
                    .as_deref()
                    .map(str::to_ascii_lowercase)
                    .unwrap_or_default();
                let deco = if !word_deco.is_empty() && word_deco != "none" {
                    word_deco
                } else if cached.skip_deco {
                    "none".to_string()
                } else {
                    typography.text_decoration.to_ascii_lowercase()
                };
                if deco != "none" {
                    for token in deco.split_whitespace() {
                        render_word_decoration(
                            canvas,
                            canvas_w,
                            canvas_h,
                            &cached.word,
                            cached.opacity,
                            token,
                            &cached.word.color,
                            cached.off_x,
                            cached.off_y,
                            cached.scale,
                        );
                    }
                }
            }
            deco_words[word_pos] = Some((cached.word, cached.off_x, cached.off_y));
        } else {
            render_word_composited(
                canvas,
                canvas_w,
                canvas_h,
                &p.word,
                p.opacity,
                clip_opacity,
                typography,
                font_store,
                frame_idx,
                is_representative,
                p.off_x,
                p.off_y,
                p.scale,
                p.rotation,
                p.blur,
                (bx0, by0, bx1, by1),
                p.reveal,
                false,
            );
            crate::diag::trace_raster(clip_id, p.rotation, p.blur);
        }
    }
    // Line-continuous style-decoration pass: maximal runs of adjacent
    // direct-path words on the same line, one line per run per decoration
    // token. A hidden or composited word breaks the run (its decoration was
    // drawn per-word, transformed with the word).
    if consolidate_style_deco {
        let mut run: Vec<(&WordLayout, f64, f64)> = Vec::new();
        for slot in deco_words.iter() {
            let Some((word, off_x, off_y)) = slot else {
                flush_deco_run(
                    canvas,
                    canvas_w,
                    canvas_h,
                    &mut run,
                    style_deco.as_str(),
                    clip_opacity,
                );
                continue;
            };
            if let Some((prev, _, _)) = run.last() {
                if prev.line_index != word.line_index {
                    flush_deco_run(
                        canvas,
                        canvas_w,
                        canvas_h,
                        &mut run,
                        style_deco.as_str(),
                        clip_opacity,
                    );
                }
            }
            run.push((word, *off_x, *off_y));
        }
        flush_deco_run(
            canvas,
            canvas_w,
            canvas_h,
            &mut run,
            style_deco.as_str(),
            clip_opacity,
        );
    }
    // Composite stage: the rasterized layer is now handed to the compositor
    // (direct canvas write on the CPU path; upload in the GPU executor).
    crate::diag::trace_composite(clip_id);

    let g = ROUTE_GROUP_CALLS.with(|c| c.get());
    let w = ROUTE_WORD_CALLS.with(|c| c.get());
    let verdict = if g > 0 && w == 0 {
        "OK: unified group-box path (Path A) only"
    } else if g == 0 && w > 0 {
        "OK: unified per-word box path (Path B deleted — single render_box_at)"
    } else if g > 0 && w > 0 {
        "MIXED: both paths fired"
    } else {
        "NO_BOX_DRAWN"
    };
    if route_diagnostics_enabled() {
        emit_route(format!(
            "[TEXT_RENDER_ROUTE_SUMMARY] clip_id={} group_box_draw_calls={} per_word_box_draw_calls={} verdict={}",
            clip_id, g, w, verdict
        ));
    }

    ner_forensic::flush_glyph_metrics(frame_idx);
}
