/// Simple dissolve blend: lerp between input_a and input_b by progress.
pub const DISSOLVE_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct DissolveParams {
    progress: f32,
};
@group(0) @binding(3) var<uniform> params: DissolveParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@fragment
fn fs_dissolve(input: VertexOutput) -> @location(0) vec4<f32> {
    let color_a = textureSample(texture_a, input_sampler, input.uv);
    let color_b = textureSample(texture_b, input_sampler, input.uv);
    let alpha = mix(color_a.a, color_b.a, params.progress);
    let rgb = mix(color_a.rgb * color_a.a, color_b.rgb * color_b.a, params.progress);
    if (alpha <= 0.0) { return vec4<f32>(0.0); }
    return vec4<f32>(rgb / alpha, alpha);
}
";

/// Additive-dissolve blend: A + B*progress.
/// Textures are Rgba8UnormSrgb; wgpu auto-converts sRGB→linear on sample
/// and linear→sRGB on write, so we work in linear space.
pub const ADDITIVE_DISSOLVE_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct AdditiveParams {
    progress: f32,
};
@group(0) @binding(3) var<uniform> params: AdditiveParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@fragment
fn fs_additive_dissolve(input: VertexOutput) -> @location(0) vec4<f32> {
    let a = textureSample(texture_a, input_sampler, input.uv);
    let b = textureSample(texture_b, input_sampler, input.uv);
    return vec4(
        clamp(a.r + b.r * params.progress, 0.0, 1.0),
        clamp(a.g + b.g * params.progress, 0.0, 1.0),
        clamp(a.b + b.b * params.progress, 0.0, 1.0),
        a.a,
    );
}
";

/// Non-additive dissolve: normalized blend that preserves brightness (no
/// additive buildup at the midpoint). Samples are already linear (sRGB textures
/// are auto-decoded by wgpu), so no manual sRGB conversion is needed.
pub const NON_ADDITIVE_DISSOLVE_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct NonAddParams { progress: f32, };
@group(0) @binding(3) var<uniform> params: NonAddParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn na_luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs_non_additive(input: VertexOutput) -> @location(0) vec4<f32> {
    let a = textureSampleLevel(texture_a, input_sampler, input.uv, 0.0).rgb;
    let b = textureSampleLevel(texture_b, input_sampler, input.uv, 0.0).rgb;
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
    let blendedLum = na_luma(mixed);
    let maxLum = max(na_luma(a), na_luma(b));
    if (blendedLum > maxLum && blendedLum > 0.001) {
        mixed = mixed * (maxLum / blendedLum);
    }
    return vec4<f32>(mixed, 1.0);
}
";

/// Film dissolve: optical-printer simulation (front-loaded curve, lifted blacks,
/// compressed highlights, midpoint desaturation + warm shift).
pub const FILM_DISSOLVE_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct FilmParams { progress: f32, exposure: f32, };
@group(0) @binding(3) var<uniform> params: FilmParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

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

  fn fl_luma(c: vec3<f32>) -> f32 {
      return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
  }

  fn fl_lin(c: vec3<f32>) -> vec3<f32> {
      return pow(c, vec3<f32>(2.2));
  }

  fn fl_unlin(c: vec3<f32>) -> vec3<f32> {
      return pow(c, vec3<f32>(0.454545));
  }
  
  @fragment
  fn fs_film_dissolve(input: VertexOutput) -> @location(0) vec4<f32> {
      let a = lin_to_srgb3(textureSampleLevel(texture_a, input_sampler, input.uv, 0.0).rgb);
      let b = lin_to_srgb3(textureSampleLevel(texture_b, input_sampler, input.uv, 0.0).rgb);
      let la = fl_lin(a);
      let lb = fl_lin(b);
      let p = params.progress;
      let filmCurve = 1.0 - pow(1.0 - p, 3.0);
      let lift = 0.03 * (1.0 - abs(2.0 * p - 1.0));
      let compress = 0.95;
      let satDrop = 1.0 - 0.15 * sin(p * 3.14159265);
      var mixed = mix(la, lb, filmCurve);
      mixed = mixed * compress + vec3<f32>(lift);
      let lum = fl_luma(mixed);
      mixed = mix(vec3<f32>(lum), mixed, satDrop);
      let warmth = 0.02 * sin(p * 3.14159265);
      mixed.r = mixed.r + warmth;
      mixed.g = mixed.g + warmth * 0.5;
      let strength = params.exposure / 100.0;
      let straight = mix(la, lb, p);
      mixed = mix(straight, mixed, strength * sin(p * 3.14159265));
      let raw_out = clamp(fl_unlin(mixed), vec3<f32>(0.0), vec3<f32>(1.0));
      return vec4<f32>(srgb_to_lin3(raw_out), 1.0);
  }
  ";

/// Dip to black: both clips fade through black.
pub const DIP_TO_BLACK_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct DipParams {
    progress: f32,
};
@group(0) @binding(3) var<uniform> params: DipParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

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
fn fs_dip_to_black(input: VertexOutput) -> @location(0) vec4<f32> {
    let black_phase = select(1.0 - params.progress * 2.0, (params.progress - 0.5) * 2.0, params.progress >= 0.5);
    var raw: vec3<f32>;
    if (params.progress < 0.5) {
        let a = lin_to_srgb3(textureSample(texture_a, input_sampler, input.uv).rgb);
        raw = a * black_phase;
    } else {
        let b = lin_to_srgb3(textureSample(texture_b, input_sampler, input.uv).rgb);
        raw = b * black_phase;
    }
    return vec4<f32>(srgb_to_lin3(raw), 1.0);
}
";

/// Dip to white: both clips fade through white.
pub const DIP_TO_WHITE_FRAGMENT: &str = r"
@group(0) @binding(0) var texture_a: texture_2d<f32>;
@group(0) @binding(1) var texture_b: texture_2d<f32>;
@group(0) @binding(2) var input_sampler: sampler;

struct DipWhiteParams {
    progress: f32,
    /// The dip colour, 0..1 channels — the canonical colour convention.
    dip_r: f32,
    dip_g: f32,
    dip_b: f32,
};
@group(0) @binding(3) var<uniform> params: DipWhiteParams;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@fragment
fn fs_dip_to_white(input: VertexOutput) -> @location(0) vec4<f32> {
    let white_phase = select(1.0 - params.progress * 2.0, (params.progress - 0.5) * 2.0, params.progress >= 0.5);
    // The dip COLOUR, not a hard-coded white. The retired shader always
    // dipped through white, so the `dipColor` control did nothing.
    let dip = vec3<f32>(params.dip_r, params.dip_g, params.dip_b);
    if (params.progress < 0.5) {
        let a = textureSample(texture_a, input_sampler, input.uv);
        let r = a.r * white_phase + dip.r * (1.0 - white_phase);
        let g = a.g * white_phase + dip.g * (1.0 - white_phase);
        let b = a.b * white_phase + dip.b * (1.0 - white_phase);
        return vec4(r, g, b, a.a);
    } else {
        let b = textureSample(texture_b, input_sampler, input.uv);
        let r = b.r * white_phase + dip.r * (1.0 - white_phase);
        let g = b.g * white_phase + dip.g * (1.0 - white_phase);
        let b2 = b.b * white_phase + dip.b * (1.0 - white_phase);
        return vec4(r, g, b2, b.a);
    }
}
";
