use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use tracing::{debug, info, warn};

use crate::types::*;

/// Bundled fallback font (Inter, SIL OFL 1.1). Used when a requested family
/// could not be loaded (missing from the snapshot, download failure, etc.) so
/// exports stay readable instead of drawing TEXT_FALLBACK rectangles.
const FALLBACK_FONT_BYTES: &[u8] = include_bytes!("../../fonts/Inter-Regular.ttf");

/// Raw bytes of the bundled Inter fallback for single-line burn-in effects
/// (`simple-text`, `timecode`) rasterized in `ner-renderer`.
pub fn fallback_font_bytes() -> &'static [u8] {
    FALLBACK_FONT_BYTES
}

/// Convert desired em pixels to ab_glyph PxScale. PxScale::from(px) means
/// (ascent-descent) pixel height, so em sizes must be scaled by
/// (ascent-descent)/units_per_em to render at true CSS/em size (Phase 1K).
pub(crate) fn em_px_scale<F: Font>(font: &F, em_px: f32) -> PxScale {
    let upem = font.units_per_em().unwrap_or(2048.0);
    let range = font.ascent_unscaled() - font.descent_unscaled();
    PxScale::from(em_px * range / upem)
}

/// Lazy-parse the bundled fallback once (bytes leaked for a 'static ref).
pub(crate) fn fallback_font() -> &'static FontRef<'static> {
    static FALLBACK: OnceLock<FontRef<'static>> = OnceLock::new();
    FALLBACK.get_or_init(|| {
        let leaked: &'static [u8] = Box::leak(FALLBACK_FONT_BYTES.to_vec().into_boxed_slice());
        FontRef::try_from_slice(leaked).expect("bundled fallback font must parse")
    })
}

/// Track which families have already warned about missing fonts so the
/// `[FONT_FALLBACK]` log does not spam once per word per frame.
static FALLBACK_WARNED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

// TEXT_RENDER_ROUTE diagnostic counters (thread-local; reset per render_text
// call). The native export has TWO box systems: the unified
// `caption_group_box` (Path A) and the per-word `background_color`/
// `background_opacity` legacy path (Path B). A plain text layer with one
// background box MUST draw through Path A only (group > 0, per-word == 0). If
// it draws through Path B, the box can become invisible (opacity 0) or lose
// group-box semantics. These counters are reset at the start of each
// `render_text` call and incremented by the two draw paths. Thread-local
// because a single `render_text` call runs synchronously on one thread and
// never re-enters itself.
thread_local! {
    pub(crate) static ROUTE_GROUP_CALLS: std::cell::Cell<u32> = std::cell::Cell::new(0);
    pub(crate) static ROUTE_WORD_CALLS: std::cell::Cell<u32> = std::cell::Cell::new(0);
    // Per-thread capture sink for the TEXT_RENDER_ROUTE diagnostic. `with_route_logs`
    // (test helper) installs a sink on the current thread so route events are
    // captured without depending on `tracing`'s global subscriber threading, which
    // proved racy under parallel `cargo test` runs.
    pub(crate) static ROUTE_SINK: std::cell::RefCell<Option<std::sync::Arc<std::sync::Mutex<Vec<String>>>>> =
        const { std::cell::RefCell::new(None) };
}

/// Emit a TEXT_RENDER_ROUTE diagnostic line: forward it to `tracing` (for the
/// real export) and, when a per-thread sink is installed, also append it there.
pub(crate) fn emit_route(line: String) {
    ROUTE_SINK.with(|s| {
        if let Some(sink) = s.borrow().as_ref() {
            sink.lock().unwrap().push(line.clone());
        }
    });
    debug!("{}", line);
}

/// Route-string diagnostics are only worth their allocation when something can
/// observe them: an installed per-thread test sink or explicit `EXPORT_DIAG=1`.
/// Normal playback must not build per-word `String`s merely to discard them.
pub(crate) fn route_diagnostics_enabled() -> bool {
    ROUTE_SINK.with(|s| s.borrow().is_some()) || crate::diag::diag_enabled()
}

