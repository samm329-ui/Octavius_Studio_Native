//! automation.rs — Audio keyframe automation evaluation (contract §2, §4).
//!
//! Mirrors the editor's outgoing-segment interpolation semantics
//! (video-editor/src/features/editor/engine/keyframe-engine.ts) and the
//! AutomationLane semantics of audio/automation/resolve-automation.ts:
//!   - segment A→B uses A's OUTGOING interpolation
//!     (`outgoing_interpolation` falls back to `interpolation`)
//!   - "hold" = zero-order hold, "linear" = lerp,
//!     "ease-in"/"ease-out"/"ease-in-out" = CSS-style cubic bezier presets,
//!     "bezier" = the keyframe's outHandle.
//!   - "preset" = the shared easing authority (ner_curves) with the authored
//!     preset id and params (2026-11-13, D3). Frequency-domain params still
//!     ramp exponentially in Hz regardless of easing (Web Audio parity).
//!
//! Values are UI-domain (dB, Hz, ms, %); each DSP stage converts per the
//! contract's parameter-domain table. Times are clip-local milliseconds.

use ner_protocol::snapshot::{ExportKeyframeTrack, Keyframe};

/// Resolved parameter stream for one (effect, param): static value + optional
/// keyframe track. `value_at(t)` is the single read API used by every stage.
#[derive(Debug, Clone, Default)]
pub struct ParamAutomation {
    pub static_value: f64,
    pub keyframes: Vec<Keyframe>,
}

impl ParamAutomation {
    pub fn constant(v: f64) -> Self {
        Self {
            static_value: v,
            keyframes: Vec::new(),
        }
    }

