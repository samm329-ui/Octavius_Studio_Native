//! Visual-state evidence model and pixel-region verification.
//!
//! No diagnostic UI is added. Visual evidence comes from:
//! 1. DOM + computed-style snapshots collected by the frontend on demand
//!    (selective, never continuous full-DOM serialization).
//! 2. Render-config / text-layout / GPU metadata attached to those records.
//! 3. Selective pixel-region evidence computed from an actual rendered RGBA
//!    frame (e.g. the tap copy or a selected frame), which proves what the
//!    pipeline actually produced instead of trusting CSS.
//!
//! A mismatch is reported only with explicit expected-vs-actual evidence;
//! CSS alone never proves GPU output.

use serde::{Deserialize, Serialize};

use crate::schema::EVENT_SCHEMA_VERSION;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Geometry {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Axis-aligned transformed bounds `[x, y, w, h]` when measurable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transformed_bounds: Option<[f64; 4]>,
    /// Clip rectangle `[x, y, w, h]` applied by ancestor overflow/clip-path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipping_bounds: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overflow: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct VisualStyle {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blur: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_index: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct TextLayoutEvidence {
    /// Safe hash (e.g. FNV-1a hex) of the text content, never raw private text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_length: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alignment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph_count: Option<u32>,
    /// `[x, y, w, h]` of the laid-out glyph bounds in frame coordinates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph_bounds: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_bounds: Option<[f64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overflow: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipped: Option<bool>,
    /// Actual rendering path: `dom`, `canvas`, `skia`, `webgl`, `webgpu`, `cpu`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct RenderEvidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_dimensions: Option<[u32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_pass: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_call_identity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    /// Evidence source: `dom_computed_style`, `render_config`, `pixel_region`, `gpu_metadata`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// Intended visual configuration used to detect unpropagated or mismatched state.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ExpectedVisualProps {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_transparent: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_content_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overflow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipping_region: Option<[f64; 4]>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VisualDifference {
    pub field: String,
    pub expected: String,
    pub actual: String,
    pub severity: String,
    /// 0.0..1.0 — pixel evidence is stronger than CSS-only evidence.
    pub confidence: f64,
    /// `dom_computed_style`, `pixel_evidence`, `render_config`, `text_layout`.
    pub source: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegionRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Bounded pixel-region evidence computed from actual RGBA output.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FramePixelEvidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    pub frame_width: u32,
    pub frame_height: u32,
    pub region: RegionRect,
    pub sampled_pixels: u32,
    pub total_pixels_in_region: u32,
    pub mean_rgba: [f32; 4],
    pub min_alpha: u8,
    pub max_alpha: u8,
    /// Fraction of sampled pixels with alpha > alpha_epsilon (8).
    pub non_transparent_ratio: f32,
    /// Fraction with 8 < alpha < 248.
    pub semi_transparent_ratio: f32,
    /// Fraction with alpha >= 248.
    pub opaque_ratio: f32,
    /// True when non_transparent_ratio exceeds the detection threshold (0.05).
    pub background_detected: bool,
    pub sampling_stride: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A machine-readable visual mismatch finding.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VisualMismatch {
    pub kind: String,
    pub object_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    pub expected: String,
    pub observed: String,
    pub severity: String,
    pub confidence: f64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_evidence: Option<FramePixelEvidence>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VisualStateRecord {
    #[serde(default = "default_schema")]
    pub schema_version: u16,
    #[serde(default)]
    pub captured_at_ms: u64,
    pub object_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeline_item_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    #[serde(default)]
    pub geometry: Geometry,
    #[serde(default)]
    pub style: VisualStyle,
    #[serde(default)]
    pub text: TextLayoutEvidence,
    #[serde(default)]
    pub render: RenderEvidence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<ExpectedVisualProps>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<VisualDifference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixel_evidence: Option<FramePixelEvidence>,
}

fn default_schema() -> u16 {
    EVENT_SCHEMA_VERSION
}

const ALPHA_EPSILON: u8 = 8;
const ALPHA_OPAQUE: u8 = 248;
const MAX_SAMPLED_PIXELS: u32 = 65_536;
const BACKGROUND_DETECT_RATIO: f32 = 0.05;

/// Compute bounded pixel-region evidence from a tightly packed RGBA buffer.
///
/// The region is clamped to the frame. When the region exceeds the sample
/// budget, pixels are sampled with a uniform stride and `sampling_stride`
/// records the step so the report can state the sampling limitation.
pub fn analyze_rgba_region(
    rgba: &[u8],
    frame_width: u32,
    frame_height: u32,
    region: RegionRect,
    frame_id: Option<&str>,
) -> Result<FramePixelEvidence, String> {
    if frame_width == 0 || frame_height == 0 {
        return Err("frame dimensions must be non-zero".to_string());
    }
    let expected_len = (frame_width as usize)
        .checked_mul(frame_height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| "frame dimensions overflow".to_string())?;
    if rgba.len() < expected_len {
        return Err(format!(
            "rgba buffer too small: {} < {} ({}x{}x4)",
            rgba.len(),
            expected_len,
            frame_width,
            frame_height
        ));
    }
    if region.width == 0 || region.height == 0 {
        return Err("region must be non-empty".to_string());
    }
    let x0 = region.x.min(frame_width - 1);
    let y0 = region.y.min(frame_height - 1);
    let x1 = region.x.saturating_add(region.width).min(frame_width);
    let y1 = region.y.saturating_add(region.height).min(frame_height);
    let rw = x1.saturating_sub(x0);
    let rh = y1.saturating_sub(y0);
    if rw == 0 || rh == 0 {
        return Err("region is outside frame bounds".to_string());
    }
    let total_pixels = rw.saturating_mul(rh);
    let stride = (total_pixels / MAX_SAMPLED_PIXELS).max(1);

    let mut sum = [0u64; 4];
    let mut count: u32 = 0;
    let mut min_alpha = u8::MAX;
    let mut max_alpha = 0u8;
    let mut non_transparent: u32 = 0;
    let mut semi_transparent: u32 = 0;
    let mut opaque: u32 = 0;

    let mut linear: u32 = 0;
    for py in y0..y1 {
        for px in x0..x1 {
            if linear % stride == 0 {
                let idx = ((py as usize) * (frame_width as usize) + (px as usize)) * 4;
                let r = rgba[idx];
                let g = rgba[idx + 1];
                let b = rgba[idx + 2];
                let a = rgba[idx + 3];
                sum[0] += r as u64;
                sum[1] += g as u64;
                sum[2] += b as u64;
                sum[3] += a as u64;
                count += 1;
                min_alpha = min_alpha.min(a);
                max_alpha = max_alpha.max(a);
                if a > ALPHA_EPSILON {
                    non_transparent += 1;
                }
                if a > ALPHA_EPSILON && a < ALPHA_OPAQUE {
                    semi_transparent += 1;
                }
                if a >= ALPHA_OPAQUE {
                    opaque += 1;
                }
            }
            linear = linear.saturating_add(1);
        }
    }
    if count == 0 {
        return Err("no pixels sampled".to_string());
    }
    let cf = count as f64;
    let non_ratio = non_transparent as f32 / count as f32;
    Ok(FramePixelEvidence {
        frame_id: frame_id.map(|s| s.to_string()),
        frame_width,
        frame_height,
        region: RegionRect {
            x: x0,
            y: y0,
            width: rw,
            height: rh,
        },
        sampled_pixels: count,
        total_pixels_in_region: total_pixels,
        mean_rgba: [
            (sum[0] as f64 / cf) as f32,
            (sum[1] as f64 / cf) as f32,
            (sum[2] as f64 / cf) as f32,
            (sum[3] as f64 / cf) as f32,
        ],
        min_alpha,
        max_alpha,
        non_transparent_ratio: non_ratio,
        semi_transparent_ratio: semi_transparent as f32 / count as f32,
        opaque_ratio: opaque as f32 / count as f32,
        background_detected: non_ratio > BACKGROUND_DETECT_RATIO,
        sampling_stride: stride,
        note: if stride > 1 {
            Some(format!("uniform stride {stride}; sampled {count}/{total_pixels} pixels"))
        } else {
            None
        },
    })
}

/// Detect a background-transparency mismatch from pixel evidence.
pub fn detect_background_mismatch(
    object_id: &str,
    evidence: &FramePixelEvidence,
    expected_transparent: bool,
    min_ratio: f32,
) -> Option<VisualMismatch> {
    if expected_transparent {
        if evidence.non_transparent_ratio >= min_ratio.max(0.01) {
            return Some(VisualMismatch {
                kind: "background_not_transparent".to_string(),
                object_id: object_id.to_string(),
                frame_id: evidence.frame_id.clone(),
                expected: "transparent background (alpha 0)".to_string(),
                observed: format!(
                    "non-transparent pixels ratio={:.3} semi={:.3} opaque={:.3} mean_rgba=({:.1},{:.1},{:.1},{:.1}) min_alpha={} max_alpha={} sampled={}",
                    evidence.non_transparent_ratio,
                    evidence.semi_transparent_ratio,
                    evidence.opaque_ratio,
                    evidence.mean_rgba[0],
                    evidence.mean_rgba[1],
                    evidence.mean_rgba[2],
                    evidence.mean_rgba[3],
                    evidence.min_alpha,
                    evidence.max_alpha,
                    evidence.sampled_pixels
                ),
                severity: "visual_mismatch".to_string(),
                confidence: if evidence.sampled_pixels >= 64 && evidence.non_transparent_ratio >= 0.2 {
                    0.95
                } else {
                    0.75
                },
                source: "pixel_evidence".to_string(),
                pixel_evidence: Some(evidence.clone()),
            });
        }
    } else if evidence.non_transparent_ratio < 0.01 {
        return Some(VisualMismatch {
            kind: "background_missing".to_string(),
            object_id: object_id.to_string(),
            frame_id: evidence.frame_id.clone(),
            expected: "opaque/visible background".to_string(),
            observed: format!(
                "region is fully transparent (non_transparent_ratio={:.3}, max_alpha={})",
                evidence.non_transparent_ratio, evidence.max_alpha
            ),
            severity: "visual_mismatch".to_string(),
            confidence: if evidence.sampled_pixels >= 64 { 0.9 } else { 0.7 },
            source: "pixel_evidence".to_string(),
            pixel_evidence: Some(evidence.clone()),
        });
    }
    None
}

fn is_transparent_css(value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase().replace(' ', "");
    v.is_empty()
        || v == "transparent"
        || v == "none"
        || v == "rgba(0,0,0,0)"
        || v == "rgba(0,0,0,0.0)"
        || v == "hsla(0,0%,0%,0)"
}

/// Compare intended visual properties with an observed visual-state record.
///
/// Each difference names its evidence source; CSS-derived differences carry
/// lower confidence than pixel-evidence differences.
pub fn compare_expected(
    expected: &ExpectedVisualProps,
    actual: &VisualStateRecord,
) -> Vec<VisualDifference> {
    let mut out = Vec::new();
    let mut push = |field: &str,
                    exp: String,
                    act: String,
                    severity: &str,
                    confidence: f64,
                    source: &str| {
        out.push(VisualDifference {
            field: field.to_string(),
            expected: exp,
            actual: act,
            severity: severity.to_string(),
            confidence,
            source: source.to_string(),
        });
    };

    if let Some(expected_transparent) = expected.background_transparent {
        if expected_transparent {
            if let Some(bg) = &actual.style.background_color {
                if !is_transparent_css(bg) {
                    push(
                        "style.background_color",
                        "transparent".to_string(),
                        bg.clone(),
                        "visual_mismatch",
                        0.8,
                        "dom_computed_style",
                    );
                }
            }
            if let Some(bg_op) = actual.style.background_opacity {
                if bg_op > 0.01 {
                    push(
                        "style.background_opacity",
                        "0".to_string(),
                        format!("{bg_op:.3}"),
                        "visual_mismatch",
                        0.8,
                        "dom_computed_style",
                    );
                }
            }
            if let Some(ev) = &actual.pixel_evidence {
                if ev.non_transparent_ratio >= BACKGROUND_DETECT_RATIO {
                    push(
                        "pixel.background_transparency",
                        "transparent background (non_transparent_ratio < 0.05)".to_string(),
                        format!(
                            "non_transparent_ratio={:.3}, semi={:.3}, opaque={:.3}, mean_rgba=({:.1},{:.1},{:.1},{:.1})",
                            ev.non_transparent_ratio,
                            ev.semi_transparent_ratio,
                            ev.opaque_ratio,
                            ev.mean_rgba[0],
                            ev.mean_rgba[1],
                            ev.mean_rgba[2],
                            ev.mean_rgba[3]
                        ),
                        "visual_mismatch",
                        0.95,
                        "pixel_evidence",
                    );
                }
            }
        } else {
            if let Some(bg) = &actual.style.background_color {
                if is_transparent_css(bg) {
                    push(
                        "style.background_color",
                        "visible background".to_string(),
                        bg.clone(),
                        "visual_mismatch",
                        0.8,
                        "dom_computed_style",
                    );
                }
            }
            if let Some(ev) = &actual.pixel_evidence {
                if ev.non_transparent_ratio < 0.01 {
                    push(
                        "pixel.background_visibility",
                        "visible background (non_transparent_ratio >= 0.01)".to_string(),
                        format!("non_transparent_ratio={:.3}, max_alpha={}", ev.non_transparent_ratio, ev.max_alpha),
                        "visual_mismatch",
                        0.9,
                        "pixel_evidence",
                    );
                }
            }
        }
    }

    if let (Some(exp), Some(act)) = (expected.background_opacity, actual.style.background_opacity) {
        if (exp - act).abs() > 0.02 {
            push(
                "style.background_opacity",
                format!("{exp:.3}"),
                format!("{act:.3}"),
                "visual_mismatch",
                0.8,
                "dom_computed_style",
            );
        }
    }
    if let (Some(exp), Some(act)) = (&expected.foreground_color, &actual.style.foreground_color) {
        let norm = |s: &str| s.trim().to_ascii_lowercase().replace(' ', "");
        if norm(exp) != norm(act) {
            push(
                "style.foreground_color",
                exp.clone(),
                act.clone(),
                "visual_mismatch",
                0.8,
                "dom_computed_style",
            );
        }
    }
    if let (Some(exp), Some(act)) = (expected.opacity, actual.style.opacity) {
        if (exp - act).abs() > 0.02 {
            push(
                "style.opacity",
                format!("{exp:.3}"),
                format!("{act:.3}"),
                "visual_mismatch",
                0.8,
                "dom_computed_style",
            );
        }
    }
    if let Some(exp_visible) = expected.visible {
        if let Some(vis) = &actual.style.visibility {
            let act_visible = !vis.trim().eq_ignore_ascii_case("hidden");
            if act_visible != exp_visible {
                push(
                    "style.visibility",
                    if exp_visible { "visible" } else { "hidden" }.to_string(),
                    vis.clone(),
                    "visual_mismatch",
                    0.85,
                    "dom_computed_style",
                );
            }
        }
    }
    if let (Some(exp), Some(act)) = (&expected.text_content_hash, &actual.text.content_hash) {
        if exp != act {
            push(
                "text.content_hash",
                exp.clone(),
                act.clone(),
                "visual_mismatch",
                0.85,
                "text_layout",
            );
        }
    }
    if let (Some(exp), Some(act)) = (&expected.font_family, &actual.text.font_family) {
        if !exp.eq_ignore_ascii_case(act) {
            push(
                "text.font_family",
                exp.clone(),
                act.clone(),
                "visual_mismatch",
                0.75,
                "text_layout",
            );
        }
    }
    if let (Some(exp), Some(act)) = (&expected.font_size, &actual.text.font_size) {
        if exp.trim() != act.trim() {
            push(
                "text.font_size",
                exp.clone(),
                act.clone(),
                "visual_mismatch",
                0.75,
                "text_layout",
            );
        }
    }
    if let (Some(exp), Some(act)) = (expected.line_count, actual.text.line_count) {
        if exp != act {
            push(
                "text.line_count",
                exp.to_string(),
                act.to_string(),
                "visual_mismatch",
                0.7,
                "text_layout",
            );
        }
    }
    if expected.overflow.as_deref() != Some("clip") {
        let clipped = actual.text.clipped == Some(true)
            || actual.text.overflow == Some(true)
            || actual.geometry.overflow.as_deref() == Some("hidden");
        if clipped {
            push(
                "geometry.clipping",
                "not clipped".to_string(),
                format!(
                    "clipped/overflow (text.overflow={:?}, text.clipped={:?}, geometry.overflow={:?})",
                    actual.text.overflow, actual.text.clipped, actual.geometry.overflow
                ),
                "visual_mismatch",
                0.75,
                "text_layout",
            );
        }
    }

    out
}

/// Merge `compare_expected` + pixel-background mismatch into a record's
/// `differences`, returning any `VisualMismatch` entries for reporting.
pub fn evaluate_visual_record(record: &mut VisualStateRecord) -> Vec<VisualMismatch> {
    let mut mismatches = Vec::new();
    if let Some(expected) = &record.expected {
        let diffs = compare_expected(expected, record);
        record.differences.extend(diffs);
        if let (Some(exp_transparent), Some(evidence)) =
            (expected.background_transparent, &record.pixel_evidence)
        {
            if let Some(m) =
                detect_background_mismatch(&record.object_id, evidence, exp_transparent, 0.05)
            {
                mismatches.push(m);
            }
        }
    }
    for d in &record.differences {
        if d.field.starts_with("pixel.") || d.field == "style.background_color" || d.field == "style.background_opacity" {
            mismatches.push(VisualMismatch {
                kind: if d.field.starts_with("pixel.") {
                    "background_not_transparent".to_string()
                } else {
                    "style_background_mismatch".to_string()
                },
                object_id: record.object_id.clone(),
                frame_id: record.frame_id.clone(),
                expected: d.expected.clone(),
                observed: d.actual.clone(),
                severity: d.severity.clone(),
                confidence: d.confidence,
                source: d.source.clone(),
                pixel_evidence: record.pixel_evidence.clone(),
            });
        }
    }
    mismatches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record_with_bg(bg: Option<&str>, bg_opacity: Option<f64>) -> VisualStateRecord {
        VisualStateRecord {
            schema_version: EVENT_SCHEMA_VERSION,
            captured_at_ms: 1,
            object_id: "caption-1".to_string(),
            component_id: Some("CaptionOverlay".to_string()),
            project_id: None,
            timeline_item_id: Some("clip-1".to_string()),
            frame_id: Some("frame-12".to_string()),
            geometry: Geometry {
                x: 100.0,
                y: 200.0,
                width: 400.0,
                height: 80.0,
                ..Default::default()
            },
            style: VisualStyle {
                foreground_color: Some("rgb(255, 255, 255)".to_string()),
                background_color: bg.map(|s| s.to_string()),
                background_opacity: bg_opacity,
                opacity: Some(1.0),
                visibility: Some("visible".to_string()),
                ..Default::default()
            },
            text: TextLayoutEvidence {
                content_hash: Some("fnv1a:abc".to_string()),
                font_family: Some("Inter".to_string()),
                font_size: Some("48px".to_string()),
                line_count: Some(2),
                render_path: Some("canvas".to_string()),
                ..Default::default()
            },
            render: RenderEvidence::default(),
            expected: Some(ExpectedVisualProps {
                background_transparent: Some(true),
                foreground_color: Some("rgb(255, 255, 255)".to_string()),
                opacity: Some(1.0),
                visible: Some(true),
                ..Default::default()
            }),
            differences: Vec::new(),
            pixel_evidence: None,
        }
    }

    #[test]
    fn transparent_rgba_region_has_no_background() {
        let rgba = vec![0u8; 4 * 16 * 8];
        let ev = analyze_rgba_region(
            &rgba,
            16,
            8,
            RegionRect { x: 0, y: 0, width: 16, height: 8 },
            Some("f1"),
        )
        .unwrap();
        assert_eq!(ev.non_transparent_ratio, 0.0);
        assert!(!ev.background_detected);
        assert!(detect_background_mismatch("cap", &ev, true, 0.05).is_none());
    }

    #[test]
    fn opaque_rgba_region_reports_background_mismatch() {
        // White text row plus a semi-opaque dark box background everywhere.
        let mut rgba = vec![0u8; 4 * 16 * 8];
        for y in 0..8 {
            for x in 0..16 {
                let idx = (y * 16 + x) * 4;
                let is_text = y >= 3 && y <= 4 && x >= 4 && x <= 11;
                if is_text {
                    rgba[idx..idx + 4].copy_from_slice(&[255, 255, 255, 255]);
                } else {
                    rgba[idx..idx + 4].copy_from_slice(&[20, 20, 20, 180]);
                }
            }
        }
        let ev = analyze_rgba_region(
            &rgba,
            16,
            8,
            RegionRect { x: 0, y: 0, width: 16, height: 8 },
            Some("frame-12"),
        )
        .unwrap();
        assert!(ev.background_detected);
        assert!(ev.non_transparent_ratio > 0.9);
        assert!(ev.semi_transparent_ratio > 0.5);
        let mismatch = detect_background_mismatch("caption-1", &ev, true, 0.05)
            .expect("background mismatch must be detected");
        assert_eq!(mismatch.kind, "background_not_transparent");
        assert_eq!(mismatch.source, "pixel_evidence");
        assert!(mismatch.confidence >= 0.9);

        let mut rec = record_with_bg(Some("rgba(20, 20, 20, 0.7)"), Some(0.7));
        rec.pixel_evidence = Some(ev);
        let mismatches = evaluate_visual_record(&mut rec);
        assert!(mismatches.iter().any(|m| m.kind == "background_not_transparent"));
        assert!(rec.differences.iter().any(|d| d.field == "pixel.background_transparency"));
        assert!(rec.differences.iter().any(|d| d.field == "style.background_color"));
    }

    #[test]
    fn css_only_transparent_background_passes_when_no_pixel_evidence() {
        let mut rec = record_with_bg(Some("transparent"), Some(0.0));
        let mismatches = evaluate_visual_record(&mut rec);
        assert!(mismatches.is_empty());
        assert!(rec.differences.is_empty());
    }

    #[test]
    fn foreground_and_text_mismatches_are_reported() {
        let mut rec = record_with_bg(Some("transparent"), Some(0.0));
        rec.style.foreground_color = Some("rgb(0, 0, 0)".to_string());
        rec.text.line_count = Some(3);
        rec.text.clipped = Some(true);
        if let Some(expected) = rec.expected.as_mut() {
            expected.line_count = Some(2);
        }
        let mismatches = evaluate_visual_record(&mut rec);
        assert!(mismatches.is_empty() || mismatches.iter().all(|m| m.kind != "background_not_transparent"));
        let fields: Vec<_> = rec.differences.iter().map(|d| d.field.as_str()).collect();
        assert!(fields.contains(&"style.foreground_color"));
        assert!(fields.contains(&"text.line_count"));
        assert!(fields.contains(&"geometry.clipping"));
    }

    #[test]
    fn region_is_clamped_and_stride_limits_samples() {
        let rgba = vec![255u8; 4 * 300 * 300];
        let ev = analyze_rgba_region(
            &rgba,
            300,
            300,
            RegionRect { x: 250, y: 250, width: 100, height: 100 },
            None,
        )
        .unwrap();
        assert_eq!(ev.region.width, 50);
        assert_eq!(ev.region.height, 50);
        assert!(ev.sampled_pixels <= 65_536);
        assert!(ev.sampling_stride >= 1);
        assert_eq!(ev.mean_rgba[3], 255.0);
        assert!(analyze_rgba_region(&rgba, 0, 10, RegionRect { x: 0, y: 0, width: 1, height: 1 }, None).is_err());
        assert!(analyze_rgba_region(&rgba[..10], 300, 300, RegionRect { x: 0, y: 0, width: 1, height: 1 }, None).is_err());
    }

    #[test]
    fn visual_record_round_trips() {
        let rec = record_with_bg(Some("transparent"), Some(0.0));
        let json = serde_json::to_string(&rec).unwrap();
        let back: VisualStateRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(back, rec);
    }
}
