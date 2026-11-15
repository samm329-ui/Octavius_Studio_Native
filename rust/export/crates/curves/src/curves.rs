//! Authoritative cubic Bézier solvers, auto-tangent estimators and tangent alignment.

use serde::{Deserialize, Serialize};

/// Supported parameter interpolation modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum InterpolationMode {
    Hold,
    Linear,
    Bezier,
    AutoBezier,
    ContinuousBezier,
    EaseIn,
    EaseOut,
    EaseInOut,
    Preset,
}

impl InterpolationMode {
    pub fn from_str_name(name: &str) -> Self {
        match name {
            "hold" | "step" => Self::Hold,
            "linear" => Self::Linear,
            "bezier" => Self::Bezier,
            "auto-bezier" | "auto" => Self::AutoBezier,
            "continuous-bezier" | "continuous" => Self::ContinuousBezier,
            "ease-in" => Self::EaseIn,
            "ease-out" => Self::EaseOut,
            "ease-in-out" | "ease" => Self::EaseInOut,
            "preset" => Self::Preset,
            _ => Self::Linear,
        }
    }
}

/// Evaluates cubic Bézier progress $y(t)$ for normalized time $x \in [0, 1]$.
///
/// Uses an 8-iteration Newton-Raphson solver followed by a 60-iteration
/// bisection fallback for numerical robustness.
pub fn solve_cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }

    // Direct linear shortcut
    if (x1 - y1).abs() < 1e-7 && (x2 - y2).abs() < 1e-7 {
        return x;
    }

    let mut t = x; // Initial estimate
    for _ in 0..8 {
        let x_err = sample_curve_x(x1, x2, t) - x;
        if x_err.abs() < 1e-7 {
            return sample_curve_y(y1, y2, t);
        }
        let dxdt = sample_curve_derivative_x(x1, x2, t);
        if dxdt.abs() < 1e-6 {
            break;
        }
        t -= x_err / dxdt;
        if !(0.0..=1.0).contains(&t) {
            break;
        }
    }

    // Bisection fallback
    let mut t0 = 0.0;
    let mut t1 = 1.0;
    t = x;
    for _ in 0..60 {
        let x_est = sample_curve_x(x1, x2, t);
        if (x_est - x).abs() < 1e-7 {
            return sample_curve_y(y1, y2, t);
        }
        if x > x_est {
            t0 = t;
        } else {
            t1 = t;
        }
        t = (t0 + t1) * 0.5;
    }

    sample_curve_y(y1, y2, t)
}

#[inline]
fn sample_curve_derivative_y(y1: f64, y2: f64, t: f64) -> f64 {
    3.0 * (1.0 - 3.0 * t) * (1.0 - t) * y1 + 3.0 * (2.0 - 3.0 * t) * t * y2 + 3.0 * t * t
}

/// Derivative dy/dx of the cubic bezier at normalized x.
/// Same two-phase solve as `solve_cubic_bezier`, then dy/dx = y'(t) / x'(t).
/// Endpoints return 0 (one-sided slope is not a finite value there).
pub fn solve_cubic_bezier_derivative(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    if x <= 0.0 || x >= 1.0 {
        return 0.0;
    }

    let mut t = x;
    let mut solved = false;
    for _ in 0..8 {
        let x_err = sample_curve_x(x1, x2, t) - x;
        if x_err.abs() < 1e-7 {
            solved = true;
            break;
        }
        let dxdt = sample_curve_derivative_x(x1, x2, t);
        if dxdt.abs() < 1e-6 {
            break;
        }
        t -= x_err / dxdt;
        if !(0.0..=1.0).contains(&t) {
            break;
        }
    }
    if !solved {
        let mut t0 = 0.0;
        let mut t1 = 1.0;
        t = x;
        for _ in 0..60 {
            let x_est = sample_curve_x(x1, x2, t);
            if (x_est - x).abs() < 1e-7 {
                break;
            }
            if x > x_est {
                t0 = t;
            } else {
                t1 = t;
            }
            t = (t0 + t1) * 0.5;
        }
    }

    let dxdt = sample_curve_derivative_x(x1, x2, t);
    if dxdt.abs() < 1e-12 {
        return 0.0;
    }
    sample_curve_derivative_y(y1, y2, t) / dxdt
}

#[inline]
fn sample_curve_x(x1: f64, x2: f64, t: f64) -> f64 {
    let one_minus_t = 1.0 - t;
    3.0 * one_minus_t * one_minus_t * t * x1 + 3.0 * one_minus_t * t * t * x2 + t * t * t
}

#[inline]
fn sample_curve_y(y1: f64, y2: f64, t: f64) -> f64 {
    let one_minus_t = 1.0 - t;
    3.0 * one_minus_t * one_minus_t * t * y1 + 3.0 * one_minus_t * t * t * y2 + t * t * t
}

