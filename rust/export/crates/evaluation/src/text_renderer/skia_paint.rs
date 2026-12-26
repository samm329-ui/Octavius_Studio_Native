//! Skia CPU paint backend (feature `skia-paint`, default since adoption).
//! rustybuzz shapes glyphs; ttf-parser resolves variation axes and outlines;
//! Skia rasterizes variation-cloned blobs into a reusable CPU surface.
//! The legacy ab_glyph pipeline stays available via NER_TEXT_BACKEND=legacy.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

use skia_safe::{Color4f, Data, Font, Paint, PathBuilder, Point, Shader, Surface, TileMode};

use super::blur_raster::blur_alpha_mask_f32;
use super::font_store::{shape_text_cached, FontStore, ShapedGlyph};
use crate::types::*;

thread_local! {
    static SURFACE_CACHE: RefCell<Option<(u32, u32, Surface)>> = const { RefCell::new(None) };
    /// Keyed by `(bytes_ptr, bytes_len, weight)` so variable fonts cloned at
    /// distinct weights (e.g. 400 vs 700) never collide in the cache.
    static TYPEFACE_CACHE: RefCell<HashMap<(usize, usize, u16), skia_safe::Typeface>> = RefCell::new(HashMap::new());
}

fn parse_hex_color(s: &str) -> Option<[u8; 4]> {
    let h = s.trim().strip_prefix('#')?;
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    match h.len() {
        6 => Some([b(0)?, b(2)?, b(4)?, 255]),
        8 => Some([b(0)?, b(2)?, b(4)?, b(6)?]),
        _ => None,
    }
}

fn rgba_paint(c: [u8; 4], alpha_scale: f32) -> Paint {
    let mut p = Paint::default();
    p.set_anti_alias(true);
    let a = (c[3] as f32 / 255.0) * alpha_scale.clamp(0.0, 1.0);
    p.set_color4f(
        Color4f::new(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, a),
        None,
    );
    p
}

fn typeface_for(bytes: &'static [u8], weight: u16) -> Option<skia_safe::Typeface> {
    let key = (bytes.as_ptr() as usize, bytes.len(), weight);
    TYPEFACE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(tf) = cache.get(&key) {
            return Some(tf.clone());
        }
        let mgr = skia_safe::FontMgr::new();
        let data = Data::new_copy(bytes);
        let tf = mgr.new_from_data(data, 0)?;
        // Variable fonts: clone at the shaping weight so blob outlines match.
        let tf = match ttf_parser::Face::parse(bytes, 0) {
            Ok(face) if face.is_variable() => {
                let mut has_wght = false;
                for axis in face.variation_axes() {
                    if axis.tag == ttf_parser::Tag::from_bytes(b"wght") {
                        has_wght = true;
                    }
                }
                if has_wght {
                    let coords = [skia_safe::font_arguments::variation_position::Coordinate {
                        axis: skia_safe::font_arguments::variation_position::Coordinate::wght,
                        value: weight as f32,
                    }];
                    let position = skia_safe::font_arguments::VariationPosition { coordinates: &coords };
                    let args = skia_safe::FontArguments::new().set_variation_design_position(position);
                    tf.clone_with_arguments(&args).unwrap_or(tf)
                } else {
                    tf
                }
            }
            _ => tf,
        };
        cache.insert(key, tf.clone());
        Some(tf)
    })
}

fn shape_word(
    bytes: &'static [u8],
    text: &str,
    px: f32,
    weight: u16,
    letter_spacing: f32,
    word_spacing: f32,
) -> (Vec<ShapedGlyph>, f32) {
    let Some(mut out) = shape_text_cached(bytes, text, px, weight) else {
        return (Vec::new(), 0.0);
    };
    let ls = if letter_spacing.is_finite() { letter_spacing } else { 0.0 };
    let ws = if word_spacing.is_finite() { word_spacing } else { 0.0 };
    if ls != 0.0 || ws != 0.0 {
        let n_chars = text.chars().count().max(1) as f32;
        let n_spaces = text.chars().filter(|c| c.is_whitespace()).count() as f32;
        let mut extra_x = 0.0f32;
        let space_extra = if ws != 0.0 && !out.is_empty() {
            (ws * n_spaces) / out.len() as f32
        } else {
            0.0
        };
        let char_extra = if ls != 0.0 && !out.is_empty() {
            (ls * n_chars) / out.len() as f32
        } else {
            0.0
        };
        for g in &mut out {
            g.x += extra_x;
            g.adv += char_extra + space_extra;
            extra_x += char_extra + space_extra;
        }
    }
    let total_adv: f32 = out.iter().map(|g| g.adv).sum();
    (out, total_adv)
}

fn glyph_path(face: &ttf_parser::Face, gid: u16, scale: f32) -> Option<skia_safe::Path> {
    struct Sink { b: PathBuilder, scale: f32 }
    impl ttf_parser::OutlineBuilder for Sink {
        fn move_to(&mut self, x: f32, y: f32) { self.b.move_to(Point::new(x * self.scale, -y * self.scale)); }
        fn line_to(&mut self, x: f32, y: f32) { self.b.line_to(Point::new(x * self.scale, -y * self.scale)); }
        fn quad_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
            self.b.quad_to(Point::new(x1 * self.scale, -y1 * self.scale), Point::new(x2 * self.scale, -y2 * self.scale));
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32) {
            self.b.cubic_to(Point::new(x1 * self.scale, -y1 * self.scale), Point::new(x2 * self.scale, -y2 * self.scale), Point::new(x3 * self.scale, -y3 * self.scale));
        }
        fn close(&mut self) { self.b.close(); }
    }
    let mut sink = Sink { b: PathBuilder::new(), scale };
    face.outline_glyph(ttf_parser::GlyphId(gid), &mut sink)?;
    Some(sink.b.detach())
}

