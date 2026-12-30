//! FP16 (`Rgba16Float`) linear-premultiplied shader variants for the quality
//! rendering profile. These are separate WGSL sources from the RGBA8 shaders:
//! the RGBA8 path stores straight-alpha sRGB bytes (with `sample_byte` /
//! `emit_byte` re-encoding around byte-space math), while the FP16 path stores
//! linear premultiplied values. Keeping the variants separate preserves the
//! RGBA8 pipeline byte-for-byte.

/// Full composite blend-mode shader operating on linear premultiplied
/// textures. The uniform layout is identical to the RGBA8 `CompositeParams`
/// (same WGSL struct), so the Rust `shaders::CompositeParams` is reused.
///
/// Math: source and destination are linear premultiplied. Straight colours
/// `s = src_p.rgb / src_p.a`, `d = dst_p.rgb / dst_p.a` feed the same W3C
/// blend functions as the RGBA8 compositor; the blended result is reassembled
/// directly in premultiplied form:
///   out_p.rgb = B(s,d)·src_a·dst_a + s·src_a·(1-dst_a) + d·dst_a·(1-src_a)
///   out_a     = src_a + dst_a·(1-src_a)
/// For Normal (B = s) this reduces to `src_p + dst_p·(1 - src_a)`.
pub const FP16_COMPOSITE_FRAGMENT: &str = r"
@group(0) @binding(0) var dst_texture: texture_2d<f32>;
@group(0) @binding(1) var src_texture: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct CompositeParams {
    output_size: vec2<f32>,
    src_rect: vec4<f32>,
    dst_rect: vec4<f32>,
    opacity: f32,
    blend_mode: f32,
    blend_mode_param: f32,
};
@group(0) @binding(3) var<uniform> params: CompositeParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn dissolve_hash(x: f32, y: f32, seed: f32) -> f32 {
    let su = u32(seed * 1000000.0);
    var h: u32 = u32(x) * 374761393u ^ u32(y) * 668265263u ^ su * 1274126177u;
    h = h ^ (h >> 13u);
    h = h * 1274126177u;
    h = h ^ (h >> 16u);
    return f32(h & 0x00FFFFFFu) / 16777215.0;
}

fn blend_channel(src: f32, dst: f32, mode: i32) -> f32 {
    if (mode == 1) {
        return src * dst;
    } else if (mode == 2) {
        return 1.0 - (1.0 - src) * (1.0 - dst);
    } else if (mode == 3) {
        if (dst < 0.5) { return 2.0 * src * dst; }
        else { return 1.0 - 2.0 * (1.0 - src) * (1.0 - dst); }
    } else if (mode == 4) {
        return min(src, dst);
    } else if (mode == 5) {
        return max(src, dst);
    } else if (mode == 6) {
        if (src >= 1.0) { return 1.0; }
        else { return min(dst / (1.0 - src), 1.0); }
    } else if (mode == 7) {
        if (src <= 0.0) { return 0.0; }
        else { return 1.0 - min((1.0 - dst) / src, 1.0); }
    } else if (mode == 8) {
        if (src < 0.5) { return 2.0 * src * dst; }
        else { return 1.0 - 2.0 * (1.0 - src) * (1.0 - dst); }
    } else if (mode == 9) {
        if (src < 0.5) {
            return dst - (1.0 - 2.0 * src) * dst * (1.0 - dst);
        } else {
            var d: f32;
            if (dst < 0.25) {
                d = ((16.0 * dst - 12.0) * dst + 4.0) * dst;
            } else {
                d = sqrt(dst);
            }
            return dst + (2.0 * src - 1.0) * (d - dst);
        }
    } else if (mode == 10) {
        return abs(src - dst);
    } else if (mode == 11) {
        return src + dst - 2.0 * src * dst;
    } else if (mode == 17) {
        return max(dst + src - 1.0, 0.0);
    } else if (mode == 19) {
        return min(dst + src, 1.0);
    } else if (mode == 21) {
        if (src <= 0.5) {
            if (src <= 0.000001) { return 0.0; }
            else { return 1.0 - min((1.0 - dst) / (2.0 * src), 1.0); }
        } else {
            if (src >= 0.999999) { return 1.0; }
            else { return min(dst / (2.0 * (1.0 - src)), 1.0); }
        }
    } else if (mode == 22) {
        return clamp(dst + 2.0 * src - 1.0, 0.0, 1.0);
    } else if (mode == 23) {
        if (src <= 0.5) { return min(dst, 2.0 * src); }
        else { return max(dst, 2.0 * src - 1.0); }
    } else if (mode == 24) {
        if (dst + src >= 1.0) { return 1.0; } else { return 0.0; }
    } else if (mode == 25) {
        return max(dst - src, 0.0);
    } else if (mode == 26) {
        if (abs(src) < 0.000001) { return 1.0; }
        else { return clamp(dst / src, 0.0, 1.0); }
    } else {
        return src;
    }
}

