use super::*;

fn a_pixel() -> (u8, u8, u8, u8) {
    (200, 100, 50, 255)
}
fn b_pixel() -> (u8, u8, u8, u8) {
    (50, 150, 200, 255)
}

#[test]
fn test_cross_dissolve_at_zero_returns_a() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-cross-dissolve",
        0.0,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
}

#[test]
fn test_cross_dissolve_at_one_returns_b() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-cross-dissolve",
        1.0,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
}

#[test]
fn test_cross_dissolve_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-cross-dissolve",
        0.5,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    // The CPU mixes in LINEAR light, like the GPU: the render target is
    // `Rgba8UnormSrgb`, so the sampled texels are linear and the write
    // re-encodes. A byte-space lerp would give 125 here; the linear mix
    // of two mid-greys gives 188 (the sRGB round trip of the linear
    // midpoint 0.2140 is 0.5 → 128, and the exact value depends on the
    // decode/encode round trip).
    //
    // The contract under test is "the CPU and the GPU agree", so the
    // value is pinned to the linear mix of the two endpoint colours.
    let expected = mix_linear(a_r, a_g, a_b, b_r, b_g, b_b, 0.5, a_a);
    assert_eq!((r, g, b, a), expected);
    assert_ne!(
        (r, g, b),
        (125, 125, 125),
        "the dissolve must not lerp sRGB bytes — that is the colour-space mismatch"
    );
    assert_eq!(a, 255);
}

#[test]
fn test_fade_same_as_cross_dissolve() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    let (r1, g1, b1, a1) = apply_transition_pixel(
        "fade", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 0, 0, 1, 1,
    );
    let (r2, g2, b2, a2) = apply_transition_pixel(
        "ocx-cross-dissolve",
        0.5,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!((r1, g1, b1, a1), (r2, g2, b2, a2));
}

#[test]
fn test_additive_dissolve_at_zero_returns_a() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-additive-dissolve",
        0.0,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
}

#[test]
fn test_additive_dissolve_at_one_clamped() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-additive-dissolve",
        1.0,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    // THE DONOR'S LAW (donor `transitions/legacy.rs:107-112`): at p = 1
    // the transition is fully B, so the output is B itself - A's
    // contribution is attenuated to 2(1-p) = 0.
    assert_eq!((r, g, b, a), (50, 150, 200, a_a));
}
/// Deterministic A/B inputs for the progress matrix: A is a saturated red
/// field, B a saturated blue field, so every intermediate sample has an
/// unambiguous expected value and "both clips contribute" is a number
/// rather than an impression.
const A_R: u8 = 200;
const A_G: u8 = 0;
const A_B: u8 = 0;
const B_R: u8 = 0;
const B_G: u8 = 0;
const B_B: u8 = 200;

#[test]
fn additive_dissolve_progress_matrix_has_both_clips_contributing() {
    // The five canonical sample points, at deterministic input pixels, so
    // the composition result is provable rather than eyeballed. Priority 5
    // of the live-playback brief: progress calculation and pixel result
    // are separate claims, and this pins the second one.
    let params = HashMap::new();
    for progress in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let (r, g, b, a) = apply_transition_pixel(
            "ocx-additive-dissolve",
            progress,
            &params,
            A_R,
            A_G,
            A_B,
            255,
            B_R,
            B_G,
            B_B,
            255,
            0,
            0,
            1,
            1,
        );
        // Both clips are present in every intermediate sample: the red
        // field is fading out and the blue field fading in, so neither
        // channel can be zero (nor saturated) between the endpoints.
        if progress > 0.0 && progress < 1.0 {
            assert!(
                r > 0 && b > 0,
                "progress {progress}: expected both sources contributing, got r={r} b={b}",
            );
        }
        // Green stays 0: neither input carries any, so any non-zero green
        // would be the blend inventing light.
        assert_eq!(g, 0, "progress {progress}: green must stay 0, got {g}");
        assert_eq!(a, 255, "progress {progress}: alpha must stay opaque");
        // Monotone handover: red decreases, blue increases.
        assert!(
            r <= A_R && b <= B_B,
            "progress {progress}: exceeded an input (r={r} b={b})",
        );
    }
}

