//! First derivative of easing progress w.r.t. normalized `u`.
//!
//! Mirror of `easing-derivatives.ts` — this is the same logic the curve
//! panel's Velocity/Acceleration modes used to compute in TypeScript; it now
//! lives next to the evaluator so the native side, the wasm facade and the
//! tests share one implementation.
//!
//! Analytic where a closed form is cheap and exact (polynomials, sine, expo,
//! circ, back/overshoot, ease/snappy beziers, spring via the evaluator path).
//! For the remaining families a central difference of `evaluate_preset` itself
//! is applied with h = 1e-7 (error ~1e-9). `circInOut`'s vertical tangent at
//! t = 0.5 has no finite derivative; it falls to the numeric path.

use std::collections::HashMap;

use crate::curves::solve_cubic_bezier_derivative;
use crate::easing::evaluate_preset;

const LN2: f64 = std::f64::consts::LN_2;

/// First derivative of the preset at `u ∈ [0, 1]`.
/// Returns exactly 0 at the endpoints.
pub fn evaluate_preset_derivative(id: &str, params: Option<&HashMap<String, f64>>, u: f64) -> f64 {
    let t = u.clamp(0.0, 1.0);
    if t <= 0.0 || t >= 1.0 {
        return 0.0;
    }
    match id {
        "linear" => 1.0,
        "hold" | "step" => 0.0,
        "ease" => solve_cubic_bezier_derivative(0.25, 0.1, 0.25, 1.0, t),
        "easeIn" | "ease-in" => solve_cubic_bezier_derivative(0.42, 0.0, 1.0, 1.0, t),
        "easeOut" | "ease-out" => solve_cubic_bezier_derivative(0.0, 0.0, 0.58, 1.0, t),
        "easeInOut" | "ease-in-out" => solve_cubic_bezier_derivative(0.42, 0.0, 0.58, 1.0, t),
        "snappy" => solve_cubic_bezier_derivative(0.22, 1.0, 0.36, 1.0, t),

        // Polynomials — power rule
        "quadIn" | "easeInQuad" => 2.0 * t,
        "quadOut" | "easeOutQuad" => 2.0 * (1.0 - t),
        "quadInOut" | "easeInOutQuad" => {
            if t < 0.5 { 4.0 * t } else { 4.0 - 4.0 * t }
        }
        "cubicIn" | "easeInCubic" => 3.0 * t * t,
        "cubicOut" | "easeOutCubic" => 3.0 * (1.0 - t) * (1.0 - t),
        "cubicInOut" | "easeInOutCubic" => {
            if t < 0.5 { 12.0 * t * t } else { 3.0 * (-2.0 * t + 2.0).powi(2) }
        }
        "quartIn" | "easeInQuart" => 4.0 * t.powi(3),
        "quartOut" | "easeOutQuart" => 4.0 * (1.0 - t).powi(3),
        "quartInOut" | "easeInOutQuart" => {
            if t < 0.5 { 32.0 * t.powi(3) } else { 4.0 * (-2.0 * t + 2.0).powi(3) }
        }
        "quintIn" | "easeInQuint" => 5.0 * t.powi(4),
        "quintOut" | "easeOutQuint" => 5.0 * (1.0 - t).powi(4),
        "quintInOut" | "easeInOutQuint" => {
            if t < 0.5 { 80.0 * t.powi(4) } else { 5.0 * (-2.0 * t + 2.0).powi(4) }
        }

        // Sine
        "sineIn" | "easeInSine" => (std::f64::consts::PI / 2.0) * (t * std::f64::consts::PI / 2.0).sin(),
        "sineOut" | "easeOutSine" => (std::f64::consts::PI / 2.0) * (t * std::f64::consts::PI / 2.0).cos(),
        "sineInOut" | "easeInOutSine" => (std::f64::consts::PI / 2.0) * (std::f64::consts::PI * t).sin(),

        // Expo
        "expoIn" | "easeInExpo" => 10.0 * LN2 * 2.0_f64.powf(10.0 * t - 10.0),
        "expoOut" | "easeOutExpo" => 10.0 * LN2 * 2.0_f64.powf(-10.0 * t),
        "expoInOut" | "easeInOutExpo" => {
            if t < 0.5 {
                10.0 * LN2 * 2.0_f64.powf(20.0 * t - 10.0)
            } else {
                10.0 * LN2 * 2.0_f64.powf(-20.0 * t + 10.0)
            }
        }

        // Circ
        "circIn" | "easeInCirc" => t / (1.0 - t * t).max(1e-12).sqrt(),
        "circOut" | "easeOutCirc" => (1.0 - t) / (2.0 * t - t * t).max(1e-12).sqrt(),

        // Back / overshoot — analytic
        "backIn" | "easeInBack" => {
            let s = resolve_param(params, "amount", 1.70158);
            3.0 * (s + 1.0) * t * t - 2.0 * s * t
        }
        "backOut" | "easeOutBack" => {
            let s = resolve_param(params, "amount", 1.70158);
            3.0 * (s + 1.0) * (t - 1.0).powi(2) + 2.0 * s * (t - 1.0)
        }
        "overshoot" => {
            let s = resolve_param(params, "amount", 1.2);
            3.0 * (s + 1.0) * (t - 1.0).powi(2) + 2.0 * s * (t - 1.0)
        }
        "backInOut" | "easeInOutBack" => {
            let s1 = resolve_param(params, "amount", 1.70158) * 1.525;
            if t < 0.5 {
                let tt = 2.0 * t;
                3.0 * (s1 + 1.0) * tt * tt - 2.0 * s1 * tt
            } else {
                let tt = 2.0 * t - 2.0;
                3.0 * (s1 + 1.0) * tt * tt + 2.0 * s1 * tt
            }
        }

        // Everything with a truly nasty closed form stays on the authored
        // evaluator with a tiny-h central difference (error ~1e-9).
        _ => {
            let h = 1e-7;
            (evaluate_preset(id, params, t + h) - evaluate_preset(id, params, t - h)) / (2.0 * h)
        }
    }
}