fn w3c_lum(c: vec3<f32>) -> f32 { return dot(c, vec3(0.3, 0.59, 0.11)); }
fn w3c_sat(c: vec3<f32>) -> f32 { return max(max(c.x, c.y), c.z) - min(min(c.x, c.y), c.z); }
fn w3c_clip_color(c: vec3<f32>) -> vec3<f32> {
    let l = w3c_lum(c);
    let n = min(min(c.x, c.y), c.z);
    let x = max(max(c.x, c.y), c.z);
    var col = c;
    if (n < 0.0) {
        col = vec3(l) + ((col - vec3(l)) * l) / (l - n);
    }
    let x2 = max(max(col.x, col.y), col.z);
    if (x2 > 1.0) {
        col = vec3(l) + ((col - vec3(l)) * (1.0 - l)) / (x2 - l);
    } else if (x > 1.0) {
        col = vec3(l) + ((c - vec3(l)) * (1.0 - l)) / (x - l);
    }
    return col;
}
fn w3c_set_sat(c: vec3<f32>, s: f32) -> vec3<f32> {
    let cmin = min(min(c.x, c.y), c.z);
    let cmax = max(max(c.x, c.y), c.z);
    if (cmax > cmin) {
        return (c - vec3(cmin)) * s / (cmax - cmin);
    } else {
        return vec3(0.0);
    }
}
fn w3c_set_lum(c: vec3<f32>, l: f32) -> vec3<f32> {
    let d = l - w3c_lum(c);
    return w3c_clip_color(c + vec3(d));
}

@fragment
fn fs_fp16_composite(input: VertexOutput) -> @location(0) vec4<f32> {
    let dst_p = textureSample(dst_texture, input_sampler, input.uv);
    let frag_coord = input.uv * params.output_size;
    let rel = (frag_coord - params.dst_rect.xy) / max(params.dst_rect.zw, vec2<f32>(0.0001));
    if (rel.x < 0.0 || rel.x > 1.0 || rel.y < 0.0 || rel.y > 1.0) {
        return dst_p;
    }
    let src_size = vec2<f32>(textureDimensions(src_texture));
    let src_uv = params.src_rect.xy / src_size + rel * (params.src_rect.zw / src_size);
    let src_p = textureSample(src_texture, input_sampler, src_uv) * params.opacity;
    let mode = i32(params.blend_mode);
    let src_a = clamp(src_p.a, 0.0, 1.0);
    let dst_a = clamp(dst_p.a, 0.0, 1.0);
    let out_a = src_a + dst_a * (1.0 - src_a);
    if (out_a <= 0.0) { return vec4<f32>(0.0, 0.0, 0.0, 0.0); }
    if (mode == 16) {
        let h = dissolve_hash(frag_coord.x, frag_coord.y, params.blend_mode_param);
        if (h >= src_a) { return dst_p; }
    }
    let s = select(vec3<f32>(0.0), src_p.rgb / max(src_p.a, 0.000001), src_p.a > 0.000001);
    let d = select(vec3<f32>(0.0), dst_p.rgb / max(dst_p.a, 0.000001), dst_p.a > 0.000001);
    var blend_rgb = s;
    if (mode >= 12 && mode <= 15) {
        if (mode == 12) {
            let sat_b = w3c_sat(d);
            let lum_b = w3c_lum(d);
            let tmp = w3c_set_sat(s, sat_b);
            blend_rgb = w3c_set_lum(tmp, lum_b);
        } else if (mode == 13) {
            let sat_s = w3c_sat(s);
            let lum_b = w3c_lum(d);
            let tmp = w3c_set_sat(d, sat_s);
            blend_rgb = w3c_set_lum(tmp, lum_b);
        } else if (mode == 14) {
            let lum_b = w3c_lum(d);
            blend_rgb = w3c_set_lum(s, lum_b);
        } else {
            let lum_s = w3c_lum(s);
            blend_rgb = w3c_set_lum(d, lum_s);
        }
    } else if (mode == 18 || mode == 20) {
        let s_sum = s.r + s.g + s.b;
        let d_sum = d.r + d.g + d.b;
        if (mode == 18) {
            if (d_sum < s_sum) { blend_rgb = d; } else if (s_sum < d_sum) { blend_rgb = s; } else { blend_rgb = d; }
        } else {
            if (d_sum > s_sum) { blend_rgb = d; } else if (s_sum > d_sum) { blend_rgb = s; } else { blend_rgb = d; }
        }
    } else if (mode != 0 && mode != 16) {
        blend_rgb = vec3(
            blend_channel(s.r, d.r, mode),
            blend_channel(s.g, d.g, mode),
            blend_channel(s.b, d.b, mode),
        );
    }
    let out_rgb = blend_rgb * (src_a * dst_a)
        + s * (src_a * (1.0 - dst_a))
        + d * (dst_a * (1.0 - src_a));
    return vec4<f32>(out_rgb, out_a);
}
";

