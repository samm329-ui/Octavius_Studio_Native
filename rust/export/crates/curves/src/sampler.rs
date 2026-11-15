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
}
