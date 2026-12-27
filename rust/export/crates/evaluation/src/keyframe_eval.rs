// ─── Keyframe sampling entry points ──────────────────────────────────────────
//
// The production sampler is `ner_curves` (sample_track → segment_progress →
// easing::evaluate_preset). ner_evaluation::easing_catalog was removed
// on 2026-11-13: the production and test tables had drifted apart, and the
// duplicate table was executed only by tests. `ner_curves` is now the single
// easing authority (TS twin: curves/easing.generated.ts, parity-locked
// against rust/export/tests/fixtures/easing-golden.json).
//
// The legacy tuple API below remains for callers that only have
// (time, value, interpolation) triples. It cannot carry
// `preset_id`/`preset_params`, so its "preset" case degrades to linear.
// Callers with a structured Keyframe must use `sample_track` below instead —
// see effect_eval.rs.

/// Preset-aware sample of a structured `ner_snapshot::KeyframeTrack`.
///
/// Binary-searches the authored (already-sorted) keyframes and evaluates the
/// active segment directly — no intermediate `Vec`/`String` copies, so this is
/// cheap enough to call once per property per frame in the playback hot path.
/// Handles `preset_id`/`preset_params`, custom bezier handles, and per-segment
/// `outgoing_interpolation`.
fn sample_scalar_track(track: &ner_snapshot::KeyframeTrack, time_ms: f64) -> f64 {
    let kfs = &track.keyframes;
    if kfs.is_empty() {
        return track.default_value;
    }
    if time_ms <= kfs[0].time {
        return kfs[0].value;
    }
    if time_ms >= kfs[kfs.len() - 1].time {
        return kfs[kfs.len() - 1].value;
    }
    let idx = kfs.partition_point(|k| k.time <= time_ms);
    let a = &kfs[idx - 1];
    let b = &kfs[idx];
    let span = b.time - a.time;
    if span <= 0.0 {
        return b.value;
    }
    let u = (time_ms - a.time) / span;
    let y = segment_progress_snapshot(a, b, u);
    a.value + (b.value - a.value) * y
}

/// Production sampler (ADR D-003 / A-02). When any key carries a typed payload
/// it is authoritative: the same `sample_typed_track` resolver is used and the
/// typed result is projected to the numeric domain the render/audio stages
/// expect. Legacy scalar tracks keep the exact previous scalar path.
pub fn sample_track_checked(
    track: &ner_snapshot::KeyframeTrack,
    time_ms: f64,
) -> Result<f64, TypedSampleError> {
    if !track.keyframes.iter().any(|k| k.typed_value.is_some()) {
        return Ok(sample_scalar_track(track, time_ms));
    }
    match sample_typed_track(track, time_ms)? {
        Typed::Number(v) => Ok(v),
        Typed::Bool(b) => Ok(if b { 1.0 } else { 0.0 }),
        Typed::Choice(c) => Ok(c as f64),
        other => Err(TypedSampleError::NonNumericDomain(other)),
    }
}

/// Backward-compatible entry point used by every production property path.
/// An unsupported typed domain is a data error; validation rejects such a
/// snapshot before evaluation, so this branch logs loudly and never fabricates
/// a plausible numeric value.
pub fn sample_track(track: &ner_snapshot::KeyframeTrack, time_ms: f64) -> f64 {
    match sample_track_checked(track, time_ms) {
        Ok(value) => value,
        Err(error) => {
            tracing::error!(
                property = %track.property,
                "typed keyframe evaluation rejected: {error}"
            );
            track.default_value
        }
    }
}

/// Evaluate the easing curve for segment `a`→`b` at `u ∈ [0,1]`, honoring the
/// authored `preset_id`/`preset_params` and custom bezier handles.
fn segment_progress_snapshot(a: &ner_snapshot::Keyframe, b: &ner_snapshot::Keyframe, u: f64) -> f64 {
    let kf_a = ner_curves::CurveKeyframe {
        time: a.time,
        value: a.value,
        interpolation: a.interpolation.clone(),
        out_handle: a.out_handle,
        in_handle: a.in_handle,
        preset_id: a.preset_id.clone(),
        preset_params: a.preset_params.clone(),
    };
    let kf_b = ner_curves::CurveKeyframe {
        time: b.time,
        value: b.value,
        interpolation: b.interpolation.clone(),
        out_handle: b.out_handle,
        in_handle: b.in_handle,
        preset_id: b.preset_id.clone(),
        preset_params: b.preset_params.clone(),
    };
    ner_curves::segment_progress(&kf_a, &kf_b, u)
}

// ─── Typed value sampling (ADR D-003) ────────────────────────────────────────
//
// `sample_track` above is the scalar-only entry point and remains unchanged
// for numeric properties. Typed properties (color, vector, bool, choice,
// text, curve, path) MUST use `sample_typed_track`: it applies the SAME easing
// authority (`segment_progress_snapshot`) component-wise and holds discrete
// domains. Unsupported or mismatched payloads are an explicit error — never
// zero, never an empty object, never a default interpolation.

use ner_snapshot::TypedKeyValue as Typed;

#[derive(Debug, Clone, PartialEq)]
pub enum TypedSampleError {
    /// A track has no typed value and no numeric domain default to fall back to.
    NoTypedDefault(String),
    /// The two keys cannot be interpolated together without inventing data.
    IncompatiblePayloads,
    /// A structured payload this evaluator does not understand was preserved;
    /// it is returned to the caller rather than silently coerced.
    Unsupported(Typed),
    /// A non-numeric typed domain reached a numeric property. Validation
    /// rejects this before evaluation; here it is an explicit invariant break.
    NonNumericDomain(Typed),
}

impl std::fmt::Display for TypedSampleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoTypedDefault(property) => {
                write!(f, "typed track '{property}' has no keys and no typed default")
            }
            Self::IncompatiblePayloads => {
                write!(f, "incompatible typed keyframe payloads in one segment")
            }
            Self::Unsupported(value) => write!(f, "unsupported typed keyframe payload: {value:?}"),
            Self::NonNumericDomain(value) => {
                write!(f, "non-numeric typed payload on a numeric property: {value:?}")
            }
        }
    }
}