#[cfg(test)]
pub(crate) fn set_route_sink(sink: Option<std::sync::Arc<std::sync::Mutex<Vec<String>>>>) {
    ROUTE_SINK.with(|s| *s.borrow_mut() = sink);
}

pub(crate) fn warn_once_fallback_family(family: &str, weight: u16, style: &str) {
    let mut guard = FALLBACK_WARNED.lock().unwrap_or_else(|p| p.into_inner());
    let warned = guard.get_or_insert_with(HashSet::new);
    if warned.insert(family.to_lowercase()) {
        warn!(
            "[FONT_FALLBACK] family='{}' weight={} style='{}' not in store — using bundled Inter",
            family, weight, style
        );
    }
}

/// Key for font cache: (family_lowercase, weight, style_lowercase)
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub(crate) struct FontKey {
    pub(crate) family: String,
    pub(crate) weight: u16,
    pub(crate) style: String,
}

/// Canonical family key - matching-only identity for font family variants.
///
/// SAFETY INVARIANT (R1): this is used ONLY for matching variants of the
/// same registered family, never as a replacement for the stored family
/// identity. FontKey.family keeps its original metadata for registration
/// and diagnostics; every get_font comparison runs through this canonical
/// projection. Distinct real families remain distinct because only style/
/// weight suffixes and non-alphanumerics are folded, not arbitrary tokens.
///
/// Shared contract with job.rs::canonical_family_key and the TS
/// inferFontIdentity helper in native-export-adapter.ts - keep them
/// in sync (verified by shared font-identity-fixtures.json).
pub(crate) fn canonical_family_key(name: &str) -> String {
    let mut out = name.trim().to_lowercase();
    const STYLE_SUFFIXES: &[&str] = &[
        "extrabolditalic",
        "extralightitalic",
        "ultrabolditalic",
        "ultralightitalic",
        "semibolditalic",
        "semi-bolditalic",
        "demibolditalic",
        "demi-bolditalic",
        "mediumitalic",
        "lightitalic",
        "bolditalic",
        "regularitalic",
        "thinitalic",
        "blackitalic",
        "heavyitalic",
        "extrabold",
        "extralight",
        "ultrabold",
        "ultralight",
        "semibold",
        "semi-bold",
        "demi-bold",
        "demibold",
        "medium",
        "regular",
        "bold",
        "light",
        "thin",
        "black",
        "heavy",
        "book",
        "italic",
        "oblique",
    ];
    loop {
        let mut matched = false;
        for suffix in STYLE_SUFFIXES {
            if out.ends_with(suffix) {
                let cut = out.len() - suffix.len();
                if cut == 0 {
                    continue;
                }
                out.truncate(cut);
                while out.ends_with(['-', '_', ' ']) {
                    out.pop();
                }
                out = out.trim().to_string();
                if out.is_empty() {
                    break;
                }
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }
    out.chars().filter(|c| c.is_alphanumeric()).collect()
}

pub(crate) fn normalize_family(name: &str) -> String {
    canonical_family_key(name)
}

/// Canonical style vocabulary for matching (TEXT-001(a)). Word styles arrive
/// as `"normal"` (CSS) while registered faces carry `"regular"`/`"italic"`;
/// folding those vocabularies here is what makes an exact match possible.
/// Unknown vocabularies pass through lowercased so they stay distinct.
pub(crate) fn canonical_style_name(style: &str) -> String {
    match style.trim().to_lowercase().as_str() {
        "" | "normal" | "regular" => "regular".to_string(),
        "italic" | "oblique" => "italic".to_string(),
        other => other.to_string(),
    }
}

/// Font store: holds parsed fonts keyed by (family, weight, style).
/// All fonts must be loaded before rendering begins.
pub struct FontStore {
    fonts: Vec<(FontKey, Vec<u8>)>,
    parsed: HashMap<FontKey, FontRef<'static>>,
    /// Raw leaked font bytes per resolved key (Phase 1 Skia paint seam).
    bytes: HashMap<FontKey, &'static [u8]>,
}

impl FontStore {
    pub fn new() -> Self {
        Self {
            fonts: Vec::new(),
            parsed: HashMap::new(),
            bytes: HashMap::new(),
        }
    }

    /// Register font bytes for a given family/weight/style.
    /// Font data must outlive the FontStore (leaked or 'static).
    pub fn load_font(&mut self, family: &str, weight: u16, style: &str, bytes: Vec<u8>) {
        let key = FontKey {
            family: family.to_lowercase(),
            weight,
            style: style.to_lowercase(),
        };
        // Leak the bytes so FontRef can reference them
        let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        match FontRef::try_from_slice(leaked) {
            Ok(font) => {
                info!(
                    "[FONT] Loaded font: family={} weight={} style={} glyphs={}",
                    key.family,
                    key.weight,
                    key.style,
                    font.glyph_count()
                );
                self.parsed.insert(key.clone(), font);
                self.bytes.insert(key.clone(), leaked);
                #[cfg(feature = "skia-paint")]
                super::skia_paint::prewarm(leaked, key.weight);
                // Store the key for reference (actual bytes are leaked)
                self.fonts.push((key, Vec::new()));
            }
            Err(e) => {
                warn!(
                    "[FONT] Failed to parse font: family={} weight={} style={} error={}",
                    key.family, key.weight, key.style, e
                );
            }
        }
    }

    /// Get a font by family/weight/style, with fallback chain:
    /// 1. Normalized exact match (family + weight + style)
    /// 2. Normalized family + weight (any style)
    /// 3. Normalized family + regular weight (400)
    /// 4. Normalized family + closest weight
    /// 5. Normalized family (any weight/style)
    /// 6. Bundled fallback font (Inter) so output stays readable; never None
    /// Deterministic resolution (TEXT-001(a)). Stage order is the historical
    /// fallback chain, but every stage now sorts its candidates by a total
    /// order instead of taking the first HashMap hit:
    ///   1. family + requested weight + canonical-style match
    ///   2. family + requested weight (style-mismatched faces last)
    ///   3. family + weight 400 (style-mismatched last)
    ///   4. family + closest weight (ties: style match, then bolder first)
    /// Within a stage the tie-break is (style mismatch, raw style, family),
    /// so the winner depends only on the registered faces — never on
    /// HashMap iteration or registration order.
    fn resolve_font_key(&self, family: &str, weight: u16, style: &str) -> Option<FontKey> {
        let norm = normalize_family(family);
        let req_style = canonical_style_name(style);
        let mismatch = |k: &FontKey| u8::from(canonical_style_name(&k.style) != req_style);
        let diff = |k: &FontKey| (k.weight as i32 - weight as i32).unsigned_abs();
        let mut family_keys: Vec<&FontKey> = self
            .parsed
            .keys()
            .filter(|k| normalize_family(&k.family) == norm)
            .collect();
        family_keys.sort_by_key(|k| {
            (
                mismatch(k),
                diff(k),
                std::cmp::Reverse(k.weight),
                k.style.clone(),
                k.family.clone(),
            )
        });
        family_keys
            .iter()
            .find(|k| k.weight == weight && mismatch(k) == 0)
            .or_else(|| family_keys.iter().find(|k| k.weight == weight))
            .or_else(|| family_keys.iter().find(|k| k.weight == 400))
            // Stage 4 keeps the historical closest-weight precedence; only
            // its tie-breaks are new (style match, then bolder first).
            .or_else(|| {
                family_keys.iter().min_by_key(|k| {
                    (
                        diff(k),
                        mismatch(k),
                        std::cmp::Reverse(k.weight),
                        k.style.clone(),
                        k.family.clone(),
                    )
                })
            })
            .map(|k| (*k).clone())
    }

    pub fn get_font(&self, family: &str, weight: u16, style: &str) -> Option<&FontRef<'static>> {
        if let Some(key) = self.resolve_font_key(family, weight, style) {
            if let Some(f) = self.parsed.get(&key) {
                return Some(f);
            }
        }
        // Bundled fallback font (readable output instead of fallback
        // rectangles / wrong first-available font). Warn once per family.
        warn_once_fallback_family(family, weight, style);
        Some(fallback_font())
    }

    /// Same lookup as [`get_font`](Self::get_font) but also returns the actual
    /// `FontKey` that was matched. Used to detect when the requested
    /// weight/style had to fall back to a lighter/upright face so the renderer
    /// can synthesize faux-bold / faux-italic to preserve the Preview look.
    /// Raw font bytes for the same deterministic resolution as `get_font`.
    /// Returns None when resolution falls back to the bundled Inter face
    /// (callers then keep the legacy painter for that word).
    pub(crate) fn font_bytes_for(&self, family: &str, weight: u16, style: &str) -> Option<&'static [u8]> {
        if let Some(key) = self.resolve_font_key(family, weight, style) {
            if let Some(bytes) = self.bytes.get(&key).copied() {
                return Some(bytes);
            }
        }
        // Mirror get_font fallback: bundled Inter closest weight.
        let faces = super::bundled_fonts::bundled_font_faces("Inter")?;
        let mut best: Option<&super::bundled_fonts::BundledFace> = None;
        for f in faces {
            let better = match best {
                None => true,
                Some(b) => (f.weight as i32 - weight as i32).unsigned_abs() < (b.weight as i32 - weight as i32).unsigned_abs(),
            };
            if better {
                best = Some(f);
            }
        }
        best.map(|f| f.bytes)
    }

    pub(crate) fn get_font_key(&self, family: &str, weight: u16, style: &str) -> Option<FontKey> {
        // TEXT-001(a): same deterministic resolver as get_font — this lookup
        // previously duplicated the chain with its own HashMap lottery, so
        // synthetic-bold/italic detection could disagree with the painter.
        self.resolve_font_key(family, weight, style)
    }

    /// Check if any fonts are loaded
    pub fn has_fonts(&self) -> bool {
        !self.parsed.is_empty()
    }

    /// Number of loaded fonts
    pub fn font_count(&self) -> usize {
        self.parsed.len()
    }
}

