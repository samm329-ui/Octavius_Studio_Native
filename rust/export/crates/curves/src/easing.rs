//! Canonical easing catalog and preset evaluation.
//!
//! THE evaluator used by the production keyframe sampler
//! (`ner_curves::sampler::sample_track` → `ner_curves::segment_progress`),
//! the audio parameter automation, and the snapshot validator. The TypeScript
//! twin (`curves/easing.generated.ts`) is parity-locked to this file against
//! `rust/export/tests/fixtures/easing-golden.json` (≤ 1e-6); any formula edit
//! here MUST be mirrored there and the fixture regenerated.
//!
//! Semantics: u is clamped to [0, 1]; u <= 0 → exactly 0.0, u >= 1 → exactly
//! 1.0. Unknown ids degrade silently to linear `u` (forward-compat for
//! projects authored in a newer build; the snapshot validator warns).
//! `hold`/`step` return 0.0 (progress-hold sentinel). Physics families may
//! exceed [0, 1]. `spring` is a true damped harmonic oscillator step response:
//! stiffness (k), damping (c), mass (m) are all read and meaningful.

use std::collections::HashMap;

use crate::curves::solve_cubic_bezier;

/// Evaluates progress $u \in [0, 1]$ under a named easing preset.
pub fn evaluate_preset(preset_id: &str, params: Option<&HashMap<String, f64>>, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    if u <= 0.0 {
        return 0.0;
    }
    if u >= 1.0 {
        return 1.0;
    }
    match preset_id {
        "linear" => u,
        "hold" | "step" => 0.0,
        "ease" => solve_cubic_bezier(0.25, 0.1, 0.25, 1.0, u),
        "easeIn" | "ease-in" => solve_cubic_bezier(0.42, 0.0, 1.0, 1.0, u),
        "easeOut" | "ease-out" => solve_cubic_bezier(0.0, 0.0, 0.58, 1.0, u),
        "easeInOut" | "ease-in-out" => solve_cubic_bezier(0.42, 0.0, 0.58, 1.0, u),
        "snappy" => solve_cubic_bezier(0.22, 1.0, 0.36, 1.0, u),

        // Quad
        "quadIn" | "easeInQuad" => u * u,
        "quadOut" | "easeOutQuad" => 1.0 - (1.0 - u) * (1.0 - u),
        "quadInOut" | "easeInOutQuad" => {
            if u < 0.5 {
                2.0 * u * u
            } else {
                1.0 - (-2.0 * u + 2.0).powi(2) / 2.0
            }
        }

        // Cubic
        "cubicIn" | "easeInCubic" => u * u * u,
        "cubicOut" | "easeOutCubic" => 1.0 - (1.0 - u).powi(3),
        "cubicInOut" | "easeInOutCubic" => {
            if u < 0.5 {
                4.0 * u * u * u
            } else {
                1.0 - (-2.0 * u + 2.0).powi(3) / 2.0
            }
        }

        // Quart
        "quartIn" | "easeInQuart" => u.powi(4),
        "quartOut" | "easeOutQuart" => 1.0 - (1.0 - u).powi(4),
        "quartInOut" | "easeInOutQuart" => {
            if u < 0.5 {
                8.0 * u.powi(4)
            } else {
                1.0 - (-2.0 * u + 2.0).powi(4) / 2.0
            }
        }

        // Quint
        "quintIn" | "easeInQuint" => u.powi(5),
        "quintOut" | "easeOutQuint" => 1.0 - (1.0 - u).powi(5),
        "quintInOut" | "easeInOutQuint" => {
            if u < 0.5 {
                16.0 * u.powi(5)
            } else {
                1.0 - (-2.0 * u + 2.0).powi(5) / 2.0
            }
        }

        // Sine
        "sineIn" | "easeInSine" => 1.0 - ((u * std::f64::consts::PI) / 2.0).cos(),
        "sineOut" | "easeOutSine" => ((u * std::f64::consts::PI) / 2.0).sin(),
        "sineInOut" | "easeInOutSine" => -(((u * std::f64::consts::PI).cos() - 1.0) / 2.0),

        // Expo
        "expoIn" | "easeInExpo" => {
            if u == 0.0 {
                0.0
            } else {
                2.0_f64.powf(10.0 * u - 10.0)
            }
        }
        "expoOut" | "easeOutExpo" => {
            if u == 1.0 {
                1.0
            } else {
                1.0 - 2.0_f64.powf(-10.0 * u)
            }
        }
        "expoInOut" | "easeInOutExpo" => {
            if u == 0.0 {
                0.0
            } else if u == 1.0 {
                1.0
            } else if u < 0.5 {
                2.0_f64.powf(20.0 * u - 10.0) / 2.0
            } else {
                (2.0 - 2.0_f64.powf(-20.0 * u + 10.0)) / 2.0
            }
        }

        // Circ
        "circIn" | "easeInCirc" => 1.0 - (1.0 - u * u).max(0.0).sqrt(),
        "circOut" | "easeOutCirc" => (1.0 - (u - 1.0).powi(2)).max(0.0).sqrt(),
        "circInOut" | "easeInOutCirc" => {
            if u < 0.5 {
                (1.0 - (1.0 - (2.0 * u).powi(2)).max(0.0).sqrt()) / 2.0
            } else {
                ((1.0 - (-2.0 * u + 2.0).powi(2)).max(0.0).sqrt() + 1.0) / 2.0
            }
        }

        // Back
        "backIn" | "easeInBack" => {
            let s = resolve_param(params, "amount", 1.70158);
            let c3 = s + 1.0;
            c3 * u * u * u - s * u * u
        }
        "backOut" | "easeOutBack" => {
            let s = resolve_param(params, "amount", 1.70158);
            let c3 = s + 1.0;
            1.0 + c3 * (u - 1.0).powi(3) + s * (u - 1.0).powi(2)
        }
        "backInOut" | "easeInOutBack" => {
            let s = resolve_param(params, "amount", 1.70158);
            let c2 = s * 1.525;
            if u < 0.5 {
                ((2.0 * u).powi(2) * ((c2 + 1.0) * 2.0 * u - c2)) / 2.0
            } else {
                ((2.0 * u - 2.0).powi(2) * ((c2 + 1.0) * (u * 2.0 - 2.0) + c2) + 2.0) / 2.0
            }
        }
        "overshoot" => {
            let s = resolve_param(params, "amount", 1.2);
            let c3 = s + 1.0;
            1.0 + c3 * (u - 1.0).powi(3) + s * (u - 1.0).powi(2)
        }

        // Bounce
        "bounceOut" | "easeOutBounce" => evaluate_bounce_out(u),
        "bounceIn" | "easeInBounce" => 1.0 - evaluate_bounce_out(1.0 - u),
        "bounceInOut" | "easeInOutBounce" => {
            if u < 0.5 {
                (1.0 - evaluate_bounce_out(1.0 - 2.0 * u)) / 2.0
            } else {
                (1.0 + evaluate_bounce_out(2.0 * u - 1.0)) / 2.0
            }
        }

        // Elastic
        "elastic" | "elasticOut" | "easeOutElastic" => {
            let amp = resolve_param(params, "amplitude", 1.0);
            let freq = resolve_param(params, "frequency", 2.5);
            let damp = resolve_param(params, "damping", 2.0);
            elastic_out(u, amp, freq, damp)
        }
        "elasticIn" | "easeInElastic" => {
            let amp = resolve_param(params, "amplitude", 1.0);
            let freq = resolve_param(params, "frequency", 2.5);
            let damp = resolve_param(params, "damping", 2.0);
            elastic_in(u, amp, freq, damp)
        }
        "elasticInOut" | "easeInOutElastic" => {
            let amp = resolve_param(params, "amplitude", 1.0);
            let freq = resolve_param(params, "frequency", 2.5);
            let damp = resolve_param(params, "damping", 2.0);
            elastic_in_out(u, amp, freq, damp)
        }

        // Spring — damped harmonic oscillator step response.
        // Parameters: stiffness (k), mass (m), dampingRatio (ζ). ζ >= 1 is
        // smooth like other editors' spring presets (no overshoot); ζ < 1 gives
        // the classic springy bounce. Legacy `damping` (raw coefficient) is
        // accepted and converted so old snapshots keep their intent.
        "spring" => {
            let k = resolve_param(params, "stiffness", 170.0);
            let m = resolve_param(params, "mass", 1.0);
            // Degenerate authored params fall back to linear instead of
            // emitting NaN or a discontinuous curve.
            if !(k > 0.0) || !(m > 0.0) {
                return u;
            }
            // Prefer dampingRatio; accept legacy raw `damping` otherwise.
            let zeta = match params.and_then(|p| p.get("dampingRatio")).copied() {
                Some(v) if v.is_finite() && v >= 0.0 => v,
                _ => match params.and_then(|p| p.get("damping")).copied() {
                    Some(c) if c.is_finite() && c >= 0.0 => c / (2.0 * (k * m).sqrt()),
                    _ => 1.0, // default: critically damped, like other editors
                },
            };
            let wn = (k / m).sqrt();
            if zeta < 1.0 {
                let wd = wn * (1.0 - zeta * zeta).sqrt();
                let decay = (-zeta * wn * u).exp();
                let ratio = zeta / (1.0 - zeta * zeta).sqrt();
                1.0 - decay * ((wd * u).cos() + ratio * (wd * u).sin())
            } else if (zeta - 1.0).abs() <= 1e-9 {
                1.0 - (-wn * u).exp() * (1.0 + wn * u)
            } else {
                let s = (zeta * zeta - 1.0).sqrt();
                let r1 = -wn * (zeta + s);
                let r2 = -wn * (zeta - s);
                1.0 - (r2 * (r1 * u).exp() - r1 * (r2 * u).exp()) / (r2 - r1)
            }
        }

        _ => u,
    }
}