/// Warm the typeface cache at font-load time (off the playback path).
pub fn prewarm(bytes: &'static [u8], weight: u16) {
    let _ = typeface_for(bytes, weight);
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, radii: [f32; 4]) -> skia_safe::Path {
    let [rtl, rtr, rbr, rbl] = radii;
    let mut p = PathBuilder::new();
    p.move_to(Point::new(x + rtl, y));
    p.line_to(Point::new(x + w - rtr, y));
    p.quad_to(Point::new(x + w, y), Point::new(x + w, y + rtr));
    p.line_to(Point::new(x + w, y + h - rbr));
    p.quad_to(Point::new(x + w, y + h), Point::new(x + w - rbr, y + h));
    p.line_to(Point::new(x + rbl, y + h));
    p.quad_to(Point::new(x, y + h), Point::new(x, y + h - rbl));
    p.line_to(Point::new(x, y + rtl));
    p.quad_to(Point::new(x, y), Point::new(x + rtl, y));
    p.close();
    p.detach()
}

fn draw_word_background(
    canvas: &skia_safe::Canvas,
    word: &WordLayout,
    typography: &EvaluatedTypography,
    opacity: f32,
) {
    let cx = word.x as f32;
    let cy = word.y as f32;
    if let Some(wb) = word.word_box.as_ref().filter(|b| b.enabled) {
        let pad_x = wb.padding_x as f32;
        let pad_y = wb.padding_y as f32;
        let x = cx - word.width as f32 * 0.5 - pad_x;
        let y = cy - word.height as f32 * 0.5 - pad_y;
        let w = word.width as f32 + pad_x * 2.0;
        let h = word.height as f32 + pad_y * 2.0;
        let radii = [
            wb.radius_tl as f32,
            wb.radius_tr as f32,
            wb.radius_br as f32,
            wb.radius_bl as f32,
        ];
        let path = rounded_rect_path(x, y, w, h, radii);
        if let Some(grad) = &wb.gradient {
            let tg = TextGradient {
                kind: grad.kind.clone(),
                angle: grad.angle,
                stops: vec![
                    (0.0, parse_hex_color(&grad.color_a).unwrap_or([255, 255, 255, 255])),
                    (1.0, parse_hex_color(&grad.color_b).unwrap_or([0, 0, 0, 255])),
                ],
            };
            if let Some(p) = gradient_paint(&tg, (x, y, x + w, y + h), opacity * wb.opacity as f32) {
                canvas.draw_path(&path, &p);
            }
        } else {
            let p = rgba_paint(wb.color, opacity * wb.opacity as f32);
            canvas.draw_path(&path, &p);
        }
        if let Some(border) = &wb.border {
            if border.width > 0.0 {
                let mut bp = rgba_paint(border.color, opacity);
                bp.set_style(skia_safe::PaintStyle::Stroke);
                bp.set_stroke_width(border.width as f32);
                canvas.draw_path(&path, &bp);
            }
        }
        return;
    }
    let bg = word.background_color_override.as_ref().or(word.background_color.as_ref());
    if let Some(bg_str) = bg {
        if let Some(c) = parse_hex_color(bg_str) {
            let pad = typography.padding as f32;
            let x = cx - word.width as f32 * 0.5 - pad;
            let y = cy - word.height as f32 * 0.5 - pad;
            let w = word.width as f32 + pad * 2.0;
            let h = word.height as f32 + pad * 2.0;
            let p = rgba_paint(c, opacity * wb_opacity(word));
            let path = rounded_rect_path(x, y, w, h, [typography.border_radius as f32; 4]);
            canvas.draw_path(&path, &p);
        }
    }
}

fn wb_opacity(word: &WordLayout) -> f32 {
    word.background_opacity_override.unwrap_or(word.background_opacity) as f32
}

fn make_blob(typeface: &skia_safe::Typeface, px: f32, runs: &[ShapedGlyph]) -> Option<skia_safe::TextBlob> {
    let mut font = Font::from_typeface(typeface, px);
    // Match legacy unhinted coverage: fractional glyph origins, no hinting.
    font.set_subpixel(true);
    font.set_hinting(skia_safe::FontHinting::None);
    let mut builder = skia_safe::TextBlobBuilder::new();
    {
        let (glyphs, positions) = builder.alloc_run_pos(&font, runs.len(), None);
        for (i, g) in runs.iter().enumerate() {
            glyphs[i] = g.gid;
            positions[i] = Point::new(g.x, g.y);
        }
    }
    builder.make()
}

