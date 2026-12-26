use super::*;
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct ShapeStyle {
    /// Fill color in RGBA. Defaults to the preview's `#808080` fallback.
    pub fill: [u8; 4],
    /// Border radius as a fraction (0..1) of half the smaller rect dimension.
    /// 0 = square corners.
    pub border_radius_norm: f64,
}

/// Parse a `#RRGGBB` or `#RRGGBBAA` hex color string into RGBA.
pub fn parse_hex_color(hex: &str) -> Option<[u8; 4]> {
    let hex = hex.trim_start_matches('#');
    let parse = |s: &str| u8::from_str_radix(s, 16).ok();
    match hex.len() {
        6 => Some([
            parse(&hex[0..2])?,
            parse(&hex[2..4])?,
            parse(&hex[4..6])?,
            255,
        ]),
        8 => Some([
            parse(&hex[0..2])?,
            parse(&hex[2..4])?,
            parse(&hex[4..6])?,
            parse(&hex[6..8])?,
        ]),
        _ => None,
    }
}

#[derive(Clone)]
pub struct EvaluatedTransform {
    pub x: f64,
    pub y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotate: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub width: f64,
    pub height: f64,
    pub flip_x: bool,
    pub flip_y: bool,
}

#[derive(Clone)]
pub struct EvaluatedCompositing {
    pub opacity: f64,
    pub blend_mode: BlendMode,
    pub blend_mode_param: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum BlendMode {
    Normal,
    Dissolve,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    // Premiere 27 — subtractive/additive/complex/difference extensions
    LinearBurn,
    DarkerColor,
    LinearDodge,
    LighterColor,
    VividLight,
    LinearLight,
    PinLight,
    HardMix,
    Subtract,
    Divide,
}

/// Technology family — classifies where an effect runs in the pipeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TechnologyFamily {
    /// CPU-native Rust implementation (current renderer)
    Native,
    /// CSS filter equivalent (brightness, contrast, blur, etc.)
    CssFilter,
    /// WebGL/GPU shader effect
    WebGl,
    /// GPU compute shader effect
    GpuCompute,
}

impl TechnologyFamily {
    pub fn classify(kind: &str) -> Self {
        match kind {
            // CSS filter equivalents — implemented natively but conceptually CSS filters
            "brightness" | "contrast" | "saturate" | "saturation" | "hue-rotate" | "sepia"
            | "grayscale" | "invert" | "blur" | "gaussian-blur" => TechnologyFamily::CssFilter,
            // GPU-class effects — currently run on CPU but belong in GPU pipeline
            "sharpen"
            | "unsharp-mask"
            | "camera-blur"
            | "directional-blur"
            | "reduce-interlace-flicker" => TechnologyFamily::GpuCompute,
            // Color grading — native matrix ops
            "tint"
            | "color-balance"
            | "extract"
            | "ocx-color-grade"
            | "asc-cdl"
            | "brightness-contrast"
            | "levels"
            | "procamp"
            | "posterize"
            | "video-limiter"
            | "lighting-effects"
            | "glow" => TechnologyFamily::Native,
            // Post-process / compositing-level
            "drop-shadow" | "offset" | "basic-3d" | "flip" => TechnologyFamily::Native,
            _ => TechnologyFamily::Native,
        }
    }
}

/// Pipeline stage — where an effect applies in the canonical render order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum PipelineStage {
    /// Applied BEFORE crop (GPU effects, inner CSS filter)
    PreCrop = 0,
    /// Applied AFTER crop (legacy CSS filter on outer element)
    PostCrop = 1,
    /// Transform-level operations (flip, offset)
    TransformSpace = 2,
    /// Compositing-level (drop-shadow, etc.)
    Compositing = 3,
}

impl PipelineStage {
    pub fn for_effect(kind: &str) -> Self {
        match kind {
            // All CSS filter effects run in the filter pipeline (pre-crop for inner div)
            "brightness"
            | "contrast"
            | "saturate"
            | "saturation"
            | "hue-rotate"
            | "sepia"
            | "grayscale"
            | "invert"
            | "blur"
            | "gaussian-blur"
            | "sharpen"
            | "unsharp-mask"
            | "camera-blur"
            | "directional-blur"
            | "reduce-interlace-flicker"
            | "tint"
            | "color-balance"
            | "extract"
            | "ocx-color-grade"
            | "asc-cdl"
            | "brightness-contrast"
            | "levels"
            | "procamp"
            | "posterize"
            | "video-limiter"
            | "lighting-effects"
            | "glow" => PipelineStage::PreCrop,
            // Transform-space effects
            "flip" | "offset" | "basic-3d" => PipelineStage::TransformSpace,
            // Compositing effects
            "drop-shadow" => PipelineStage::Compositing,
            _ => PipelineStage::PreCrop,
        }
    }
}

/// Canonical effect parameters in factor space (1.0 = identity).
///
/// This is the single contract consumed by BOTH the CPU and GPU renderers.
/// The evaluation layer normalizes browser-space UI values (percentages,
/// pixel radii, etc.) into this struct exactly once, so renderers never
/// parse browser JSON keys themselves.

#[derive(Clone)]
pub struct EvaluatedEffect {
    pub effect_id: String,
    pub kind: String,
    pub params: EffectParams,
    /// Authored string for text effects (`simple-text` content). Empty for
    /// every other kind. Strings cannot ride `EffectParams` (Copy+f64 map),
    /// so they travel here, filled by evaluation from the effect bag.
    pub text: String,
    pub order: u32,
    pub technology_family: TechnologyFamily,
    pub pipeline_stage: PipelineStage,
    /// Canonical effect masks (`params.effectMasks`, same schema as clip
    /// opacity masks). Empty = no masking (pipeline unchanged).
    /// Semantic contract: mask = spatial selector for the effect —
    /// `output = input * (1 - coverage) + effect(input) * coverage`.
    pub masks: Vec<Mask>,
}