/// Whether a preset id is known to this evaluator.
///
/// Deliberately wider than the 36-entry display catalog: the three
/// direction-only ids (`circIn`, `circInOut`, `elasticInOut`) are evaluatable
/// and used by snapshots authored elsewhere. Unknown ids degrade to linear in
/// production; the snapshot validator surfaces a warning.
pub fn is_known_preset_id(id: &str) -> bool {
    matches!(
        id,
        "linear"
            | "hold"
            | "step"
            | "ease"
            | "easeIn"
            | "easeOut"
            | "easeInOut"
            | "ease-in"
            | "ease-out"
            | "ease-in-out"
            | "snappy"
            | "quadIn"
            | "quadOut"
            | "quadInOut"
            | "easeInQuad"
            | "easeOutQuad"
            | "easeInOutQuad"
            | "cubicIn"
            | "cubicOut"
            | "cubicInOut"
            | "easeInCubic"
            | "easeOutCubic"
            | "easeInOutCubic"
            | "quartIn"
            | "quartOut"
            | "quartInOut"
            | "easeInQuart"
            | "easeOutQuart"
            | "easeInOutQuart"
            | "quintIn"
            | "quintOut"
            | "quintInOut"
            | "easeInQuint"
            | "easeOutQuint"
            | "easeInOutQuint"
            | "sineIn"
            | "sineOut"
            | "sineInOut"
            | "easeInSine"
            | "easeOutSine"
            | "easeInOutSine"
            | "expoIn"
            | "expoOut"
            | "expoInOut"
            | "easeInExpo"
            | "easeOutExpo"
            | "easeInOutExpo"
            | "circIn"
            | "circOut"
            | "circInOut"
            | "easeInCirc"
            | "easeOutCirc"
            | "easeInOutCirc"
            | "backIn"
            | "backOut"
            | "backInOut"
            | "easeInBack"
            | "easeOutBack"
            | "easeInOutBack"
            | "overshoot"
            | "bounceIn"
            | "bounceOut"
            | "bounceInOut"
            | "easeInBounce"
            | "easeOutBounce"
            | "easeInOutBounce"
            | "elastic"
            | "elasticIn"
            | "elasticOut"
            | "elasticInOut"
            | "easeInElastic"
            | "easeOutElastic"
            | "easeInOutElastic"
            | "spring"
    )
}