/// Draw `blob` blurred by `sigma` in `color` at `alpha`, offset by `offset`.
/// Filters on `draw_text_blob` emit no halo on the CPU surface (unit-tested),
/// and image-filter blur spreads narrower than the legacy mask blur. Phase 1S
/// aligns the model with the legacy painter: rasterize the blob (fractional
/// origins preserved) into an alpha mask, blur with the shared
/// `blur_alpha_mask_f32`, then draw the colorized premul mask image.
fn draw_blurred_blob(
    canvas: &skia_safe::Canvas,
    blob: &skia_safe::TextBlob,
    bbox: (f32, f32, f32, f32),
    sigma: f32,
    color: [u8; 4],
    alpha: f32,
    offset: (f32, f32),
) {
    // Legacy region pad mirrors glow radius (= 2*sigma) + 2.
    let pad = ((sigma * 2.0).ceil() as i32) + 2;
    let (x0, y0, x1, y1) = bbox;
    let ox = x0.floor() as i32 - pad;
    let oy = y0.floor() as i32 - pad;
    let w = x1.ceil() as i32 - ox + pad;
    let h = y1.ceil() as i32 - oy + pad;
    if w <= 0 || h <= 0 {
        return;
    }
    let Some(mut surf) = Surface::new_raster_n32_premul((w, h)) else { return };
    {
        let c = surf.canvas();
        c.clear(Color4f::new(0.0, 0.0, 0.0, 0.0));
        c.translate(Point::new(-ox as f32, -oy as f32));
        c.draw_text_blob(blob, Point::new(0.0, 0.0), &rgba_paint([255, 255, 255, 255], 1.0));
    }
    let info = skia_safe::ImageInfo::new_n32_premul((w, h), None);
    let mut raw = vec![0u8; (w * h * 4) as usize];
    if !surf.read_pixels(&info, &mut raw, (w * 4) as usize, (0, 0)) {
        return;
    }
    let mut mask: Vec<f32> = raw.chunks_exact(4).map(|p| p[3] as f32 / 255.0).collect();
    if sigma > 0.0 {
        blur_alpha_mask_f32(&mut mask, w as u32, h as u32, sigma as f64);
    }
    // Colorized premultiplied bytes in N32 memory order (B,G,R,A).
    let ca = (color[3] as f32 / 255.0) * alpha.clamp(0.0, 1.0);
    let mut bytes = vec![0u8; (w * h * 4) as usize];
    for (i, m) in mask.iter().enumerate() {
        let a = (m * ca).clamp(0.0, 1.0);
        let o = i * 4;
        bytes[o] = (color[2] as f32 / 255.0 * a * 255.0).round() as u8;
        bytes[o + 1] = (color[1] as f32 / 255.0 * a * 255.0).round() as u8;
        bytes[o + 2] = (color[0] as f32 / 255.0 * a * 255.0).round() as u8;
        bytes[o + 3] = (a * 255.0).round() as u8;
    }
    let Some(img) = skia_safe::images::raster_from_data(
        &info,
        skia_safe::Data::new_copy(&bytes),
        (w * 4) as usize,
    ) else {
        return;
    };
    // Legacy rounds shadow offsets to integers; keep the same placement.
    canvas.save();
    canvas.translate(Point::new(offset.0.round(), offset.1.round()));
    canvas.draw_image(&img, Point::new(ox as f32, oy as f32), None);
    canvas.restore();
}

fn gradient_paint(grad: &TextGradient, bbox: (f32, f32, f32, f32), alpha: f32) -> Option<Paint> {
    if grad.stops.len() < 2 {
        return None;
    }
    let colors: Vec<Color4f> = grad.stops.iter().map(|(_, c)| {
        Color4f::new(c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, (c[3] as f32 / 255.0) * alpha)
    }).collect();
    let positions: Vec<f32> = grad.stops.iter().map(|(p, _)| *p as f32).collect();
    let (x0, y0, x1, y1) = bbox;
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let shader = if grad.kind == "radial" {
        let r = ((x1 - x0).max(y1 - y0)) * 0.5;
        Shader::radial_gradient(Point::new(cx, cy), r, colors.as_slice(), Some(&positions[..]), TileMode::Clamp, None, None)
    } else {
        let rad = grad.angle.to_radians() as f32;
        let dx = rad.sin();
        let dy = -rad.cos();
        let len = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt() * 0.5;
        Shader::linear_gradient(
            (Point::new(cx - dx * len, cy - dy * len), Point::new(cx + dx * len, cy + dy * len)),
            colors.as_slice(),
            Some(&positions[..]),
            TileMode::Clamp,
            None,
            None,
        )
    }?;
    let mut p = Paint::default();
    p.set_anti_alias(true);
    p.set_shader(shader);
    Some(p)
}

/// True when the frame uses a feature the Skia word painter does not yet
/// reproduce. The caller must then use the legacy painter.
///
/// The production path used to return after `render_words_skia`, silently
/// dropping per-word animated transforms, box shadows, the legacy single
/// stroke/glow fields, and the second glow pass used by per-word glow.
/// Keep this list explicit: every entry is a parity hole that is covered by
/// the legacy-path regression suite but not by the Skia tests.
pub(super) fn requires_legacy_painter(typography: &EvaluatedTypography) -> bool {
    if !typography.shadow_layers.is_empty() {
        return true;
    }
    // Legacy paints all word backplates and glyph-effect layers before the
    // glyph pass. Skia paints word-by-word, which changes compositing for
    // overlapping words, so effect/backplate frames stay authoritative in the
    // legacy painter until that two-pass order is ported.
    if !typography.glow_layers.is_empty() || !typography.glyph_shadow_layers.is_empty() {
        return true;
    }
    // Legacy consolidates style decoration into continuous line runs; Skia
    // still paints each word's decoration separately.
    if !typography.text_decoration.eq_ignore_ascii_case("none") {
        return true;
    }
    if typography.words.iter().any(|w| {
        w.underline
            || w.strikethrough
            || w.decoration_override
                .as_deref()
                .is_some_and(|d| !d.is_empty() && !d.eq_ignore_ascii_case("none"))
            || w.blur > 0.0
            || w.anim_blur != 0.0
            || w.skew_x_deg != 0.0
            || w.skew_y_deg != 0.0
            || w.anim_offset_x != 0.0
            || w.anim_offset_y != 0.0
    }) {
        return true;
    }
    if typography.words.iter().any(|w| {
        w.word_box.as_ref().is_some_and(|b| b.enabled)
            || w.background_color.is_some()
            || w.background_color_override.is_some()
    }) {
        return true;
    }
    if typography.glow_layers.is_empty() && typography.glow.is_some() {
        return true;
    }
    if typography.stroke_layers.is_empty() && typography.stroke.is_some() {
        return true;
    }
    if typography.words.iter().any(|w| {
        w.word_glow.is_some()
            || w.word_shadow.is_some()
            || w.word_box.as_ref().and_then(|b| b.shadow).is_some()
    }) {
        return true;
    }
    let Some(dynamic) = &typography.dynamic else { return false };
    if dynamic.container_opacity != 1.0
        || dynamic.container_scale != 1.0
        || dynamic.container_translate_x != 0.0
        || dynamic.container_translate_y != 0.0
        || dynamic.container_rotation_deg != 0.0
        || dynamic.container_reveal_x.is_some()
    {
        return true;
    }
    dynamic.words.iter().any(|w| {
        w.opacity != 1.0
            || w.scale != 1.0
            || w.translate_x != 0.0
            || w.translate_y != 0.0
            || w.rotation_deg != 0.0
    })
}

