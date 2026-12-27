//! Authoritative keyframe track sampling and segment progress evaluation.

use std::collections::HashMap;
use serde::{Deserialize, Serialize};

use crate::curves::solve_cubic_bezier;
use crate::easing::evaluate_preset;

/// Authoritative keyframe representation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CurveKeyframe {
    pub time: f64,
    pub value: f64,
    pub interpolation: String,
    pub out_handle: Option<[f64; 2]>,
    pub in_handle: Option<[f64; 2]>,
    pub preset_id: Option<String>,
    pub preset_params: Option<HashMap<String, f64>>,
}

/// Resolve the cubic segments whose integral and subdivision can be exact.
pub fn cubic_segment_controls(a: &CurveKeyframe, b: &CurveKeyframe) -> Option<([f64; 2], [f64; 2])> {
    let points = match a.interpolation.as_str() {
        "bezier" | "auto-bezier" | "continuous-bezier" | "auto" | "continuous" =>
            (a.out_handle.unwrap_or([0.42, 0.0]), b.in_handle.unwrap_or([0.58, 1.0])),
        "ease-in" => ([0.42, 0.0], [1.0, 1.0]),
        "ease-out" => ([0.0, 0.0], [0.58, 1.0]),
        "ease-in-out" | "ease" => ([0.42, 0.0], [0.58, 1.0]),
        "preset" => match a.preset_id.as_deref()? {
            "ease" => ([0.25, 0.1], [0.25, 1.0]),
            "easeIn" | "ease-in" => ([0.42, 0.0], [1.0, 1.0]),
            "easeOut" | "ease-out" => ([0.0, 0.0], [0.58, 1.0]),
            "easeInOut" | "ease-in-out" => ([0.42, 0.0], [0.58, 1.0]),
            "snappy" => ([0.22, 1.0], [0.36, 1.0]),
            _ => return None,
        },
        _ => return None,
    };
    (points.0.iter().chain(points.1.iter()).all(|v| v.is_finite())
        && (0.0..=1.0).contains(&points.0[0]) && (0.0..=1.0).contains(&points.1[0]))
        .then_some(points)
}

/// Integral of normalized cubic progress over time [0, u]. Integrate y(t)x'(t)
/// in the Bézier parameter after solving x(t)=u.
pub fn cubic_progress_integral(out: [f64; 2], input: [f64; 2], u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    let poly = |a: f64, b: f64| [3.0*a, 3.0*b-6.0*a, 1.0+3.0*a-3.0*b];
    let x = poly(out[0], input[0]);
    let y = poly(out[1], input[1]);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..52 {
        let t = (lo+hi)*0.5;
        if ((x[2]*t+x[1])*t+x[0])*t < u { lo = t; } else { hi = t; }
    }
    let t = (lo+hi)*0.5;
    let mut area = 0.0;
    for (i, yi) in y.iter().enumerate() {
        for (j, xj) in x.iter().enumerate() {
            let power = (i+j+2) as i32;
            area += yi * (j+1) as f64 * xj * t.powi(power) / power as f64;
        }
    }
    area
}

/// Evaluates normalized segment progress $u \in [0, 1]$ between keyframe `a` and `b`.
///
/// Follows standard NLE per-segment semantics: the outgoing interpolation
/// of keyframe `a` governs the transition curve towards `b`.
pub fn segment_progress(a: &CurveKeyframe, b: &CurveKeyframe, u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    match a.interpolation.as_str() {
        "hold" | "step" => 0.0,
        "bezier" | "auto-bezier" | "continuous-bezier" | "auto" | "continuous" => {
            // Normalized handle offsets default to standard ease if omitted
            let out = a.out_handle.unwrap_or([0.42, 0.0]);
            let inp = b.in_handle.unwrap_or([0.58, 1.0]);
            solve_cubic_bezier(out[0], out[1], inp[0], inp[1], u)
        }
        "preset" => {
            let pid = a.preset_id.as_deref().unwrap_or("linear");
            evaluate_preset(pid, a.preset_params.as_ref(), u)
        }
        "ease-in" => solve_cubic_bezier(0.42, 0.0, 1.0, 1.0, u),
        "ease-out" => solve_cubic_bezier(0.0, 0.0, 0.58, 1.0, u),
        "ease-in-out" | "ease" => solve_cubic_bezier(0.42, 0.0, 0.58, 1.0, u),
        "linear" => u,
        _ => u,
    }
}