fn resolve_param(params: Option<&HashMap<String, f64>>, key: &str, default: f64) -> f64 {
    params
        .and_then(|p| p.get(key))
        .copied()
        .filter(|v| v.is_finite())
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: [f64; 64] = {
        let mut out = [0.0; 64];
        let mut i = 0usize;
        while i < 64 {
            out[i] = 0.005 + (i as f64 / 64.0) * 0.99;
            i += 1;
        }
        out
    };

    fn numeric_derivative(id: &str, params: Option<&HashMap<String, f64>>, u: f64) -> f64 {
        let h = 1e-6;
        (evaluate_preset(id, params, u + h) - evaluate_preset(id, params, u - h)) / (2.0 * h)
    }

    #[test]
    fn derivative_matches_finite_difference_for_all_catalog_presets() {
        // Numerical tolerance tracks the TS derivative suite: analytic families
        // 1e-3, numeric families 5e-3 (finite-difference semantics of the
        // evaluator dominate at steep slopes).
        let ids = [
            "linear", "ease", "easeIn", "easeOut", "easeInOut", "snappy",
            "quadIn", "quadOut", "quadInOut", "cubicIn", "cubicOut", "cubicInOut",
            "quartIn", "quartOut", "quartInOut", "quintIn", "quintOut", "quintInOut",
            "sineIn", "sineOut", "sineInOut", "expoIn", "expoOut", "expoInOut",
            "circIn", "circOut", "circInOut",
            "backIn", "backOut", "backInOut", "overshoot",
            "bounceIn", "bounceOut", "bounceInOut",
            "elastic", "elasticIn", "elasticOut", "elasticInOut", "spring",
        ];
        for id in ids {
            for u in GRID {
                // circInOut's vertical tangent at t=0.5 has no finite slope
                if id == "circInOut" && (u - 0.5).abs() < 0.02 {
                    continue;
                }
                let got = evaluate_preset_derivative(id, None, u);
                let want = numeric_derivative(id, None, u);
                let eps = if matches!(
                    id,
                    "bounceIn" | "bounceOut" | "bounceInOut" | "elastic" | "elasticIn" | "elasticOut"
                        | "elasticInOut" | "spring" | "circInOut"
                ) {
                    5e-3
                } else {
                    1e-3
                };
                assert!(
                    (got - want).abs() <= eps,
                    "{id}@u={u}: derivative={got} finite={want} (|δ|={})",
                    (got - want).abs()
                );
            }
        }
    }

    #[test]
    fn derivative_endpoints_are_zero() {
        for id in [
            "linear", "quadIn", "cubicOut", "sineIn", "expoInOut", "backIn", "overshoot",
            "bounceIn", "elasticOut", "spring", "circInOut",
        ] {
            assert_eq!(evaluate_preset_derivative(id, None, 0.0), 0.0);
            assert_eq!(evaluate_preset_derivative(id, None, 1.0), 0.0);
        }
    }

    #[test]
    fn spring_derivative_is_param_aware() {
        let soft = evaluate_preset_derivative(
            "spring",
            Some(&HashMap::from([("stiffness".to_string(), 30.0), ("damping".to_string(), 5.0), ("mass".to_string(), 4.0)])),
            0.15,
        );
        let hard = evaluate_preset_derivative(
            "spring",
            Some(&HashMap::from([("stiffness".to_string(), 600.0), ("damping".to_string(), 40.0), ("mass".to_string(), 0.2)])),
            0.15,
        );
        assert!(soft.is_finite() && hard.is_finite());
        assert_ne!(soft, hard, "different spring params must produce different derivatives");
    }
}
