//! Stereo-field analysis: correlation, width, balance and mid/side levels.
//!
//! Values match the browser engine's definitions (`audio-analysis-engine.ts`)
//! so the existing stereo-scope graph keeps the same meaning:
//!
//! - **correlation** — Pearson-style `Σlr / √(Σl²·Σr²)` in `-1..=1`;
//! - **width** — `sideRms / (midRms + sideRms)`, 0 = mono, →1 = very wide;
//! - **balance** — `(rmsR − rmsL) / (rmsR + rmsL)` in `-1..=1`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StereoReport {
    pub correlation: f32,
    pub width: f32,
    pub balance: f32,
    pub mid_rms_db: f64,
    pub side_rms_db: f64,
    /// `midRms / sideRms` in dB — large positive means near-mono.
    pub mid_side_ratio_db: f64,
}

fn db(x: f64) -> f64 {
    if x > 0.0 {
        20.0 * x.log10()
    } else {
        f64::NEG_INFINITY
    }
}

/// Measure the stereo field. Returns `None` for mono (there is no field).
pub fn stereo_report(left: &[f32], right: &[f32]) -> Option<StereoReport> {
    let n = left.len().min(right.len());
    if n == 0 {
        return None;
    }
    let (mut sum_lr, mut sum_l2, mut sum_r2) = (0.0f64, 0.0f64, 0.0f64);
    let (mut sum_mid2, mut sum_side2) = (0.0f64, 0.0f64);
    for i in 0..n {
        let l = left[i] as f64;
        let r = right[i] as f64;
        sum_lr += l * r;
        sum_l2 += l * l;
        sum_r2 += r * r;
        let mid = (l + r) * 0.5;
        let side = (l - r) * 0.5;
        sum_mid2 += mid * mid;
        sum_side2 += side * side;
    }
    let norm_l = sum_l2.sqrt();
    let norm_r = sum_r2.sqrt();
    let correlation = if norm_l > 1e-6 && norm_r > 1e-6 {
        (sum_lr / (norm_l * norm_r)) as f32
    } else {
        0.0
    };
    let mid_rms = (sum_mid2 / n as f64).sqrt();
    let side_rms = (sum_side2 / n as f64).sqrt();
    let denom = mid_rms + side_rms;
    let width = if denom > 1e-9 {
        (side_rms / denom) as f32
    } else {
        0.0
    };
    let rms_l = (sum_l2 / n as f64).sqrt();
    let rms_r = (sum_r2 / n as f64).sqrt();
    let balance = if rms_l + rms_r > 1e-9 {
        ((rms_r - rms_l) / (rms_r + rms_l)) as f32
    } else {
        0.0
    };
    Some(StereoReport {
        correlation,
        width,
        balance,
        mid_rms_db: db(mid_rms),
        side_rms_db: db(side_rms),
        mid_side_ratio_db: db(mid_rms) - db(side_rms),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    fn sine(frames: usize, hz: f64, amp: f64) -> Vec<f32> {
        (0..frames)
            .map(|i| (2.0 * PI * hz * i as f64 / 48_000.0).sin() as f32 * amp as f32)
            .collect()
    }

    #[test]
    fn identical_channels_are_perfectly_correlated_and_mono() {
        let l = sine(4800, 1000.0, 0.5);
        let s = stereo_report(&l, &l).expect("stereo");
        assert!((s.correlation - 1.0).abs() < 1e-6);
        assert!(s.width < 1e-6, "identical channels are mono: {}", s.width);
        assert!(s.balance.abs() < 1e-6);
    }

    #[test]
    fn inverted_phase_is_negative_correlation() {
        let l = sine(4800, 1000.0, 0.5);
        let r: Vec<f32> = l.iter().map(|s| -s).collect();
        let s = stereo_report(&l, &r).expect("stereo");
        assert!((s.correlation + 1.0).abs() < 1e-6);
        assert!(s.width > 0.99, "anti-phase is fully wide: {}", s.width);
    }

    #[test]
    fn one_sided_signal_is_hard_panned() {
        let l = sine(4800, 1000.0, 0.5);
        let r = vec![0.0f32; l.len()];
        let s = stereo_report(&l, &r).expect("stereo");
        assert!((s.balance + 1.0).abs() < 1e-6, "balance {}", s.balance);
        // Width is side/(mid+side); for a hard pan mid and side are equal, so
        // 0.5 is "fully panned", 0 is mono and 1 is anti-phase (the two
        // extremes of the scale).
        assert!((s.width - 0.5).abs() < 1e-6, "width {}", s.width);
        assert!(
            (s.mid_side_ratio_db - 0.0).abs() < 1e-6,
            "mid and side are equal for a hard pan"
        );
    }

    #[test]
    fn unrelated_tones_are_close_to_uncorrelated() {
        let l = sine(48_000, 440.0, 0.5);
        let r = sine(48_000, 880.0, 0.5);
        let s = stereo_report(&l, &r).expect("stereo");
        assert!(
            s.correlation.abs() < 0.1,
            "unrelated tones should be ~0 correlated, got {}",
            s.correlation
        );
    }

    #[test]
    fn silence_has_no_field_but_does_not_divide_by_zero() {
        let s = stereo_report(&[0.0; 100], &[0.0; 100]).expect("stereo");
        assert_eq!(0.0, s.correlation);
        assert_eq!(0.0, s.width);
        assert_eq!(0.0, s.balance);
        assert!(s.mid_rms_db.is_infinite());
    }

    #[test]
    fn empty_or_mismatched_inputs_are_handled() {
        assert!(stereo_report(&[], &[]).is_none());
        let s = stereo_report(&[0.5, 0.5], &[0.5]).expect("uses the shorter channel");
        assert!((s.correlation - 1.0).abs() < 1e-6);
    }
}