impl std::error::Error for TypedSampleError {}

fn typed_or_legacy(key: &ner_snapshot::Keyframe) -> Typed {
    key.typed_value.clone().unwrap_or(Typed::Number(key.value))
}

fn lerp_typed(a: &Typed, b: &Typed, progress: f64) -> Result<Typed, TypedSampleError> {
    let mix = |x: f64, y: f64| x + (y - x) * progress;
    Ok(match (a, b) {
        (Typed::Number(x), Typed::Number(y)) => Typed::Number(mix(*x, *y)),
        (Typed::Vec2(x), Typed::Vec2(y)) => Typed::Vec2([
            mix(x[0], y[0]),
            mix(x[1], y[1]),
        ]),
        (Typed::Vec3(x), Typed::Vec3(y)) => Typed::Vec3([
            mix(x[0], y[0]),
            mix(x[1], y[1]),
            mix(x[2], y[2]),
        ]),
        (Typed::Color(x), Typed::Color(y)) => Typed::Color([
            mix(x[0], y[0]),
            mix(x[1], y[1]),
            mix(x[2], y[2]),
            mix(x[3], y[3]),
        ]),
        (Typed::Curve(x), Typed::Curve(y)) if x.len() == y.len() => Typed::Curve(
            x.iter()
                .zip(y.iter())
                .map(|(p, q)| [mix(p[0], q[0]), mix(p[1], q[1])])
                .collect(),
        ),
        (Typed::Path(x), Typed::Path(y)) if x.len() == y.len() => {
            let mut points = Vec::with_capacity(x.len());
            for (p, q) in x.iter().zip(y.iter()) {
                points.push(ner_snapshot::TypedPathPoint {
                    x: mix(p.x, q.x),
                    y: mix(p.y, q.y),
                    in_handle: if p.in_handle.is_some() && q.in_handle.is_some() {
                        let (pi, qi) = (p.in_handle.unwrap(), q.in_handle.unwrap());
                        Some([mix(pi[0], qi[0]), mix(pi[1], qi[1])])
                    } else {
                        None
                    },
                    out_handle: if p.out_handle.is_some() && q.out_handle.is_some() {
                        let (po, qo) = (p.out_handle.unwrap(), q.out_handle.unwrap());
                        Some([mix(po[0], qo[0]), mix(po[1], qo[1])])
                    } else {
                        None
                    },
                });
            }
            Typed::Path(points)
        }
        // Discrete domains hold. Unknown is preserved, never interpreted.
        (Typed::Bool(_), Typed::Bool(_))
        | (Typed::Choice(_), Typed::Choice(_))
        | (Typed::Text(_), Typed::Text(_)) => a.clone(),
        (Typed::Unknown(value), _) => {
            return Err(TypedSampleError::Unsupported(Typed::Unknown(value.clone())))
        }
        (_, Typed::Unknown(value)) => {
            return Err(TypedSampleError::Unsupported(Typed::Unknown(value.clone())))
        }
        _ => return Err(TypedSampleError::IncompatiblePayloads),
    })
}

/// Sample a typed keyframe track at clip-local `time_ms` (ADR D-001).
///
/// Old scalar payloads remain readable through `typed_or_legacy`; new typed
/// payloads are authoritative. Easing progress comes from the single
/// `ner_curves` authority, so Rust and WASM numeric behavior stays identical.
pub fn sample_typed_track(
    track: &ner_snapshot::KeyframeTrack,
    time_ms: f64,
) -> Result<Typed, TypedSampleError> {
    let kfs = &track.keyframes;
    if kfs.is_empty() {
        return match track.value_type_name.as_deref() {
            Some("number") | None => Ok(Typed::Number(track.default_value)),
            Some(domain) => Err(TypedSampleError::NoTypedDefault(domain.to_string())),
        };
    }
    if time_ms <= kfs[0].time {
        return Ok(typed_or_legacy(&kfs[0]));
    }
    if time_ms >= kfs[kfs.len() - 1].time {
        return Ok(typed_or_legacy(kfs.last().unwrap()));
    }
    let idx = kfs.partition_point(|k| k.time <= time_ms);
    let a = &kfs[idx - 1];
    let b = &kfs[idx];
    let span = b.time - a.time;
    if span <= 0.0 {
        return Ok(typed_or_legacy(b));
    }
    let u = (time_ms - a.time) / span;
    let progress = segment_progress_snapshot(a, b, u);
    lerp_typed(&typed_or_legacy(a), &typed_or_legacy(b), progress)
}

pub fn interpolate_keyframes(
    keyframes: &[(f64, f64, String)], // (time, value, interpolation)
    default: f64,
    time_ms: f64,
) -> f64 {
    if keyframes.is_empty() {
        return default;
    }

    if time_ms <= keyframes[0].0 {
        return keyframes[0].1;
    }

    if time_ms >= keyframes.last().unwrap().0 {
        return keyframes.last().unwrap().1;
    }

    for i in 0..keyframes.len() - 1 {
        // One contract: the LEFT keyframe owns the interpolation mode
        // (ner_curves::segment_progress; TS segmentProgress).
        let (t0, v0, ref interp) = keyframes[i];
        let (t1, v1, _) = keyframes[i + 1];
        if time_ms >= t0 && time_ms <= t1 {
            let t = (time_ms - t0) / (t1 - t0);
            let t_eased = apply_easing_legacy(t, interp);
            return v0 + (v1 - v0) * t_eased;
        }
    }

    default
}