impl Default for FontStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Single shaped glyph produced by `rustybuzz` in pixel space relative to
/// origin `(0.0, 0.0)`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapedGlyph {
    pub(crate) gid: u16,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) adv: f32,
}

// FontStore returns immutable 'static font data. Its address and length thus
// identify the actual face for the lifetime of this cache, including when a
// family is reloaded. Color and opacity do not affect shaping.
type ShapeKey = (usize, usize, String, u32, u16);
thread_local! {
    static SHAPES: std::cell::RefCell<(u64, usize, HashMap<ShapeKey, (u64, usize, Vec<ShapedGlyph>)>)> =
        std::cell::RefCell::new((0, 0, HashMap::new()));
}

pub(crate) fn shape_text_cached(
    bytes: &'static [u8], text: &str, px: f32, weight: u16,
) -> Option<Vec<ShapedGlyph>> {
    const MAX_BYTES: usize = 4 * 1024 * 1024;
    const MAX_ENTRIES: usize = 512;
    let key = (bytes.as_ptr() as usize, bytes.len(), text.to_string(), px.to_bits(), weight);
    if let Some(glyphs) = SHAPES.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.0 = cache.0.wrapping_add(1);
        let seq = cache.0;
        cache.2.get_mut(&key).map(|entry| { entry.0 = seq; entry.2.clone() })
    }) { return Some(glyphs); }
    let glyphs = shape_text_rustybuzz(bytes, text, px, weight)?;
    let size = text.len().saturating_add(glyphs.capacity().saturating_mul(std::mem::size_of::<ShapedGlyph>()))
        .saturating_add(std::mem::size_of::<ShapeKey>() + 3 * std::mem::size_of::<usize>());
    if size <= MAX_BYTES {
        SHAPES.with(|cache| {
            let mut cache = cache.borrow_mut();
            while cache.2.len() >= MAX_ENTRIES || cache.1.saturating_add(size) > MAX_BYTES {
                let Some(oldest) = cache.2.iter().min_by_key(|(_, entry)| entry.0).map(|(k, _)| k.clone()) else { break };
                if let Some((_, bytes, _)) = cache.2.remove(&oldest) { cache.1 = cache.1.saturating_sub(bytes); }
            }
            let seq = cache.0;
            cache.1 += size;
            cache.2.insert(key, (seq, size, glyphs.clone()));
        });
    }
    Some(glyphs)
}