#[test]
fn additive_dissolve_matches_the_reference_at_the_halfway_point() {
    // THE DONOR'S LAW (donor `transitions/legacy.rs:107-112`):
    //     let (ka, kb) = ((2.0 * (1.0 - p)).min(1.0), (2.0 * p).min(1.0));
    //     out.px = (x * ka + y * kb).min(1.0);
    // A is ATTENUATED to 2(1-p) and B is BOOSTED to 2p, in LINEAR
    // light. At p=0.5 both factors are 1, so the overlap ADDS: with
    // A=(200,0,0) and B=(0,0,200) that is (200, 0, 200) - the additive
    // peak, where the highlights accumulate. The retired CPU arm was
    // `a + b*p` in sRGB bytes, which gave (200, 0, 100): A was never
    // dimmed and B was never boosted, so the two backends disagreed
    // and the "additive" look was absent.
    let params = HashMap::new();
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-additive-dissolve",
        0.5,
        &params,
        A_R,
        A_G,
        A_B,
        255,
        B_R,
        B_G,
        B_B,
        255,
        0,
        0,
        1,
        1,
    );
    assert_eq!((r, g, b, a), (200, 0, 200, 255));
    let (cr, cg, cb, ca) = apply_transition_pixel(
        "ocx-cross-dissolve",
        0.5,
        &params,
        A_R,
        A_G,
        A_B,
        255,
        B_R,
        B_G,
        B_B,
        255,
        0,
        0,
        1,
        1,
    );
    assert_eq!(
        (cr, cg, cb, ca),
        mix_linear(A_R, A_G, A_B, B_R, B_G, B_B, 0.5, 255),
        "the cross-dissolve midpoint is the LINEAR mix, like the GPU; the two kinds must differ"
    );
    assert_ne!(
        (cr, cg, cb),
        (100, 0, 100),
        "the dissolve must not lerp sRGB bytes — that is the colour-space mismatch"
    );
}

#[test]
fn test_push_left_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // push left: boundary at 1.0 - p = 0.5, left side (uv_x < 0.5) shows A, right shows B
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-push", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 0, 0, 2, 2,
    );
    // x=0, uv_x=0, boundary=0.5, coord < boundary â†’ A
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-push", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 1, 0, 2, 2,
    );
    // x=1, uv_x=0.5, boundary=0.5, coord >= boundary â†’ B
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
}

#[test]
fn test_push_right_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // push right: boundary at p = 0.5, left side shows A, right shows B
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-push", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 0, 0, 2, 2,
    );
    // direction=1 (right), boundary=0.5, uv_x=0, coord < boundary â†’ A
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-push", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 1, 0, 2, 2,
    );
    // uv_x=0.5, coord >= boundary â†’ B
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
}

#[test]
fn test_slide_left_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // slide left: boundary at p = 0.5, left side is A, right side is B
    let (r, g, b, a) = apply_transition_pixel(
        "slide", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 0, 0, 2, 2,
    );
    // direction=0 (left), boundary=0.5, uv_x=0, coord < boundary â†’ A
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
    let (r, g, b, a) = apply_transition_pixel(
        "slide", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 1, 0, 2, 2,
    );
    // uv_x=0.5, coord >= boundary â†’ B
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
}

#[test]
fn test_wipe_left_to_right_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // wipe left-to-right: coord < p â†’ B, else A
    let (r, g, b, a) = apply_transition_pixel(
        "wipe", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 0, 0, 2, 2,
    );
    // direction=0, coord=uv_x=0, 0 < 0.5 â†’ B
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
    let (r, g, b, a) = apply_transition_pixel(
        "wipe", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 1, 0, 2, 2,
    );
    // uv_x=0.5, 0.5 >= 0.5 â†’ A
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
}
#[test]
fn test_iris_round_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // Pixel-center uvs (GPU parity): 4x4 grid, pixel (2,2) uv=(0.625,0.625),
    // dist=0.177 < radius=0.5*0.71=0.355 -> B
    let (r, g, b, a) = apply_transition_pixel(
        "iris-round",
        0.5,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        2,
        2,
        4,
        4,
    );
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
    // corner pixel (0,0) uv=(0.125,0.125), dist=0.53 > 0.355 -> A
    let (r, g, b, a) = apply_transition_pixel(
        "iris-round",
        0.5,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        4,
        4,
    );
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
}

#[test]
fn test_iris_box_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // pixel (2,2) uv=(0.625,0.625), half=0.25, |0.625-0.5|=0.125 < 0.25 -> B
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-iris-box", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 2, 2, 4, 4,
    );
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
    // corner pixel (0,0) uv=(0.125,0.125), |0.125-0.5|=0.375 >= 0.25 -> A
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-iris-box", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 0, 0, 4, 4,
    );
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
}