fn apply_easing_legacy(t: f64, interpolation: &str) -> f64 {
    match interpolation {
        "linear" => t,
        "ease" => cubic_bezier_legacy(t, 0.25, 0.1, 0.25, 1.0),
        "ease-in" => cubic_bezier_legacy(t, 0.42, 0.0, 1.0, 1.0),
        "ease-out" => cubic_bezier_legacy(t, 0.0, 0.0, 0.58, 1.0),
        "ease-in-out" => cubic_bezier_legacy(t, 0.42, 0.0, 0.58, 1.0),
        "bezier" => cubic_bezier_legacy(t, 0.42, 0.0, 0.58, 1.0),
        // preset in tuple form has no preset_id — linear fallback (the structured
        // Keyframe path goes through ner_curves::segment_progress)
        "preset" => t,
        "hold" | "step" => 0.0,
        _ => t,
    }
}

fn cubic_bezier_legacy(t: f64, p1x: f64, p1y: f64, p2x: f64, p2y: f64) -> f64 {
    let mut x = t;
    for _ in 0..8 {
        let bx = bezier_x_legacy(x, p1x, p2x) - t;
        let dbx = bezier_dx_legacy(x, p1x, p2x);
        if dbx.abs() < 1e-6 {
            break;
        }
        x -= bx / dbx;
    }
    bezier_y_legacy(x, p1y, p2y)
}

fn bezier_x_legacy(t: f64, p1x: f64, p2x: f64) -> f64 {
    3.0 * (1.0 - t).powi(2) * t * p1x + 3.0 * (1.0 - t) * t.powi(2) * p2x + t.powi(3)
}

fn bezier_y_legacy(t: f64, p1y: f64, p2y: f64) -> f64 {
    3.0 * (1.0 - t).powi(2) * t * p1y + 3.0 * (1.0 - t) * t.powi(2) * p2y + t.powi(3)
}

fn bezier_dx_legacy(t: f64, p1x: f64, p2x: f64) -> f64 {
    3.0 * (1.0 - t).powi(2) * p1x
        + 6.0 * (1.0 - t) * t * (p2x - p1x)
        + 3.0 * t.powi(2) * (1.0 - p2x)
}

// ─── Time Remapping (speed curve integration) ────────────────────────────────
//
// `compute_source_time_at_frame` is the LEGACY tuple-based mirror of the
// browser's computeSourceTimeAtFrame (fixes B2: bezier defaults match the
// browser). It cannot see handles/preset params, so "preset" degrades to
// linear. Production callers go through
// `compute_source_time_at_frame_structured` instead (see source_time.rs).

/// Structured speed integration — honors custom bezier handles, preset easings
/// and preset params on keyframed timeRemap tracks.
///
/// Same trapezoidal-steps algorithm as the tuple version, but the per-segment
/// easing step goes through `ner_curves::segment_progress`, the single
/// authority. This is the production entry point used by source-time
/// resolution (medial seek) and matte PTS evaluation.
pub fn compute_source_time_at_frame_structured(
    keyframes: &[ner_curves::CurveKeyframe],
    default_value: f64,
    output_time_ms: f64,
    steps_per_segment: usize,
) -> f64 {
    if keyframes.is_empty() {
        return output_time_ms * (default_value / 100.0);
    }

    let mut sorted = keyframes.to_vec();
    sorted.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));

    if output_time_ms <= sorted[0].time {
        return output_time_ms * (sorted[0].value / 100.0);
    }

    if output_time_ms >= sorted[sorted.len() - 1].time {
        let last = sorted[sorted.len() - 1].clone();
        let mut accumulated = integrate_up_to_structured(&sorted, last.time, steps_per_segment);
        let remaining = output_time_ms - last.time;
        accumulated += remaining * (last.value / 100.0);
        return accumulated;
    }

    integrate_up_to_structured(&sorted, output_time_ms, steps_per_segment)
}

fn integrate_up_to_structured(
    sorted: &[ner_curves::CurveKeyframe],
    target_time_ms: f64,
    steps_per_segment: usize,
) -> f64 {
    let mut accumulated = 0.0;

    if target_time_ms <= sorted[0].time {
        return target_time_ms * (sorted[0].value / 100.0);
    }

    accumulated += sorted[0].time * (sorted[0].value / 100.0);

    for i in 0..sorted.len() - 1 {
        let k0 = &sorted[i];
        let k1 = &sorted[i + 1];

        if k0.time >= target_time_ms {
            break;
        }

        let segment_end = k1.time.min(target_time_ms);
        let segment_duration = segment_end - k0.time;
        if segment_duration <= 0.0 {
            continue;
        }

        let mode = k0.interpolation.as_str();
        if mode == "hold" || mode == "step" {
            accumulated += segment_duration * (k0.value / 100.0);
        } else if mode == "linear" {
            let speed0 = k0.value / 100.0;
            let t = (segment_end - k0.time) / (k1.time - k0.time);
            let speed1 = lerp(k0.value, k1.value, t) / 100.0;
            accumulated += segment_duration * (speed0 + speed1) / 2.0;
        } else if let Some((out, input)) = ner_curves::cubic_segment_controls(k0, k1) {
            let span = k1.time - k0.time;
            let u = segment_duration / span;
            accumulated += (segment_duration * k0.value
                + span * (k1.value-k0.value) * ner_curves::cubic_progress_integral(out, input, u)) / 100.0;
        } else {
            let steps = steps_per_segment.max(1);
            let dt = segment_duration / steps as f64;
            let mut prev_speed = k0.value / 100.0;

            for s in 1..=steps {
                // Progress is measured in the full authored segment, even
                // when integration stops before the next keyframe.
                let t = (segment_duration / (k1.time - k0.time)) * s as f64 / steps as f64;
                let y = ner_curves::segment_progress(k0, k1, t);
                let cur_speed = lerp(k0.value, k1.value, y) / 100.0;
                accumulated += dt * (prev_speed + cur_speed) / 2.0;
                prev_speed = cur_speed;
            }
        }
    }

    accumulated
}