/// Shape `text` with `rustybuzz` at `px` em-pixels and `weight` (applying the
/// `wght` variation axis when present on variable fonts). Shared between
/// `FontStore::measure_styled` and `skia_paint` so layout measurement and
/// glyph positioning use identical shaping semantics.
pub(crate) fn shape_text_rustybuzz(
    bytes: &[u8],
    text: &str,
    px: f32,
    weight: u16,
) -> Option<Vec<ShapedGlyph>> {
    let face = ttf_parser::Face::parse(bytes, 0).ok()?;
    let upem = face.units_per_em();
    if upem == 0 {
        return None;
    }
    let mut rb_face = rustybuzz::Face::from_slice(bytes, 0)?;
    if face.is_variable() {
        let wght = ttf_parser::Tag::from_bytes(b"wght");
        if face.variation_axes().into_iter().any(|axis| axis.tag == wght) {
            rb_face.set_variation(wght, weight as f32);
        }
    }
    let mut buffer = rustybuzz::UnicodeBuffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    let glyphs = rustybuzz::shape(&rb_face, &[], buffer);
    let scale = px / upem as f32;
    let mut pen_x = 0.0f32;
    let mut out = Vec::with_capacity(glyphs.glyph_infos().len());
    for (info, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions().iter()) {
        let adv = pos.x_advance as f32 * scale;
        out.push(ShapedGlyph {
            gid: info.glyph_id as u16,
            x: pen_x + pos.x_offset as f32 * scale,
            y: -(pos.y_offset as f32 * scale),
            adv,
        });
        pen_x += adv;
    }
    Some(out)
}