/// Authoritative track sampling at continuous timestamp `time_ms`.
///
/// Rules:
/// 1. Clamps outside authored range (holds first/last keyframe value).
/// 2. Returns `default_value` if track has no keyframes.
/// 3. Returns the later keyframe's value for degenerate segments ($span \le 0$).
/// 4. Binary search for the containing segment — O(log n) per sample.
/// 5. At an exact keyframe hit on a non-final interior keyframe, the segment
///    to the RIGHT wins (u = 0 → left keyframe's outgoing value), matching
///    the TypeScript sampler (`sorted[i].time <= timeMs < sorted[i+1].time`).
pub fn sample_track(keyframes: &[CurveKeyframe], default_value: f64, time_ms: f64) -> f64 {
    if keyframes.is_empty() {
        return default_value;
    }

    if time_ms <= keyframes[0].time {
        return keyframes[0].value;
    }
    if time_ms >= keyframes[keyframes.len() - 1].time {
        return keyframes[keyframes.len() - 1].value;
    }

    // partition_point gives the count of keys with time <= time_ms; for a
    // non-final keyframe exactly at time_ms this selects the segment to its
    // right, matching TS. `idx >= 1` is guaranteed by the guards above.
    let idx = keyframes.partition_point(|k| k.time <= time_ms);
    let a = &keyframes[idx - 1];
    let b = &keyframes[idx];
    let span = b.time - a.time;
    if span <= 0.0 {
        return b.value;
    }
    let u = (time_ms - a.time) / span;
    let progressed = segment_progress(a, b, u);
    a.value + (b.value - a.value) * progressed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_integral_matches_independent_sample_quadrature() {
        for (out, input) in [
            ([0.25, 0.0], [0.75, 1.0]),
            ([0.42, 0.0], [0.58, 1.0]),
            ([0.18, 0.1], [0.71, 0.9]),
        ] {
            let a = CurveKeyframe { interpolation: "bezier".into(), out_handle: Some(out), ..Default::default() };
            let b = CurveKeyframe { in_handle: Some(input), ..Default::default() };
            for end in [0.125, 0.5, 0.875, 1.0] {
                let n = 20_000;
                let h = end / n as f64;
                let mut area = 0.0;
                for i in 0..n {
                    area += segment_progress(&a, &b, (i as f64 + 0.5)*h)*h;
                }
                assert!((cubic_progress_integral(out, input, end)-area).abs() < 0.000001);
            }
        }
    }

    #[test]
    fn test_sample_track_linear() {
        let track = vec![
            CurveKeyframe {
                time: 0.0,
                value: 10.0,
                interpolation: "linear".into(),
                ..Default::default()
            },
            CurveKeyframe {
                time: 1000.0,
                value: 20.0,
                interpolation: "linear".into(),
                ..Default::default()
            },
        ];
        assert_eq!(sample_track(&track, 0.0, -10.0), 10.0);
        assert_eq!(sample_track(&track, 0.0, 0.0), 10.0);
        assert_eq!(sample_track(&track, 0.0, 500.0), 15.0);
        assert_eq!(sample_track(&track, 0.0, 1000.0), 20.0);
        assert_eq!(sample_track(&track, 0.0, 1500.0), 20.0);
    }

    #[test]
    fn test_sample_track_bezier_handles() {
        let track = vec![
            CurveKeyframe {
                time: 0.0,
                value: 0.0,
                interpolation: "bezier".into(),
                out_handle: Some([0.42, 0.0]),
                ..Default::default()
            },
            CurveKeyframe {
                time: 1000.0,
                value: 100.0,
                interpolation: "bezier".into(),
                in_handle: Some([0.58, 1.0]),
                ..Default::default()
            },
        ];
        let mid = sample_track(&track, 0.0, 500.0);
        assert!((mid - 50.0).abs() < 1.0);
    }

    #[test]
    fn test_sample_track_exact_interior_keyframe_hit_uses_right_segment() {
        // A --(hold)--> B --(linear)--> C ; at exactly t == B.time the
        // right segment governs (u = 0, hold at B's own value).
        let track = vec![
            CurveKeyframe { time: 0.0, value: 5.0, interpolation: "hold".into(), ..Default::default() },
            CurveKeyframe { time: 500.0, value: 10.0, interpolation: "linear".into(), ..Default::default() },
            CurveKeyframe { time: 1000.0, value: 20.0, interpolation: "linear".into(), ..Default::default() },
        ];
        assert_eq!(sample_track(&track, 0.0, 500.0), 10.0);
        assert_eq!(sample_track(&track, 0.0, 499.999), 5.0);
    }

    #[test]
    fn test_sample_track_hold() {
        let track = vec![
            CurveKeyframe {
                time: 0.0,
                value: 5.0,
                interpolation: "hold".into(),
                ..Default::default()
            },
            CurveKeyframe {
                time: 1000.0,
                value: 15.0,
                interpolation: "linear".into(),
                ..Default::default()
            },
        ];
        assert_eq!(sample_track(&track, 0.0, 499.0), 5.0);
        assert_eq!(sample_track(&track, 0.0, 1000.0), 15.0);
    }

    #[test]
    fn phase0_production_sampler_uses_right_key_in_handle() {
        let track = vec![
            CurveKeyframe {
                time: 0.0,
                value: 0.0,
                interpolation: "bezier".into(),
                out_handle: Some([0.42, 0.0]),
                ..Default::default()
            },
            CurveKeyframe {
                time: 1000.0,
                value: 100.0,
                interpolation: "linear".into(),
                in_handle: Some([0.1, 0.1]),
                ..Default::default()
            },
        ];
        let got = sample_track(&track, 0.0, 500.0);
        let expected = 100.0 * crate::curves::solve_cubic_bezier(0.42, 0.0, 0.1, 0.1, 0.5);
        let wrong_owner = 100.0 * crate::curves::solve_cubic_bezier(0.42, 0.0, 0.58, 1.0, 0.5);
        assert!((got - expected).abs() < 1e-9, "got {got}");
        assert!(
            (got - wrong_owner).abs() > 1e-6,
            "got {got} unexpectedly matches a default/left-owner handle"
        );
    }

    #[test]
    fn phase0_unknown_interpolation_currently_falls_back_to_linear() {
        let track = vec![
            CurveKeyframe {
                time: 0.0,
                value: 0.0,
                interpolation: "not-a-mode".into(),
                ..Default::default()
            },
            CurveKeyframe {
                time: 1000.0,
                value: 100.0,
                interpolation: "linear".into(),
                ..Default::default()
            },
        ];
        assert_eq!(
            segment_progress(&track[0], &track[1], 0.5),
            0.5,
            "live sampler silently degrades an unknown mode to linear"
        );
    }
}