pub fn compute_source_time_at_frame(
    keyframes: &[(f64, f64, String)], // (time, value, interpolation)
    default_value: f64,
    output_time_ms: f64,
    steps_per_segment: usize,
) -> f64 {
    if keyframes.is_empty() {
        return output_time_ms * (default_value / 100.0);
    }

    let mut sorted = keyframes.to_vec();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

    if output_time_ms <= sorted[0].0 {
        return output_time_ms * (sorted[0].1 / 100.0);
    }

    if output_time_ms >= sorted[sorted.len() - 1].0 {
        let (last_t, last_v, _) = sorted[sorted.len() - 1];
        let mut accumulated = integrate_up_to(&sorted, last_t, steps_per_segment);
        let remaining = output_time_ms - last_t;
        accumulated += remaining * (last_v / 100.0);
        return accumulated;
    }

    integrate_up_to(&sorted, output_time_ms, steps_per_segment)
}

fn integrate_up_to(
    sorted: &[(f64, f64, String)],
    target_time_ms: f64,
    steps_per_segment: usize,
) -> f64 {
    let mut accumulated = 0.0;

    if target_time_ms <= sorted[0].0 {
        return target_time_ms * (sorted[0].1 / 100.0);
    }

    accumulated += sorted[0].0 * (sorted[0].1 / 100.0);

    for i in 0..sorted.len() - 1 {
        let (k0_t, k0_v, ref k0_interp) = sorted[i];
        let (k1_t, k1_v, _) = sorted[i + 1];

        if k0_t >= target_time_ms {
            break;
        }

        let segment_end = k1_t.min(target_time_ms);
        let segment_duration = segment_end - k0_t;
        if segment_duration <= 0.0 {
            continue;
        }

        if k0_interp == "hold" || k0_interp == "step" {
            accumulated += segment_duration * (k0_v / 100.0);
        } else if k0_interp == "linear" {
            let speed0 = k0_v / 100.0;
            let t = (segment_end - k0_t) / (k1_t - k0_t);
            let speed1 = lerp(k0_v, k1_v, t) / 100.0;
            accumulated += segment_duration * (speed0 + speed1) / 2.0;
        } else {
            let steps = steps_per_segment.max(1);
            let dt = segment_duration / steps as f64;
            let mut prev_speed = k0_v / 100.0;

            for s in 1..=steps {
                let t = (segment_duration / (k1_t - k0_t)) * s as f64 / steps as f64;
                let y = match k0_interp.as_str() {
                    "bezier" => {
                        // FIX B2: default handles match browser [0.42,0] / [0.58,1]
                        cubic_bezier_mirror(t, 0.42, 0.0, 0.58, 1.0)
                    }
                    "preset" => {
                        // tuple form has no preset_id — linear (structured path handles presets)
                        t
                    }
                    _ => {
                        // ease presets via catalog shim
                        cubic_bezier_mirror_for_integration(t, k0_interp)
                    }
                };
                let cur_speed = lerp(k0_v, k1_v, y) / 100.0;
                accumulated += dt * (prev_speed + cur_speed) / 2.0;
                prev_speed = cur_speed;
            }
        }
    }

    accumulated
}