/// Render all words with the Skia backend onto `canvas` (straight RGBA).
/// Per-word reveal wipes are supported. Group box is already painted by the
/// caller. Unsupported frames are routed to the legacy painter by
/// `requires_legacy_painter`.
pub fn render_words_skia(
    canvas: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    typography: &EvaluatedTypography,
    clip_opacity: f64,
    font_store: &FontStore,
) {
    let timing = std::env::var_os("NER_TEXT_TIMING").is_some();
    let t_start = Instant::now();
    let mut shape_ms = 0.0f64;
    let mut typeface_ms = 0.0f64;
    let mut surface_ms = 0.0f64;
    let mut readback_ms = 0.0f64;

    SURFACE_CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let need_new = match &*slot {
            Some((w, h, _)) => *w != canvas_w || *h != canvas_h,
            None => true,
        };
        if need_new {
            let surf_t0 = Instant::now();
            let surface = Surface::new_raster_n32_premul((canvas_w as i32, canvas_h as i32))
                .expect("skia raster surface");
            surface_ms += surf_t0.elapsed().as_secs_f64() * 1000.0;
            *slot = Some((canvas_w, canvas_h, surface));
        }
        let (_, _, surface) = slot.as_mut().unwrap();
        let canvas2 = surface.canvas();
        canvas2.clear(Color4f::new(0.0, 0.0, 0.0, 0.0));

        for (wi, word) in typography.words.iter().enumerate() {
            if let Some(dyn_state) = &typography.dynamic {
                if let Some(st) = dyn_state.words.get(wi) {
                    if !st.visible {
                        continue;
                    }
                }
            }
            let family = if word.font_family_override.is_some() {
                word.font_family_override.as_deref().unwrap()
            } else if !word.font_family.is_empty() {
                &word.font_family
            } else {
                &typography.font_family
            };
            let weight = (word.font_weight_override.unwrap_or(word.font_weight) as u16).clamp(1, 1000);
            let Some(bytes) = font_store.font_bytes_for(family, weight, &word.font_style) else {
                tracing::warn!("[SKIA-PAINT] no font bytes for family={family} weight={weight}; skipping word");
                continue;
            };
            let size_scale = word.scale * word.anim_scale;
            let px = (word.font_size_override.unwrap_or(word.font_size) * size_scale) as f32;
            if px <= 0.0 {
                continue;
            }
            let opacity = (clip_opacity * word.opacity * word.anim_opacity
                * word.opacity_override.unwrap_or(1.0)) as f32;

            let t0 = Instant::now();
            let face = match ttf_parser::Face::parse(bytes, 0) {
                Ok(f) => f,
                Err(_) => continue,
            };
            let scale = px / face.units_per_em() as f32;
            // Match ab_glyph ascent/descent convention (OS/2 typo metrics)
            // so baselines align with the legacy painter (Phase 1O).
            let asc_u = face.typographic_ascender().unwrap_or_else(|| face.ascender()) as f32;
            let desc_u = face.typographic_descender().unwrap_or_else(|| face.descender()) as f32;
            let ascent = asc_u * scale;
            let descent = desc_u * scale;
            // Shape once at origin, then shift by centered start_x and baseline_y.
            let ls = (typography.letter_spacing * size_scale) as f32;
            let ws = (typography.word_spacing * size_scale) as f32;
            let (mut runs, total_adv) = shape_word(bytes, &word.text, px, weight, ls, ws);
            let start_x = word.x as f32 + word.offset_x as f32 - total_adv * 0.5;
            let baseline_y = word.y as f32 + word.offset_y as f32 + (ascent + descent) * 0.5;
            for g in &mut runs {
                g.x += start_x;
                g.y += baseline_y;
            }
            shape_ms += t0.elapsed().as_secs_f64() * 1000.0;

            let tf_t0 = Instant::now();
            let Some(typeface) = typeface_for(bytes, weight) else { continue };
            typeface_ms += tf_t0.elapsed().as_secs_f64() * 1000.0;
            let Some(blob) = make_blob(&typeface, px, &runs) else { continue };

            let rotation = word.rotation as f32 + word.anim_rotation as f32;
            let cx = word.x as f32;
            let cy = word.y as f32;
            canvas2.save();
            if rotation != 0.0 {
                canvas2.translate(Point::new(cx, cy));
                canvas2.rotate(rotation, None);
                canvas2.translate(Point::new(-cx, -cy));
            }

            // Legacy rule (pipeline.rs): group box suppresses inherited
            // per-word backgrounds unless the word carries its own box/override.
            let suppress_bg = typography.caption_group_box.is_some()
                && word.word_box.is_none()
                && word.background_color_override.is_none();
            if !suppress_bg {
                draw_word_background(canvas2, word, typography, opacity);
            }
            if let Some(dyn_state) = &typography.dynamic {
                if let Some(st) = dyn_state.words.get(wi) {
                    if let Some(p) = st.reveal_x {
                        let x0 = word.x as f32 - word.width as f32 * 0.5;
                        let y0 = word.y as f32 - word.height as f32 * 0.5;
                        let rect = skia_safe::Rect::from_xywh(
                            x0,
                            y0,
                            word.width as f32 * p.clamp(0.0, 1.0) as f32,
                            word.height as f32,
                        );
                        canvas2.clip_rect(&rect, None, false);
                    }
                }
            }

            // Glow + shadow: blurred-blob image passes (legacy uses blurred
            // masks; filters on draw_text_blob emit no halo — see helper).
            let run_bbox = (
                start_x - 8.0,
                baseline_y - ascent - 8.0,
                start_x + total_adv + 8.0,
                baseline_y - descent + 8.0,
            );
            let glows: Vec<Glow> = if let Some(g) = word.word_glow { vec![g] } else { typography.glow_layers.clone() };
            for glow in &glows {
                let sigma = (glow.radius as f32 * 0.5).max(0.3);
                draw_blurred_blob(
                    canvas2,
                    &blob,
                    run_bbox,
                    sigma,
                    glow.color,
                    opacity * glow.amount as f32,
                    (0.0, 0.0),
                );
            }

            // Shadow: offset blurred blob (legacy rounds offsets; Skia keeps
            // fractional offsets consistent with glyph origins).
            let shadows: Vec<BoxShadow> = if let Some(s) = word.word_shadow { vec![s] } else { typography.glyph_shadow_layers.clone() };
            for sh in &shadows {
                let sigma = if sh.blur > 0.0 { (sh.blur as f32 * 0.5).max(0.1) } else { 0.0 };
                draw_blurred_blob(
                    canvas2,
                    &blob,
                    run_bbox,
                    sigma,
                    sh.color,
                    opacity,
                    (sh.x as f32, sh.y as f32),
                );
            }

            // Stroke layers (widest first), then outline layers.
            let strokes: Vec<Stroke> = if let Some(s) = word.word_stroke { vec![s] } else { typography.stroke_layers.clone() };
            let mut strokes_sorted = strokes;
            strokes_sorted.sort_by(|a, b| b.width.partial_cmp(&a.width).unwrap_or(std::cmp::Ordering::Equal));
            for s in &strokes_sorted {
                let mut sp = rgba_paint(s.color, opacity);
                sp.set_style(skia_safe::PaintStyle::Stroke);
                sp.set_stroke_width(s.width as f32);
                for g in &runs {
                    if let Some(p) = glyph_path(&face, g.gid, scale) {
                        canvas2.save();
                        canvas2.translate(Point::new(g.x, g.y));
                        canvas2.draw_path(&p, &sp);
                        canvas2.restore();
                    }
                }
            }
            let outlines: Vec<Stroke> = if let Some(o) = word.outline { vec![o] } else { typography.outline_layers.clone() };
            for o in &outlines {
                let mut sp = rgba_paint(o.color, opacity);
                sp.set_style(skia_safe::PaintStyle::Stroke);
                sp.set_stroke_width((o.width as f32) * 2.0);
                for g in &runs {
                    if let Some(p) = glyph_path(&face, g.gid, scale) {
                        canvas2.save();
                        canvas2.translate(Point::new(g.x, g.y));
                        canvas2.draw_path(&p, &sp);
                        canvas2.restore();
                    }
                }
            }

            // Fill.
            let fill_color = word.color_override.unwrap_or_else(|| parse_hex_color(&word.color).unwrap_or([255, 255, 255, 255]));
            let grad = word.word_gradient.as_ref().or(typography.text_gradient.as_ref());
            let fill_paint = grad
                .and_then(|g| {
                    gradient_paint(
                        g,
                        (word.x as f32 - word.width as f32 * 0.5, word.y as f32 - word.height as f32 * 0.5,
                         word.x as f32 + word.width as f32 * 0.5, word.y as f32 + word.height as f32 * 0.5),
                        opacity,
                    )
                })
                .unwrap_or_else(|| rgba_paint(fill_color, opacity));
            canvas2.draw_text_blob(&blob, Point::new(0.0, 0.0), &fill_paint);
            let deco = word.decoration_override.clone().unwrap_or_default();
            let want_underline = word.underline || deco.contains("underline");
            let want_strike = word.strikethrough || deco.contains("line-through");
            if want_underline || want_strike {
                let thick = (px * 0.045).max(1.0);
                let x0 = word.x as f32 - total_adv * 0.5;
                let mut dp = rgba_paint(fill_color, opacity);
                if want_underline {
                    let uy = baseline_y - descent * 0.35;
                    canvas2.draw_rect(skia_safe::Rect::from_xywh(x0, uy, total_adv, thick), &dp);
                }
                if want_strike {
                    let sy = baseline_y - ascent * 0.28;
                    canvas2.draw_rect(skia_safe::Rect::from_xywh(x0, sy, total_adv, thick), &dp);
                }
                let _ = &mut dp;
            }
            canvas2.restore();
        }

        // Composite premultiplied Skia pixels over the straight-alpha canvas.
        let info = skia_safe::ImageInfo::new_n32_premul((canvas_w as i32, canvas_h as i32), None);
        let mut pixels = vec![0u8; (canvas_w * canvas_h * 4) as usize];
        let rb_t0 = Instant::now();
        let ok = surface.read_pixels(&info, &mut pixels, (canvas_w * 4) as usize, (0, 0));
        readback_ms += rb_t0.elapsed().as_secs_f64() * 1000.0;
        if !ok {
            tracing::warn!("[SKIA-PAINT] surface readback failed dims={canvas_w}x{canvas_h}");
            return;
        }
        for i in 0..(canvas_w * canvas_h) as usize {
            let sa = pixels[i * 4 + 3] as f32 / 255.0;
            if sa <= 0.0 {
                continue;
            }
            let inv = 1.0 - sa;
            let un = |pre: u8| -> f32 {
                if sa > 0.0 { (pre as f32 / 255.0) / sa } else { 0.0 }
            };
            // N32 premul memory order is B,G,R,A bytes; map back to R,G,B.
            // Write straight-alpha source-over (divide by out_a): the canvas
            // may be a transparent GPU texture buffer, where premultiplied
            // bytes would darken halo/fringe texels (Phase 1T).
            const ORDER: [usize; 3] = [2, 1, 0];
            let da = canvas[i * 4 + 3] as f32 / 255.0;
            let out_a = sa + da * inv;
            for k in 0..3 {
                let src = un(pixels[i * 4 + ORDER[k]]).min(1.0);
                let dst = canvas[i * 4 + k] as f32 / 255.0;
                let v = if out_a > 0.0 { (src * sa + dst * da * inv) / out_a } else { 0.0 };
                canvas[i * 4 + k] = (v * 255.0).round().clamp(0.0, 255.0) as u8;
            }
            canvas[i * 4 + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    });

    if timing {
        eprintln!(
            "[SKIA-PAINT] words={} shape_ms={shape_ms:.2} typeface_ms={typeface_ms:.2} surface_ms={surface_ms:.2} readback_ms={readback_ms:.2} total_ms={:.2}",
            typography.words.len(),
            t_start.elapsed().as_secs_f64() * 1000.0
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_word() -> WordLayout {
        WordLayout {
            text: "Hi".to_string(),
            index: 0,
            line_index: 0,
            position_in_line: 0,
            line_word_count: 1,
            start_ms: 0.0,
            end_ms: f64::MAX,
            x: 100.0,
            y: 40.0,
            width: 60.0,
            height: 48.0,
            is_active: true,
            is_appeared: true,
            is_keyword: false,
            is_power: false,
            color: "#ffffff".to_string(),
            opacity: 1.0,
            font_size: 32.0,
            font_weight: 400.0,
            font_family: "Inter".to_string(),
            background_color: None,
            background_opacity: 1.0,
            color_override: None,
            opacity_override: None,
            font_size_override: None,
            font_weight_override: None,
            font_family_override: None,
            background_color_override: None,
            background_opacity_override: None,
            text_align: "center".to_string(),
            animation: None,
            anim_opacity: 1.0,
            anim_offset_x: 0.0,
            anim_offset_y: 0.0,
            anim_scale: 1.0,
            anim_blur: 0.0,
            anim_rotation: 0.0,
            font_style: "normal".to_string(),
            rotation: 0.0,
            scale: 1.0,
            offset_x: 0.0,
            offset_y: 0.0,
            skew_x_deg: 0.0,
            skew_y_deg: 0.0,
            anchor_x: 0.0,
            anchor_y: 0.0,
            blur: 0.0,
            word_box: None,
            underline: false,
            strikethrough: false,
            word_shadow: None,
            word_glow: None,
            word_stroke: None,
            outline: None,
            word_gradient: None,
            decoration_override: None,
        }
    }

    fn test_typography(word: WordLayout) -> EvaluatedTypography {
        EvaluatedTypography {
            font_family: "Inter".to_string(),
            font_size: 32.0,
            font_weight: 400.0,
            color: "#ffffff".to_string(),
            text_align: "center".to_string(),
            background_color: None,
            background_opacity: 1.0,
            border_radius: 0.0,
            padding: 4.0,
            box_shadow: None,
            stroke: None,
            text_gradient: None,
            glow: None,
            letter_spacing: 0.0,
            line_height: 1.2,
            font_style: "normal".to_string(),
            text_transform: "none".to_string(),
            text_decoration: "none".to_string(),
            word_spacing: 0.0,
            word_break: "normal".to_string(),
            writing_mode: "horizontal-tb".to_string(),
            max_width: 200.0,
            stroke_layers: Vec::new(),
            glow_layers: Vec::new(),
            shadow_layers: Vec::new(),
            glyph_shadow_layers: Vec::new(),
            outline_layers: Vec::new(),
            background_gradient: None,
            words: vec![word],
            layout: LayoutResult {
                version: 1,
                box_width: 200.0,
                box_height: 80.0,
                baseline: 40.0,
                content_bounds: Bounds4 { x0: 0.0, y0: 0.0, x1: 200.0, y1: 80.0 },
                pivot: Point2D { x: 100.0, y: 40.0 },
                line_metrics: Vec::new(),
                line_count: 1,
                word_count: 1,
                word_behavior: "plain".to_string(),
                layout_hash: String::new(),
            },
            caption_group_box: None,
            canonical_words: None,
            dynamic: None,
        }
    }

    fn test_store() -> FontStore {
        let mut store = FontStore::new();
        let faces = super::super::bundled_fonts::bundled_font_faces("Inter").unwrap();
        for f in faces {
            store.load_font("Inter", f.weight, f.style, f.bytes.to_vec());
        }
        store
    }

    fn px(canvas: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * w + x) * 4;
        [canvas[i], canvas[i + 1], canvas[i + 2], canvas[i + 3]]
    }

    #[test]
    fn skia_guard_allows_static_and_reveal_only() {
        let typo = test_typography(test_word());
        assert!(!requires_legacy_painter(&typo));

        let mut reveal = test_typography(test_word());
        let mut dyn_state = TypographyDynamicState::default();
        dyn_state.words = vec![WordRenderState {
            reveal_x: Some(0.5),
            ..Default::default()
        }];
        reveal.dynamic = Some(dyn_state);
        assert!(!requires_legacy_painter(&reveal));
    }

    #[test]
    fn skia_guard_rejects_animated_transforms() {
        let mut typo = test_typography(test_word());
        let mut dyn_state = TypographyDynamicState::default();
        dyn_state.words = vec![WordRenderState {
            translate_x: 1.0,
            ..Default::default()
        }];
        typo.dynamic = Some(dyn_state);
        assert!(requires_legacy_painter(&typo));

        let mut container = test_typography(test_word());
        let mut dyn_state = TypographyDynamicState::default();
        dyn_state.container_scale = 1.1;
        container.dynamic = Some(dyn_state);
        assert!(requires_legacy_painter(&container));
    }

    #[test]
    fn skia_guard_rejects_unsupported_effect_sources() {
        let mut stroke = test_typography(test_word());
        stroke.stroke = Some(Stroke {
            width: 2.0,
            color: [255, 255, 255, 255],
        });
        assert!(requires_legacy_painter(&stroke));

        let mut glow = test_typography(test_word());
        glow.glow = Some(Glow {
            amount: 1.0,
            radius: 4.0,
            color: [255, 255, 255, 255],
        });
        assert!(requires_legacy_painter(&glow));

        let mut box_shadow = test_typography(test_word());
        box_shadow.shadow_layers = vec![BoxShadow {
            x: 1.0,
            y: 1.0,
            blur: 2.0,
            color: [0, 0, 0, 255],
        }];
        assert!(requires_legacy_painter(&box_shadow));

        let mut word = test_word();
        word.word_glow = Some(Glow {
            amount: 1.0,
            radius: 4.0,
            color: [255, 255, 255, 255],
        });
        assert!(requires_legacy_painter(&test_typography(word)));

        let mut style_glow = test_typography(test_word());
        style_glow.glow_layers = vec![Glow {
            amount: 1.0,
            radius: 4.0,
            color: [255, 255, 255, 255],
        }];
        assert!(requires_legacy_painter(&style_glow));

        let mut backplate = test_typography(test_word());
        backplate.words[0].background_color = Some("#000000".to_string());
        assert!(requires_legacy_painter(&backplate));

        let mut skew = test_typography(test_word());
        skew.words[0].skew_x_deg = 12.0;
        assert!(requires_legacy_painter(&skew));

        let mut blur = test_typography(test_word());
        blur.words[0].anim_blur = 4.0;
        assert!(requires_legacy_painter(&blur));

        let mut decoration = test_typography(test_word());
        decoration.words[0].underline = true;
        assert!(requires_legacy_painter(&decoration));
    }

    #[test]
    fn hex_color_parses() {
        assert_eq!(parse_hex_color("#ff8000"), Some([255, 128, 0, 255]));
        assert_eq!(parse_hex_color("#ff800080"), Some([255, 128, 0, 128]));
        assert_eq!(parse_hex_color("red"), None);
    }

    #[test]
    fn background_paints_word_box_area() {
        let mut word = test_word();
        word.background_color = Some("#00ff00".to_string());
        let typo = test_typography(word);
        let mut canvas = vec![0u8; 200 * 80 * 4];
        render_words_skia(&mut canvas, 200, 80, &typo, 1.0, &test_store());
        // Top-left inside padded word box: green background, not glyph white.
        let c = px(&canvas, 200, 72, 20);
        assert!(c[1] > 150 && c[3] > 200, "background pixel {c:?}");
    }

    #[test]
    fn underline_paints_below_baseline() {
        let mut word = test_word();
        word.underline = true;
        let typo = test_typography(word);
        let mut canvas = vec![0u8; 200 * 80 * 4];
        render_words_skia(&mut canvas, 200, 80, &typo, 1.0, &test_store());
        let plain = test_typography(test_word());
        let mut plain_canvas = vec![0u8; 200 * 80 * 4];
        render_words_skia(&mut plain_canvas, 200, 80, &plain, 1.0, &test_store());
        let mut found = false;
        for y in 52..72 {
            for x in 80..120 {
                if px(&canvas, 200, x, y)[3] > 60 && px(&plain_canvas, 200, x, y)[3] == 0 {
                    found = true;
                }
            }
        }
        assert!(found, "underline pixels missing below baseline");
    }

    #[test]
    fn reveal_clips_right_side() {
        let mut typo = test_typography(test_word());
        let mut dyn_state = TypographyDynamicState::default();
        dyn_state.words = vec![WordRenderState { reveal_x: Some(0.25), ..Default::default() }];
        typo.dynamic = Some(dyn_state);
        let mut canvas = vec![0u8; 200 * 80 * 4];
        render_words_skia(&mut canvas, 200, 80, &typo, 1.0, &test_store());
        let mut right_painted = 0usize;
        for y in 20..60 {
            for x in 120..140 {
                if px(&canvas, 200, x, y)[3] > 0 {
                    right_painted += 1;
                }
            }
        }
        assert_eq!(right_painted, 0, "reveal clip leaked pixels on right side");
    }

    /// Phase 1Q probe: legacy per-char advances vs shaped advances.
    #[test]
    fn advance_contract_probe() {
        let faces = super::super::bundled_fonts::bundled_font_faces("Inter").unwrap();
        let bold = faces.iter().find(|f| f.weight == 700).expect("Inter Bold face");
        let bytes = bold.bytes;
        let face = ttf_parser::Face::parse(bytes, 0).unwrap();
        let px = 72.0f32;
        let scale = px / face.units_per_em() as f32;
        for text in ["Parity", "Text"] {
            let mut pen = 0.0f32;
            print!("[ADV] {text} legacy:");
            for ch in text.chars() {
                let gid = face.glyph_index(ch).expect("glyph id");
                let adv = face.glyph_hor_advance(gid).unwrap_or(0) as f32 * scale;
                print!(" {}@{}+{}", ch, pen, adv);
                pen += adv;
            }
            println!(" total={pen:.2}");
            let (runs, total) = shape_word(bytes, text, px, 700, 0.0, 0.0);
            print!("[ADV] {text} shaped:");
            for g in &runs {
                print!(" g{}@{}+{}", g.gid, g.x, g.adv);
            }
            println!(" total={total:.2}");
        }
    }

    #[test]
    fn blur_step_profile_probe() {
        for sigma in [2.25f64, 4.5, 9.0] {
            let (w, h) = (120u32, 20u32);
            let mut m = vec![0.0f32; (w * h) as usize];
            for y in 0..h {
                for x in 60..w {
                    m[(y * w + x) as usize] = 1.0;
                }
            }
            blur_alpha_mask_f32(&mut m, w, h, sigma);
            let row = &m[(10 * w) as usize..(11 * w) as usize];
            let pts: Vec<String> = [1i32, 3, 5, 7, 9]
                .iter()
                .map(|d| format!("d{}={:.3}", d, row[(60 - d) as usize]))
                .collect();
            eprintln!("[BLUR] sigma={sigma} {}", pts.join(" "));
        }
    }

    #[test]
    fn glow_paints_halo_outside_glyph() {
        let mut typo = test_typography(test_word());
        typo.glow_layers = vec![Glow { amount: 1.0, radius: 8.0, color: [255, 170, 0, 255] }];
        let mut canvas = vec![0u8; 200 * 80 * 4];
        render_words_skia(&mut canvas, 200, 80, &typo, 1.0, &test_store());
        let mut halo = 0usize;
        for y in 0..80 {
            for x in 0..200 {
                let c = px(&canvas, 200, x, y);
                if c[3] > 10 && (c[0] as i32) > (c[1] as i32) + 10 && (c[0] as i32) > (c[2] as i32) + 20 {
                    halo += 1;
                }
            }
        }
        assert!(halo > 30, "glow halo pixels missing: {halo}");
    }

    #[test]
    fn typeface_cache_separates_distinct_weights_and_fonts_and_reuses_identical() {
        let faces = super::super::bundled_fonts::bundled_font_faces("Inter").unwrap();
        let regular = faces.iter().find(|f| f.weight == 400).unwrap().bytes;
        let jb = super::super::bundled_fonts::bundled_font_faces("JetBrainsMono").unwrap()[0].bytes;

        TYPEFACE_CACHE.with(|c| c.borrow_mut().clear());

        let tf_a1 = typeface_for(regular, 400).expect("regular 400");
        let tf_a2 = typeface_for(regular, 400).expect("regular 400 cached");
        assert_eq!(
            tf_a1.unique_id(),
            tf_a2.unique_id(),
            "identical (bytes, weight) must reuse cached typeface"
        );
        assert_eq!(TYPEFACE_CACHE.with(|c| c.borrow().len()), 1);

        let _tf_a_bold = typeface_for(regular, 700).expect("same bytes, weight 700");
        assert_eq!(
            TYPEFACE_CACHE.with(|c| c.borrow().len()),
            2,
            "distinct weight for same bytes must not collide in TYPEFACE_CACHE"
        );

        let tf_b = typeface_for(jb, 400).expect("distinct font");
        assert_ne!(
            tf_a1.unique_id(),
            tf_b.unique_id(),
            "distinct font bytes must produce distinct typeface"
        );
        assert_eq!(TYPEFACE_CACHE.with(|c| c.borrow().len()), 3);
    }

    #[test]
    fn skia_paint_letter_spacing_expands_rendered_width() {
        let mut w0 = test_word();
        w0.text = "AV".to_string();
        let t0 = test_typography(w0.clone());
        let mut c0 = vec![0u8; 200 * 80 * 4];
        render_words_skia(&mut c0, 200, 80, &t0, 1.0, &test_store());

        let mut t1 = test_typography(w0);
        t1.letter_spacing = 24.0;
        let mut c1 = vec![0u8; 200 * 80 * 4];
        render_words_skia(&mut c1, 200, 80, &t1, 1.0, &test_store());

        let span = |canvas: &[u8]| -> usize {
            let (mut min_x, mut max_x) = (200usize, 0usize);
            for y in 0..80 {
                for x in 0..200 {
                    if px(canvas, 200, x, y)[3] > 20 {
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                    }
                }
            }
            max_x.saturating_sub(min_x)
        };
        assert!(
            span(&c1) > span(&c0) + 16,
            "letter_spacing must expand rendered glyph span: s0={}, s1={}",
            span(&c0),
            span(&c1)
        );
    }
}