fn use_legacy_measuring() -> bool {
    static LEGACY: OnceLock<bool> = OnceLock::new();
    *LEGACY.get_or_init(|| {
        matches!(
            std::env::var("NER_TEXT_BACKEND").as_deref(),
            Ok("legacy") | Ok("off") | Ok("0")
        )
    })
}

/// Font-backed text measurer: real shaped advance widths (`rustybuzz` by
/// default, or `ab_glyph` when `NER_TEXT_BACKEND=legacy`) for layout parity
/// with the painter and browser preview `measureText`. Falls back to the
/// 0.6× heuristic when the requested family cannot be resolved.
impl TextMeasurer for FontStore {
    fn measure(&self, text: &str, font_size: f64, weight: u16, family: &str) -> f64 {
        self.measure_styled(text, font_size, weight, "regular", family)
    }
    fn measure_styled(
        &self,
        text: &str,
        font_size: f64,
        weight: u16,
        style: &str,
        family: &str,
    ) -> f64 {
        if !use_legacy_measuring() {
            if let Some(bytes) = self.font_bytes_for(family, weight, style) {
                if let Some(glyphs) = shape_text_cached(bytes, text, font_size as f32, weight) {
                    return glyphs.iter().map(|g| g.adv as f64).sum();
                }
            }
        }
        match self.get_font(family, weight, style) {
            Some(font) => {
                let ppem = font_size as f32;
                let scaled = font.as_scaled(em_px_scale(font, ppem));
                text.chars()
                    .map(|c| scaled.h_advance(font.glyph_id(c)) as f64)
                    .sum()
            }
            None => text.chars().count() as f64 * font_size * 0.6,
        }
    }
    fn line_height(&self, font_size: f64, css: f64) -> f64 {
        if css.is_finite() && css > 0.0 {
            if css > font_size * 3.0 {
                font_size * 1.2
            } else if css <= 10.0 {
                font_size * css
            } else {
                css
            }
        } else {
            font_size * 1.2
        }
    }
}