fn resolve_param(params: Option<&HashMap<String, f64>>, key: &str, default: f64) -> f64 {
    params
        .and_then(|p| p.get(key))
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

fn elastic_out(t: f64, amp: f64, freq: f64, damp: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let a = amp.max(0.1);
    let f = freq.clamp(0.5, 8.0);
    let d = damp.clamp(0.2, 10.0);
    let p = 0.3 * (2.0 / f);
    let s = p / 4.0;
    let decay = (-d * t * 1.2).exp();
    let base =
        a * 2_f64.powf(-10.0 * t) * (((t - s) * (2.0 * std::f64::consts::PI)) / p).sin() + 1.0;
    decay * base + (1.0 - decay) * t
}

fn elastic_in(t: f64, amp: f64, freq: f64, damp: f64) -> f64 {
    1.0 - elastic_out(1.0 - t, amp, freq, damp)
}

fn elastic_in_out(t: f64, amp: f64, freq: f64, damp: f64) -> f64 {
    if t < 0.5 {
        elastic_in(t * 2.0, amp, freq, damp) / 2.0
    } else {
        elastic_out(t * 2.0 - 1.0, amp, freq, damp) / 2.0 + 0.5
    }
}

fn evaluate_bounce_out(mut x: f64) -> f64 {
    let n1 = 7.5625;
    let d1 = 2.75;
    if x < 1.0 / d1 {
        n1 * x * x
    } else if x < 2.0 / d1 {
        x -= 1.5 / d1;
        n1 * x * x + 0.75
    } else if x < 2.5 / d1 {
        x -= 2.25 / d1;
        n1 * x * x + 0.9375
    } else {
        x -= 2.625 / d1;
        n1 * x * x + 0.984375
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_presets_endpoints() {
        let presets = [
            "linear", "ease", "ease-in", "ease-out", "ease-in-out",
            "easeInQuad", "easeOutQuad", "easeInOutQuad",
            "easeInCubic", "easeOutCubic", "easeInOutCubic",
            "easeInQuart", "easeOutQuart", "easeInOutQuart",
            "easeInQuint", "easeOutQuint", "easeInOutQuint",
            "easeInSine", "easeOutSine", "easeInOutSine",
            "easeInExpo", "easeOutExpo", "easeInOutExpo",
            "easeInCirc", "easeOutCirc", "easeInOutCirc",
            "easeInBack", "easeOutBack", "easeInOutBack",
            "easeInBounce", "easeOutBounce", "easeInOutBounce",
            "easeOutElastic", "easeInElastic", "easeInOutElastic",
            "backIn", "backOut", "backInOut", "overshoot",
            "bounceIn", "bounceOut", "bounceInOut",
            "elastic", "elasticIn", "elasticOut", "elasticInOut",
            "spring", "quadIn", "quintInOut", "snappy",
        ];
        for p in presets {
            let start = evaluate_preset(p, None, 0.0);
            let end = evaluate_preset(p, None, 1.0);
            assert!(start.abs() < 1e-12, "{p} start={start}");
            assert!((end - 1.0).abs() < 1e-12, "{p} end={end}");
        }
    }

    #[test]
    fn test_spring_is_mass_aware() {
        let light = evaluate_preset("spring", Some(&HashMap::from([("mass".to_string(), 0.2)])), 0.25);
        let heavy = evaluate_preset("spring", Some(&HashMap::from([("mass".to_string(), 4.0)])), 0.25);
        assert!(light > heavy, "lighter mass should progress faster early: {light} vs {heavy}");

        // Default (critically damped) spring settles by t=1
        let late = evaluate_preset("spring", None, 0.9);
        assert!((late - 1.0).abs() < 0.25, "late spring ~ {late}");

        // Underdamped variant (dampingRatio < 1) can overshoot like a classic spring
        let under = evaluate_preset("spring", Some(&HashMap::from([("dampingRatio".to_string(), 0.2)])), 0.34);
        assert!(under > 1.0, "underdamped spring at u=0.34 should have overshot: {under}");

        // Mass/stiffness extremes stay finite and endpoint-exact
        for u in [0.0, 0.1, 0.5, 0.9, 1.0] {
            let v = evaluate_preset(
                "spring",
                Some(&HashMap::from([
                    ("stiffness".to_string(), 600.0),
                    ("dampingRatio".to_string(), 0.3),
                ])),
                u,
            );
            assert!(v.is_finite(), "non-finite spring at {u}");
        }
    }

    #[test]
    fn test_known_preset_ids_are_dispatchable() {
        for id in [
            "linear", "ease", "easeIn", "easeOut", "easeInOut", "snappy",
            "quadIn", "quadOut", "quadInOut", "cubicIn", "cubicOut", "cubicInOut",
            "quartIn", "quartOut", "quartInOut", "quintIn", "quintOut", "quintInOut",
            "sineIn", "sineOut", "sineInOut", "expoIn", "expoOut", "expoInOut",
            "circIn", "circOut", "circInOut",
            "backIn", "backOut", "backInOut", "overshoot",
            "bounceIn", "bounceOut", "bounceInOut",
            "elastic", "elasticIn", "elasticOut", "elasticInOut", "spring",
        ] {
            assert!(is_known_preset_id(id), "{id} should be known");
            let v = evaluate_preset(id, None, 0.5);
            assert!(v.is_finite(), "{id} returned non-finite at u=0.5");
        }
        assert!(!is_known_preset_id("definitely-not-a-preset"));
        assert_eq!(evaluate_preset("definitely-not-a-preset", None, 0.5), 0.5);
    }
}
