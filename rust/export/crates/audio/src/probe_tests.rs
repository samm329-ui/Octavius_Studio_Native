//! Unit tests for probe.rs — the single authority for curve math.
//! Ported from the former TS mirror (audio-effect-graph-math.ts) with the
//! same tolerances, plus probe-level integration asserts.

#[cfg(test)]
mod tests {
    use super::super::probe::*;
    use crate::dsp::{rbj_coeffs, BiquadType};
    use serde_json::Value;
    use std::collections::HashMap;


    #[test]
    fn peaking_six_db_at_f0() {
        let c = rbj_coeffs(BiquadType::Peaking, 1000.0, 1.0, 6.0, PROBE_SAMPLE_RATE);
        let at = biquad_response_db(&c, 1000.0, PROBE_SAMPLE_RATE);
        assert!((at - 6.0).abs() < 0.1, "peaking @ f0 = {at} dB");
        let far = biquad_response_db(&c, 40.0, PROBE_SAMPLE_RATE);
        assert!(far.abs() < 0.1, "peaking far from f0 = {far} dB");
    }

    #[test]
    fn lowpass_minus_three_db_at_cutoff() {
        let c = rbj_coeffs(BiquadType::LowPass, 2000.0, std::f64::consts::FRAC_1_SQRT_2, 0.0, PROBE_SAMPLE_RATE);
        let at = biquad_response_db(&c, 2000.0, PROBE_SAMPLE_RATE);
        assert!((at + 3.01).abs() < 0.15, "lowpass @ cutoff = {at} dB");
    }

    #[test]
    fn lowshelf_boosts_lows_only() {
        let c = rbj_coeffs(BiquadType::LowShelf, 120.0, 0.707, 9.0, PROBE_SAMPLE_RATE);
        let low = biquad_response_db(&c, 10.0, PROBE_SAMPLE_RATE);
        let high = biquad_response_db(&c, 8000.0, PROBE_SAMPLE_RATE);
        assert!((low - 9.0).abs() < 0.2, "shelf low = {low}");
        assert!(high.abs() < 0.2, "shelf high = {high}");
    }

    #[test]
    fn cascade_sums_in_db() {
        let bands = [
            BandSpec { ty: BiquadType::Peaking, freq: 1000.0, q: 1.4, gain_db: 6.0 },
            BandSpec { ty: BiquadType::Peaking, freq: 1010.0, q: 1.4, gain_db: 6.0 },
        ];
        let db = eq_cascade_response_db(&bands, 1005.0, PROBE_SAMPLE_RATE);
        assert!(db > 10.5 && db < 12.1, "overlapping boosts ≈ sum, got {db}");
    }

    #[test]
    fn nyquist_clamp_stays_finite() {
        let c = rbj_coeffs(BiquadType::HighPass, 30000.0, 1.0, 0.0, PROBE_SAMPLE_RATE);
        assert!(biquad_response_db(&c, 30000.0, PROBE_SAMPLE_RATE).is_finite());
    }

    #[test]
    fn graphic_eq_flat_is_zero_and_bands_localized() {
        let flat = [0.0; 31];
        assert!(graphic_eq_response_db(&flat, 1000.0, PROBE_SAMPLE_RATE).abs() < 0.05);
        let mut at20 = flat;
        at20[0] = 6.0;
        assert!(graphic_eq_response_db(&at20, 20.0, PROBE_SAMPLE_RATE) > 4.0);
        assert!(graphic_eq_response_db(&at20, 1000.0, PROBE_SAMPLE_RATE).abs() < 0.1);
        let mut at1k = flat;
        at1k[17] = 6.0;
        assert!(graphic_eq_response_db(&at1k, 1000.0, PROBE_SAMPLE_RATE) > 4.5);
        let legacy30 = [0.0; 30];
        assert!(graphic_eq_response_db(&legacy30, 1000.0, PROBE_SAMPLE_RATE).is_finite());
    }

    #[test]
    fn tube_compressor_soft_knee() {
        assert_eq!(tube_compressor_transfer_db(-40.0, -20.0, 4.0), -40.0);
        let out = tube_compressor_transfer_db(0.0, -20.0, 4.0);
        assert!(out < 0.0 && out > -20.0, "loud input compressed: {out}");
    }

