//! WGSL fragment shader generator for GPU effects.

use super::super::*;

/// Kinds with a shader arm in this file. Single source of truth for the WGSL
/// validation test and the public `has_shader_for` coverage query.
pub const LEGACY_SHADER_KINDS: &[&str] = &[
    "brightness", "contrast", "saturate", "saturation", "hue-rotate", "sepia",
    "grayscale", "invert", "tint", "blur", "gaussian-blur", "sharpen", "color-balance",
    "extract", "ocx-color-grade", "asc-cdl", "brightness-contrast", "levels", "procamp",
    "posterize", "video-limiter", "lighting-effects", "glow", "camera-blur",
    "directional-blur", "unsharp-mask", "reduce-interlace-flicker", "lens-distortion",
    "magnify", "mirror", "offset", "spherize", "turbulent-displace", "twirl",
    "wave-warp", "ocx-fx-tempest-shake", "ocx-fx-alpha-regal", "ocx-fx-velvet-blur", "ocx-fx-noir-vignette",
    "ocx-fx-marble-mosaic", "ocx-fx-arched-crop", "ocx-fx-gilded-stroke", "ocx-fx-regal-shadow",
    "ocx-fx-echo-halo", "ocx-fx-halo-edge", "ocx-fx-prism-split", "ocx-fx-bokeh-velvet",
    "ocx-fx-velvet-focus", "ocx-fx-diamond-glint", "ocx-fx-aurora-leaks", "ocx-fx-celestial-rays",
    "ocx-fx-stardust-glow",
];

impl RenderGraphExecutor {
    /// FP16 variant of [`Self::effect_fragment_shader`]: same effect math in
    /// byte/display space, but the input is a linear premultiplied
    /// `Rgba16Float` texture. Only the `sample_byte` / `emit_byte` helpers are
    /// swapped so every qualified effect body is reused verbatim.
    pub(crate) fn fp16_effect_fragment_shader(effect: &EffectOp) -> Result<String> {
        const RGBA8_SAMPLE: &str = "fn sample_byte(uv: vec2<f32>) -> vec4<f32> {\n    let s = textureSample(input_texture, input_sampler, uv);\n    return vec4(linear_to_srgb(s.r), linear_to_srgb(s.g), linear_to_srgb(s.b), s.a);\n}";
        const FP16_SAMPLE: &str = "fn sample_byte(uv: vec2<f32>) -> vec4<f32> {\n    let s = textureSample(input_texture, input_sampler, uv);\n    let straight = select(vec3<f32>(0.0), s.rgb / max(s.a, 0.000001), s.a > 0.000001);\n    return vec4(linear_to_srgb(straight.r), linear_to_srgb(straight.g), linear_to_srgb(straight.b), s.a);\n}";
        const RGBA8_EMIT: &str = "fn emit_byte(rgb: vec3<f32>, a: f32) -> vec4<f32> {\n    return vec4(srgb_to_linear(rgb.r), srgb_to_linear(rgb.g), srgb_to_linear(rgb.b), a);\n}";
        const FP16_EMIT: &str = "fn emit_byte(rgb: vec3<f32>, a: f32) -> vec4<f32> {\n    let aa = clamp(a, 0.0, 1.0);\n    return vec4(srgb_to_linear(rgb.r) * aa, srgb_to_linear(rgb.g) * aa, srgb_to_linear(rgb.b) * aa, aa);\n}";
        let source = Self::effect_fragment_shader(effect)?;
        if !source.contains(RGBA8_SAMPLE) || !source.contains(RGBA8_EMIT) {
            anyhow::bail!(
                "effect '{}' cannot be compiled for FP16: byte-space helpers missing",
                effect.kind
            );
        }
        Ok(source
            .replacen(RGBA8_SAMPLE, FP16_SAMPLE, 1)
            .replacen(RGBA8_EMIT, FP16_EMIT, 1))
    }