#[inline]
fn sample_curve_derivative_x(x1: f64, x2: f64, t: f64) -> f64 {
    let one_minus_t = 1.0 - t;
    3.0 * (1.0 - 3.0 * t) * one_minus_t * x1 + 3.0 * (2.0 - 3.0 * t) * t * x2 + 3.0 * t * t
}

/// Computes smooth auto-Bézier tangents for `curr` using Catmull-Rom harmonic slope estimation.
///
/// Returns `(in_handle, out_handle)` normalized relative to neighboring segments.
pub fn compute_auto_bezier_handles(
    prev: Option<(f64, f64)>,
    curr: (f64, f64),
    next: Option<(f64, f64)>,
) -> ([f64; 2], [f64; 2]) {
    match (prev, next) {
        (Some(p), Some(n)) => {
            let dt1 = (curr.0 - p.0).max(1e-6);
            let dt2 = (n.0 - curr.0).max(1e-6);
            let s1 = (curr.1 - p.1) / dt1;
            let s2 = (n.1 - curr.1) / dt2;
            let slope = if s1 * s2 <= 0.0 {
                0.0
            } else {
                2.0 * s1 * s2 / (s1 + s2)
            };
            let in_dx = -dt1 / 3.0;
            let in_dy = in_dx * slope;
            let out_dx = dt2 / 3.0;
            let out_dy = out_dx * slope;
            ([in_dx, in_dy], [out_dx, out_dy])
        }
        (Some(p), None) => {
            let dt = (curr.0 - p.0).max(1e-6);
            let slope = (curr.1 - p.1) / dt;
            let in_dx = -dt / 3.0;
            let in_dy = in_dx * slope;
            ([in_dx, in_dy], [0.0, 0.0])
        }
        (None, Some(n)) => {
            let dt = (n.0 - curr.0).max(1e-6);
            let slope = (n.1 - curr.1) / dt;
            let out_dx = dt / 3.0;
            let out_dy = out_dx * slope;
            ([0.0, 0.0], [out_dx, out_dy])
        }
        (None, None) => ([0.0, 0.0], [0.0, 0.0]),
    }
}

/// Aligns incoming and outgoing handles to maintain collinear continuity.
///
/// When `changed_is_out` is true, `in_handle` rotates to be collinear with `out_handle`.
/// When false, `out_handle` rotates to be collinear with `in_handle`.
pub fn align_continuous_bezier_handles(
    in_handle: [f64; 2],
    out_handle: [f64; 2],
    changed_is_out: bool,
) -> ([f64; 2], [f64; 2]) {
    if changed_is_out {
        let out_len = (out_handle[0].powi(2) + out_handle[1].powi(2)).sqrt();
        let in_len = (in_handle[0].powi(2) + in_handle[1].powi(2)).sqrt();
        if out_len < 1e-6 || in_len < 1e-6 {
            return (in_handle, out_handle);
        }
        let scale = in_len / out_len;
        let new_in = [-out_handle[0] * scale, -out_handle[1] * scale];
        (new_in, out_handle)
    } else {
        let in_len = (in_handle[0].powi(2) + in_handle[1].powi(2)).sqrt();
        let out_len = (out_handle[0].powi(2) + out_handle[1].powi(2)).sqrt();
        if in_len < 1e-6 || out_len < 1e-6 {
            return (in_handle, out_handle);
        }
        let scale = out_len / in_len;
        let new_out = [-in_handle[0] * scale, -in_handle[1] * scale];
        (in_handle, new_out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_solve_cubic_bezier_linear() {
        assert!((solve_cubic_bezier(0.0, 0.0, 1.0, 1.0, 0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_solve_cubic_bezier_ease_in_out() {
        let mid = solve_cubic_bezier(0.42, 0.0, 0.58, 1.0, 0.5);
        assert!((mid - 0.5).abs() < 1e-4);
    }

    #[test]
    fn test_auto_bezier_handles_flat_peak() {
        let prev = Some((0.0, 0.0));
        let curr = (100.0, 50.0);
        let next = Some((200.0, 0.0));
        let (in_h, out_h) = compute_auto_bezier_handles(prev, curr, next);
        assert_eq!(in_h[1], 0.0);
        assert_eq!(out_h[1], 0.0);
    }

    #[test]
    fn test_align_continuous_handles() {
        let in_h = [-10.0, 0.0];
        let out_h = [10.0, 5.0];
        let (new_in, _) = align_continuous_bezier_handles(in_h, out_h, true);
        assert!(new_in[0] < 0.0);
        assert!(new_in[1] < 0.0);
    }
}