    #[test]
    fn dehum_notches_fundamental_and_harmonics() {
        let base = |f: f64| dehum_response_db(60.0, 4, 12.0, 18.0, f, PROBE_SAMPLE_RATE);
        for f in [60.0, 120.0, 180.0, 240.0] {
            assert!(base(f) < -3.0, "notch at {f} Hz: {}", base(f));
        }
        assert!(base(1000.0).abs() < 1.0, "1 kHz off notch: {}", base(1000.0));
    }

    #[test]
    fn deesser_attenuates_center_only() {
        let at = deesser_response_db(6000.0, -10.0, 1.0, 6000.0, PROBE_SAMPLE_RATE);
        assert!(at < -6.0, "center sibilance attenuated: {at}");
        let away = deesser_response_db(6000.0, -10.0, 1.0, 500.0, PROBE_SAMPLE_RATE);
        assert!(away.abs() < 0.5, "lows unaffected: {away}");
    }

    #[test]
    fn compressor_linear_below_knee() {
        assert_eq!(compressor_transfer_db(-30.0, -20.0, 4.0, 0.0), -30.0);
        assert_eq!(compressor_transfer_db(-10.0, -20.0, 4.0, 0.0), -17.5);
    }

    #[test]
    fn limiter_gate_expander_transfers() {
        assert_eq!(limiter_transfer_db(-30.0, -10.0, -2.0), -30.0);
        assert_eq!(limiter_transfer_db(0.0, -10.0, -2.0), -2.0);
        assert_eq!(gate_transfer_db(-30.0, -18.0, -60.0), -90.0);
        assert_eq!(gate_transfer_db(-10.0, -18.0, -60.0), -10.0);
        assert_eq!(expander_transfer_db(-10.0, -20.0, 2.0), -10.0);
        assert!(expander_transfer_db(-30.0, -20.0, 2.0) < -30.0);
    }

    #[test]
    fn waveshaper_bounded_and_odd() {
        let mut x = -2.0;
        while x <= 2.0 {
            let y = waveshaper_curve(x, 2.0);
            assert!((-1.0..=1.0).contains(&y), "bounded at {x}: {y}");
            x += 0.2;
        }
        assert!((waveshaper_curve(0.5, 1.5) + waveshaper_curve(-0.5, 1.5)).abs() < 1e-6);
    }

    #[test]
    fn effect_curve_rejects_unknown_kind() {
        assert!(effect_curve("not-a-kind", &HashMap::new(), 20.0, 20000.0, 64).is_err());
        assert!(effect_curve("multiband-compressor", &HashMap::new(), -60.0, 0.0, 64).is_err());
    }

    #[test]
    fn effect_curve_parametric_eq_boosts_band() {
        let mut p = HashMap::new();
        p.insert("hpfEnable".into(), Value::Bool(false));
        p.insert("band1Enable".into(), Value::Bool(true));
        p.insert("band1Type".into(), Value::String("peaking".into()));
        p.insert("band1Freq".into(), Value::from(1000.0));
        p.insert("band1Gain".into(), Value::from(12.0));
        p.insert("band1Q".into(), Value::from(2.0));
        let pts = effect_curve("parametric-eq", &p, 20.0, 20000.0, 129).unwrap();
        let peak = pts.iter().map(|pt| pt[1]).fold(f64::NEG_INFINITY, f64::max);
        assert!(peak > 10.0, "peaking band boost reaches the curve: {peak}");
    }

    #[test]
    fn effect_curve_compressor_hits_full_transfer() {
        let mut p = HashMap::new();
        p.insert("thresholdDb".into(), Value::from(-20.0));
        p.insert("ratio".into(), Value::from(4.0));
        p.insert("kneeDb".into(), Value::from(0.0));
        p.insert("mix".into(), Value::from(100.0));
        let pts = effect_curve("compressor", &p, -60.0, 0.0, 121).unwrap();
        assert!(pts[0][1] <= -59.0, "floor unity: {}", pts[0][1]);
        let top = pts.last().unwrap();
        assert!((top[0] - 0.0).abs() < 1e-9);
        // 0 dB in, soft-knee=0, threshold -20, ratio 4 → -20 + 20/4 = -15 dB
        assert!((top[1] - (-15.0)).abs() < 1e-9, "full-ratio plateau: {}", top[1]);
    }
}