/// Temporal neighbour blend for the FP16 quality profile. Both inputs are
/// linear premultiplied working textures; `mix(a, b, weight)` is the same
/// linear-premultiplied cross-fade as the CPU `blend_frames` helper, evaluated
/// in the working half-float representation. Uniform: `weight` at offset 0
/// (16-byte padded struct).
pub const FP16_TEMPORAL_BLEND_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct TemporalParams {
    weight: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
};
@group(0) @binding(3) var<uniform> params: TemporalParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@fragment
fn fs_fp16_temporal_blend(input: VertexOutput) -> @location(0) vec4<f32> {
    let a = textureSample(texture_a, input_sampler, input.uv);
    let b = textureSample(texture_b, input_sampler, input.uv);
    return mix(a, b, clamp(params.weight, 0.0, 1.0));
}
";

/// FP16 transition family operating on linear premultiplied inputs. All entry
/// points share one uniform struct (`Fp16TransitionParams`, 32 bytes):
/// `progress` (offset 0), `exposure` (4), padding (8..16), `dip` colour
/// (16..32). Only the dissolve/blend family is qualified for FP16.
pub const FP16_TRANSITION_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct Fp16TransitionParams {
    progress: f32,
    exposure: f32,
    _pad0: f32,
    _pad1: f32,
    dip: vec4<f32>,
};
@group(0) @binding(3) var<uniform> params: Fp16TransitionParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn unpremul(c: vec4<f32>) -> vec3<f32> {
    return select(vec3<f32>(0.0), c.rgb / max(c.a, 0.000001), c.a > 0.000001);
}
fn lin_to_srgb(c: f32) -> f32 {
    if (c <= 0.0031308) { return 12.92 * c; }
    return 1.055 * pow(c, 1.0 / 2.4) - 0.055;
}
fn srgb_to_lin(c: f32) -> f32 {
    if (c <= 0.04045) { return c / 12.92; }
    return pow((c + 0.055) / 1.055, 2.4);
}
fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(lin_to_srgb(v.x), lin_to_srgb(v.y), lin_to_srgb(v.z));
}
fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(srgb_to_lin(v.x), srgb_to_lin(v.y), srgb_to_lin(v.z));
}

@fragment
fn fs_fp16_dissolve(input: VertexOutput) -> @location(0) vec4<f32> {
    let a = textureSample(texture_a, input_sampler, input.uv);
    let b = textureSample(texture_b, input_sampler, input.uv);
    let alpha = mix(a.a, b.a, params.progress);
    let rgb = mix(a.rgb * a.a, b.rgb * b.a, params.progress);
    if (alpha <= 0.0) { return vec4<f32>(0.0); }
    return vec4<f32>(rgb / alpha, alpha);
}

@fragment
fn fs_fp16_additive(input: VertexOutput) -> @location(0) vec4<f32> {
    let a = textureSample(texture_a, input_sampler, input.uv);
    let b = textureSample(texture_b, input_sampler, input.uv);
    let rgb = clamp(a.rgb + b.rgb * params.progress, vec3<f32>(0.0), vec3<f32>(1.0));
    let out_a = clamp(a.a + b.a * params.progress, 0.0, 1.0);
    return vec4<f32>(min(rgb, vec3<f32>(out_a)), out_a);
}