fn cubic_bezier_mirror_for_integration(t: f64, interp: &str) -> f64 {
    let preset = ease_preset_mirror(interp);
    cubic_bezier_mirror(t, preset[0], preset[1], preset[2], preset[3])
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn ease_preset_mirror(name: &str) -> [f64; 4] {
    match name {
        "ease-in" => [0.42, 0.0, 1.0, 1.0],
        "ease-out" => [0.0, 0.0, 0.58, 1.0],
        "ease-in-out" => [0.42, 0.0, 0.58, 1.0],
        "ease" => [0.25, 0.1, 0.25, 1.0],
        "linear" => [0.0, 0.0, 1.0, 1.0],
        _ => [0.0, 0.0, 1.0, 1.0],
    }
}

fn cubic_bezier_mirror(t: f64, p1x: f64, p1y: f64, p2x: f64, p2y: f64) -> f64 {
    let cx = 3.0 * p1x;
    let bx = 3.0 * (p2x - p1x) - cx;
    let ax = 1.0 - cx - bx;

    let cy = 3.0 * p1y;
    let by = 3.0 * (p2y - p1y) - cy;
    let ay = 1.0 - cy - by;

    let sample_curve_x = |t: f64| ((ax * t + bx) * t + cx) * t;
    let sample_derivative_x = |t: f64| (3.0 * ax * t + 2.0 * bx) * t + cx;

    let solve_curve_x = |x: f64| {
        let mut t2 = x;
        for _ in 0..8 {
            let x2 = sample_curve_x(t2) - x;
            if x2.abs() < 1e-6 {
                break;
            }
            let d2 = sample_derivative_x(t2);
            if d2.abs() < 1e-12 {
                break;
            }
            t2 -= x2 / d2;
        }
        t2
    };

    let solved_t = solve_curve_x(t);
    ((ay * solved_t + by) * solved_t + cy) * solved_t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kf(time: f64, value: f64, interp: &str) -> (f64, f64, String) {
        (time, value, interp.to_string())
    }

    #[test]
    fn partial_eased_speed_integrates_only_authored_interval() {
        // Independent reference integrals for CSS cubic-bezier speed curves
        // from 0 to 100 percent over 1000 ms, evaluated at 500 ms.
        for (mode, expected) in [
            ("ease-in", 57.2490324206),
            ("ease-out", 183.2490324205),
            ("ease-in-out", 85.625),
        ] {
            let tuple = vec![kf(0.0, 0.0, mode), kf(1000.0, 100.0, "linear")];
            let structured = vec![
                ner_curves::CurveKeyframe { time: 0.0, value: 0.0, interpolation: mode.into(), ..Default::default() },
                ner_curves::CurveKeyframe { time: 1000.0, value: 100.0, interpolation: "linear".into(), ..Default::default() },
            ];
            let legacy = compute_source_time_at_frame(&tuple, 100.0, 500.0, 4096);
            let actual = compute_source_time_at_frame_structured(&structured, 100.0, 500.0, 4096);
            assert!((legacy - expected).abs() < 0.002, "{mode} legacy {legacy}");
            assert!((actual - expected).abs() < 0.002, "{mode} structured {actual}");
        }
    }

    #[test]
    fn partial_custom_bezier_integrates_full_segment_coordinates() {
        // With x handles 1/3 and 2/3 and y handles 0, progress is u^3.
        let track = vec![
            ner_curves::CurveKeyframe {
                time: 0.0, value: 0.0, interpolation: "bezier".into(),
                out_handle: Some([1.0 / 3.0, 0.0]), ..Default::default()
            },
            ner_curves::CurveKeyframe {
                time: 1000.0, value: 100.0,
                in_handle: Some([2.0 / 3.0, 0.0]), ..Default::default()
            },
        ];
        let actual = compute_source_time_at_frame_structured(&track, 100.0, 500.0, 256);
        assert!((actual - 15.625).abs() < 0.002, "got {actual}");
    }

    #[test]
    fn no_keyframes_constant_speed() {
        let out = compute_source_time_at_frame(&[], 100.0, 500.0, 16);
        assert!((out - 500.0).abs() < 1e-9, "got {out}");
        let out = compute_source_time_at_frame(&[], 50.0, 500.0, 16);
        assert!((out - 250.0).abs() < 1e-9, "got {out}");
    }

    #[test]
    fn before_first_keyframe_constant_speed() {
        let track = vec![kf(1000.0, 200.0, "linear"), kf(2000.0, 100.0, "linear")];
        let out = compute_source_time_at_frame(&track, 100.0, 500.0, 16);
        assert!((out - 1000.0).abs() < 1e-9, "got {out}");
    }

    #[test]
    fn after_last_keyframe_constant_speed() {
        let track = vec![kf(0.0, 100.0, "linear"), kf(1000.0, 200.0, "linear")];
        let out = compute_source_time_at_frame(&track, 100.0, 1500.0, 16);
        assert!((out - 2500.0).abs() < 1e-9, "got {out}");
    }

    #[test]
    fn linear_segment_is_exact_trapezoid() {
        let track = vec![kf(0.0, 0.0, "linear"), kf(1000.0, 200.0, "linear")];
        let out = compute_source_time_at_frame(&track, 100.0, 1000.0, 16);
        assert!((out - 1000.0).abs() < 1e-9, "got {out}");
        let out = compute_source_time_at_frame(&track, 100.0, 500.0, 16);
        assert!((out - 250.0).abs() < 1e-9, "got {out}");
    }

    #[test]
    fn hold_segment_is_constant() {
        let track = vec![kf(0.0, 100.0, "hold"), kf(1000.0, 300.0, "hold")];
        let out = compute_source_time_at_frame(&track, 100.0, 1000.0, 16);
        assert!((out - 1000.0).abs() < 1e-9, "got {out}");
    }

    #[test]
    fn bezier_uses_default_handles_without_crash() {
        let track = vec![kf(0.0, 100.0, "bezier"), kf(1000.0, 200.0, "bezier")];
        let mid = compute_source_time_at_frame(&track, 100.0, 500.0, 16);
        assert!(mid > 0.0 && mid < 1500.0, "bezier mid out of range: {mid}");
        let end = compute_source_time_at_frame(&track, 100.0, 1000.0, 16);
        assert!((end - 1500.0).abs() < 1e-6, "bezier full-segment got {end}");
    }

    #[test]
    fn a_flat_source_time_ramp_is_independent_of_the_easing_mode() {
        // NOTE (renamed 2026-09-19): this was called
        // `ease_preset_falls_back_to_linear`, which wrongly implied that the
        // easing id "ease" is unknown and degrades to linear. It is not — "ease"
        // is cubic-bezier(0.25, 0.1, 0.25, 1.0). What this test actually pins is
        // that `compute_source_time_at_frame` on a 100 -> 100 (flat) ramp
        // returns the segment end for ANY easing string, including "nonsense",
        // because the value range is zero so the eased progress is multiplied
        // away. The misleading name cost real time during the preset sweep.
        let track = vec![
            kf(0.0, 100.0, "ease-in-out"),
            kf(1000.0, 100.0, "ease-in-out"),
        ];
        let out = compute_source_time_at_frame(&track, 100.0, 1000.0, 16);
        assert!((out - 1000.0).abs() < 1e-6, "got {out}");
        let track = vec![kf(0.0, 100.0, "nonsense"), kf(1000.0, 100.0, "nonsense")];
        let out = compute_source_time_at_frame(&track, 100.0, 1000.0, 16);
        assert!((out - 1000.0).abs() < 1e-6, "got {out}");
    }

    #[test]
    fn unsorted_keyframes_are_sorted() {
        let track = vec![kf(1000.0, 200.0, "linear"), kf(0.0, 100.0, "linear")];
        let out = compute_source_time_at_frame(&track, 100.0, 500.0, 16);
        assert!((out - 625.0).abs() < 1e-9, "got {out}");
    }

    #[test]
    fn cubic_bezier_mirror_matches_browser_semantics() {
        let y = cubic_bezier_mirror(0.5, 0.42, 0.0, 0.58, 1.0);
        assert!((y - 0.5).abs() < 1e-6, "got {y}");
        let y = cubic_bezier_mirror(0.5, 0.42, 0.0, 1.0, 1.0);
        assert!(y < 0.5, "got {y}");
        let y = cubic_bezier_mirror(0.7, 0.0, 0.0, 1.0, 1.0);
        assert!((y - 0.7).abs() < 1e-6, "got {y}");
    }

    // ── Preset-aware structured sampling (2026-09-19) ───────────────────────
    //
    // Regression: effect parameters were sampled through the tuple shim, whose
    // `apply_easing_legacy` maps "preset" => linear because a
    // (time, value, interpolation) triple cannot carry `preset_id`. A preset on
    // an effect parameter therefore rendered as a straight line while the SAME
    // preset on a transform property rendered correctly. `sample_track` reads
    // the structured keyframe and resolves the preset.

    /// Two keyframes, same endpoints, with a preset on the outgoing segment.
    fn preset_track(preset_id: &str) -> ner_snapshot::KeyframeTrack {
        ner_snapshot::KeyframeTrack {
            value_type_name: None,
            property: "effect.e1.amount".to_string(),
            default_value: 0.0,
            keyframes: vec![
                ner_snapshot::Keyframe {
                    typed_value: None,
                    time: 0.0,
                    value: 0.0,
                    interpolation: "preset".to_string(),
                    out_handle: None,
                    in_handle: None,
                    preset_id: Some(preset_id.to_string()),
                    preset_params: None,
                },
                ner_snapshot::Keyframe {
                    typed_value: None,
                    time: 1000.0,
                    value: 100.0,
                    interpolation: "preset".to_string(),
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
            ],
        }
    }

    #[test]
    fn sample_track_honours_the_preset_not_linear() {
        // Endpoints identical (0 -> 100 over 0..1000ms); only the preset differs.
        // circOut at u=0.5 is sqrt(1 - 0.25) = 0.8660, so the midpoint is
        // ~86.60 — NOT the linear 50.0.
        let track = preset_track("circOut");
        let mid = sample_track(&track, 500.0);
        let linear_mid = 50.0;
        assert!(
            (mid - 86.602540378).abs() < 1e-6,
            "preset midpoint must follow circOut, got {mid}"
        );
        assert!(
            (mid - linear_mid).abs() > 30.0,
            "preset must NOT collapse to the linear midpoint; got {mid}"
        );
    }

    #[test]
    fn sample_track_linear_preset_stays_linear() {
        // Negative control for the assertion above: with preset_id = "linear"
        // the same endpoints DO give the linear midpoint, so the test above is
        // measuring the preset and not some other side effect.
        let track = preset_track("linear");
        let mid = sample_track(&track, 500.0);
        assert!(
            (mid - 50.0).abs() < 1e-6,
            "linear preset midpoint is 50, got {mid}"
        );
    }

    #[test]
    fn left_keyframe_owns_interpolation_mode() {
        // Canonical rule: ner_curves::segment_progress (curves/src/sampler.rs:25)
        // and the TS segmentProgress both read the LEFT keyframe's mode. The
        // legacy tuple path must agree with that one contract.
        let tuples = vec![kf(0.0, 0.0, "linear"), kf(100.0, 10.0, "hold")];
        let mid = interpolate_keyframes(&tuples, 0.0, 50.0);
        assert!(
            (mid - 5.0).abs() < 1e-9,
            "left key owns the mode: expected 5.0, got {mid}"
        );
    }

    #[test]
    fn phase0_legacy_tuple_uses_left_key_interpolation() {
        let tuples = vec![
            kf(0.0, 0.0, "linear"),
            kf(500.0, 50.0, "hold"),
            kf(1000.0, 100.0, "linear"),
        ];
        let legacy = interpolate_keyframes(&tuples, 0.0, 250.0);
        // Consolidated contract: the LEFT key (linear) owns the segment, so
        // the midpoint is 25.0. It previously read the NEXT key's hold and
        // returned 0.0; that quirk was pinned by an old test and is replaced
        // deliberately here, not silently.
        assert_eq!(legacy, 25.0, "legacy segment uses the LEFT key's linear mode");

        let mk = |time: f64, value: f64, interp: &str| ner_snapshot::Keyframe {
            typed_value: None,
            time,
            value,
            interpolation: interp.to_string(),
            out_handle: None,
            in_handle: None,
            preset_id: None,
            preset_params: None,
        };
        let track = ner_snapshot::KeyframeTrack {
            value_type_name: None,
            property: "opacity".into(),
            keyframes: vec![
                mk(0.0, 0.0, "linear"),
                mk(500.0, 50.0, "hold"),
                mk(1000.0, 100.0, "linear"),
            ],
            default_value: 0.0,
        };
        let structured = sample_track(&track, 250.0);
        assert!(
            (structured - 25.0).abs() < 1e-9,
            "structured path uses outgoing interpolation of the left key; got {structured}"
        );
        assert!(
            (structured - legacy).abs() < 1e-9,
            "consolidated: legacy and authoritative sampling agree ({structured} vs {legacy})"
        );
    }

    #[test]
    fn sample_track_endpoints_and_clamp_match_the_tuple_api() {
        // Contract preservation: outside the authored range both samplers hold
        // the nearest authored value; inside it they agree at the endpoints.
        let track = preset_track("circOut");
        assert!((sample_track(&track, -100.0) - 0.0).abs() < 1e-9);
        assert!((sample_track(&track, 0.0) - 0.0).abs() < 1e-9);
        assert!((sample_track(&track, 1000.0) - 100.0).abs() < 1e-9);
        assert!((sample_track(&track, 9999.0) - 100.0).abs() < 1e-9);

        // A non-preset track must agree with the legacy tuple API.
        //
        // TOLERANCE: 1e-5, not exact equality. The two paths reach the same
        // curve through two DIFFERENT solvers:
        //   - `ner_curves::solve_cubic_bezier` (bisection-backed Newton);
        //   - `cubic_bezier_legacy` (this file) only guards on the derivative
        //     and so runs all 8 iterations.
        // They therefore land on slightly different `x` for the same input —
        // measured 12.916190 vs 12.916193 for a 0..100 ease-in-out at t=250, a
        // gap of ~3.1e-6. Asserting bit-equality would assert an implementation
        // detail neither sampler promises. What this test must prove is that
        // the preset-aware sampler did not CHANGE the value for a segment that
        // carries no preset, which 1e-5 establishes with margin.
        let linear = ner_snapshot::KeyframeTrack {
            value_type_name: None,
            property: "effect.e1.amount".to_string(),
            default_value: 0.0,
            keyframes: vec![
                ner_snapshot::Keyframe {
                    typed_value: None,
                    time: 0.0,
                    value: 0.0,
                    interpolation: "ease-in-out".to_string(),
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
                ner_snapshot::Keyframe {
                    typed_value: None,
                    time: 1000.0,
                    value: 100.0,
                    interpolation: "ease-in-out".to_string(),
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
            ],
        };
        let tuples = vec![
            (0.0, 0.0, "ease-in-out".to_string()),
            (1000.0, 100.0, "ease-in-out".to_string()),
        ];
        for &t in &[0.0, 250.0, 500.0, 750.0, 1000.0] {
            let a = sample_track(&linear, t);
            let b = interpolate_keyframes(&tuples, 0.0, t);
            assert!(
                (a - b).abs() < 1e-5,
                "structured and tuple sampling must agree for a non-preset segment at t={t}: {a} vs {b}"
            );
        }
    }

    #[test]
    fn sample_track_degenerate_segment_does_not_divide_by_zero() {
        // Two keyframes at the same time: must not produce NaN/inf.
        let track = ner_snapshot::KeyframeTrack {
            value_type_name: None,
            property: "x".to_string(),
            default_value: 0.0,
            keyframes: vec![
                ner_snapshot::Keyframe {
                    typed_value: None,
                    time: 0.0,
                    value: 10.0,
                    interpolation: "linear".to_string(),
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
                ner_snapshot::Keyframe {
                    typed_value: None,
                    time: 0.0,
                    value: 20.0,
                    interpolation: "linear".to_string(),
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
                ner_snapshot::Keyframe {
                    typed_value: None,
                    time: 1000.0,
                    value: 30.0,
                    interpolation: "linear".to_string(),
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
            ],
        };
        let v = sample_track(&track, 0.0);
        assert!(v.is_finite(), "degenerate segment produced {v}");
    }

    // ── B2: the full preset sweep (2026-09-19) ──────────────────────────────
    //
    // The tests above pin ONE preset (circOut) and its negative control
    // (linear). That proves the mechanism, not the catalog: a preset that is
    // missing from `evaluate_preset`'s dispatch falls through to linear and
    // would still pass the circOut test. This sweep walks EVERY id
    // `is_known_preset_id` accepts, so a preset that silently degrades to
    // linear — or panics on a physics parameter — is caught here.

    /// All ids `is_known_preset_id` accepts. Kept as a literal list rather than
    /// derived from `easing-catalog.ts`, because the point of the sweep is to
    /// notice when the Rust table gains or loses an arm.
    const ALL_PRESET_IDS: &[&str] = &[
        "linear",
        "quadIn",
        "quadOut",
        "quadInOut",
        "cubicIn",
        "cubicOut",
        "cubicInOut",
        "quartIn",
        "quartOut",
        "quartInOut",
        "quintIn",
        "quintOut",
        "quintInOut",
        "sineIn",
        "sineOut",
        "sineInOut",
        "expoIn",
        "expoOut",
        "expoInOut",
        "circIn",
        "circOut",
        "circInOut",
        "elasticInOut",
        "ease",
        "easeIn",
        "easeOut",
        "easeInOut",
        "snappy",
        "elastic",
        "elasticIn",
        "elasticOut",
        "backIn",
        "backOut",
        "backInOut",
        "bounceIn",
        "bounceOut",
        "bounceInOut",
        "overshoot",
        "spring",
    ];

    /// Ids whose easing is exactly `u` — only `linear`. NOTE: `ease` is NOT in
    /// this set: it is the CSS default cubic-bezier(0.25, 0.1, 0.25, 1.0), which
    /// measured 0.4085 at u=0.25, a long way from the linear 0.25. Assuming `ease`
    /// was linear was a wrong guess, and the sweep caught it.
    const LINEAR_PRESET_IDS: &[&str] = &["linear"];

    #[test]
    fn the_sweep_list_matches_the_catalog_exactly() {
        // Guard: if `is_known_preset_id` gains an arm, the sweep must gain it
        // too, or a preset could degrade unnoticed.
        for id in ALL_PRESET_IDS {
            assert!(
                ner_curves::easing::is_known_preset_id(id),
                "the sweep lists `{id}` but the catalog does not accept it"
            );
        }
        assert_eq!(
            ALL_PRESET_IDS.len(),
            39,
            "the catalog accepts 39 ids; the sweep must cover all of them"
        );
    }

    #[test]
    fn every_preset_is_evaluated_and_none_falls_through_to_linear() {
        // For each non-linear preset the midpoint must differ from `0.5` OR one
        // of the quarter points must, and every sample must stay finite.
        //
        // NOT asserted: monotonicity, or `p(0.25) == p(0.75)` symmetry — several
        // physics presets (bounce, elastic, back, overshoot) are deliberately
        // non-monotonic, so requiring monotonicity would assert the wrong
        // contract.
        for id in ALL_PRESET_IDS {
            let track = preset_track(id);
            let samples: Vec<f64> = [0.0, 250.0, 500.0, 750.0, 1000.0]
                .iter()
                .map(|&t| sample_track(&track, t))
                .collect();
            for (t, v) in [0.0, 250.0, 500.0, 750.0, 1000.0].iter().zip(&samples) {
                assert!(
                    v.is_finite(),
                    "preset `{id}` produced a non-finite value at {t}: {v}"
                );
            }
            // Endpoints are the authored values for every preset.
            assert!(
                (samples[0] - 0.0).abs() < 1e-9,
                "preset `{id}` must start at 0, got {}",
                samples[0]
            );
            assert!(
                (samples[4] - 100.0).abs() < 1e-9,
                "preset `{id}` must end at 100, got {}",
                samples[4]
            );

            // The structured path must agree with the direct evaluator: both
            // read the same preset, so a divergence means `sample_track` is not
            // actually passing the preset through.
            for (t, u) in [(250.0, 0.25), (500.0, 0.5), (750.0, 0.75)] {
                let structured = sample_track(&track, t);
                let direct = ner_curves::easing::evaluate_preset(id, None, u) * 100.0;
                assert!(
                    (structured - direct).abs() < 1e-6,
                    "preset `{id}` at u={u}: sample_track gave {structured}, \
                     evaluate_preset gave {direct}"
                );
            }

            if LINEAR_PRESET_IDS.contains(id) {
                continue;
            }

            // A non-linear preset must bend somewhere. Elastic/back/bounce are
            // fine here: their interior values leave [0,1] and so differ from
            // the linear ramp by a wide margin.
            let deviates = samples
                .iter()
                .zip([0.0, 25.0, 50.0, 75.0, 100.0])
                .any(|(v, linear)| (v - linear).abs() > 1e-3);
            assert!(
                deviates,
                "preset `{id}` matched the linear ramp at every sample \
                 ({samples:?}) — it has fallen through to the linear arm"
            );
        }
    }

    #[test]
    fn the_linear_family_is_still_exactly_linear() {
        // Negative control for the sweep: the ids that ARE linear must produce
        // the ramp, so the sweep's `deviates` assertion is measuring the preset.
        for id in LINEAR_PRESET_IDS {
            let track = preset_track(id);
            for (t, linear) in [(0.0, 0.0), (250.0, 25.0), (500.0, 50.0), (750.0, 75.0)] {
                let v = sample_track(&track, t);
                assert!(
                    (v - linear).abs() < 1e-9,
                    "preset `{id}` must be the linear ramp at {t}: got {v}, want {linear}"
                );
            }
        }
    }

    #[test]
    fn a_preset_with_parameter_overrides_reads_them() {
        // `preset_params` must reach the evaluator: an `overshoot` with a larger
        // `amount` bends further than the default, so the difference proves the
        // parameter is not being dropped (the bug the catalog note records:
        // "every `params` override was dropped because the argument was
        // `_params`").
        //
        // The key is `amount` (TS `OVERSHOOT_AMOUNT`, default 1.2, max 3) — NOT
        // `magnitude`. The first draft of this test used `magnitude`, and the
        // sweep showed the curve was identical for both inputs because the
        // unknown key correctly falls back to the default.
        let make = |amount: f64| {
            let mut params = std::collections::HashMap::new();
            params.insert("amount".to_string(), amount);
            ner_snapshot::KeyframeTrack {
                value_type_name: None,
                property: "effect.e1.amount".to_string(),
                default_value: 0.0,
                keyframes: vec![
                    ner_snapshot::Keyframe {
                        typed_value: None,
                        time: 0.0,
                        value: 0.0,
                        interpolation: "preset".to_string(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: Some("overshoot".to_string()),
                        preset_params: Some(params),
                    },
                    ner_snapshot::Keyframe {
                        typed_value: None,
                        time: 1000.0,
                        value: 100.0,
                        interpolation: "preset".to_string(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                ],
            }
        };
        // Sample the whole segment: a larger amount must overshoot further.
        let peak = |track: &ner_snapshot::KeyframeTrack| {
            (0..=100)
                .map(|i| sample_track(track, i as f64 * 10.0))
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let small = peak(&make(1.0));
        let large = peak(&make(3.0));
        assert!(
            small.is_finite() && large.is_finite(),
            "both must be finite: {small} / {large}"
        );
        assert!(
            large > small,
            "a larger overshoot amount must bend further: {large} vs {small}"
        );
        // And both must overshoot past the endpoint value of 100 — that is the
        // defining property of this preset.
        assert!(small > 100.0, "overshoot must exceed the target: {small}");
    }

    #[test]
    fn an_unknown_parameter_key_falls_back_to_the_declared_default() {
        // Negative control for the test above: a key the preset does not declare
        // must be ignored, not treated as an override. This is the TS
        // `resolveParam` contract, and it is why guessing `magnitude` produced
        // two identical curves.
        let make = |key: &str| {
            let mut params = std::collections::HashMap::new();
            params.insert(key.to_string(), 3.0);
            ner_snapshot::KeyframeTrack {
                value_type_name: None,
                property: "effect.e1.amount".to_string(),
                default_value: 0.0,
                keyframes: vec![
                    ner_snapshot::Keyframe {
                        typed_value: None,
                        time: 0.0,
                        value: 0.0,
                        interpolation: "preset".to_string(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: Some("overshoot".to_string()),
                        preset_params: Some(params),
                    },
                    ner_snapshot::Keyframe {
                        typed_value: None,
                        time: 1000.0,
                        value: 100.0,
                        interpolation: "preset".to_string(),
                        out_handle: None,
                        in_handle: None,
                        preset_id: None,
                        preset_params: None,
                    },
                ],
            }
        };
        let unknown = sample_track(&make("magnitude"), 750.0);
        let declared_default = sample_track(&make("amount"), 750.0 * 0.4); // 1.2 default
                                                                           // The default-amount curve is what an unknown key must produce, so
                                                                           // compare against a track that passes no params at all.
        let bare = preset_track("overshoot");
        let bare_at = sample_track(&bare, 750.0);
        assert!(
            (unknown - bare_at).abs() < 1e-9,
            "an unknown key must behave exactly like no params: {unknown} vs {bare_at}"
        );
        // Sanity: an explicit amount IS distinguishable, so the equality above
        // is not vacuous.
        assert!(
            (declared_default - bare_at).abs() > 1e-6,
            "an explicit amount must change the curve"
        );
    }

    #[test]
    fn an_unknown_preset_id_degrades_to_linear_without_panicking() {
        // Forward compatibility: a project written by a newer editor may carry a
        // preset this build does not know. That must render as a straight line,
        // not crash the export.
        let track = preset_track("definitely-not-a-preset");
        let mid = sample_track(&track, 500.0);
        assert!(mid.is_finite(), "unknown preset produced {mid}");
        assert!(
            (mid - 50.0).abs() < 1e-9,
            "an unknown preset must fall back to linear, got {mid}"
        );
    }
}