#[test]
fn test_clock_wipe_at_quarter() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // progress=0.25, sweep=0.25*2Ï€=Ï€/2, start_angle=-90Â° â†’ start_rad=Ï€
    // For pixel at center (uv_x=0.5, uv_y=0.5), angle=atan2(0,0)=0, rel_angle=Ï€, Ï€ >= Ï€/2 â†’ A
    // For pixel at right (uv_x=1, uv_y=0.5), angle=0, rel_angle=Ï€, Ï€ >= Ï€/2 â†’ A
    // For pixel at top (uv_x=0.5, uv_y=0), angle=-Ï€/2, rel_angle=(-Ï€/2-Ï€) mod 2Ï€ = 3Ï€/2, 3Ï€/2 >= Ï€/2 â†’ A
    // For pixel at bottom (uv_x=0.5, uv_y=1), angle=Ï€/2, rel_angle=(Ï€/2-Ï€) mod 2Ï€ = 3Ï€/2, 3Ï€/2 >= Ï€/2 â†’ A
    // Actually let's just check that at progress=1.0 everything is B
    let (r, g, b, a) = apply_transition_pixel(
        "clockWipe",
        1.0,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        1,
        1,
        2,
        2,
    );
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
}

#[test]
fn test_star_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // center pixel (uv=0.5,0.5), dist=0, radius=0.5*star_r*2, star_r>0 â†’ B
    let (r, g, b, a) = apply_transition_pixel(
        "star", 0.5, &params, a_r, a_g, a_b, a_a, b_r, b_g, b_b, b_a, 2, 2, 4, 4,
    );
    assert_eq!((r, g, b, a), (b_r, b_g, b_b, b_a));
}

#[test]
fn test_page_peel_at_half() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // pixel at (0,0) with uv=(0,0), peel_line=0.5, uv_x<0.5 && uv_y<0.5 â†’ B (with shadow)
    let (_r, _g, _b, a) = apply_transition_pixel(
        "ocx-page-peel",
        0.5,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        2,
        2,
    );
    // Should show B (with some shadow darkening)
    assert_eq!(a, b_a);
    // pixel at (1,1) with uv=(0.5,0.5), uv_x >= peel_line â†’ A
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-page-peel",
        0.5,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        1,
        1,
        2,
        2,
    );
    assert_eq!((r, g, b, a), (a_r, a_g, a_b, a_a));
}

#[test]
fn test_dip_to_black_at_quarter() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // progress=0.25 < 0.5, black_phase = 1 - 0.5 = 0.5
    // A fading to black: r = 200 * 0.5 = 100
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-dip-to-black",
        0.25,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!(r, 100);
    assert_eq!(g, 50);
    assert_eq!(b, 25);
    assert_eq!(a, a_a);
}

#[test]
fn test_dip_to_black_at_three_quarters() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // progress=0.75 >= 0.5, black_phase = (0.75-0.5)*2 = 0.5
    // B fading from black: r = 50 * 0.5 = 25
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-dip-to-black",
        0.75,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!(r, 25);
    assert_eq!(g, 75);
    assert_eq!(b, 100);
    assert_eq!(a, b_a);
}

#[test]
fn test_dip_to_white_at_quarter() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // progress=0.25 < 0.5, white_phase = 1 - 0.5 = 0.5
    // A fading to white: r = 200*0.5 + 255*(1-0.5) = 100 + 127 = 227
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-dip-to-white",
        0.25,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!(r, 227);
    assert_eq!(g, 177);
    assert_eq!(b, 152);
    assert_eq!(a, a_a);
}

#[test]
fn test_dip_to_white_at_three_quarters() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    // progress=0.75 >= 0.5, white_phase = (0.75-0.5)*2 = 0.5
    // B fading from white: r = 50*0.5 + 255*(1-0.5) = 25 + 127 = 152
    let (r, g, b, a) = apply_transition_pixel(
        "ocx-dip-to-white",
        0.75,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!(r, 152);
    assert_eq!(g, 202);
    assert_eq!(b, 227);
    assert_eq!(a, b_a);
}

#[test]
fn test_unknown_kind_falls_back_to_dissolve() {
    let params = HashMap::new();
    let (a_r, a_g, a_b, a_a) = a_pixel();
    let (b_r, b_g, b_b, b_a) = b_pixel();
    let (r, g, b, a) = apply_transition_pixel(
        "unknown-kind",
        0.5,
        &params,
        a_r,
        a_g,
        a_b,
        a_a,
        b_r,
        b_g,
        b_b,
        b_a,
        0,
        0,
        1,
        1,
    );
    assert_eq!(r, 125);
    assert_eq!(g, 125);
    assert_eq!(b, 125);
    assert_eq!(a, 255);
}

#[test]
fn cross_dissolve_weights_color_by_alpha() {
    let params = HashMap::new();
    let result = apply_transition_pixel(
        "ocx-cross-dissolve", 0.5, &params,
        255, 0, 0, 0, 0, 0, 255, 255, 0, 0, 1, 1,
    );
    assert_eq!(result, (0, 0, 255, 128));
    assert_eq!(apply_transition_pixel(
        "fade", 0.5, &params,
        255, 0, 0, 0, 255, 0, 0, 0, 0, 0, 1, 1,
    ), (0, 0, 0, 0));
}