@fragment
fn fs_fp16_non_additive(input: VertexOutput) -> @location(0) vec4<f32> {
    let ra = textureSampleLevel(texture_a, input_sampler, input.uv, 0.0);
    let rb = textureSampleLevel(texture_b, input_sampler, input.uv, 0.0);
    let a = unpremul(ra);
    let b = unpremul(rb);
    let wA = 1.0 - params.progress;
    let wB = params.progress;
    var nA = wA;
    var nB = wB;
    let total = wA + wB;
    if (total > 0.0) {
        nA = wA / total;
        nB = wB / total;
    }
    var mixed = a * nA + b * nB;
    let blendedLum = dot(mixed, vec3<f32>(0.2126, 0.7152, 0.0722));
    let maxLum = max(
        dot(a, vec3<f32>(0.2126, 0.7152, 0.0722)),
        dot(b, vec3<f32>(0.2126, 0.7152, 0.0722)),
    );
    if (blendedLum > maxLum && blendedLum > 0.001) {
        mixed = mixed * (maxLum / blendedLum);
    }
    let out_a = clamp(mix(ra.a, rb.a, params.progress), 0.0, 1.0);
    return vec4<f32>(mixed * out_a, out_a);
}

@fragment
fn fs_fp16_film(input: VertexOutput) -> @location(0) vec4<f32> {
    let ra = textureSampleLevel(texture_a, input_sampler, input.uv, 0.0);
    let rb = textureSampleLevel(texture_b, input_sampler, input.uv, 0.0);
    let a = lin_to_srgb3(unpremul(ra));
    let b = lin_to_srgb3(unpremul(rb));
    let la = pow(a, vec3<f32>(2.2));
    let lb = pow(b, vec3<f32>(2.2));
    let p = params.progress;
    let filmCurve = 1.0 - pow(1.0 - p, 3.0);
    let lift = 0.03 * (1.0 - abs(2.0 * p - 1.0));
    let compress = 0.95;
    let satDrop = 1.0 - 0.15 * sin(p * 3.14159265);
    var mixed = mix(la, lb, filmCurve);
    mixed = mixed * compress + vec3<f32>(lift);
    let lum = dot(mixed, vec3<f32>(0.2126, 0.7152, 0.0722));
    mixed = mix(vec3<f32>(lum), mixed, satDrop);
    let warmth = 0.02 * sin(p * 3.14159265);
    mixed.r = mixed.r + warmth;
    mixed.g = mixed.g + warmth * 0.5;
    let strength = params.exposure / 100.0;
    let straight = mix(la, lb, p);
    mixed = mix(straight, mixed, strength * sin(p * 3.14159265));
    let raw_out = clamp(pow(mixed, vec3<f32>(0.454545)), vec3<f32>(0.0), vec3<f32>(1.0));
    let out_a = clamp(mix(ra.a, rb.a, p), 0.0, 1.0);
    return vec4<f32>(srgb_to_lin3(raw_out) * out_a, out_a);
}

@fragment
fn fs_fp16_dip_black(input: VertexOutput) -> @location(0) vec4<f32> {
    let phase = select(1.0 - params.progress * 2.0, (params.progress - 0.5) * 2.0, params.progress >= 0.5);
    var src: vec4<f32>;
    if (params.progress < 0.5) {
        src = textureSample(texture_a, input_sampler, input.uv);
    } else {
        src = textureSample(texture_b, input_sampler, input.uv);
    }
    let raw = lin_to_srgb3(unpremul(src)) * phase;
    let lin = srgb_to_lin3(raw);
    let out_a = clamp(src.a, 0.0, 1.0);
    return vec4<f32>(lin * out_a, out_a);
}

@fragment
fn fs_fp16_dip_white(input: VertexOutput) -> @location(0) vec4<f32> {
    let phase = select(1.0 - params.progress * 2.0, (params.progress - 0.5) * 2.0, params.progress >= 0.5);
    var src: vec4<f32>;
    if (params.progress < 0.5) {
        src = textureSample(texture_a, input_sampler, input.uv);
    } else {
        src = textureSample(texture_b, input_sampler, input.uv);
    }
    let straight = unpremul(src);
    let rgb = straight * phase + params.dip.rgb * (1.0 - phase);
    let out_a = clamp(src.a, 0.0, 1.0);
    return vec4<f32>(rgb * out_a, out_a);
}
";
