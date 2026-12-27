use crate::*;

/// Apply a transition pixel for the CPU fallback renderer.
/// This mirrors the GPU WGSL shaders for each transition kind.
pub(crate) fn apply_transition_pixel(
    kind: &str,
    progress: f64,
    params: &HashMap<String, f64>,
    a_r: u8,
    a_g: u8,
    a_b: u8,
    a_a: u8,
    b_r: u8,
    b_g: u8,
    b_b: u8,
    b_a: u8,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
) -> (u8, u8, u8, u8) {
    let p = progress as f32;
    // GPU fragment uvs sit at pixel CENTERS (fullscreen-quad interpolation),
    // so the CPU mirror must use (x + 0.5) / w — not the corner x/w. This
    // half-pexel is what keeps wipe geometry parity-exact on both backends.
    let uv_x = (x as f32 + 0.5) / w as f32;
    let uv_y = (y as f32 + 0.5) / h as f32;

    match kind {
        // â”€â”€ Dissolve family (CPU fallback â€” same as transition_opacity) â”€â”€
        "ocx-cross-dissolve" | "fade" => {
            // Match the GPU's premultiplied linear-light interpolation.
            mix_dissolve_rgba([a_r, a_g, a_b, a_a], [b_r, b_g, b_b, b_a], p)
        }
        "ocx-additive-dissolve" => {
            // THE DONOR'S LAW (donor `transitions/legacy.rs:107-112`):
            //
            // ```text
            // "ocx-tr-additive-dissolve" => {
            //     let (ka, kb) = ((2.0 * (1.0 - p)).min(1.0), (2.0 * p).min(1.0));
            //     out.px = (x * ka + y * kb).min(1.0);
            // }
            // ```
            //
            // A is ATTENUATED to 2(1-p) and B is boosted to 2p, so the
            // overlap accumulates the highlights and clamps - which is the
            // "additive" look. The retired CPU arm was `a + b*p` in sRGB
            // bytes: no attenuation of A, no boost of B, and the wrong
            // colour space (the donor works in linear light).
            let ka = (2.0 * (1.0 - p)).min(1.0);
            let kb = (2.0 * p).min(1.0);
            let la = srgb_to_linear(a_r as f64 / 255.0);
            let lb = srgb_to_linear(b_r as f64 / 255.0);
            let lg = srgb_to_linear(a_g as f64 / 255.0);
            let lgb = srgb_to_linear(b_g as f64 / 255.0);
            let lbb = srgb_to_linear(a_b as f64 / 255.0);
            let lbbb = srgb_to_linear(b_b as f64 / 255.0);
            let r = (la * ka as f64 + lb * kb as f64).min(1.0);
            let g = (lg * ka as f64 + lgb * kb as f64).min(1.0);
            let b = (lbb * ka as f64 + lbbb * kb as f64).min(1.0);
            (
                (linear_to_srgb(r) * 255.0 + 0.5) as u8,
                (linear_to_srgb(g) * 255.0 + 0.5) as u8,
                (linear_to_srgb(b) * 255.0 + 0.5) as u8,
                a_a,
            )
        }
        // \u{2500}\u{2500} Adopted donor dissolves (vendor/transitions/dissolve.rs) \u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}
        //
        // The donor's dissolves are LINEAR-LIGHT PREMULTIPLIED, so the colour
        // bridge is: decode sRGB -> linear -> premultiply, run the donor's
        // maths verbatim, then unpremultiply -> encode sRGB. The same bridge
        // the other vendor modules use.
        //
        // These are DONOR-FAITHFUL: the donor's `dissolve.rs` maths is used
        // as-is, including its burn order, luma threshold, hold window and
        // non-additive brightness comparison.
        "ocx-burn-alpha" | "ocx-dip-to-color" | "ocx-luma-fade" | "ocx-non-additive-dissolve" => {
            use vendor::transitions::dissolve as donor;
            use vendor::transitions::Tx;
            let tx = Tx::new(kind, p, params, w, h);
            let a = vendor::transitions::decode(a_r, a_g, a_b, a_a);
            let b = vendor::transitions::decode(b_r, b_g, b_b, b_a);
            let c = match kind {
                "ocx-burn-alpha" => donor::burn_alpha(&tx, a, b, x as f32 + 0.5, y as f32 + 0.5),
                "ocx-dip-to-color" => donor::dip_to_color(&tx, a, b),
                "ocx-luma-fade" => donor::luma_fade(&tx, a, b),
                _ => donor::non_additive_dissolve(&tx, a, b),
            };
            vendor::transitions::encode(c)
        }
        // â”€â”€ Push: B pushes A out â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        // direction: 0=left, 1=right, 2=up, 3=down (default 0=left)
        "ocx-push" => {
            let direction = params.get("direction").copied().unwrap_or(0.0) as i32;
            let (boundary, _uv_a, _uv_b) = match direction {
                0 => {
                    // push left: A moves left, B comes from right
                    let boundary = 1.0 - p;
                    let uv_a = uv_x + p;
                    let uv_b = uv_x + p - 1.0;
                    (boundary, uv_a, uv_b)
                }
                1 => {
                    // push right: A moves right, B comes from left
                    let boundary = p;
                    let uv_a = uv_x - p;
                    let uv_b = uv_x + 1.0 - p;
                    (boundary, uv_a, uv_b)
                }
                2 => {
                    // push up: A moves up, B comes from bottom
                    let boundary = 1.0 - p;
                    let uv_a = uv_y + p;
                    let uv_b = uv_y + p - 1.0;
                    (boundary, uv_a, uv_b)
                }
                _ => {
                    // push down: A moves down, B comes from top
                    let boundary = p;
                    let uv_a = uv_y - p;
                    let uv_b = uv_y + 1.0 - p;
                    (boundary, uv_a, uv_b)
                }
            };
            let coord = if direction >= 2 { uv_y } else { uv_x };
            if coord < boundary {
                // Sample A (with offset) â€” for CPU, just use A directly
                (a_r, a_g, a_b, a_a)
            } else {
                // Sample B (with offset) â€” for CPU, just use B directly
                (b_r, b_g, b_b, b_a)
            }
        }
        // â”€â”€ Slide: B slides over A (A stays in place) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        // direction: 0=left, 1=right, 2=up, 3=down (default 1=right)
        "slide" => {
            let direction = params.get("direction").copied().unwrap_or(1.0) as i32;
            let (boundary, coord) = match direction {
                0 => (p, uv_x),       // slide left: B enters from right
                1 => (1.0 - p, uv_x), // slide right: B enters from left
                2 => (p, uv_y),       // slide up: B enters from bottom
                _ => (1.0 - p, uv_y), // slide down: B enters from top
            };
            if coord < boundary {
                (a_r, a_g, a_b, a_a)
            } else {
                (b_r, b_g, b_b, b_a)
            }
        }
        // â”€â”€ Wipe: directional wipe with optional softness â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        // direction: 0=left-to-right, 1=right-to-left, 2=top-to-bottom, 3=bottom-to-top
        "wipe" => {
            let direction = params.get("direction").copied().unwrap_or(0.0) as i32;
            let softness = params.get("softness").copied().unwrap_or(0.0) as f32;
            let coord = match direction {
                0 => uv_x,
                1 => 1.0 - uv_x,
                2 => uv_y,
                _ => 1.0 - uv_y,
            };
            if softness > 0.0 {
                let edge = p;
                let t = ((coord - edge + softness) / (2.0 * softness)).clamp(0.0, 1.0);
                // The GPU mixes in LINEAR light (the render target is
                // `Rgba8UnormSrgb`, so the sampled texels are linear and the
                // write re-encodes). The retired CPU arm lerped the sRGB
                // BYTES, so the two backends produced different
                // mid-transition pixels for the same progress.
                mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, t, a_a)
            } else {
                if coord < p {
                    (b_r, b_g, b_b, b_a)
                } else {
                    (a_r, a_g, a_b, a_a)
                }
            }
        }
        // â”€â”€ Iris: circular reveal â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "circle" | "iris-round" => {
            // ONE aspect-corrected radius law, shared with the WGSL and the
            // GLSL:
            //   center = uv - 0.5, with center.x scaled by the aspect
            //   max_r   = |(0.5·aspect, 0.5)|      ← the farthest corner
            //   radius  = progress · max_r
            //
            // The retired CPU law was `p * 0.71` and the WGSL `p *
            // 0.70710678` — three different constants, none of them
            // aspect-corrected. The reveal was therefore an ELLIPSE on a
            // 16:9 frame and stopped short of the corners.
            let aspect = w as f32 / h as f32;
            let dx = (uv_x - 0.5) * aspect;
            let dy = uv_y - 0.5;
            let dist = (dx * dx + dy * dy).sqrt();
            let max_r = 0.5 * ((aspect * aspect) + 1.0).sqrt();
            let radius = p * max_r;
            if dist < radius {
                (b_r, b_g, b_b, b_a)
            } else {
                (a_r, a_g, a_b, a_a)
            }
        }
        // â”€â”€ Iris box: rectangular reveal â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "ocx-iris-box" | "rectangle" => {
            let half = p * 0.5;
            if (uv_x - 0.5).abs() < half && (uv_y - 0.5).abs() < half {
                (b_r, b_g, b_b, b_a)
            } else {
                (a_r, a_g, a_b, a_a)
            }
        }
        // â”€â”€ Iris diamond: diamond-shaped reveal â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "ocx-iris-diamond" => {
            let dx = (uv_x - 0.5).abs();
            let dy = (uv_y - 0.5).abs();
            let dist = dx + dy;
            let radius = p * 1.0;
            if dist < radius {
                (b_r, b_g, b_b, b_a)
            } else {
                (a_r, a_g, a_b, a_a)
            }
        }
        // â”€â”€ Iris cross: cross-shaped reveal â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "ocx-iris-cross" => {
            let dx = (uv_x - 0.5).abs();
            let dy = (uv_y - 0.5).abs();
            let arm_width = p * 0.3;
            if dx < arm_width || dy < arm_width {
                (b_r, b_g, b_b, b_a)
            } else {
                (a_r, a_g, a_b, a_a)
            }
        }
        // â”€â”€ Clock wipe: radial sweep â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "clockWipe" => {
            let start_angle = params.get("startAngle").copied().unwrap_or(-90.0) as f32;
            let start_rad = (start_angle + 180.0) * std::f32::consts::PI / 180.0;
            // The π offset: the sweep starts at 12 o'clock, like the native
            // shader path. The retired CPU arm had NO offset, so it swept
            // 180° away from the GPU — and the CPU's own radial-wipe arm
            // already had the offset, so the CPU was inconsistent with
            // itself as well.
            //
            // The centre is aspect-corrected, so the sweep is a true circle
            // on a non-square frame (the GLSL reference does the same).
            let aspect = w as f32 / h as f32;
            let dx = (uv_x - 0.5) * aspect;
            let dy = uv_y - 0.5;
            let angle = dy.atan2(dx) + std::f32::consts::PI;
            let rel_angle = (angle - start_rad).rem_euclid(2.0 * std::f32::consts::PI);
            let sweep = p * 2.0 * std::f32::consts::PI;
            if rel_angle < sweep {
                (b_r, b_g, b_b, b_a)
            } else {
                (a_r, a_g, a_b, a_a)
            }
        }
        // â”€â”€ Star: star-shaped reveal â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "star" => {
            let cx = 0.5;
            let cy = 0.5;
            let dx = uv_x - cx;
            let dy = uv_y - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let angle = dy.atan2(dx);
            // 5-pointed star radius modulation
            let star_r = 0.3 + 0.1 * (5.0 * angle).cos();
            let radius = p * star_r * 2.0;
            if dist < radius {
                (b_r, b_g, b_b, b_a)
            } else {
                (a_r, a_g, a_b, a_a)
            }
        }
        // â”€â”€ Page peel: simplified peel effect â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "ocx-page-peel" | "ocx-page-turn" => {
            // The VERTICAL FOLD model, ported from the native WGSL, so the CPU
            // and the GPU draw the same transition.
            //
            // The retired CPU arm drew a top-left corner TRIANGLE with a
            // fake shadow while the WGSL drew a vertical fold at
            // `x = 1 - progress` — two different transitions under one kind.
            let fold_pos = 1.0 - p;
            let dist_to_fold = uv_x - fold_pos;
            if kind == "ocx-page-peel" {
                // PAGE PEEL: the outgoing side folds away with a shadow.
                if dist_to_fold > 0.0 {
                    let shadow = ((dist_to_fold - 0.0) / 0.15).clamp(0.0, 1.0);
                    let shadow = shadow * shadow * (3.0 - 2.0 * shadow); // smoothstep
                    let k = 0.5 + 0.5 * shadow;
                    (
                        (a_r as f32 * k) as u8,
                        (a_g as f32 * k) as u8,
                        (a_b as f32 * k) as u8,
                        a_a,
                    )
                } else {
                    (b_r, b_g, b_b, b_a)
                }
            } else {
                // PAGE TURN: the same fold, plus the thin underside band.
                if dist_to_fold > 0.0 {
                    let t = (dist_to_fold / 0.2).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t); // smoothstep
                    let k = 0.4 + 0.6 * s;
                    (
                        (a_r as f32 * k) as u8,
                        (a_g as f32 * k) as u8,
                        (a_b as f32 * k) as u8,
                        a_a,
                    )
                } else if dist_to_fold > -0.08 {
                    (
                        (a_r as f32 * 0.6) as u8,
                        (a_g as f32 * 0.6) as u8,
                        (a_b as f32 * 0.6) as u8,
                        a_a,
                    )
                } else {
                    (b_r, b_g, b_b, b_a)
                }
            }
        }
        // â”€â”€ Dip to black: both clips fade through black â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "ocx-dip-to-black" => {
            let black_phase = if p < 0.5 {
                1.0 - p * 2.0
            } else {
                (p - 0.5) * 2.0
            };
            if p < 0.5 {
                // A fading to black
                let r = a_r as f32 * black_phase;
                let g = a_g as f32 * black_phase;
                let b = a_b as f32 * black_phase;
                (r as u8, g as u8, b as u8, a_a)
            } else {
                // B fading from black
                let r = b_r as f32 * black_phase;
                let g = b_g as f32 * black_phase;
                let b = b_b as f32 * black_phase;
                (r as u8, g as u8, b as u8, b_a)
            }
        }
        // â”€â”€ Dip to white: both clips fade through white â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        "ocx-dip-to-white" => {
            // The dip COLOUR, not a hard-coded white. The canonical colour
            // convention is 0..1 channels (`dipColorR/G/B`), the same one the
            // GLSL and the WGSL use.
            let dip_r =
                (params.get("dipColorR").copied().unwrap_or(1.0) as f32 * 255.0).clamp(0.0, 255.0);
            let dip_g =
                (params.get("dipColorG").copied().unwrap_or(1.0) as f32 * 255.0).clamp(0.0, 255.0);
            let dip_b =
                (params.get("dipColorB").copied().unwrap_or(1.0) as f32 * 255.0).clamp(0.0, 255.0);
            let white_phase = if p < 0.5 {
                1.0 - p * 2.0
            } else {
                (p - 0.5) * 2.0
            };
            if p < 0.5 {
                let r = a_r as f32 * white_phase + dip_r * (1.0 - white_phase);
                let g = a_g as f32 * white_phase + dip_g * (1.0 - white_phase);
                let b = a_b as f32 * white_phase + dip_b * (1.0 - white_phase);
                (r as u8, g as u8, b as u8, a_a)
            } else {
                let r = b_r as f32 * white_phase + dip_r * (1.0 - white_phase);
                let g = b_g as f32 * white_phase + dip_g * (1.0 - white_phase);
                let b = b_b as f32 * white_phase + dip_b * (1.0 - white_phase);
                (r as u8, g as u8, b as u8, b_a)
            }
        }
        // â•â•â• 1:1 CPU ports of the GPU wipe/blend shaders (core 36 kinds) â•â•â•
        // Below this line every arm mirrors its WGSL shader exactly:
        //   - Mask-Wipe Core variants (shaders.rs:606) blend in LINEAR space
        //     (sRGB texels auto-decoded/auto-encoded) â€” implemented by
        //     decoding to linear, mixing, re-encoding.
        //   - WIPE-bespoke entry points (shaders.rs:1) mix sRGB-decoded
        //     colors then re-encode â€” a byte-level mix in linear space with
        //     sRGB round-trips on read/write, equivalent to mixing the
        //     decoded floats and re-encoding once.

        // â”€â”€ BAND_WIPE: fs_band_wipe (shaders.rs:82) â”€â”€

        // â”€â”€ CHECKER_WIPE: fs_checker_wipe (shaders.rs:101) â”€â”€

        // â”€â”€ CHECKERBOARD: fs_checkerboard (shaders.rs:114) â”€â”€
        // ── CHECKERBOARD: fs_checkerboard (shaders.rs:114) ──
        "ocx-checkerboard" => {
            let count_w = params
                .get("u_width")
                .or_else(|| params.get("width"))
                .copied()
                .unwrap_or(50.0)
                .max(1.0) as f32;
            let count_h = params
                .get("u_height")
                .or_else(|| params.get("height"))
                .copied()
                .unwrap_or(50.0)
                .max(1.0) as f32;
            // blockSize = count/res → grid = floor(uv * res/count)
            let grid_x = (uv_x * w as f32 / count_w).floor() as i32;
            let grid_y = (uv_y * h as f32 / count_h).floor() as i32;
            let delay = checkerboard_hash(grid_x, grid_y) * 0.5;
            let local_p = ((p - delay) / (1.0 - delay)).clamp(0.0, 1.0);
            let edge = smoothstep_f32(0.3, 0.7, local_p);
            mix_srgb(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // ── RANDOM_BLOCKS: fs_random_blocks (shaders.rs:128) ──
        "ocx-random-blocks" => {
            // The panel's control is `blockSize` (px); `width` / `height` are
            // the retired spellings, kept as aliases. The GPU's
            // `fs_random_blocks` uses the same 30 px default.
            let count_w = params
                .get("blockSize")
                .or_else(|| params.get("u_width"))
                .or_else(|| params.get("width"))
                .copied()
                .unwrap_or(30.0)
                .max(1.0) as f32;
            let count_h = params
                .get("blockSize")
                .or_else(|| params.get("u_height"))
                .or_else(|| params.get("height"))
                .copied()
                .unwrap_or(30.0)
                .max(1.0) as f32;
            let grid_x = (uv_x * w as f32 / count_w).floor() as i32;
            let grid_y = (uv_y * h as f32 / count_h).floor() as i32;
            let hv = checker_wipe_hash(grid_x, grid_y);
            let local_p = ((p - hv) / (1.0 - hv * 0.8)).clamp(0.0, 1.0);
            let edge = if local_p >= 0.5 { 1.0 } else { 0.0 };
            mix_srgb(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // ── RANDOM_WIPE: fs_random_wipe (shaders.rs:157) ──
        "ocx-random-wipe" => {
            let n = random_wipe_hash((uv_x * w as f32).floor() as i32);
            let local_p = ((p - n * 0.5) / (1.0 - n * 0.5)).clamp(0.0, 1.0);
            // step(uv.y, localP): 1 when localP >= uv.y
            let edge = if local_p >= uv_y { 1.0 } else { 0.0 };
            mix_srgb(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // ── VENETIAN_BLINDS: fs_venetian_blinds (shaders.rs:169) ──

        // ── BARN_DOORS: MASK_WIPE v2 (shaders.rs:644) — linear-space blend ──

        // ── INSET: MASK_WIPE v5 (shaders.rs:682) ──
        "ocx-inset" => {
            let soft = params.get("softness").copied().unwrap_or(0.0) as f32 / 0.15 * 0.08;
            let scale = 1.0 - p;
            let d_x = (uv_x - 0.5).abs();
            let d_y = (uv_y - 0.5).abs();
            let half = scale * 0.5;
            let (edge_x, edge_y) = if soft > 0.0 {
                (
                    smoothstep_f32(half - soft, half + soft, d_x),
                    smoothstep_f32(half - soft, half + soft, d_y),
                )
            } else {
                // step(d, halfSize): 1 when d <= halfSize (inside box)
                (
                    if d_x <= half { 1.0 } else { 0.0 },
                    if d_y <= half { 1.0 } else { 0.0 },
                )
            };
            let edge = edge_x * edge_y;
            // mix(color_a, color_b, edge)
            mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // â”€â”€ PINWHEEL: MASK_WIPE v7 (shaders.rs:700) â”€â”€
        "ocx-pinwheel" => {
            let blades = params.get("blades").copied().unwrap_or(4.0).max(1.0) as f32;
            let soft = params.get("softness").copied().unwrap_or(0.0) as f32 / 0.15 * 0.15;
            let aspect = (w as f32 / h as f32).max(0.0001);
            let cx = (uv_x - 0.5) * aspect;
            let cy = uv_y - 0.5;
            let ang = cy.atan2(cx) + std::f32::consts::PI;
            let blade_angle = 2.0 * std::f32::consts::PI / blades;
            let rel_angle = ang - blade_angle * (ang / blade_angle).floor();
            let blade_p = rel_angle / blade_angle;
            let edge = if soft > 0.0 {
                smoothstep_f32(p - soft, p + soft, blade_p)
            } else {
                if blade_p <= p {
                    1.0
                } else {
                    0.0
                }
            };
            mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // â”€â”€ RADIAL_WIPE: MASK_WIPE v4 (shaders.rs:670) â”€â”€
        "ocx-radial-wipe" => {
            let angle_deg = params
                .get("angle")
                .or_else(|| params.get("startAngle"))
                .copied()
                .unwrap_or(0.0) as f32;
            let soft = params.get("softness").copied().unwrap_or(0.0) as f32 / 0.15 * 0.3;
            let aspect = (w as f32 / h as f32).max(0.0001);
            let cx = (uv_x - 0.5) * aspect;
            let cy = uv_y - 0.5;
            let ang = cy.atan2(cx) + std::f32::consts::PI;
            let start_rad = (angle_deg + 180.0) * std::f32::consts::PI / 180.0;
            let rel_angle = (ang - start_rad).rem_euclid(2.0 * std::f32::consts::PI);
            let sweep = p * 2.0 * std::f32::consts::PI;
            let edge = if soft > 0.0 {
                smoothstep_f32(sweep - soft, sweep + soft, rel_angle)
            } else {
                if rel_angle <= sweep {
                    1.0
                } else {
                    0.0
                }
            };
            mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // â”€â”€ SPIRAL_BOXES: MASK_WIPE v10 (shaders.rs:726) â”€â”€
        "ocx-spiral-boxes" => {
            let aspect = (w as f32 / h as f32).max(0.0001);
            let cx = (uv_x - 0.5) * aspect;
            let cy = uv_y - 0.5;
            let r = (cx * cx + cy * cy).sqrt();
            let theta = cy.atan2(cx);
            // WGSL fract(x) = x - floor(x) ∈ [0,1); Rust fract() truncates
            // toward zero — use rem_euclid for exact parity.
            let spiral = (theta / (2.0 * std::f32::consts::PI) + r * 3.0 - p * 2.0).rem_euclid(1.0);
            let edge = if spiral <= 0.5 { 1.0 } else { 0.0 };
            mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // â”€â”€ WEDGE_WIPE: MASK_WIPE v12 (shaders.rs:744) â”€â”€
        "ocx-wedge-wipe" => {
            let soft = params.get("softness").copied().unwrap_or(0.0) as f32 / 0.15 * 0.2;
            let aspect = (w as f32 / h as f32).max(0.0001);
            let cx = (uv_x - 0.5) * aspect;
            let cy = uv_y - 0.5;
            let ang = cy.atan2(cx);
            let wedge = ang.sin().abs();
            let edge = if soft > 0.0 {
                smoothstep_f32(p - soft, p + soft, wedge)
            } else {
                if wedge <= p {
                    1.0
                } else {
                    0.0
                }
            };
            mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, edge, a_a)
        }
        // â”€â”€ ZIG_ZAG_BLOCKS: MASK_WIPE v13 (shaders.rs:754) â”€â”€

        // â”€â”€ CENTER_SPLIT: MASK_WIPE v14 (shaders.rs:769) â”€â”€
        "ocx-center-split" => {
            // The panel's control is `splitDirection` (a SELECT), and the
            // encoder turns it into the OPTION INDEX: 0 = horizontal,
            // 1 = vertical. `splitDir` / `orientation` are the retired
            // spellings, kept as aliases for projects saved before the
            // rename.
            let orientation = params
                .get("splitDirection")
                .or_else(|| params.get("splitDir"))
                .or_else(|| params.get("orientation"))
                .copied()
                .unwrap_or(0.0) as f32;
            // `softness` arrives as the canonical BAND (0..0.15); the
            // backend undoes that scale ONCE to recover the 0..1 normalized
            // softness the edge factors below were written against.
            // Dividing the band by 100 again is the double conversion that
            // made the native wipe 666x too wide.
            let soft = params.get("softness").copied().unwrap_or(0.0) as f32 / 0.15 * 0.05;
            let split = p * 0.5;
            let e = if orientation < 0.5 {
                let left_edge = 0.5 - split;
                let right_edge = 0.5 + split;
                if soft > 0.0 {
                    let left = smoothstep_f32(left_edge - soft, left_edge + soft, uv_x);
                    let right = 1.0 - smoothstep_f32(right_edge - soft, right_edge + soft, uv_x);
                    1.0 - left * right
                } else {
                    let l = if uv_x >= left_edge { 1.0 } else { 0.0 };
                    let r = if uv_x <= right_edge { 1.0 } else { 0.0 };
                    l * r
                }
            } else {
                let top_edge = 0.5 - split;
                let bottom_edge = 0.5 + split;
                if soft > 0.0 {
                    let top = smoothstep_f32(top_edge - soft, top_edge + soft, uv_y);
                    let bottom = 1.0 - smoothstep_f32(bottom_edge - soft, bottom_edge + soft, uv_y);
                    1.0 - top * bottom
                } else {
                    let t = if uv_y >= top_edge { 1.0 } else { 0.0 };
                    let b = if uv_y <= bottom_edge { 1.0 } else { 0.0 };
                    t * b
                }
            };
            // mix(color_a, color_b, e) â€” e=1 inside the split (B revealed)
            mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, e, a_a)
        }
        // â”€â”€ PAINT_SPLATTER: fs_fi_paint_splatter (uses iinoise, sRGB mix) â”€â”€

        // â”€â”€ FILM_DISSOLVE: fs_film_dissolve (shaders.rs:2303) â”€â”€
        // Optical-printer curve. Inputs: sRGB texels â†’ lin_to_srgb3 = decode
        // (no-op on decoded values) â†’ fl_lin Î³2.2 â†’ curve â†’ fl_unlin Î³0.4545.
        "ocx-film-dissolve" => {
            // The panel's control is `u_exposure`; `exposure` is the
            // retired spelling, kept as an alias.
            let exposure = params
                .get("u_exposure")
                .or_else(|| params.get("exposure"))
                .copied()
                .unwrap_or(30.0) as f32;
            let p_f = p as f64;
            // a, b are sRGB byte values; lin_to_srgb3(decoded) â‰ˆ byte/255.
            let la = [
                (a_r as f64 / 255.0).powf(2.2),
                (a_g as f64 / 255.0).powf(2.2),
                (a_b as f64 / 255.0).powf(2.2),
            ];
            let lb = [
                (b_r as f64 / 255.0).powf(2.2),
                (b_g as f64 / 255.0).powf(2.2),
                (b_b as f64 / 255.0).powf(2.2),
            ];
            let film_curve = 1.0 - (1.0 - p_f).powi(3);
            let lift = 0.03 * (1.0 - (2.0 * p_f - 1.0).abs());
            let compress = 0.95;
            let sat_drop = 1.0 - 0.15 * (p_f * std::f64::consts::PI).sin();
            let mut mixed = [
                la[0] + (lb[0] - la[0]) * film_curve,
                la[1] + (lb[1] - la[1]) * film_curve,
                la[2] + (lb[2] - la[2]) * film_curve,
            ];
            for c in mixed.iter_mut() {
                *c = *c * compress + lift;
            }
            let lum = mixed[0] * 0.2126 + mixed[1] * 0.7152 + mixed[2] * 0.0722;
            let warmth = 0.02 * (p_f * std::f64::consts::PI).sin();
            for c in 0..3 {
                mixed[c] = lum + (mixed[c] - lum) * sat_drop;
            }
            mixed[0] += warmth;
            mixed[1] += warmth * 0.5;
            let strength = exposure as f64 / 100.0;
            let straight = [
                la[0] + (lb[0] - la[0]) * p_f,
                la[1] + (lb[1] - la[1]) * p_f,
                la[2] + (lb[2] - la[2]) * p_f,
            ];
            let w = strength * (p_f * std::f64::consts::PI).sin();
            for c in 0..3 {
                mixed[c] = straight[c] + (mixed[c] - straight[c]) * w;
            }
            (
                ((mixed[0].clamp(0.0, 1.0)).powf(0.4545) * 255.0 + 0.5) as u8,
                ((mixed[1].clamp(0.0, 1.0)).powf(0.4545) * 255.0 + 0.5) as u8,
                ((mixed[2].clamp(0.0, 1.0)).powf(0.4545) * 255.0 + 0.5) as u8,
                a_a,
            )
        }
        // â”€â”€ Unknown transition kind: fall back to cross-dissolve â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        _ => {
            // Unknown or unimplemented transition kind. NEVER fail the
            // export: degrade to cross-dissolve (duration, timing and
            // overlap are preserved by the evaluator/builder). Log once per
            // (job, kind) so developers see the gap without flooding per-pixel
            // logs â€” `RENDERER_TRANSITION_DEGRADE` is a rate-limited,
            // once-per-kind diagnostic.
            warn_once_per_kind(kind);
            let r = a_r as f32 + (b_r as f32 - a_r as f32) * p;
            let g = a_g as f32 + (b_g as f32 - a_g as f32) * p;
            let b = a_b as f32 + (b_b as f32 - a_b as f32) * p;
            (r as u8, g as u8, b as u8, a_a)
        }
    }
}

/// Kinds already reported as degraded during this process. Diagnostics are
/// per-process once-per-kind; a 500-frame export emits at most one line per
/// unknown kind.
static DEGRADE_REPORTED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

pub(crate) fn warn_once_per_kind(kind: &str) {
    let mut reported = DEGRADE_REPORTED.lock().unwrap_or_else(|p| p.into_inner());
    if reported.insert(kind.to_string()) {
        tracing::error!(
            "[RENDERER_TRANSITION_DEGRADE] transition kind '{}' has no dedicated CPU \
             implementation â€” rendering cross-dissolve fallback (export continues). \
             Add the kind to apply_transition_pixel and CPU_IMPLEMENTED_TRANSITION_KINDS.",
            kind
        );
    }
}

// â”€â”€â”€ Frame-level CPU transition implementations â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
//
// 1:1 Rust ports of the WGSL shaders in `ner_gpu::shaders` (which are
// themselves faithful ports of the Preview GLSL). Kinds that need
// neighborhood sampling (transforms, blends with wide support)
// cannot be expressed per-pixel, so they render here against the full
// A/B buffers. All math mirrors the WGSL exactly: linear-space blending
// on sRGB-decoded texels, the same hash tables, the same smoothstep/step
// decisions.

/// The GPU wipe shaders' deterministic hash tables (shaders.rs:39-65).
/// CHECKER_WIPE_HASH: 4Ã—4, CHECKERBOARD_HASH: 2Ã—2, RANDOM_WIPE_HASH: 64 columns.
const CHECKER_WIPE_HASH: [f32; 16] = [
    0.0,
    0.25,
    0.4296875,
    0.17578125,
    0.24609375,
    0.59765625,
    0.638671875,
    0.234375,
    0.15625,
    0.25,
    0.9375,
    0.556640625,
    0.04296875,
    0.7646484375,
    0.6953125,
    0.1943359375,
];
const CHECKERBOARD_HASH: [f32; 4] = [0.0, 0.25, 0.24609375, 0.59765625];
const RANDOM_WIPE_HASH: [f32; 64] = [
    0.0, 0.25, 0.4296875, 0.17578125, 0.5, 0.23828125, 0.09375, 0.56835938, 0.4140625, 0.07128906,
    0.0859375, 0.33105469, 0.69140625, 0.47314453, 0.445, 0.61132813, 0.71484375, 0.32226563,
    0.66210938, 0.0078125, 0.953125, 0.13671875, 0.37255859, 0.78515625, 0.29370117, 0.37890625,
    0.68457031, 0.67578125, 0.71484375, 0.734375, 0.1796875, 0.22070313, 0.12109375, 0.64453125,
    0.86328125, 0.34550476, 0.5, 0.27636719, 0.54296875, 0.69921875, 0.70703125, 0.640625,
    0.13867188, 0.328125, 0.52832031, 0.73828125, 0.68505859, 0.76171875, 0.73339844, 0.22265625,
    0.7734375, 0.58203125, 0.54101563, 0.13671875, 0.6875, 0.85351563, 0.16796875, 0.57617188,
    0.25, 0.66113281, 0.94140625, 0.1328125, 0.953125, 0.72265625,
];
pub(crate) fn checker_wipe_hash(gx: i32, gy: i32) -> f32 {
    let x = gx.clamp(0, 3) as usize;
    let y = gy.clamp(0, 3) as usize;
    CHECKER_WIPE_HASH[y * 4 + x]
}
pub(crate) fn checkerboard_hash(gx: i32, gy: i32) -> f32 {
    let x = gx.clamp(0, 1) as usize;
    let y = gy.clamp(0, 1) as usize;
    CHECKERBOARD_HASH[y * 2 + x]
}
pub(crate) fn random_wipe_hash(col: i32) -> f32 {
    RANDOM_WIPE_HASH[col.clamp(0, 63) as usize]
}

/// Cross-backend deterministic integer hash (WGSL `ihash`, shaders.rs:3281).
/// `p` is the lattice coordinate (floor'd), matching i32 conversion in WGSL.
pub fn ihash(x: f32, y: f32) -> f32 {
    let n = (x as i32)
        .wrapping_mul(374761393i32)
        .wrapping_add((y as i32).wrapping_mul(668265263i32));
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177i32);
    let n = n ^ (n >> 16);
    (n & 0x7fffffff) as f32 / 2147483647.0
}

/// Cross-backend deterministic value noise (WGSL `iinoise`, shaders.rs:3287).
pub fn iinoise(px: f32, py: f32) -> f32 {
    let ix = px.floor();
    let iy = py.floor();
    let fx = px - ix;
    let fy = py - iy;
    let ffx = fx * fx * (3.0 - 2.0 * fx);
    let ffy = fy * fy * (3.0 - 2.0 * fy);
    let a = ihash(ix, iy);
    let b = ihash(ix + 1.0, iy);
    let c = ihash(ix, iy + 1.0);
    let d = ihash(ix + 1.0, iy + 1.0);
    (a * (1.0 - ffx) + b * ffx) * (1.0 - ffy) + (c * (1.0 - ffx) + d * ffx) * ffy
}

#[inline]
pub(crate) fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// sRGB-domain mix: replicates the WIPE-bespoke shaders' pipeline — decode
/// texels to sRGB floats (`lin_to_srgb3`), mix in sRGB space, re-encode once
/// (`srgb_to_lin3` on write). The decode+encode round-trip is the identity,
/// so this is a plain byte lerp.
#[inline]
pub(crate) fn mix_srgb(
    ar: u8,
    ag: u8,
    ab: u8,
    br: u8,
    bg: u8,
    bb: u8,
    t: f32,
    alpha: u8,
) -> (u8, u8, u8, u8) {
    let r = ar as f32 + (br as f32 - ar as f32) * t;
    let g = ag as f32 + (bg as f32 - ag as f32) * t;
    let b = ab as f32 + (bb as f32 - ab as f32) * t;
    (r as u8, g as u8, b as u8, alpha)
}

/// Interpolate straight-alpha inputs in premultiplied linear light, then
/// return straight-alpha pixels for the ordinary compositor.
fn mix_dissolve_rgba(a: [u8; 4], b: [u8; 4], t: f32) -> (u8, u8, u8, u8) {
    let t = (t as f64).clamp(0.0, 1.0);
    let wa = a[3] as f64 / 255.0 * (1.0 - t);
    let wb = b[3] as f64 / 255.0 * t;
    let alpha = wa + wb;
    if alpha <= 0.0 {
        return (0, 0, 0, 0);
    }
    let mut rgb = [0u8; 3];
    for c in 0..3 {
        let linear = (srgb_to_linear(a[c] as f64 / 255.0) * wa
            + srgb_to_linear(b[c] as f64 / 255.0) * wb) / alpha;
        rgb[c] = (linear_to_srgb(linear.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8;
    }
    (rgb[0], rgb[1], rgb[2], (alpha * 255.0 + 0.5) as u8)
}

/// Linear-domain mix: replicates the Mask-Wipe Core shaders' `mix()` on
/// wgpu-decoded (linear) texel values, with one sRGB re-encode on write.
#[inline]
pub(crate) fn mix_linear(
    ar: u8,
    ag: u8,
    ab: u8,
    br: u8,
    bg: u8,
    bb: u8,
    t: f32,
    alpha: u8,
) -> (u8, u8, u8, u8) {
    let lin_a = [
        srgb_to_linear(ar as f64 / 255.0),
        srgb_to_linear(ag as f64 / 255.0),
        srgb_to_linear(ab as f64 / 255.0),
    ];
    let lin_b = [
        srgb_to_linear(br as f64 / 255.0),
        srgb_to_linear(bg as f64 / 255.0),
        srgb_to_linear(bb as f64 / 255.0),
    ];
    let mut out = [0u8; 3];
    for c in 0..3 {
        let mixed = lin_a[c] * (1.0 - t as f64) + lin_b[c] * t as f64;
        out[c] = (linear_to_srgb(mixed.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8;
    }
    (out[0], out[1], out[2], alpha)
}

/// Sample a texel at integer-space coordinates `(sx, sy)` (already multiplied
/// by buffer size), replicating WGSL `textureSampleLevel` with a
/// clamp-to-edge linear sampler. RGB interpolated in LINEAR space (sRGB
/// texels auto-decoded), alpha raw â€” identical to `sample_bilinear` above.
pub(crate) fn sample_buf_clamped(src: &[u8], w: usize, h: usize, sx: f64, sy: f64) -> [f32; 4] {
    let (r, g, b, a) = sample_bilinear(
        src,
        w as u32,
        h as u32,
        sx.clamp(0.0, w as f64),
        sy.clamp(0.0, h as f64),
    );
    [r as f32, g as f32, b as f32, a as f32]
}

/// True when `kind` has a frame-level (buffer-wide) CPU implementation.
/// Band-slide samples A at per-band shifted UVs; whip/cross-zoom blur along
/// multi-tap kernels.
pub(crate) fn is_frame_level_transition(kind: &str) -> bool {
    matches!(kind, "ocx-whip" | "ocx-cross-zoom" | "ocx-band-slide")
        // The ported DONOR transitions are IMAGE-LEVEL: they resample A and
        // B away from the current pixel (a mosaic samples at a block
        // centre, a wipe samples along a field, a card flip samples a
        // warped quad), so they cannot run in the per-pixel path.
        || vendor::transitions::is_frame_level_kind(kind)
}

/// Render a full transition frame. Kinds needing buffer-wide sampling run here;
/// everything else falls through to the per-pixel `apply_transition_pixel`.
/// Returns false when the kind has no frame-level implementation.
pub(crate) fn apply_transition_frame(
    kind: &str,
    progress: f64,
    params: &HashMap<String, f64>,
    buf_a: &[u8],
    buf_b: &[u8],
    out: &mut [u8],
    w: usize,
    h: usize,
) -> bool {
    let p = progress.clamp(0.0, 1.0) as f32;

    // THE DONOR'S CONTRACT (donor `transitions/mod.rs:54-58`): `p = 0` is
    // EXACTLY the outgoing frame and `p = 1` is EXACTLY the incoming frame.
    // The donor short-circuits both ends; the ported kernels are field
    // sweeps that would otherwise land a pixel of the wrong frame on the
    // boundary.
    if p <= 0.0 {
        let n = out.len().min(buf_a.len());
        out[..n].copy_from_slice(&buf_a[..n]);
        return true;
    }
    if p >= 1.0 {
        let n = out.len().min(buf_b.len());
        out[..n].copy_from_slice(&buf_b[..n]);
        return true;
    }

    // THE DONOR'S IMAGE-LEVEL TRANSITIONS.
    //
    // The donor's transitions paint whole frames and resample A and B away
    // from the current pixel, so they get their own path: both source
    // frames are available here, and the vendor's `apply_frame` returns the
    // result in the donor's linear-light premultiplied space, which is
    // encoded back to sRGB u8 here.
    {
        use vendor::transitions::{Ctx, Frame, Tx};
        // The vendor's modules (and Tx definition defaults) are keyed by
        // the DONOR's ids. FX-3: resolve fi-* spellings here so the CPU
        // fallback reaches the donor kernels instead of degrading, and
        // bridge TS control names (blockSize/intensity) onto donor params.
        let donor_id = vendor::transitions::donor_id(kind);
        let bridged;
        let effective_params = if kind.starts_with("fi-") {
            bridged = vendor::transitions::bridge_fi_params(&donor_id, params);
            &bridged
        } else {
            params
        };
        let tx = Tx::new(&donor_id, p, effective_params, w, h);
        let ctx = Ctx {
            tx,
            a: Frame::new(w, h, buf_a),
            b: Frame::new(w, h, buf_b),
        };
        if let Some(lin) = vendor::transitions::apply_frame(&donor_id, &ctx) {
            let n = (w * h).min(lin.len() / 4);
            for i in 0..n {
                let (r, g, b, a) = vendor::transitions::encode([
                    lin[i * 4],
                    lin[i * 4 + 1],
                    lin[i * 4 + 2],
                    lin[i * 4 + 3],
                ]);
                let o = i * 4;
                if o + 3 >= out.len() {
                    break;
                }
                out[o] = r;
                out[o + 1] = g;
                out[o + 2] = b;
                out[o + 3] = a;
            }
            return true;
        }
    }

    // GPU fragment uvs sit at pixel centers (fullscreen quad, NDC half-texel).
    let cuv = |x: usize, y: usize| ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);

    match kind {
        // â”€â”€ WHIP: fs_whip (shaders.rs:3171) â€” directional motion-blur slide â”€â”€
        "ocx-whip" => {
            let dir = params.get("direction").copied().unwrap_or(1.0) as f32;
            // The panel's control is `blur` (the donor's parameter name);
            // `blurAmount` is the retired spelling, kept as an alias.
            let blur_px = params
                .get("blur")
                .or_else(|| params.get("blurAmount"))
                .copied()
                .unwrap_or(30.0) as f32
                / 100.0
                * 20.0;
            for y in 0..h {
                for x in 0..w {
                    let (uv_x, uv_y) = cuv(x, y);
                    let mut color = [0.0f32; 3];
                    let mut total = 0.0f32;
                    let mut i = -4.0f32;
                    loop {
                        if i > 4.0 {
                            break;
                        }
                        let weight = -i.abs() / 5.0 + 1.0;
                        let mut t = p + i * blur_px / 64.0 * 0.1;
                        t = t.clamp(0.0, 1.0);
                        let (mut off_x, mut off_y) = (0.0f32, 0.0f32);
                        let (mut bs_x, mut bs_y) = (0.0f32, 0.0f32);
                        if dir < 0.5 {
                            off_x = t;
                            bs_x = 1.0;
                        } else if dir < 1.5 {
                            off_x = -t;
                            bs_x = -1.0;
                        } else if dir < 2.5 {
                            off_y = t;
                            bs_y = 1.0;
                        } else {
                            off_y = -t;
                            bs_y = -1.0;
                        }
                        let a = sample_buf_clamped(
                            buf_a,
                            w,
                            h,
                            (uv_x + off_x) as f64 * w as f64,
                            (uv_y + off_y) as f64 * h as f64,
                        );
                        let b = sample_buf_clamped(
                            buf_b,
                            w,
                            h,
                            (uv_x + off_x - bs_x) as f64 * w as f64,
                            (uv_y + off_y - bs_y) as f64 * h as f64,
                        );
                        // step(uv.x + off.x, progress): 1 when progress >= uv.x + off.x
                        let edge = if p >= uv_x + off_x { 1.0 } else { 0.0 };
                        for c in 0..3 {
                            color[c] += (a[c] + (b[c] - a[c]) * edge) * weight;
                        }
                        total += weight;
                        i += 1.0;
                    }
                    let idx = (y * w + x) * 4;
                    // srgb_to_lin3(color / total) â†’ sRGB write re-encodes: the
                    // round-trip is the identity, so the byte value passes through.
                    for c in 0..3 {
                        let v = (color[c] / total).clamp(0.0, 255.0);
                        out[idx + c] = (v + 0.5) as u8;
                    }
                    out[idx + 3] = 255;
                }
            }
            true
        }

        // â”€â”€ CROSS_ZOOM: fs_cross_zoom (shaders.rs:3200) â€” zoom + radial blur â”€â”€
        "ocx-cross-zoom" => {
            let zoom = params.get("zoomAmount").copied().unwrap_or(200.0) as f32 / 100.0;
            let sin_p = (p * std::f32::consts::PI).sin();
            let scale_a = 1.0 + p * (zoom - 1.0);
            let scale_b = zoom - p * (zoom - 1.0);
            for y in 0..h {
                for x in 0..w {
                    let (uv_x, uv_y) = cuv(x, y);
                    let uv_a_x = (uv_x - 0.5) / scale_a + 0.5;
                    let uv_a_y = (uv_y - 0.5) / scale_a + 0.5;
                    let uv_b_x = (uv_x - 0.5) / scale_b + 0.5;
                    let uv_b_y = (uv_y - 0.5) / scale_b + 0.5;
                    let dir_x = 0.5 - uv_x;
                    let dir_y = 0.5 - uv_y;
                    let blur_strength = sin_p * 0.03;
                    // Linear-space accumulation (sRGB texels auto-decoded on sample).
                    let mut color_a = [0.0f64; 3];
                    let mut color_b = [0.0f64; 3];
                    let mut total = 0.0f32;
                    for i in 0..24i32 {
                        let t = i as f32 / 24.0;
                        let weight = 1.0 - (t - 0.5).abs() * 0.5;
                        let off_x = dir_x * t * blur_strength;
                        let off_y = dir_y * t * blur_strength;
                        let sa_x = uv_a_x + off_x;
                        let sa_y = uv_a_y + off_y;
                        let sb_x = uv_b_x + off_x;
                        let sb_y = uv_b_y + off_y;
                        if (0.0..=1.0).contains(&sa_x) && (0.0..=1.0).contains(&sa_y) {
                            let s = sample_buf_clamped(
                                buf_a,
                                w,
                                h,
                                sa_x as f64 * w as f64,
                                sa_y as f64 * h as f64,
                            );
                            for c in 0..3 {
                                color_a[c] += srgb_to_linear(s[c] as f64 / 255.0) * weight as f64;
                            }
                        }
                        if (0.0..=1.0).contains(&sb_x) && (0.0..=1.0).contains(&sb_y) {
                            let s = sample_buf_clamped(
                                buf_b,
                                w,
                                h,
                                sb_x as f64 * w as f64,
                                sb_y as f64 * h as f64,
                            );
                            for c in 0..3 {
                                color_b[c] += srgb_to_linear(s[c] as f64 / 255.0) * weight as f64;
                            }
                        }
                        total += weight;
                    }
                    let mut color_a = [
                        linear_to_srgb(color_a[0] / total as f64) * 255.0,
                        linear_to_srgb(color_a[1] / total as f64) * 255.0,
                        linear_to_srgb(color_a[2] / total as f64) * 255.0,
                    ];
                    let mut color_b = [
                        linear_to_srgb(color_b[0] / total as f64) * 255.0,
                        linear_to_srgb(color_b[1] / total as f64) * 255.0,
                        linear_to_srgb(color_b[2] / total as f64) * 255.0,
                    ];
                    // Chromatic aberration: r/b channel taps re-encode per sample.
                    let chrom_x = dir_x * 0.008 * sin_p;
                    let chrom_y = dir_y * 0.008 * sin_p;
                    let inb = |v: f32| (0.0..=1.0).contains(&v);
                    if inb(uv_a_x + chrom_x) && inb(uv_a_y + chrom_y) {
                        let s = sample_buf_clamped(
                            buf_a,
                            w,
                            h,
                            (uv_a_x + chrom_x) as f64 * w as f64,
                            (uv_a_y + chrom_y) as f64 * h as f64,
                        );
                        color_a[0] = s[0] as f64;
                    }
                    if inb(uv_a_x - chrom_x) && inb(uv_a_y - chrom_y) {
                        let s = sample_buf_clamped(
                            buf_a,
                            w,
                            h,
                            (uv_a_x - chrom_x) as f64 * w as f64,
                            (uv_a_y - chrom_y) as f64 * h as f64,
                        );
                        color_a[2] = s[2] as f64;
                    }
                    if inb(uv_b_x + chrom_x) && inb(uv_b_y + chrom_y) {
                        let s = sample_buf_clamped(
                            buf_b,
                            w,
                            h,
                            (uv_b_x + chrom_x) as f64 * w as f64,
                            (uv_b_y + chrom_y) as f64 * h as f64,
                        );
                        color_b[0] = s[0] as f64;
                    }
                    if inb(uv_b_x - chrom_x) && inb(uv_b_y - chrom_y) {
                        let s = sample_buf_clamped(
                            buf_b,
                            w,
                            h,
                            (uv_b_x - chrom_x) as f64 * w as f64,
                            (uv_b_y - chrom_y) as f64 * h as f64,
                        );
                        color_b[2] = s[2] as f64;
                    }
                    let dissolve = smoothstep_f32(0.3, 0.7, p);
                    let exposure = 1.0 + 0.15 * sin_p;
                    let idx = (y * w + x) * 4;
                    for c in 0..3 {
                        let blended = color_a[c] + (color_b[c] - color_a[c]) * dissolve as f64;
                        let lin =
                            srgb_to_linear((blended * exposure as f64 / 255.0).clamp(0.0, 1.0));
                        out[idx + c] = (linear_to_srgb(lin.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8;
                    }
                    out[idx + 3] = 255;
                }
            }
            true
        }

        // â”€â”€ BAND_SLIDE: fs_transform_core v==3 (shaders.rs:1923) â€” strip slide â”€â”€
        "ocx-band-slide" => {
            let direction = params.get("direction").copied().unwrap_or(0.0) as f32;
            let bands = params.get("bands").copied().unwrap_or(4.0).max(1.0) as f32;
            for y in 0..h {
                for x in 0..w {
                    let (uv_x, uv_y) = cuv(x, y);
                    // shifted = uv + p * d, d alternates Â±1 per band
                    let (sx, sy);
                    if direction < 2.0 {
                        let band = (uv_y * bands).floor();
                        let d = if (band as i64) % 2 != 0 { -1.0 } else { 1.0 };
                        sx = uv_x + p * d;
                        sy = uv_y;
                    } else {
                        let band = (uv_x * bands).floor();
                        let d = if (band as i64) % 2 != 0 { -1.0 } else { 1.0 };
                        sx = uv_x;
                        sy = uv_y + p * d;
                    }
                    let idx = (y * w + x) * 4;
                    if sx >= 0.0 && sx <= 1.0 && sy >= 0.0 && sy <= 1.0 {
                        let s = sample_buf_clamped(
                            buf_a,
                            w,
                            h,
                            sx as f64 * w as f64,
                            sy as f64 * h as f64,
                        );
                        out[idx] = s[0] as u8;
                        out[idx + 1] = s[1] as u8;
                        out[idx + 2] = s[2] as u8;
                    } else {
                        let bi = idx;
                        out[idx] = buf_b[bi];
                        out[idx + 1] = buf_b[bi + 1];
                        out[idx + 2] = buf_b[bi + 2];
                    }
                    out[idx + 3] = 255;
                }
            }
            true
        }

        // â”€â”€ MORPH_CUT: fs_morph_cut (shaders.rs:1523) â€” block-match warp â”€â”€
        _ => false,
    }
}