    /// Build from an optional snapshot track; falls back to `static_value`.
    pub fn from_track(track: Option<&ExportKeyframeTrack>, static_value: f64) -> Self {
        match track {
            None => Self::constant(static_value),
            Some(t) if t.keyframes.is_empty() => Self::constant(static_value),
            Some(t) => {
                let mut kfs = t.keyframes.clone();
                kfs.sort_by(|a, b| {
                    a.time
                        .partial_cmp(&b.time)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                Self {
                    static_value,
                    keyframes: kfs,
                }
            }
        }
    }

    pub fn is_animated(&self) -> bool {
        !self.keyframes.is_empty()
    }

    /// UI-domain value at clip-local `t_ms`.
    pub fn value_at(&self, t_ms: f64) -> f64 {
        self.eval(t_ms, false)
    }

    /// FREQUENCY-domain value at clip-local `t_ms`.
    ///
    /// The editor's Web Audio runner (audio/automation/schedule-webaudio.ts)
    /// schedules every non-held segment on a `freq`-domain binding with
    /// `exponentialRampToValueAtTime`, i.e. linear in log(Hz). Interpolating
    /// linearly in Hz would trace a different, audibly distinct trajectory, so
    /// frequency-parameter stages read through this method instead of
    /// `value_at`.
    pub fn value_at_freq(&self, t_ms: f64) -> f64 {
        self.eval(t_ms, true)
    }

    fn eval(&self, t_ms: f64, freq: bool) -> f64 {
        let kfs = &self.keyframes;
        if kfs.is_empty() {
            return self.static_value;
        }
        if t_ms <= kfs[0].time {
            return kfs[0].value;
        }
        let last = &kfs[kfs.len() - 1];
        if t_ms >= last.time {
            return last.value;
        }
        for i in 0..kfs.len() - 1 {
            let a = &kfs[i];
            let b = &kfs[i + 1];
            if t_ms >= a.time && t_ms <= b.time {
                let span = (b.time - a.time).max(1e-9);
                let u = (t_ms - a.time) / span;
                return interp_segment(a, b, u, freq);
            }
        }
        last.value
    }
}

fn outgoing_interp(kf: &Keyframe) -> String {
    kf.outgoing_interpolation
        .clone()
        .unwrap_or_else(|| kf.interpolation.clone())
        .to_lowercase()
}

fn interp_segment(a: &Keyframe, b: &Keyframe, u: f64, freq: bool) -> f64 {
    let mode = outgoing_interp(a);
    // A held point never ramps, in either domain.
    if mode == "hold" {
        return a.value;
    }
    // The editor's audio runner turns EVERY non-held segment on a frequency
    // binding into an exponential ramp in Hz, so easing modes do not survive
    // there. Match that rather than play a curve the editor never renders.
    if freq {
        return exp_between(a.value, b.value, u);
    }
    match mode.as_str() {
        "bezier" => {
            // Mirrors `sampleLane` in audio/automation/resolve-automation.ts:
            // the segment uses the LEFT keyframe's outgoing handle and the
            // second control point is its mirror image. The next keyframe's
            // inHandle is deliberately NOT consulted (the editor's lane
            // evaluator ignores it today), so native playback cannot diverge
            // from what the panel previews.
            let h = a.out_handle.unwrap_or([0.42, 0.42]);
            a.value
                + (b.value - a.value) * cubic_bezier_y(u, h[0], h[1], 1.0 - h[0], 1.0 - h[1])
        }
        "preset" => {
            // 2026-11-13: presets now go through the shared easing authority
            // (ner_curves) with the authored preset id and params — the same
            // curve the visual evaluator renders. Clip-local audio takes effect
            // block-by-block through the same curve rather than degrading to
            // linear. (Freq-domain params above remain exponential in Hz.)
            let pid = a.preset_id.as_deref().unwrap_or("linear");
            let prog = ner_curves::easing::evaluate_preset(pid, a.preset_params.as_ref(), u);
            a.value + (b.value - a.value) * prog
        }
        "ease-in" => a.value + (b.value - a.value) * cubic_bezier_y(u, 0.42, 0.0, 1.0, 1.0),
        "ease-out" => a.value + (b.value - a.value) * cubic_bezier_y(u, 0.0, 0.0, 0.58, 1.0),
        "ease-in-out" => a.value + (b.value - a.value) * cubic_bezier_y(u, 0.42, 0.0, 0.58, 1.0),
        // Anything the editor's lane resolver does not recognise ("step",
        // "ease", legacy spellings) resolves to linear there, so it does here.
        _ => a.value + (b.value - a.value) * u,
    }
}

/// Exponential ramp between two values, matching Web Audio's
/// `exponentialRampToValueAtTime`: linear in log space. Falls back to a linear
/// ramp when the endpoints cannot define an exponential path (zero or a sign
/// change) — the same inputs the editor's `safeExp` guard keeps it away from.
fn exp_between(v0: f64, v1: f64, u: f64) -> f64 {
    if v0 > 0.0 && v1 > 0.0 {
        v0 * (v1 / v0).powf(u)
    } else if v0 < 0.0 && v1 < 0.0 {
        -((-v0) * ((-v1) / (-v0)).powf(u))
    } else {
        v0 + (v1 - v0) * u
    }
}

fn cubic_bezier_y(t: f64, p1x: f64, p1y: f64, p2x: f64, p2y: f64) -> f64 {
    // Newton-Raphson on x(t), then evaluate y(t) — mirror of keyframe_eval.rs.
    let cx = 3.0 * p1x;
    let bx = 3.0 * (p2x - p1x) - cx;
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * p1y;
    let by = 3.0 * (p2y - p1y) - cy;
    let ay = 1.0 - cy - by;
    let mut ts = t;
    for _ in 0..8 {
        let x = ((ax * ts + bx) * ts + cx) * ts - t;
        let d = (3.0 * ax * ts + 2.0 * bx) * ts + cx;
        if x.abs() < 1e-6 || d.abs() < 1e-12 {
            break;
        }
        ts -= x / d;
    }
    ((ay * ts + by) * ts + cy) * ts
}

/// All automation tracks for one effect instance, keyed by param name.
#[derive(Debug, Clone, Default)]
pub struct EffectAutomation {
    pub params: std::collections::HashMap<String, ParamAutomation>,
}

impl EffectAutomation {
    /// Collect `effect.{effectId}.{param}` tracks for this effect instance.
    /// Numeric static params are merged in as constants so every stage can
    /// read ANY param through `value()` — animated or static (the `__`
    /// measurement params injected by the host land here too).
    pub fn collect(
        keyframes_by_clip: Option<
            &std::collections::HashMap<
                String,
                std::collections::HashMap<String, ExportKeyframeTrack>,
            >,
        >,
        clip_id: &str,
        effect_id: &str,
        static_params: &std::collections::HashMap<String, serde_json::Value>,
    ) -> Self {
        let mut params = std::collections::HashMap::new();
        // Static numeric + boolean values first (constants). Booleans become
        // 0.0/1.0 so `bool()` can read them. Numeric strings (select options,
        // e.g. "60" for 60 Hz) promote too — otherwise a user-chosen select
        // value would be invisible to every stage reading `value()`/`value2()`.
        for (k, v) in static_params {
            if let Some(n) = v.as_f64() {
                params.insert(k.clone(), ParamAutomation::constant(n));
            } else if let Some(b) = v.as_bool() {
                params.insert(
                    k.clone(),
                    ParamAutomation::constant(if b { 1.0 } else { 0.0 }),
                );
            } else if let Some(s) = v.as_str() {
                if let Ok(n) = s.trim().parse::<f64>() {
                    params.insert(k.clone(), ParamAutomation::constant(n));
                }
            }
        }
        // Keyframed tracks override constants.
        if let Some(by_clip) = keyframes_by_clip {
            if let Some(clip_kfs) = by_clip.get(clip_id) {
                let prefix = format!("effect.{}.", effect_id);
                for (property, track) in clip_kfs {
                    if let Some(param) = property.strip_prefix(&prefix) {
                        let sv = static_params
                            .get(param)
                            .and_then(|v| v.as_f64())
                            .unwrap_or(track.default_value);
                        params.insert(
                            param.to_string(),
                            ParamAutomation::from_track(Some(track), sv),
                        );
                    }
                }
            }
        }
        Self { params }
    }

    /// Read a numeric param (static or animated) at clip-local `t_ms`.
    pub fn value(&self, name: &str, t_ms: f64, fallback: f64) -> f64 {
        match self.params.get(name) {
            Some(p) => p.value_at(t_ms),
            None => fallback,
        }
    }

    /// Read a FREQUENCY-domain param (exponential interpolation in Hz).
    pub fn value_freq(&self, name: &str, t_ms: f64, fallback: f64) -> f64 {
        match self.params.get(name) {
            Some(p) => p.value_at_freq(t_ms),
            None => fallback,
        }
    }

    /// Boolean param read (static only — structural toggles are never animated).
    pub fn bool(&self, name: &str, fallback: bool) -> bool {
        match self.params.get(name) {
            Some(p) => p.static_value != 0.0,
            None => fallback,
        }
    }

    /// Static numeric read (time-independent). Used for parameters that are
    /// structural in the current implementation (e.g. reverb IR properties —
    /// contract §14 documents them as static in the native V1 path).
    pub fn value2(&self, name: &str, fallback: f64) -> f64 {
        match self.params.get(name) {
            Some(p) => p.static_value,
            None => fallback,
        }
    }

    pub fn is_animated(&self, name: &str) -> bool {
        self.params
            .get(name)
            .map(|p| p.is_animated())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_protocol::snapshot::Keyframe;

    fn kf(t: f64, v: f64, interp: &str) -> Keyframe {
        Keyframe {
            id: String::new(),
            time: t,
            value: v,
            interpolation: interp.to_string(),
            handles: None,
            outgoing_interpolation: None,
            incoming_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_id: None,
            preset_params: None,
        }
    }

    #[test]
    fn linear_midpoint() {
        let mut p = ParamAutomation::constant(0.0);
        p.keyframes = vec![kf(0.0, 0.0, "linear"), kf(1000.0, 6.0, "linear")];
        assert!((p.value_at(500.0) - 3.0).abs() < 1e-9);
        assert_eq!(p.value_at(-10.0), 0.0);
        assert_eq!(p.value_at(2000.0), 6.0);
    }

    #[test]
    fn hold_holds() {
        let mut p = ParamAutomation::constant(0.0);
        p.keyframes = vec![
            kf(0.0, 1.0, "linear"),
            kf(1000.0, 5.0, "hold"),
            kf(2000.0, 9.0, "linear"),
        ];
        assert_eq!(p.value_at(1500.0), 5.0);
        assert_eq!(p.value_at(1999.0), 5.0);
        assert_eq!(p.value_at(2000.0), 9.0);
    }

    #[test]
    fn ease_in_midpoint_below_linear() {
        let mut p = ParamAutomation::constant(0.0);
        // Segment interpolation comes from the STARTING keyframe's outgoing interp.
        p.keyframes = vec![kf(0.0, 0.0, "ease-in"), kf(1000.0, 10.0, "linear")];
        let mid = p.value_at(500.0);
        assert!(
            mid < 5.0,
            "ease-in at u=0.5 should be below linear (got {})",
            mid
        );
    }

    /// EXPECTED VALUES ARE GOLDEN, taken from the editor's own lane evaluator
    /// (`sampleLane` in audio/automation/resolve-automation.ts) via tsx. They
    /// pin the native evaluator to the audio-lane contract rather than to a
    /// second, private interpretation of the same keyframes.
    #[test]
    fn lane_semantics_match_editor_golden_values() {
        let sample = |points: Vec<Keyframe>, t: f64| {
            let mut p = ParamAutomation::constant(0.0);
            p.keyframes = points;
            p.value_at(t)
        };
        let near = |got: f64, want: f64| (got - want).abs() < 1e-9;

        // bezier with an explicit asymmetric outHandle [0.9, 0.1].
        let mut b0 = kf(0.0, 0.0, "bezier");
        b0.out_handle = Some([0.9, 0.1]);
        let bez = vec![b0, kf(1000.0, 10.0, "linear")];
        assert!(near(sample(bez.clone(), 250.0), 0.609246692272), "bezier 250ms");
        assert!(near(sample(bez.clone(), 500.0), 5.0), "bezier 500ms");
        assert!(near(sample(bez.clone(), 750.0), 9.390753307728), "bezier 750ms");

        // bezier with the editor's default handle [0.42, 0.42].
        let bez_def = vec![kf(0.0, 0.0, "bezier"), kf(1000.0, 10.0, "linear")];
        assert!(
            near(sample(bez_def.clone(), 250.0), 2.499999712266),
            "default bezier 250ms"
        );
        assert!(
            near(sample(bez_def, 750.0), 7.500000287734),
            "default bezier 750ms"
        );

        // "preset" now resolves through the shared easing authority with the
        // authored preset id and params (2026-11-13): quadIn = t².
        let mut preset0 = kf(0.0, 0.0, "preset");
        preset0.preset_id = Some("quadIn".into());
        let mut p = ParamAutomation::constant(0.0);
        p.keyframes = vec![preset0, kf(1000.0, 10.0, "linear")];
        assert!(near(p.value_at(250.0), 10.0 * 0.0625), "preset quadIn 250ms (quadIn)");
        assert!(near(p.value_at(750.0), 10.0 * 0.75_f64.powi(2)), "preset quadIn 750ms (quadIn)");

        // A preset with params: overshoot's backOut with amount = 2.0.
        let mut preset1 = kf(0.0, 0.0, "preset");
        preset1.preset_id = Some("overshoot".into());
        preset1.preset_params = Some(
            [("amount".to_string(), 2.0)].into_iter().collect(),
        );
        let mut p2 = ParamAutomation::constant(0.0);
        p2.keyframes = vec![preset1, kf(1000.0, 10.0, "linear")];
        let s = 2.0_f64;
        let back_out = |t: f64| {
            let tt = t - 1.0;
            let c3 = s + 1.0;
            1.0 + c3 * tt * tt * tt + s * tt * tt
        };
        assert!(near(p2.value_at(250.0), 10.0 * back_out(0.25)), "preset overshoot 250ms");
        assert!(near(p2.value_at(750.0), 10.0 * back_out(0.75)), "preset overshoot 750ms");

        // ease-in stays the editor's cubic preset.
        let ease = vec![kf(0.0, 0.0, "ease-in"), kf(1000.0, 10.0, "linear")];
        assert!(near(sample(ease.clone(), 250.0), 0.934646509940), "ease-in 250ms");
        assert!(near(sample(ease.clone(), 500.0), 3.153568125059), "ease-in 500ms");
        assert!(near(sample(ease.clone(), 750.0), 6.218618691739), "ease-in 750ms");

        // Unknown modes (e.g. "step") resolve to linear, exactly as toLaneInterp.
        let step = vec![kf(0.0, 0.0, "step"), kf(1000.0, 10.0, "linear")];
        assert!(near(sample(step, 500.0), 5.0), "unknown mode 500ms (linear)");
    }

    #[test]
    fn bezier_ignores_next_keyframes_in_handle() {
        // The editor's lane evaluator mirrors the LEFT outHandle and never reads
        // the next keyframe's inHandle. A native evaluator that preferred
        // `in_handle` would silently re-shape every bezier segment.
        let mut a = kf(0.0, 0.0, "bezier");
        a.out_handle = Some([0.9, 0.1]);
        let mut b = kf(1000.0, 10.0, "linear");
        b.in_handle = Some([0.1, 0.9]);

        let mut with_in = ParamAutomation::constant(0.0);
        with_in.keyframes = vec![a.clone(), b];
        let mut without_in = ParamAutomation::constant(0.0);
        without_in.keyframes = vec![a, kf(1000.0, 10.0, "linear")];

        for t in [100.0, 250.0, 500.0, 750.0, 900.0] {
            assert!(
                (with_in.value_at(t) - without_in.value_at(t)).abs() < 1e-12,
                "inHandle must not affect the segment at {t}ms"
            );
        }
    }

    #[test]
    fn frequency_domain_interpolates_exponentially() {
        // 100 Hz → 1000 Hz: the editor schedules an exponential ramp, so the
        // midpoint is the geometric mean (316.23 Hz), not the arithmetic 550 Hz.
        let mut p = ParamAutomation::constant(100.0);
        p.keyframes = vec![kf(0.0, 100.0, "linear"), kf(1000.0, 1000.0, "linear")];

        assert!((p.value_at(500.0) - 550.0).abs() < 1e-9, "linear domain stays linear");
        let mid = p.value_at_freq(500.0);
        assert!((mid - 316.22776601683796).abs() < 1e-9, "freq midpoint {mid}");
        // Endpoints are untouched in either domain.
        assert!((p.value_at_freq(0.0) - 100.0).abs() < 1e-9);
        assert!((p.value_at_freq(1000.0) - 1000.0).abs() < 1e-9);
    }

    #[test]
    fn frequency_domain_holds_and_degrades_safely() {
        // hold wins over the exponential ramp.
        let mut p = ParamAutomation::constant(0.0);
        p.keyframes = vec![kf(0.0, 200.0, "hold"), kf(1000.0, 800.0, "linear")];
        assert!((p.value_at_freq(500.0) - 200.0).abs() < 1e-9);

        // Zero / sign-changing endpoints cannot form an exponential path →
        // linear fallback (the editor's safeExp guard keeps it away from these).
        let mut z = ParamAutomation::constant(0.0);
        z.keyframes = vec![kf(0.0, 0.0, "linear"), kf(1000.0, 400.0, "linear")];
        assert!((z.value_at_freq(500.0) - 200.0).abs() < 1e-9, "zero endpoint falls back to linear");
    }
}