/// Parse a hex color string into RGBA bytes.
pub(crate) fn parse_color(hex: &str) -> Option<[u8; 4]> {
    let hex = hex.trim_start_matches('#');
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some([r, g, b, 255])
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some([r, g, b, a])
        }
        // Shorthand CSS hex (#abc / #abcd): browsers expand each digit to a
        // doubled pair. The editor stores preset colors verbatim ("#000",
        // "#fff"), and the evaluator's parse_css_color already accepts the
        // short form — this parser silently returned None instead, falling
        // back to white, so preset text colors never matched Preview.
        3 => {
            let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
            Some([r, g, b, 255])
        }
        4 => {
            let r = u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?;
            let g = u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?;
            let b = u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?;
            let a = u8::from_str_radix(&hex[3..4].repeat(2), 16).ok()?;
            Some([r, g, b, a])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shape_cache_uses_face_text_size_and_weight() {
        SHAPES.with(|cache| *cache.borrow_mut() = (0, 0, HashMap::new()));
        let bytes = fallback_font_bytes();
        let first = shape_text_cached(bytes, "Hello", 24.0, 400).unwrap();
        let second = shape_text_cached(bytes, "Hello", 24.0, 400).unwrap();
        assert_eq!(first.len(), second.len());
        SHAPES.with(|cache| assert_eq!(cache.borrow().2.len(), 1));
        shape_text_cached(bytes, "Hello", 25.0, 400).unwrap();
        shape_text_cached(bytes, "World", 24.0, 400).unwrap();
        shape_text_cached(bytes, "Hello", 24.0, 700).unwrap();
        SHAPES.with(|cache| assert_eq!(cache.borrow().2.len(), 4));
    }

    fn inter_store() -> FontStore {
        let mut store = FontStore::new();
        let faces = super::super::bundled_fonts::bundled_font_faces("Inter").unwrap();
        for f in faces {
            store.load_font("Inter", f.weight, f.style, f.bytes.to_vec());
        }
        store
    }

    #[test]
    fn measure_styled_matches_rustybuzz_shaping_parity() {
        let store = inter_store();
        for (text, weight) in [
            ("AVATAR", 400u16),
            ("To", 700u16),
            ("Hello World", 600u16),
            ("Café naïve — αβγ", 400u16),
        ] {
            let measured = store.measure_styled(text, 32.0, weight, "normal", "Inter");
            let bytes = store.font_bytes_for("Inter", weight, "normal").unwrap();
            let shaped: f64 = shape_text_rustybuzz(bytes, text, 32.0, weight)
                .unwrap()
                .iter()
                .map(|g| g.adv as f64)
                .sum();
            assert!(
                (measured - shaped).abs() < 1e-4,
                "measure_styled ({measured}) diverged from rustybuzz ({shaped}) for {text:?}"
            );
        }
    }

    #[test]
    fn measure_styled_uses_fallback_for_missing_family() {
        let store = inter_store();
        let inter = store.measure_styled("Testing", 24.0, 400, "normal", "Inter");
        let missing = store.measure_styled("Testing", 24.0, 400, "normal", "NonExistentFamilyXYZ");
        assert!(missing > 0.0);
        assert!(
            (inter - missing).abs() < 1e-6,
            "missing family fallback ({missing}) should match bundled Inter ({inter})"
        );
    }

    #[test]
    fn shape_text_rustybuzz_handles_mixed_script_and_unicode() {
        let store = inter_store();
        let bytes = store.font_bytes_for("Inter", 400, "normal").unwrap();
        let glyphs = shape_text_rustybuzz(bytes, "Hello 世界 مرحبا", 28.0, 400)
            .expect("mixed-script shaping must succeed");
        assert!(!glyphs.is_empty());
        assert!(glyphs.iter().all(|g| g.adv.is_finite() && g.x.is_finite() && g.y.is_finite()));
    }
}