    pub(crate) fn effect_fragment_shader(effect: &EffectOp) -> Result<String> {
        let header = r"
@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var input_sampler: sampler;

struct EffectParams {
    p0: f32, p1: f32, p2: f32, p3: f32,
    p4: f32, p5: f32, p6: f32, p7: f32,
    p8: f32, p9: f32, p10: f32, p11: f32,
    p12: f32, p13: f32, p14: f32, p15: f32,
    p16: f32, p17: f32, p18: f32, p19: f32,
    // ── Lumetri Phase B extension (packed vec4s, 976 bytes total) ──
    l_wheel_s: vec4<f32>,    // 80: shadows RGB + pad
    l_wheel_m: vec4<f32>,    // 96: midtones RGB + pad
    l_wheel_h: vec4<f32>,    // 112: highlights RGB + pad
    l_creative: vec4<f32>,   // 128: creativeSat, vibrance, fadedFilm, sharpen
    l_tint_a: vec4<f32>,     // 144: shadowTint RGB + pad
    l_tint_b: vec4<f32>,     // 160: highlightTint RGB + pad
    l_vig_a: vec4<f32>,      // 176: tintBalance, vigEnabled, vigInvert, vigAmount
    l_vig_b: vec4<f32>,      // 192: vigMid, vigRound, vigFeather, hslEnabled
    l_hsl_a: vec4<f32>,      // 208: hslInvert, hslSharpen, hueMin, hueMax
    l_hsl_b: vec4<f32>,      // 224: satMin, satMax, lumMin, lumMax
    l_hsl_color: vec4<f32>,  // 240: color RGB, hslSaturation
    l_hsl_c: vec4<f32>,      // 256: hslContrast, hslTemperature, hslTint, hslDenoise
    l_hsl_d: vec4<f32>,      // 272: hslBlur + pad
    l_rgb_counts: vec4<f32>, // 288: rgb curve counts (master, red, green, blue)
    l_rgb_pts: array<vec4<f32>, 16>, // 304: 4 ch × 8 pts × (x,y) as vec4 pairs
    l_hs_counts: vec4<f32>,  // 560: hueVsSat, hueVsHue, hueVsLuma, lumaVsSat
    l_hs_counts2: vec4<f32>, // 576: satVsSat + pad
    l_hs_pts: array<vec4<f32>, 25>, // 592: 5 curves × 10 pts × (x,y) as vec4 pairs
};
@group(0) @binding(2) var<uniform> params: EffectParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn srgb_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn linear_to_srgb(c: f32) -> f32 {
    if (c <= 0.0031308) {
        return c * 12.92;
    }
    return 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}

// Rgba8UnormSrgb textures auto-decode sRGB->linear on textureSample. Effects
// operate on the stored display values (byte space), matching the CPU renderer
// and the browser preview, so re-encode the sample to recover them.
fn sample_byte(uv: vec2<f32>) -> vec4<f32> {
    let s = textureSample(input_texture, input_sampler, uv);
    return vec4(linear_to_srgb(s.r), linear_to_srgb(s.g), linear_to_srgb(s.b), s.a);
}

// The effect result is in byte space; pre-decode so the sRGB render target
// store reproduces the exact byte values.
fn emit_byte(rgb: vec3<f32>, a: f32) -> vec4<f32> {
    return vec4(srgb_to_linear(rgb.r), srgb_to_linear(rgb.g), srgb_to_linear(rgb.b), a);
}

@fragment
fn fs_effect(input: VertexOutput) -> @location(0) vec4<f32> {
";

        let body = match effect.kind.as_str() {
            "brightness" => {
                r"
    let c = sample_byte(input.uv);
    let amount = params.p0;
    return emit_byte(clamp(c.rgb * amount, vec3(0.0), vec3(1.0)), c.a);
"
            }
            "contrast" => {
                r"
    let c = sample_byte(input.uv);
    let amount = params.p0;
    let midpoint = vec3(0.5);
    return emit_byte(clamp(midpoint + (c.rgb - midpoint) * amount, vec3(0.0), vec3(1.0)), c.a);
"
            }
            "saturate" | "saturation" => {
                r"
    let c = sample_byte(input.uv);
    let amount = params.p0;
    let gray = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    return emit_byte(clamp(mix(vec3(gray), c.rgb, amount), vec3(0.0), vec3(1.0)), c.a);
"
            }
            "hue-rotate" => {
                r"
    let c = sample_byte(input.uv);
    let angle = params.p0 * 3.14159265 / 180.0;
    let cos_a = cos(angle);
    let sin_a = sin(angle);
    let hue_mat = mat3x3(
        vec3(0.213, 0.715, 0.072),
        vec3(0.213, 0.715, 0.072),
        vec3(0.213, 0.715, 0.072)
    ) + cos_a * mat3x3(
        vec3(0.787, -0.715, -0.072),
        vec3(-0.213, 0.285, -0.072),
        vec3(-0.213, -0.715, 0.928)
    ) + sin_a * mat3x3(
        vec3(-0.213, -0.715, 0.928),
        vec3(0.143, 0.140, -0.283),
        vec3(-0.787, 0.715, 0.072)
    );
    let rotated = c.rgb * hue_mat;
    return emit_byte(clamp(rotated, vec3(0.0), vec3(1.0)), c.a);
"
            }
            "sepia" => {
                r"
    let c = sample_byte(input.uv);
    let amount = params.p0;
    let sepia = vec3(
        dot(c.rgb, vec3(0.393, 0.769, 0.189)),
        dot(c.rgb, vec3(0.349, 0.686, 0.168)),
        dot(c.rgb, vec3(0.272, 0.534, 0.131))
    );
    return emit_byte(clamp(mix(c.rgb, sepia, amount), vec3(0.0), vec3(1.0)), c.a);
"
            }
            "grayscale" => {
                r"
    let c = sample_byte(input.uv);
    let amount = params.p0;
    let gray = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    return emit_byte(mix(c.rgb, vec3(gray), amount), c.a);
"
            }
            "invert" => {
                r"
    let c = sample_byte(input.uv);
    let amount = params.p0;
    return emit_byte(mix(c.rgb, vec3(1.0) - c.rgb, amount), c.a);
"
            }
            "tint" => {
                r"
    let c = sample_byte(input.uv);
    // Duotone mapping identical to the browser preview (applyTintEffect):
    // luminance 0 -> tintBlack, luminance 1 -> tintWhite, blended by amount.
    let tint_black = vec3(params.p0, params.p1, params.p2);
    let tint_white = vec3(params.p3, params.p4, params.p5);
    let amount = params.p6;
    let l = dot(c.rgb, vec3(0.299, 0.587, 0.114));
    let tinted = mix(tint_black, tint_white, l);
    return emit_byte(mix(c.rgb, tinted, amount), c.a);
"
            }
            "blur" | "gaussian-blur" => {
                r"
    // Ported 1:1 from the preview's applyGaussianBlur (gpu-video-wrapper.tsx).
    // True-PSF kernel: weights come from the tap's ACTUAL texel distance
    // (d = |offset| * spacing), spacing = max(0.5, sigma/2) keeps >= 2 taps per
    // sigma so the lattice never undersamples the image (the old index-weighted
    // lattice spaced taps sigma texels apart -> moire/net at full resolution),
    // and the span ±3*sigma captures 99.7% of the distribution.
    let radius = params.p0;
    let dims = params.p1;
    let repeat_edge = params.p2 > 0.5;
    let tex_size = vec2<f32>(textureDimensions(input_texture));
    let texel = 1.0 / tex_size;
    if (radius < 0.001) {
        let c0 = sample_byte(input.uv);
        return emit_byte(c0.rgb, c0.a);
    }
    let sigma = max(0.5, radius * 0.15);
    let spacing = max(0.5, sigma * 0.5);
    let taps = clamp(ceil(sigma * 3.0 / spacing), 1.0, 15.0);
    let horizontal_only = dims > 0.5 && dims < 1.5;
    let vertical_only = dims > 1.5;
    // One-axis passes bound the empty axis to zero: the separable split runs
    // this shader twice, and iterating the 31x31 lattice with `continue` for
    // every off-axis tap wasted ~30x the loop iterations per fragment.
    var x_min = -taps;
    var x_max = taps;
    var y_min = -taps;
    var y_max = taps;
    if (horizontal_only) { y_min = 0.0; y_max = 0.0; }
    if (vertical_only) { x_min = 0.0; x_max = 0.0; }
    var sum = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var total = 0.0;
    for (var y = y_min; y <= y_max; y += 1.0) {
        for (var x = x_min; x <= x_max; x += 1.0) {
            let d2 = (x * x + y * y) * spacing * spacing;
            let w = exp(-d2 / (2.0 * sigma * sigma));
            let sample_uv = input.uv + vec2<f32>(x, y) * texel * spacing;
            var take = true;
            var uv2 = sample_uv;
            if (repeat_edge) {
                uv2 = clamp(sample_uv, vec2<f32>(0.0), vec2<f32>(1.0));
            } else if (sample_uv.x < 0.0 || sample_uv.x > 1.0 || sample_uv.y < 0.0 || sample_uv.y > 1.0) {
                take = false;
            }
            if (take) {
                // Alpha averages too: text/overlay textures carry their edges
                // in alpha, and CSS blur softens the composited element.
                sum = sum + sample_byte(uv2) * w;
                total = total + w;
            }
        }
    }
    let tw = max(total, 0.001);
    return emit_byte(sum.rgb / tw, sum.a / tw);
"
            }
            "sharpen" => {
                r"
    // Ported 1:1 from the preview's standalone sharpen: 2-texel Laplacian,
    // amount = sharpenAmount * 0.1 (canonical sharpen is sharpenAmount/100,
    // so the preview scale is sharpen * 10 * 0.1 = sharpen).
    let tex_size = vec2<f32>(textureDimensions(input_texture));
    let texel = 1.0 / tex_size;
    let c = sample_byte(input.uv);
    let l = sample_byte(input.uv - vec2(texel.x * 2.0, 0.0));
    let r = sample_byte(input.uv + vec2(texel.x * 2.0, 0.0));
    let t = sample_byte(input.uv - vec2(0.0, texel.y * 2.0));
    let b = sample_byte(input.uv + vec2(0.0, texel.y * 2.0));
    let laplacian = c.rgb - (l.rgb + r.rgb + t.rgb + b.rgb) * 0.25;
    let amount = params.p0 * 10.0;
    return emit_byte(clamp(c.rgb + laplacian * amount, vec3(0.0), vec3(1.0)), c.a);
"
            }
            "color-balance" => {
                r"
    // Ported 1:1 from the preview's color-balance section: smoothstep tonal
    // masks (Rec.709 luma), normalized weights, additive offsets in -1..1.
    let c = sample_byte(input.uv);
    let shadow_off = vec3(params.p0, params.p1, params.p2);
    let midtone_off = vec3(params.p3, params.p4, params.p5);
    let highlight_off = vec3(params.p6, params.p7, params.p8);
    let luma = dot(c.rgb, vec3(0.2126, 0.7152, 0.0722));
    var shadow_mask = 1.0 - smoothstep(0.18, 0.45, luma);
    var highlight_mask = smoothstep(0.55, 0.82, luma);
    var midtone_mask = smoothstep(0.20, 0.45, luma) * (1.0 - smoothstep(0.55, 0.80, luma));
    let total_weight = shadow_mask + midtone_mask + highlight_mask + 1e-6;
    shadow_mask = shadow_mask / total_weight;
    midtone_mask = midtone_mask / total_weight;
    highlight_mask = highlight_mask / total_weight;
    let out = c.rgb + shadow_off * shadow_mask + midtone_off * midtone_mask + highlight_off * highlight_mask;
    return emit_byte(clamp(out, vec3(0.0), vec3(1.0)), c.a);
"
            }
            "extract" => {
                r"
    let c = sample_byte(input.uv);
    let black_input = params.p0;
    let white_input = params.p1;
    let softness = params.p2;
    let inv = params.p3;
    let b = clamp(black_input / 255.0, 0.0, 1.0);
    let w = clamp(white_input / 255.0, 0.0, 1.0);
    let s = clamp(softness / 200.0, 0.0, 0.5);
    let l = (0.299 * c.r + 0.587 * c.g + 0.114 * c.b);
    let low_edge0 = b - s; let low_edge1 = b + s;
    let t1 = clamp((l - low_edge0) / (low_edge1 - low_edge0), 0.0, 1.0);
    let low_mask = t1 * t1 * (3.0 - 2.0 * t1);
    let high_edge0 = w - s; let high_edge1 = w + s;
    let t2 = clamp((l - high_edge0) / (high_edge1 - high_edge0), 0.0, 1.0);
    let high_mask = 1.0 - t2 * t2 * (3.0 - 2.0 * t2);
    let alpha = select(low_mask * high_mask, 1.0 - low_mask * high_mask, inv > 0.5);
    let out = l * alpha;
    return emit_byte(vec3(out), c.a);
"
            }
            "ocx-color-grade" => {
                r"
    // ═══ Lumetri Color — full per-clip pipeline (preview order) ═══
    // Ported 1:1 from gpu-video-wrapper.tsx: temp → tint → exposure →
    // contrast → saturation → RGB curves → hue/sat curves → creative look →
    // creative sharpen → color wheels → tonal (blacks/shadows/highlights/whites) →
    // creative → HSL secondary → vignette. `lum0` is the luma captured
    // BEFORE grading; the preview uses it for the saturation mixes and all
    // tonal/tint masks.
    let c = sample_byte(input.uv);
    var rgb = c.rgb;
    let lum0 = dot(rgb, vec3(0.2126, 0.7152, 0.0722));

    // ── Basic: white balance ──
    if (params.p7 != 0.0) {
        rgb.r = clamp(rgb.r + params.p7 * 0.0008, 0.0, 1.0);
        rgb.b = clamp(rgb.b - params.p7 * 0.001, 0.0, 1.0);
    }
    if (params.p8 != 0.0) {
        let tint_shift = params.p8 * 0.0004;
        rgb = clamp(vec3<f32>(rgb.r - tint_shift, rgb.g + tint_shift * 2.0, rgb.b - tint_shift), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    // ── Basic: light ──
    if (params.p0 != 0.0) {
        rgb = rgb * (1.0 + params.p0 * 0.05);
    }
    if (params.p1 != 0.0) {
        rgb = (rgb - vec3<f32>(0.5, 0.5, 0.5)) * (1.0 + params.p1 * 0.0004) + vec3<f32>(0.5, 0.5, 0.5);
    }
    // ── Basic: saturation (mix against pre-grading luma) ──
    rgb = vec3<f32>(lum0) + (rgb - vec3<f32>(lum0)) * params.p6;

    // ── RGB curves (monotone cubic, adopted from ner_color) ──
    if (params.l_rgb_counts.x > 0.5) {
        rgb.r = lc_rgb_curve(params.l_rgb_pts[0], params.l_rgb_pts[1], params.l_rgb_pts[2], params.l_rgb_pts[3], params.l_rgb_counts.x, rgb.r);
        rgb.g = lc_rgb_curve(params.l_rgb_pts[0], params.l_rgb_pts[1], params.l_rgb_pts[2], params.l_rgb_pts[3], params.l_rgb_counts.x, rgb.g);
        rgb.b = lc_rgb_curve(params.l_rgb_pts[0], params.l_rgb_pts[1], params.l_rgb_pts[2], params.l_rgb_pts[3], params.l_rgb_counts.x, rgb.b);
    }
    if (params.l_rgb_counts.y > 0.5) {
        rgb.r = lc_rgb_curve(params.l_rgb_pts[4], params.l_rgb_pts[5], params.l_rgb_pts[6], params.l_rgb_pts[7], params.l_rgb_counts.y, rgb.r);
    }
    if (params.l_rgb_counts.z > 0.5) {
        rgb.g = lc_rgb_curve(params.l_rgb_pts[8], params.l_rgb_pts[9], params.l_rgb_pts[10], params.l_rgb_pts[11], params.l_rgb_counts.z, rgb.g);
    }
    if (params.l_rgb_counts.w > 0.5) {
        rgb.b = lc_rgb_curve(params.l_rgb_pts[12], params.l_rgb_pts[13], params.l_rgb_pts[14], params.l_rgb_pts[15], params.l_rgb_counts.w, rgb.b);
    }

    // ── Hue/Saturation curves (all 5 types, preview quirks included) ──
    let hs0 = params.l_hs_counts.x;
    let hs1 = params.l_hs_counts.y;
    let hs2 = params.l_hs_counts.z;
    let hs3 = params.l_hs_counts.w;
    let hs4 = params.l_hs_counts2.x;
    if (hs0 > 0.5 || hs1 > 0.5 || hs2 > 0.5 || hs3 > 0.5 || hs4 > 0.5) {
        let hsl = lc_rgb2hsl(rgb);
        if (hsl.z >= 0.01) {
            let hue = hsl.x * 255.0;
            var sat_in = hsl.y;
            var luma_h = hsl.z;
            var hue_out = hsl.x;
            // 0: hueVsSat — S_out = S_in × f(H), red-damped.
            if (hs0 > 0.5) {
                let fh = lc_hs_hue(params.l_hs_pts[0], params.l_hs_pts[1], params.l_hs_pts[2], params.l_hs_pts[3], params.l_hs_pts[4], hs0, hue);
                var multiplier = clamp(1.0 + ((fh - 128.0) / 64.0), 0.0, 3.0);
                if ((hue < 30.0) || (hue > 225.0)) {
                    multiplier = mix(1.0, multiplier, 0.3);
                }
                sat_in = clamp(sat_in * multiplier, 0.0, 1.0);
            }
            // 1: hueVsHue — H_out = H_in + offset, red-damped.
            if (hs1 > 0.5) {
                let offset = lc_hs_hue(params.l_hs_pts[5], params.l_hs_pts[6], params.l_hs_pts[7], params.l_hs_pts[8], params.l_hs_pts[9], hs1, hue);
                var hue_shift = (offset - 128.0) / 255.0 * 0.6;
                if ((hue < 30.0) || (hue > 225.0)) {
                    hue_shift = hue_shift * 0.3;
                }
                hue_out = (hue_out + hue_shift + 1.0) % 1.0;
            }
            // 2: hueVsLuma — luma shift weighted by circular hue proximity.
            if (hs2 > 0.5) {
                let offset = clamp(lc_hs_linear(params.l_hs_pts[10], params.l_hs_pts[11], params.l_hs_pts[12], params.l_hs_pts[13], params.l_hs_pts[14], hs2, hue), 0.0, 255.0);
                let luma_shift = (offset - 128.0) / 255.0 * 1.0;
                let hue_weight = lc_hue_weight(params.l_hs_pts[10], params.l_hs_pts[11], params.l_hs_pts[12], params.l_hs_pts[13], params.l_hs_pts[14], hs2, hue);
                luma_h = clamp(luma_h + luma_shift * hue_weight, 0.0, 1.0);
            }
            // 3: lumaVsSat — S_out = S_in × f(L).
            if (hs3 > 0.5) {
                let fl = lc_hs_linear(params.l_hs_pts[15], params.l_hs_pts[16], params.l_hs_pts[17], params.l_hs_pts[18], params.l_hs_pts[19], hs3, luma_h * 255.0);
                let multiplier = clamp(0.5 + (fl / 255.0) * 1.0, 0.25, 1.5);
                sat_in = clamp(sat_in * multiplier, 0.0, 1.0);
            }
            // 4: satVsSat — S_out = S_in × f(S).
            if (hs4 > 0.5) {
                let fs = lc_hs_linear(params.l_hs_pts[20], params.l_hs_pts[21], params.l_hs_pts[22], params.l_hs_pts[23], params.l_hs_pts[24], hs4, sat_in * 255.0);
                let multiplier = clamp(0.5 + (fs / 255.0) * 1.0, 0.25, 1.5);
                sat_in = clamp(sat_in * multiplier, 0.0, 1.0);
            }
            rgb = clamp(lc_hsl2rgb(vec3<f32>(hue_out, sat_in, luma_h)), vec3<f32>(0.0), vec3<f32>(1.0));
        }
    }

    // ── Creative Look (after curves, before the remaining creative passes) ──
    // Selector and intensity occupy l_hsl_d.z / l_hsl_d.w (params 70/71).
    if (params.l_hsl_d.z > 0.5) {
        rgb = lc_apply_look(params.l_hsl_d.z, params.l_hsl_d.w, rgb);
    }

    // ── Creative: sharpen (2-texel Laplacian, amount × 0.1) ──
    if (params.l_creative.w > 0.0) {
        let tex_size = vec2<f32>(textureDimensions(input_texture));
        let texel = 1.0 / tex_size;
        let sl = sample_byte(input.uv - vec2<f32>(texel.x * 2.0, 0.0)).rgb;
        let sr = sample_byte(input.uv + vec2<f32>(texel.x * 2.0, 0.0)).rgb;
        let st = sample_byte(input.uv - vec2<f32>(0.0, texel.y * 2.0)).rgb;
        let sb = sample_byte(input.uv + vec2<f32>(0.0, texel.y * 2.0)).rgb;
        let lap = rgb - (sl + sr + st + sb) * 0.25;
        rgb = clamp(rgb + lap * (params.l_creative.w * 0.1), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // ── Color wheels: luma-preserving chroma bias ──
    if (params.l_wheel_s.x != 0.0 || params.l_wheel_s.y != 0.0 || params.l_wheel_s.z != 0.0 ||
        params.l_wheel_m.x != 0.0 || params.l_wheel_m.y != 0.0 || params.l_wheel_m.z != 0.0 ||
        params.l_wheel_h.x != 0.0 || params.l_wheel_h.y != 0.0 || params.l_wheel_h.z != 0.0) {
        let y_w = dot(rgb, vec3(0.2126, 0.7152, 0.0722));
        let c_w = rgb - vec3<f32>(y_w);
        var ws = 1.0 - smoothstep(0.25, 0.45, y_w);
        var wh = smoothstep(0.55, 0.75, y_w);
        var wm = max(1.0 - ws - wh, 0.0);
        let weight_sum = ws + wm + wh + 1e-6;
        ws = ws / weight_sum;
        wm = wm / weight_sum;
        wh = wh / weight_sum;
        var bias_s = params.l_wheel_s.xyz * 0.01;
        var bias_m = params.l_wheel_m.xyz * 0.01;
        var bias_h = params.l_wheel_h.xyz * 0.01;
        bias_s = bias_s - vec3<f32>(dot(bias_s, vec3(0.2126, 0.7152, 0.0722)));
        bias_m = bias_m - vec3<f32>(dot(bias_m, vec3(0.2126, 0.7152, 0.0722)));
        bias_h = bias_h - vec3<f32>(dot(bias_h, vec3(0.2126, 0.7152, 0.0722)));
        bias_s = clamp(bias_s, vec3<f32>(-0.5), vec3<f32>(0.5));
        bias_m = clamp(bias_m, vec3<f32>(-0.5), vec3<f32>(0.5));
        bias_h = clamp(bias_h, vec3<f32>(-0.5), vec3<f32>(0.5));
        rgb = vec3<f32>(y_w) + (c_w + ws * bias_s + wm * bias_m + wh * bias_h);
        rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // ── Tonal range (masks use the PRE-grading luma, like the preview) ──
    let black_mask = 1.0 - smoothstep(0.0, 0.2, lum0);
    if (params.p5 != 0.0) {
        rgb = rgb + vec3<f32>(params.p5 * 0.01) * black_mask;
    }
    let shadow_mask = 1.0 - smoothstep(0.0, 0.5, lum0);
    if (params.p3 != 0.0) {
        rgb = rgb * (1.0 + params.p3 * 0.03 * shadow_mask);
    }
    let highlight_mask = smoothstep(0.4, 1.0, lum0);
    if (params.p2 != 0.0) {
        rgb = rgb * (1.0 + params.p2 * 0.005 * highlight_mask);
    }
    let white_mask = smoothstep(0.8, 1.0, lum0);
    if (params.p4 != 0.0) {
        rgb = rgb + vec3<f32>(params.p4 * 0.01) * white_mask;
    }

    // ── Creative: saturation / tints / vibrance / faded film ──
    if (params.l_creative.x != 100.0) {
        let csat = clamp(params.l_creative.x / 100.0, 0.0, 2.0);
        rgb = mix(vec3<f32>(lum0), rgb, csat);
    }
    var shadow_weight = 1.0;
    var highlight_weight = 1.0;
    if (params.l_vig_a.x != 0.0) {
        let balance = params.l_vig_a.x / 100.0;
        if (balance < 0.0) {
            shadow_weight = 1.0 + abs(balance);
            highlight_weight = 1.0 - abs(balance) * 0.5;
        } else {
            highlight_weight = 1.0 + abs(balance);
            shadow_weight = 1.0 - abs(balance) * 0.5;
        }
    }
    if (params.l_tint_a.x != 0.0 || params.l_tint_a.y != 0.0 || params.l_tint_a.z != 0.0) {
        let st_mask = (1.0 - lum0) * 0.9 * shadow_weight;
        let tint_color = vec3<f32>(
            -params.l_tint_a.x * 0.004 + params.l_tint_a.z * 0.002,
            params.l_tint_a.x * 0.004 - params.l_tint_a.y * 0.004,
            params.l_tint_a.y * 0.004 - params.l_tint_a.z * 0.002,
        );
        rgb = rgb + tint_color * st_mask;
    }
    if (params.l_tint_b.x != 0.0 || params.l_tint_b.y != 0.0 || params.l_tint_b.z != 0.0) {
        let ht_mask = lum0 * 0.9 * highlight_weight;
        let tint_color = vec3<f32>(
            -params.l_tint_b.x * 0.004 + params.l_tint_b.z * 0.002,
            params.l_tint_b.x * 0.004 - params.l_tint_b.y * 0.004,
            params.l_tint_b.y * 0.004 - params.l_tint_b.z * 0.002,
        );
        rgb = rgb + tint_color * ht_mask;
    }
    if (params.l_creative.y != 0.0) {
        let pixel_sat = abs(rgb.r - lum0) + abs(rgb.g - lum0) + abs(rgb.b - lum0);
        let vibrance_amount = params.l_creative.y * 0.01;
        let selective_boost = vibrance_amount * (1.0 - clamp(pixel_sat * 2.0, 0.0, 1.0));
        rgb = rgb + (rgb - vec3<f32>(lum0)) * selective_boost;
    }
    if (params.l_creative.z != 0.0) {
        let fade = params.l_creative.z * 0.001;
        rgb = rgb + vec3<f32>(fade * 0.08);
        rgb = (rgb - vec3<f32>(0.5)) * (1.0 - fade * 0.4) + vec3<f32>(0.5);
    }

    // ── HSL Secondary: key mask + correction (export applies corrections;
    // the preview's Show-Mask visualizations are editor-only) ──
    if (params.l_vig_b.w > 0.5) {
        var mask = lc_hsl_key_mask(input.uv, params.l_hsl_a.z, params.l_hsl_a.w, params.l_hsl_b.x, params.l_hsl_b.y, params.l_hsl_b.z, params.l_hsl_b.w, params.l_hsl_d.y);
        let total_r = min(floor(params.l_hsl_c.w * 0.25) + floor(params.l_hsl_d.x * 0.25), 25.0);
        if (total_r > 0.5) {
            mask = lc_hsl_cleaned_mask(input.uv, total_r, params.l_hsl_a.z, params.l_hsl_a.w, params.l_hsl_b.x, params.l_hsl_b.y, params.l_hsl_b.z, params.l_hsl_b.w, params.l_hsl_d.y);
        }
        let effective_mask = select(mask, 1.0 - mask, params.l_hsl_a.x > 0.5);
        if (mask > 0.001) {
            let hsl = lc_rgb2hsl(rgb);
            let pix_h = hsl.x;
            let pix_s = hsl.y;
            let pix_l = hsl.z;
            var corrected = rgb;
            // Color wheel: hue rotation driven by the (R-G) diff.
            if (params.l_hsl_color.x != 0.0 || params.l_hsl_color.y != 0.0 || params.l_hsl_color.z != 0.0) {
                let hue_shift = (params.l_hsl_color.x - params.l_hsl_color.y) * 0.005;
                let h_new = fract(pix_h + hue_shift + 1.0);
                corrected = lc_hsl2rgb(vec3<f32>(h_new, pix_s, pix_l));
            }
            if (params.l_hsl_color.w != 0.0) {
                let sat_gray = dot(corrected, vec3(0.2126, 0.7152, 0.0722));
                let sat_k = 1.0 + params.l_hsl_color.w * 0.015;
                corrected = mix(vec3<f32>(sat_gray), corrected, sat_k);
            }
            if (params.l_hsl_c.x != 0.0) {
                corrected = (corrected - vec3<f32>(0.5)) * (1.0 + params.l_hsl_c.x * 0.015) + vec3<f32>(0.5);
            }
            if (params.l_hsl_c.y != 0.0) {
                let temp_k = params.l_hsl_c.y * 0.008;
                corrected.r += temp_k * (1.0 - corrected.r);
                corrected.b -= temp_k * (1.0 - corrected.b);
            }
            if (params.l_hsl_c.z != 0.0) {
                let tint_k = params.l_hsl_c.z * 0.006;
                corrected.g -= tint_k * (1.0 - corrected.g);
                corrected.r += tint_k * 0.5 * (1.0 - corrected.r);
                corrected.b += tint_k * 0.5 * (1.0 - corrected.b);
            }
            if (params.l_hsl_a.y > 0.5) {
                let tex_size = vec2<f32>(textureDimensions(input_texture));
                let px = 1.0 / tex_size;
                var blur = vec3<f32>(0.0);
                blur = blur + sample_byte(input.uv + vec2<f32>(-px.x, -px.y)).rgb;
                blur = blur + sample_byte(input.uv + vec2<f32>(0.0, -px.y)).rgb;
                blur = blur + sample_byte(input.uv + vec2<f32>(px.x, -px.y)).rgb;
                blur = blur + sample_byte(input.uv + vec2<f32>(-px.x, 0.0)).rgb;
                blur = blur + sample_byte(input.uv).rgb * 4.0;
                blur = blur + sample_byte(input.uv + vec2<f32>(px.x, 0.0)).rgb;
                blur = blur + sample_byte(input.uv + vec2<f32>(-px.x, px.y)).rgb;
                blur = blur + sample_byte(input.uv + vec2<f32>(0.0, px.y)).rgb;
                blur = blur + sample_byte(input.uv + vec2<f32>(px.x, px.y)).rgb;
                blur = blur / 12.0;
                corrected = corrected + (corrected - blur) * (params.l_hsl_a.y * 0.01);
                corrected = clamp(corrected, vec3<f32>(0.0), vec3<f32>(1.0));
            }
            rgb = mix(rgb, corrected, effective_mask);
        }
    }

    // ── Vignette ──
    if (params.l_vig_a.y > 0.5 && params.l_vig_a.w != 0.0) {
        let centered = input.uv - vec2<f32>(0.5, 0.5);
        let round_f = 1.0 + (params.l_vig_b.y / 100.0);
        let adjusted = centered * vec2<f32>(1.0, round_f);
        let dist = length(adjusted) * 2.0;
        let inner_edge = params.l_vig_b.x / 100.0;
        let feather_norm = params.l_vig_b.z / 100.0;
        let outer_edge = min(1.0, inner_edge + feather_norm);
        // Corrected vignette semantics (was inverted): 0 at center, 1 at the
        // outer edge — positive Amount darkens the frame edges.
        var vig = smoothstep(inner_edge, outer_edge, dist);
        if (params.l_vig_a.z > 0.5) {
            vig = 1.0 - vig;
        }
        let norm_amt = params.l_vig_a.w / 100.0;
        if (norm_amt > 0.0) {
            rgb = rgb * (1.0 - vig * norm_amt);
        } else {
            rgb = rgb + (vec3<f32>(1.0) - rgb) * vig * abs(norm_amt);
        }
    }

    return emit_byte(clamp(rgb, vec3(0.0), vec3(1.0)), c.a);
"
            }
            "asc-cdl" => {
                r"
     let c = sample_byte(input.uv);
     let slope_r = params.p0; let slope_g = params.p1; let slope_b = params.p2;
     let offset_r = params.p3; let offset_g = params.p4; let offset_b = params.p5;
     let power_r = params.p6; let power_g = params.p7; let power_b = params.p8;
     let saturation = params.p9;
     let r = pow(max(slope_r * c.r + offset_r, 0.0), power_r);
     let g = pow(max(slope_g * c.g + offset_g, 0.0), power_g);
     let b = pow(max(slope_b * c.b + offset_b, 0.0), power_b);
     let gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
     return emit_byte(clamp(mix(vec3(gray), vec3(r, g, b), saturation), vec3(0.0), vec3(1.0)), c.a);
 "
            }
            "brightness-contrast" => {
                r"
     let c = sample_byte(input.uv);
     let brightness = params.p0;
     let contrast = params.p1;
     let brightened = clamp(c.rgb * brightness, vec3(0.0), vec3(1.0));
     // contrast is a canonical FACTOR (1.0 = identity) — apply the CSS
     // contrast(N) formula directly: gain N around pivot 0.5. This matches
     // the CPU apply_contrast chain (effective gain N) and the browser
     // preview filter contrast(N).
     let contrasted = contrast * (brightened - 0.5) + 0.5;
     return emit_byte(clamp(contrasted, vec3(0.0), vec3(1.0)), c.a);
 "
            }
            "levels" => {
                r"
     let c = sample_byte(input.uv);
     let input_black = params.p0 / 255.0;
     let input_white = params.p1 / 255.0;
     let gamma = params.p2;
     let output_black = params.p3 / 255.0;
     let output_white = params.p4 / 255.0;
     let range = max(input_white - input_black, 0.0001);
     let gamma_inv = 1.0 / max(gamma, 0.0001);
     // sample_byte already yields normalized byte-space (0..1); pow requires a
     // non-negative base (WGSL pow is undefined for x < 0).
     let r = clamp(pow(max((c.r - input_black) / range, 0.0), gamma_inv) * (output_white - output_black) + output_black, 0.0, 1.0);
     let g = clamp(pow(max((c.g - input_black) / range, 0.0), gamma_inv) * (output_white - output_black) + output_black, 0.0, 1.0);
     let b = clamp(pow(max((c.b - input_black) / range, 0.0), gamma_inv) * (output_white - output_black) + output_black, 0.0, 1.0);
     return emit_byte(clamp(vec3(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
 "
            }
            "procamp" => {
                r"
     let c = sample_byte(input.uv);
     let brightness = params.p0;
     let contrast = params.p1;
     let saturation = params.p2;
     let hue = params.p3 * 3.14159265 / 180.0;
     let brightened = clamp(c.rgb * brightness, vec3(0.0), vec3(1.0));
     // Canonical contrast factor (1.0 = identity) applied with the CSS
     // contrast(N) formula — matches the CPU chain and the preview filter.
     let contrasted = contrast * (brightened - 0.5) + 0.5;
     let gray = 0.2126 * contrasted.r + 0.7152 * contrasted.g + 0.0722 * contrasted.b;
     let saturated = gray + saturation * (contrasted - gray);
     let cos_h = cos(hue);
     let sin_h = sin(hue);
     let hue_mat = mat3x3(
         0.213 + cos_h * 0.787 - sin_h * 0.213,
         0.715 - cos_h * 0.715 - sin_h * 0.715,
         0.072 - cos_h * 0.072 + sin_h * 0.928,
         0.213 - cos_h * 0.213 + sin_h * 0.143,
         0.715 + cos_h * 0.285 + sin_h * 0.140,
         0.072 - cos_h * 0.072 - sin_h * 0.283,
         0.213 - cos_h * 0.213 - sin_h * 0.787,
         0.715 - cos_h * 0.715 + sin_h * 0.715,
         0.072 + cos_h * 0.928 + sin_h * 0.072,
     );
     let rotated = saturated * hue_mat;
     return emit_byte(clamp(rotated, vec3(0.0), vec3(1.0)), c.a);
 "
            }
            "posterize" => {
                r"
     let c = sample_byte(input.uv);
     let levels = max(params.p0, 2.0);
     let step = 1.0 / (levels - 1.0); // sample_byte is normalised 0..1, not 0..255
     let r = floor(c.r / step + 0.5) * step;
     let g = floor(c.g / step + 0.5) * step;
     let b = floor(c.b / step + 0.5) * step;
     return emit_byte(clamp(vec3(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0)), c.a);
 "
            }
            "video-limiter" => {
                r"
     let c = sample_byte(input.uv);
     let max_luma = clamp(params.p0 / 100.0, 0.0, 1.09);
     let min_luma = clamp(params.p1 / 100.0, -0.07, 0.075);
     let lum = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
     let target_lum = clamp(lum, min_luma, max_luma); // luma is normalised 0..1
     let scale = select(1.0, target_lum / max(lum, 0.001), lum > 0.0);
     return emit_byte(clamp(c.rgb * scale, vec3(0.0), vec3(1.0)), c.a);
 "
            }
            "lighting-effects" => {
                r"
    // Typed lighting shared with the preview WebGL path (identical formulas):
    // gain(uv) = clamp(ambient + intensity * 0.7 * falloff, floor) per channel,
    // tinted by the light color. Type 0 = spot (radial falloff from center),
    // 1 = directional (uniform), 2 = omni (soft radial glow).
    let c = sample_byte(input.uv);
    let intensity = params.p0;
    let ambient = params.p1;
    let light_type = params.p2;
    let light_rgb = vec3(params.p3, params.p4, params.p5) / 255.0;
    let d = length(input.uv - vec2(0.5, 0.5)) * 1.41421356;
    var falloff = 1.0;
    if (light_type < 0.5) {
        falloff = 1.0 - smoothstep(0.25, 0.85, d);
    } else if (light_type > 1.5) {
        falloff = exp(-d * d * 4.0);
    }
    var gain = vec3<f32>(ambient) + intensity * 0.7 * falloff * light_rgb;
    gain = max(gain, vec3<f32>(0.05));
    return emit_byte(clamp(c.rgb * gain, vec3(0.0), vec3(1.0)), c.a);
"
            }
            "glow" => {
                r"
     let c = sample_byte(input.uv);
     let amount = params.p0;
     let radius = params.p1;
     let tex_size = vec2<f32>(textureDimensions(input_texture));
     let offset = radius * 0.5 / tex_size;
     var sum = vec4(0.0);
     var weight = 0.0;
     for (var dx = -2.0; dx <= 2.0; dx += 1.0) {
         for (var dy = -2.0; dy <= 2.0; dy += 1.0) {
             let w = 1.0 - abs(dx) * 0.2 - abs(dy) * 0.2;
             let uv2 = input.uv + vec2(dx * offset.x, dy * offset.y);
             sum += sample_byte(uv2) * w;
             weight += w;
         }
     }
     let glow = sum.rgb / weight;
     let result = c.rgb + glow * amount * 0.5;
     return emit_byte(clamp(result, vec3(0.0), vec3(1.0)), c.a);
 "
            }
            "camera-blur" => {
                r"
    // Ported 1:1 from the preview's applyCameraBlur: radial disc blur from
    // center with linear falloff, radius = blurPercent * 0.1. True-PSF kernel:
    // the 13x13 tap lattice is spaced radius/6 texels apart so it tiles the
    // disc contiguously (the old lattice spaced taps `radius` texels apart
    // while weighting by tap index -> net/grid artifact at full resolution);
    // weights come from the ACTUAL texel distance.
    let tex_size = vec2<f32>(textureDimensions(input_texture));
    let texel = 1.0 / tex_size;
    let radius = params.p0 * 0.1;
    if (radius < 0.001) {
        let c0 = sample_byte(input.uv);
        return emit_byte(c0.rgb, c0.a);
    }
    let spacing = radius / 6.0;
    // Alpha averages too: text/overlay textures carry their edges in alpha.
    var sum = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var total = 0.0;
    for (var y = -6.0; y <= 6.0; y += 1.0) {
        for (var x = -6.0; x <= 6.0; x += 1.0) {
            let off = vec2<f32>(x, y) * spacing;
            let dist = length(off);
            if (dist > radius) { continue; }
            let w = 1.0 - dist / max(radius, 0.001);
            sum = sum + sample_byte(input.uv + off * texel) * w;
            total = total + w;
        }
    }
    let tw = max(total, 0.001);
    return emit_byte(sum.rgb / tw, sum.a / tw);
"
            }
            "directional-blur" => {
                r"
    // Ported 1:1 from the preview's applyDirectionalBlur: 41 samples spread
    // evenly across ±blurLength with linear weights; out-of-bounds samples
    // are SKIPPED (no edge stretch, no discrete ghost copies).
    let tex_size = vec2<f32>(textureDimensions(input_texture));
    let texel = 1.0 / tex_size;
    let angle = params.p0 * 3.14159265 / 180.0;
    let blur_length = params.p1;
    if (blur_length < 0.001) {
        let c0 = sample_byte(input.uv);
        return emit_byte(c0.rgb, c0.a);
    }
    let dir = vec2<f32>(cos(angle), sin(angle));
    let num_samples = 20.0;
    let step_pixels = blur_length / num_samples;
    var sum = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    var total_weight = 0.0;
    for (var i = -20.0; i <= 20.0; i += 1.0) {
        if (i < -num_samples || i > num_samples) { continue; }
        let sample_offset = i * step_pixels;
        let sample_uv = input.uv + dir * sample_offset * texel;
        if (sample_uv.x < 0.0 || sample_uv.x > 1.0 || sample_uv.y < 0.0 || sample_uv.y > 1.0) { continue; }
        let w = 1.0 - abs(i) / (num_samples + 1.0);
        // Alpha averages too: text/overlay textures carry their edges in alpha.
        sum = sum + sample_byte(sample_uv) * w;
        total_weight = total_weight + w;
    }
    if (total_weight < 0.001) {
        let c0 = sample_byte(input.uv);
        return emit_byte(c0.rgb, c0.a);
    }
    return emit_byte(sum.rgb / total_weight, sum.a / total_weight);
"
            }
            "unsharp-mask" => {
                r"
    // Ported 1:1 from the preview's applyUnsharpMask: Gaussian edge-extract
    // (sigma = radius, 1-texel taps), threshold compared against the
    // MAX-channel difference normalized to 0..1, amount scale 0..5.
    let tex_size = vec2<f32>(textureDimensions(input_texture));
    let texel = 1.0 / tex_size;
    let original = sample_byte(input.uv);
    let sigma = max(0.1, params.p1);
    let kernel_size = clamp(ceil(sigma * 3.0), 1.0, 16.0);
    var blurred = vec3<f32>(0.0, 0.0, 0.0);
    var total_weight = 0.0;
    for (var y = -16.0; y <= 16.0; y += 1.0) {
        for (var x = -16.0; x <= 16.0; x += 1.0) {
            if (x > kernel_size || -x > kernel_size || y > kernel_size || -y > kernel_size) { continue; }
            let dist2 = x * x + y * y;
            let w = exp(-dist2 / (2.0 * sigma * sigma));
            let s = sample_byte(input.uv + vec2<f32>(x, y) * texel);
            blurred = blurred + s.rgb * w;
            total_weight = total_weight + w;
        }
    }
    blurred = blurred / max(total_weight, 0.001);
    let edge_mask = original.rgb - blurred;
    let threshold_norm = params.p2 / 255.0;
    let abs_diff = abs(edge_mask);
    let max_diff = max(abs_diff.r, max(abs_diff.g, abs_diff.b));
    let threshold_mask = select(0.0, 1.0, threshold_norm <= max_diff);
    let amount_scale = params.p0;
    let sharpened = original.rgb + edge_mask * amount_scale * threshold_mask;
    return emit_byte(clamp(sharpened, vec3(0.0), vec3(1.0)), original.a);
"
            }
            "reduce-interlace-flicker" => {
                r"
     let c = sample_byte(input.uv);
     let softness = params.p0;
     let tex_size = vec2<f32>(textureDimensions(input_texture));
     let offset = softness * 0.5 / tex_size;
     var sum = vec4(0.0);
     var weight = 0.0;
     for (var dx = -2.0; dx <= 2.0; dx += 1.0) {
         for (var dy = -2.0; dy <= 2.0; dy += 1.0) {
             let w = 1.0 - abs(dx) * 0.2 - abs(dy) * 0.2;
             let uv2 = input.uv + vec2(dx * offset.x, dy * offset.y);
             sum += sample_byte(uv2) * w;
             weight += w;
         }
     }
     let blurred = sum.rgb / weight;
     let result = c.rgb * 0.7 + blurred * 0.3;
     return emit_byte(clamp(result, vec3(0.0), vec3(1.0)), c.a);
 "
            }
            // â”€â”€ CSS-FX family (distort + Octavius looks) â”€â”€
            // One generic body reproducing the browser's CSS buildFilter
            // semantics; per-kind differences live entirely in the packed
            // params. Stage order matches the CPU apply_css_fx chain:
            // geometry â†’ corner alpha â†’ mosaic â†’ blur â†’ color â†’ vignette â†’
            // ring â†’ opacity.
            "lens-distortion"
            | "magnify"
            | "mirror"
            | "offset"
            | "spherize"
            | "turbulent-displace"
            | "twirl"
            | "wave-warp"
            | "ocx-fx-tempest-shake"
            | "ocx-fx-alpha-regal"
            | "ocx-fx-velvet-blur"
            | "ocx-fx-noir-vignette"
            | "ocx-fx-marble-mosaic"
            | "ocx-fx-arched-crop"
            | "ocx-fx-gilded-stroke"
            | "ocx-fx-regal-shadow"
            | "ocx-fx-echo-halo"
            | "ocx-fx-halo-edge"
            | "ocx-fx-prism-split"
            | "ocx-fx-bokeh-velvet"
            | "ocx-fx-velvet-focus"
            | "ocx-fx-diamond-glint"
            | "ocx-fx-aurora-leaks"
            | "ocx-fx-celestial-rays"
            | "ocx-fx-stardust-glow"
            // F-08-Alias: plain alias kinds are NOT routed here anymore —
            // their donor parameters never reach the fx_* pack, so this
            // body rendered them as identity. They are pinned CPU-only in
            // ner_protocol::effect_backends and routed per frame instead.
            => {
                r"
    let tex = vec2<f32>(textureDimensions(input_texture));
    var uv = input.uv;
    let needs_geom = (params.p1 != 1.0) || (params.p2 > 0.5) || (params.p3 != 0.0) || (params.p4 != 0.0) || (params.p5 != 0.0);
    if (needs_geom) {
        let ox = (input.uv.x - 0.5) * tex.x - params.p3;
        let oy = (input.uv.y - 0.5) * tex.y - params.p4;
        let rad = params.p5 * 3.14159265 / 180.0;
        let cr = cos(rad);
        let sr = sin(rad);
        let rx = ox * cr + oy * sr;
        let ry = -ox * sr + oy * cr;
        var sxx = params.p1;
        if (params.p2 > 0.5) { sxx = -sxx; }
        if (abs(sxx) < 1e-6) { sxx = select(-1e-6, 1e-6, sxx >= 0.0); }
        var syy = params.p1;
        if (abs(syy) < 1e-6) { syy = 1e-6; }
        uv = vec2<f32>(rx / sxx / tex.x, ry / syy / tex.y) + vec2<f32>(0.5, 0.5);
    }
    // Mosaic: quantize the SOURCE coordinates to block centers (nearest).
    if (params.p10 >= 2.0) {
        let bpx = max(params.p10, 2.0);
        let pxs = uv * tex;
        let bx = (floor(pxs.x / bpx) * bpx + bpx * 0.5) / tex.x;
        let by = (floor(pxs.y / bpx) * bpx + bpx * 0.5) / tex.y;
        uv = vec2<f32>(bx, by);
    }
    var c = sample_byte(uv);
    var c_rgb = c.rgb;
    var c_a = c.a;
    // Corner-radius alpha (CSS borderRadius + overflow hidden), output space.
    if (params.p11 > 0.001) {
        let rxn = params.p11 / 100.0;
        let rx = rxn * tex.x;
        let ry = rxn * tex.y;
        let opx = input.uv.x * tex.x;
        let opy = input.uv.y * tex.y;
        var dx = 0.0;
        if (opx < rx) { dx = rx - opx; }
        if (opx > tex.x - rx) { dx = opx - (tex.x - rx); }
        var dy = 0.0;
        if (opy < ry) { dy = ry - opy; }
        if (opy > tex.y - ry) { dy = opy - (tex.y - ry); }
        if (dx > 0.0 && dy > 0.0) {
            let nx = dx / rx;
            let ny = dy / ry;
            if (nx * nx + ny * ny > 1.0) { c_a = 0.0; }
        }
    }
    // Blur: 5x5 box average in byte space around the mapped source coords.
    if (params.p6 > 0.01) {
        let off = params.p6 / vec2<f32>(tex);
        var sum = vec3<f32>(0.0, 0.0, 0.0);
        var asum = 0.0;
        var wsum = 0.0;
        for (var dyb = -2.0; dyb <= 2.0; dyb += 1.0) {
            for (var dxb = -2.0; dxb <= 2.0; dxb += 1.0) {
                let s = sample_byte(uv + vec2<f32>(dxb * off.x, dyb * off.y));
                sum = sum + s.rgb;
                asum = asum + s.a;
                wsum = wsum + 1.0;
            }
        }
        c_rgb = sum / wsum;
        c_a = asum / wsum;
    }
    // Color chain.
    if (params.p7 != 1.0) { c_rgb = clamp(c_rgb * params.p7, vec3<f32>(0.0), vec3<f32>(1.0)); }
    if (params.p8 != 0.0) {
        let gray = dot(c_rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        c_rgb = clamp(gray + (1.0 + params.p8) * (c_rgb - gray), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if (params.p9 != 0.0) {
        let ang = params.p9 * 3.14159265 / 180.0;
        let ch = cos(ang);
        let sh = sin(ang);
        let m = mat3x3<f32>(
            0.213 + ch * 0.787 - sh * 0.213, 0.715 - ch * 0.715 - sh * 0.715, 0.072 - ch * 0.072 + sh * 0.928,
            0.213 - ch * 0.213 + sh * 0.143, 0.715 + ch * 0.285 + sh * 0.140, 0.072 - ch * 0.072 - sh * 0.283,
            0.213 - ch * 0.213 - sh * 0.787, 0.715 - ch * 0.715 + sh * 0.715, 0.072 + ch * 0.928 + sh * 0.072,
        );
        c_rgb = clamp(c_rgb * m, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    // Vignette (inset box-shadow approximation).
    if (params.p12 > 0.001) {
        let dxn = abs(input.uv.x - 0.5) * 2.0;
        let dyn = abs(input.uv.y - 0.5) * 2.0;
        let d = length(vec2<f32>(dxn, dyn)) / 1.41421356;
        let t = clamp((d - params.p13) / max(1.0 - params.p13, 0.001), 0.0, 1.0);
        c_rgb = c_rgb * (1.0 - params.p12 * t);
    }
    // Inner ring band (outline with negative offset).
    if (params.p14 > 0.5) {
        let dist = min(min(input.uv.x * tex.x, (1.0 - input.uv.x) * tex.x),
                       min(input.uv.y * tex.y, (1.0 - input.uv.y) * tex.y));
        if (dist < params.p14) {
            c_rgb = vec3<f32>(params.p16 / 255.0, params.p17 / 255.0, params.p18 / 255.0);
            c_a = 1.0;
        }
    }
    // Output opacity.
    if (params.p0 < 1.0) { c_a = c_a * params.p0; }
    return emit_byte(clamp(c_rgb, vec3<f32>(0.0), vec3<f32>(1.0)), c_a);
"
            }
            other_kind => match super::coverage::extra_shader_body(other_kind) {
                Some(body) => body,
                None => bail!("[GPU] Unsupported effect '{}'. Preflight bug.", other_kind),
            },
        };

        // Lumetri Phase B helper functions — emitted ONLY for the lumetri arm
        // (other kinds share the same uniform struct but never call these).
        let lumetri_helpers = if effect.kind == "ocx-color-grade" {
            r"
// ── Lumetri Phase B helpers (port of gpu-video-wrapper.tsx per-clip math) ──

// ── Octavius-owned Creative Look helpers. Mirrors ner_color::look exactly:
// display-encoded RGB, CSS filter order, clamp after every operation. ──
fn lc_clamp3(c: vec3<f32>) -> vec3<f32> { return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)); }
fn lc_brightness(k: f32, c: vec3<f32>) -> vec3<f32> { return lc_clamp3(c * k); }
fn lc_contrast(k: f32, c: vec3<f32>) -> vec3<f32> { return lc_clamp3((c - vec3<f32>(0.5)) * k + vec3<f32>(0.5)); }
fn lc_mat3(r0: vec3<f32>, r1: vec3<f32>, r2: vec3<f32>, c: vec3<f32>) -> vec3<f32> {
    return lc_clamp3(vec3<f32>(dot(r0, c), dot(r1, c), dot(r2, c)));
}
fn lc_saturate(k: f32, c: vec3<f32>) -> vec3<f32> {
    return lc_mat3(
        vec3<f32>(0.213 + 0.787 * k, 0.715 - 0.715 * k, 0.072 - 0.072 * k),
        vec3<f32>(0.213 - 0.213 * k, 0.715 + 0.285 * k, 0.072 - 0.072 * k),
        vec3<f32>(0.213 - 0.213 * k, 0.715 - 0.715 * k, 0.072 + 0.928 * k), c);
}
fn lc_sepia(k: f32, c: vec3<f32>) -> vec3<f32> {
    let identity = vec3<f32>(1.0, 0.0, 0.0);
    return lc_mat3(
        mix(identity, vec3<f32>(0.393, 0.769, 0.189), k),
        mix(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.349, 0.686, 0.168), k),
        mix(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.272, 0.534, 0.131), k), c);
}
fn lc_look_full(code: f32, c: vec3<f32>) -> vec3<f32> {
    if (code < 1.5) { return lc_sepia(0.12, lc_saturate(0.85, lc_contrast(1.15, c))); }
    if (code < 2.5) { return lc_brightness(1.05, lc_saturate(0.8, lc_contrast(0.9, lc_sepia(0.5, c)))); }
    if (code < 3.5) { return lc_contrast(1.15, lc_saturate(1.5, c)); }
    if (code < 4.5) { return lc_contrast(1.1, lc_saturate(0.6, c)); }
    return lc_brightness(1.1, lc_contrast(1.4, c));
}
fn lc_apply_look(code: f32, intensity: f32, c: vec3<f32>) -> vec3<f32> {
    if (code < 0.5 || intensity != intensity) { return lc_clamp3(c); }
    let k = clamp(intensity / 100.0, 0.0, 1.0);
    if (k <= 0.0) { return lc_clamp3(c); }
    return lc_clamp3(c + (lc_look_full(code, c) - c) * k);
}

fn lc_hue2rgb(tIn: f32, p: f32, q: f32) -> f32 {
    var t = tIn;
    if (t < 0.0) { t = t + 1.0; }
    if (t > 1.0) { t = t - 1.0; }
    if (t < 1.0 / 6.0) { return p + (q - p) * 6.0 * t; }
    if (t < 1.0 / 2.0) { return q; }
    if (t < 2.0 / 3.0) { return p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
    return p;
}

fn lc_hsl2rgb(c: vec3<f32>) -> vec3<f32> {
    if (c.y == 0.0) { return vec3<f32>(c.z); }
    let q = select(c.z + c.y - c.z * c.y, c.z * (1.0 + c.y), c.z < 0.5);
    let p = 2.0 * c.z - q;
    return vec3<f32>(
        lc_hue2rgb(c.x + 1.0 / 3.0, p, q),
        lc_hue2rgb(c.x, p, q),
        lc_hue2rgb(c.x - 1.0 / 3.0, p, q),
    );
}

fn lc_rgb2hsl(cIn: vec3<f32>) -> vec3<f32> {
    let c = clamp(cIn, vec3<f32>(0.0), vec3<f32>(1.0));
    let maxC = max(max(c.r, c.g), c.b);
    let minC = min(min(c.r, c.g), c.b);
    let l = (maxC + minC) / 2.0;
    var h = 0.0;
    var s = 0.0;
    if (maxC != minC) {
        let d = maxC - minC;
        let denom = select(maxC + minC, 2.0 - maxC - minC, l > 0.5);
        s = d / max(denom, 0.00001);
        if (maxC == c.r) {
            h = (c.g - c.b) / d + select(0.0, 6.0, c.g < c.b);
        } else if (maxC == c.g) {
            h = (c.b - c.r) / d + 2.0;
        } else {
            h = (c.r - c.g) / d + 4.0;
        }
        h = h / 6.0;
    }
    return vec3<f32>(h, s, l);
}

// Per-channel RGB curve: monotone cubic (Fritsch–Carlson), the GPU twin of
// ner_color::curve::curve_lut used by the CPU renderer. Up to 8 sorted
// control points (normalized 0..1), anchored at (0,0)/(1,1).
// Each vec4 holds two points: (x0, y0, x1, y1). count 0 = identity.
fn lc_rgb_curve(c0: vec4<f32>, c1: vec4<f32>, c2: vec4<f32>, c3: vec4<f32>, count: f32, x: f32) -> f32 {
    if (count < 0.5) { return x; }
    let n = min(i32(count), 8);
    var px = array<f32, 8>(c0.x, c0.z, c1.x, c1.z, c2.x, c2.z, c3.x, c3.z);
    var py = array<f32, 8>(c0.y, c0.w, c1.y, c1.w, c2.y, c2.w, c3.y, c3.w);
    var ex = array<f32, 10>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    var ey = array<f32, 10>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    // Same canonicalization as the CPU `rgb_curve_lut`: drop endpoint
    // duplicates and near-duplicate x so both backends use identical points.
    var last_x: f32 = 0.0;
    var slot: i32 = 1;
    for (var k: i32 = 0; k < 8; k++) {
        if (k >= n) { break; }
        let x = px[k];
        if (x <= 1e-6 || x >= 1.0 - 1e-6 || abs(x - last_x) < 1e-6) { continue; }
        ex[slot] = x;
        ey[slot] = py[k];
        last_x = x;
        slot = slot + 1;
    }
    let m = slot + 1;
    ex[m-1] = 1.0;
    ey[m-1] = 1.0;

    // Secant slopes between adjacent anchors and control points.
    var d = array<f32, 9>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (var i: i32 = 0; i < m - 1; i++) {
        let dx = max(ex[i+1] - ex[i], 1e-6);
        d[i] = (ey[i+1] - ey[i]) / dx;
    }

    // Fritsch–Carlson tangents: zero at sign changes, limited so the cubic
    // cannot overshoot its control points.
    var t = array<f32, 10>(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    t[0] = d[0];
    t[m-1] = d[m-2];
    for (var i: i32 = 1; i < m - 1; i++) {
        if (d[i-1] * d[i] <= 0.0) { t[i] = 0.0; } else { t[i] = (d[i-1] + d[i]) * 0.5; }
    }
    for (var i: i32 = 0; i < m - 1; i++) {
        if (abs(d[i]) < 1e-9) {
            t[i] = 0.0;
            t[i+1] = 0.0;
            continue;
        }
        let a = t[i] / d[i];
        let b = t[i+1] / d[i];
        let h = a*a + b*b;
        if (h > 9.0) {
            let k = 3.0 / sqrt(h);
            t[i] = k * a * d[i];
            t[i+1] = k * b * d[i];
        }
    }

    let xc = clamp(x, 0.0, 1.0);
    if (xc <= ex[0]) { return ey[0]; }
    if (xc >= ex[m-1]) { return ey[m-1]; }
    var seg: i32 = 0;
    for (var i: i32 = 0; i < m - 1; i++) {
        if (ex[i] <= xc && xc <= ex[i+1]) { seg = i; break; }
    }
    let hh = ex[seg+1] - ex[seg];
    let u = (xc - ex[seg]) / max(hh, 1e-6);
    let u2 = u * u;
    let u3 = u2 * u;
    let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
    let h10 = u3 - 2.0 * u2 + u;
    let h01 = -2.0 * u3 + 3.0 * u2;
    let h11 = u3 - u2;
    return h00 * ey[seg] + h10 * hh * t[seg] + h01 * ey[seg+1] + h11 * hh * t[seg+1];
}

// Hue/sat curve: linear (non-circular) interpolation — port of the preview's
// interpolateLinearCurve. Each vec4 holds two points in 0..255 UI space.
fn lc_hs_linear(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, v3: vec4<f32>, v4: vec4<f32>, count: f32, inputX: f32) -> f32 {
    if (count < 0.5) { return 128.0; }
    var px = array<f32, 10>(v0.x, v0.z, v1.x, v1.z, v2.x, v2.z, v3.x, v3.z, v4.x, v4.z);
    var py = array<f32, 10>(v0.y, v0.w, v1.y, v1.w, v2.y, v2.w, v3.y, v3.w, v4.y, v4.w);
    let n = i32(count);
    if (n == 1) {
        if (inputX < px[0]) {
            return mix(128.0, py[0], inputX / (px[0] + 0.001));
        }
        return mix(py[0], 128.0, (inputX - px[0]) / (255.0 - px[0] + 0.001));
    }
    var i = 0;
    loop {
        if (i >= n - 1) { break; }
        if (inputX >= px[i] && inputX <= px[i + 1]) {
            let denom = max(abs(px[i + 1] - px[i]), 0.001);
            let t = (inputX - px[i]) / denom;
            return mix(py[i], py[i + 1], clamp(t, 0.0, 1.0));
        }
        i = i + 1;
    }
    if (inputX < px[0]) { return 128.0; }
    if (inputX > px[n - 1]) { return 128.0; }
    return clamp(py[n - 1], 0.0, 255.0);
}

// Hue/sat curve: circular (hue wraparound) interpolation — port of the
// preview's interpolateHueCurveFixed.
fn lc_hs_hue(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, v3: vec4<f32>, v4: vec4<f32>, count: f32, inputX: f32) -> f32 {
    if (count < 0.5) { return 128.0; }
    var px = array<f32, 10>(v0.x, v0.z, v1.x, v1.z, v2.x, v2.z, v3.x, v3.z, v4.x, v4.z);
    var py = array<f32, 10>(v0.y, v0.w, v1.y, v1.w, v2.y, v2.w, v3.y, v3.w, v4.y, v4.w);
    let n = i32(count);
    if (n == 1) { return py[0]; }
    var i = 0;
    loop {
        if (i >= n - 1) { break; }
        let wrap = (px[i + 1] < px[i]) || (abs(px[i + 1] - px[i]) > 200.0);
        if (wrap) {
            if (inputX >= px[i] || inputX <= px[i + 1]) {
                let span = 255.0 - px[i] + px[i + 1] + 0.001;
                let t = select((inputX + 255.0 - px[i]) / span, (inputX - px[i]) / span, inputX >= px[i]);
                return mix(py[i], py[i + 1], t);
            }
        } else if (inputX >= px[i] && inputX <= px[i + 1]) {
            return mix(py[i], py[i + 1], (inputX - px[i]) / (px[i + 1] - px[i] + 0.001));
        }
        i = i + 1;
    }
    // Edge blend toward the first/last point near the hue wraparound
    // (preview's 0-10 / 245-255 fixups; unused slots default to neutral 128).
    if (inputX < 10.0) {
        let t = (inputX + 10.0) / 10.0;
        return mix(py[9], py[0], t);
    }
    if (inputX > 245.0) {
        let t = (inputX - 245.0) / 10.0;
        return mix(py[9], py[0], t);
    }
    return clamp(py[n - 1], 0.0, 255.0);
}

// Gaussian hue-selective weight (circular distance, sigma 25) — port of the
// preview's computeGaussianHueWeight.
fn lc_hue_weight(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, v3: vec4<f32>, v4: vec4<f32>, count: f32, pixelHue: f32) -> f32 {
    if (count < 0.5) { return 0.0; }
    var px = array<f32, 10>(v0.x, v0.z, v1.x, v1.z, v2.x, v2.z, v3.x, v3.z, v4.x, v4.z);
    var maxW = 0.0;
    let twoSigmaSq = 2.0 * 25.0 * 25.0;
    var i = 0;
    loop {
        if (i >= 10) { break; }
        if (f32(i) < count) {
            var d = abs(pixelHue - px[i]);
            d = min(d, 255.0 - d);
            maxW = max(maxW, exp(-(d * d) / twoSigmaSq));
        }
        i = i + 1;
    }
    return maxW;
}

// HSL key mask at an arbitrary uv — port of the preview's gHSLKeyMask:
// boundary-feathered hue/sat/luma windows (feather = a percentage of the
// range width, floor 0.005 in fraction space), hue wraps. Selector ranges
// arrive in UI units (hue 0..360, sat/luma 0..100) and are normalized here,
// exactly like the preview shader.
//
// `feather` is the canonical `hslSecondary.refine.feather` control as a
// FRACTION (0..1). It was hard-coded to 0.02 here, in the CPU renderer and
// in the browser GLSL, so the slider the panel exposes did nothing on the
// native path. The default of 0.02 reproduces the retired behaviour exactly.
fn lc_hsl_key_mask(uv: vec2<f32>, hueMin: f32, hueMax: f32, satMin: f32, satMax: f32, lumMin: f32, lumMax: f32, feather: f32) -> f32 {
    let px = sample_byte(uv).rgb;
    let recLuma = dot(px, vec3<f32>(0.2126, 0.7152, 0.0722));
    let hsl = lc_rgb2hsl(px);
    let pixH = hsl.x;
    let pixS = hsl.y;

    let hMn = hueMin / 360.0;
    let hMx = hueMax / 360.0;
    let sMn = satMin / 100.0;
    let sMx = satMax / 100.0;
    let lMn = lumMin / 100.0;
    let lMx = lumMax / 100.0;

    // Hue window with wraparound support.
    let hWidth = hMx - hMn;
    let hFeather = max(0.005, hWidth * feather);
    var hueMask: f32;
    if (hMn > hMx) {
        // Wrapped range (e.g. 300..60): inside = pH >= min OR pH <= max.
        hueMask = max(
            smoothstep(hMn - hFeather, hMn, pixH),
            1.0 - smoothstep(hMx, hMx + hFeather, pixH),
        );
    } else {
        hueMask = smoothstep(hMn - hFeather, hMn, pixH) *
                  (1.0 - smoothstep(hMx, hMx + hFeather, pixH));
    }
    // Saturation window (0..1).
    let sWidth = sMx - sMn;
    let sFeather = max(0.005, sWidth * feather);
    let satMask = smoothstep(sMn - sFeather, sMn, pixS) *
                  (1.0 - smoothstep(sMx, sMx + sFeather, pixS));
    // Luma window uses Rec.709 luma (0..1).
    let lWidth = lMx - lMn;
    let lFeather = max(0.005, lWidth * feather);
    let lumMask = smoothstep(lMn - lFeather, lMn, recLuma) *
                  (1.0 - smoothstep(lMx, lMx + lFeather, recLuma));
    return hueMask * satMask * lumMask;
}

// Box-blur the key mask over a (2r+1)^2 neighborhood — port of the preview's
// gHSLCleanedMask (denoise + refine blur).
fn lc_hsl_cleaned_mask(uv: vec2<f32>, radius: f32, hueMin: f32, hueMax: f32, satMin: f32, satMax: f32, lumMin: f32, lumMax: f32, feather: f32) -> f32 {
    if (radius < 0.5) {
        return lc_hsl_key_mask(uv, hueMin, hueMax, satMin, satMax, lumMin, lumMax, feather);
    }
    let tex_size = vec2<f32>(textureDimensions(input_texture));
    let px = 1.0 / tex_size;
    let r = i32(min(radius, 25.0));
    var sum = 0.0;
    var count = 0.0;
    for (var dy = -r; dy <= r; dy = dy + 1) {
        for (var dx = -r; dx <= r; dx = dx + 1) {
            let nuv = uv + vec2<f32>(f32(dx), f32(dy)) * px;
            let cuv = clamp(nuv, vec2<f32>(0.0), vec2<f32>(1.0));
            sum = sum + lc_hsl_key_mask(cuv, hueMin, hueMax, satMin, satMax, lumMin, lumMax, feather);
            count = count + 1.0;
        }
    }
    return select(lc_hsl_key_mask(uv, hueMin, hueMax, satMin, satMax, lumMin, lumMax, feather), sum / count, count > 0.0);
}
"
        } else {
            ""
        };

        // Helpers must be declared BEFORE the `@fragment fn` (WGSL has no
        // nested functions) — inject at the header's `@fragment` marker.
        let header = if effect.kind == "ocx-color-grade" {
            header.replacen("@fragment", &format!("{}\n@fragment", lumetri_helpers), 1)
        } else {
            header.to_string()
        };

        Ok(header + body + "\n}")
    }
}
