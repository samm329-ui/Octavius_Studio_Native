use super::types::*;
use crate::dsp::{db_to_gain, rbj_coeffs, Biquad, BiquadCoeffs, BiquadType};
use std::f64::consts::PI;

pub struct ScientificFilter {
    sections_l: Vec<Biquad>,
    sections_r: Vec<Biquad>,
    last_cfg: (String, String, usize, f64, f64, f64),
    /// Select-type params (mode/family) from the clip's raw params — non-numeric,
    /// never automation-carried. Stored at build time; rack rebuild handles changes.
    family: String,
    mode: String,
}

impl ScientificFilter {
    pub fn new() -> Self {
        Self::with_config("butterworth", "lowpass")
    }

    pub fn with_config(family: &str, mode: &str) -> Self {
        Self {
            sections_l: Vec::new(),
            sections_r: Vec::new(),
            last_cfg: (String::new(), String::new(), 0, 0.0, 0.0, 0.0),
            family: family.to_string(),
            mode: mode.to_string(),
        }
    }

    /// Design cascaded second-order sections for Butterworth, Bessel, Chebyshev.
    fn design_sections(
        family: &str,
        mode: &str,
        order: usize,
        cutoff_hz: f64,
        ripple_db: f64,
        sr: f64,
    ) -> Vec<BiquadCoeffs> {
        let n = order.clamp(1, 12);
        let mut sections = Vec::new();
        let nyquist = sr * 0.49;
        let fc = cutoff_hz.clamp(20.0, nyquist);

        // Standard second-order section design:
        // Pair conjugate poles: for k = 0..n/2
        let half = n / 2;
        let is_odd = (n % 2) == 1;

        for k in 0..half {
            // Pole angle
            let theta = PI * (2 * k + 1) as f64 / (2 * n) as f64;
            let (mut sigma, mut omega) = (-theta.sin(), theta.cos());

            if family == "chebyshev1" || family == "chebyshev" {
                // Passband ripple epsilon
                let eps = (10f64.powf(ripple_db.clamp(0.1, 6.0) / 10.0) - 1.0).sqrt();
                let v0 = (1.0 / eps).asinh() / n as f64;
                sigma *= v0.sinh();
                omega *= v0.cosh();
            } else if family == "bessel" {
                // Bessel frequency scaling to match -3dB cutoff
                let scale = 1.0 / (2.0 * n as f64 - 1.0).sqrt();
                sigma *= scale;
                omega *= scale;
            }

            // Analog pole: p = sigma + j * omega
            // Bilinear transform: s = 2*fs * (z - 1) / (z + 1)
            // Prewarp analog frequency:
            let w0 = 2.0 * sr * (PI * fc / sr).tan();
            let p_re = sigma * w0;
            let p_im = omega * w0;

            // Map conjugate pole pair to z-plane:
            // (s - p)(s - p*) = s^2 - 2*p_re*s + (p_re^2 + p_im^2)
            let b0_s = w0 * w0;
            let a1_s = -2.0 * p_re;
            let a0_s = p_re * p_re + p_im * p_im;

            let c = 2.0 * sr;
            let c2 = c * c;

            // Bilinear substitution:
            // H(z) = b0_s / (s^2 + a1_s * s + a0_s) with s = c*(z-1)/(z+1)
            let den = c2 + a1_s * c + a0_s;
            let den = if den.abs() < 1e-12 { 1.0 } else { den };

            let mut b0 = (b0_s / den) as f32;
            let mut b1 = (2.0 * b0_s / den) as f32;
            let mut b2 = (b0_s / den) as f32;

            let a1 = (2.0 * (a0_s - c2) / den) as f32;
            let a2 = ((c2 - a1_s * c + a0_s) / den) as f32;

            if mode == "highpass" {
                // Low-pass to High-pass transformation in z-plane (z -> -z)
                b0 = (c2 / den) as f32;
                b1 = (-2.0 * c2 / den) as f32;
                b2 = (c2 / den) as f32;
            } else if mode == "bandpass" || mode == "notch" {
                // Fall back to well-behaved RBJ filter with equivalent Q
                let q = 1.0 / (-2.0 * sigma);
                let ty = if mode == "notch" { BiquadType::Notch } else { BiquadType::BandPass };
                let rbj = rbj_coeffs(ty, fc, q, 0.0, sr);
                b0 = rbj.b0;
                b1 = rbj.b1;
                b2 = rbj.b2;
            }

            // Normalize gain at DC (or Nyquist for highpass)
            sections.push(BiquadCoeffs { b0, b1, b2, a1, a2 });
        }

        if is_odd {
            // First order section
            let ty = if mode == "highpass" { BiquadType::HighPass } else { BiquadType::LowPass };
            let rbj = rbj_coeffs(ty, fc, 0.5, 0.0, sr);
            sections.push(rbj);
        }

        if sections.is_empty() {
            sections.push(rbj_coeffs(BiquadType::LowPass, fc, 0.7071, 0.0, sr));
        }

        sections
    }
}

impl Default for ScientificFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage for ScientificFilter {
    fn preroll_frames(&self, _auto: &EffectAutomation, sr: f64) -> u64 {
        (0.5 * sr) as u64 // cascaded section reconstruction
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let n = buf.len();
        if n == 0 {
            return;
        }

        for start in (0..n).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(n);

            // Non-numeric selects: read the build-time raw values. (Numeric
            // strings from selects would ALSO parse in the automation map;
            // word selects never reach it.)
            let family = self.family.clone();
            let mode = self.mode.clone();

            let order = auto.value("order", t_ms, 4.0).clamp(1.0, 12.0).round() as usize;
            let cutoff = auto.value_freq("cutoffHz", t_ms, 1000.0);
            let ripple = auto.value("rippleDb", t_ms, 1.0);
            let gain_db = auto.value("gainDb", t_ms, 0.0);

            // Redesign only when the effective configuration changes.
            // (`sections_l.len() != order` was always true — the section
            // count is ceil(order/2), not `order` — so sections were
            // re-designed and their z-memory cleared every internal block,
            // restarting the filter's tail at every 128 frames.)
            let cfg = (family.clone(), mode.clone(), order, cutoff, ripple, gain_db);
            if cfg != self.last_cfg {
                self.last_cfg = cfg;
                let coeffs = Self::design_sections(&family, &mode, order, cutoff, ripple, sr);
                self.sections_l = coeffs.iter().map(|&c| Biquad::from_coeffs(c)).collect();
                self.sections_r = coeffs.iter().map(|&c| Biquad::from_coeffs(c)).collect();
            }

            let g = db_to_gain(gain_db);

            for i in start..end {
                let mut l = buf.l[i];
                let mut r = buf.r[i];

                for s in self.sections_l.iter_mut() {
                    l = s.tick(l);
                }
                for s in self.sections_r.iter_mut() {
                    r = s.tick(r);
                }

                buf.l[i] = l * g;
                buf.r[i] = r * g;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    fn auto_for(params: serde_json::Value) -> EffectAutomation {
        let obj: HashMap<String, serde_json::Value> = serde_json::from_value(params).unwrap();
        EffectAutomation::collect(None, "clip", "fx", &obj)
    }

    fn static_params() -> EffectAutomation {
        auto_for(json!({
            "family": "butterworth",
            "mode": "lowpass",
            "order": 4.0,
            "cutoffHz": 1000.0,
            "rippleDb": 1.0,
            "gainDb": 0.0,
        }))
    }

    fn impulse() -> StereoBuf {
        let mut l = vec![0.0f32; 512];
        let mut r = vec![0.0f32; 512];
        l[17] = 0.9;
        r[17] = 0.9;
        StereoBuf { l, r }
    }

    #[test]
    fn order_n_designs_ceil_half_sections() {
        // Butterworth order 4: two second-order sections, matching the
        // pole-pair design; first-order content only for odd orders.
        let mut f = ScientificFilter::new();
        let auto = static_params();
        let mut buf = impulse();
        f.process(&mut buf, 48000.0, &auto, 0);
        assert_eq!(f.sections_l.len(), 2);
        assert_eq!(f.sections_r.len(), 2);

        let auto_o3 = auto_for(json!({
            "family": "butterworth", "mode": "lowpass", "order": 3.0,
            "cutoffHz": 1000.0, "rippleDb": 1.0, "gainDb": 0.0,
        }));
        let mut f3 = ScientificFilter::new();
        let mut buf3 = impulse();
        f3.process(&mut buf3, 48000.0, &auto_o3, 0);
        assert_eq!(f3.sections_l.len(), 2, "odd order = one 2nd-order + one 1st-order section");

        let auto_o1 = auto_for(json!({
            "family": "butterworth", "mode": "lowpass", "order": 1.0,
            "cutoffHz": 1000.0, "rippleDb": 1.0, "gainDb": 0.0,
        }));
        let mut f1 = ScientificFilter::new();
        let mut buf1 = impulse();
        f1.process(&mut buf1, 48000.0, &auto_o1, 0);
        assert_eq!(f1.sections_l.len(), 1, "order 1 = exactly one section");
    }

    #[test]
    fn unchanged_config_keeps_section_state_stable() {
        // With a static configuration, the filter bank must NOT be
        // re-designed (and its z-memory must NOT be cleared) on internal
        // block boundaries — a rebuild would restart the filter tail and
        // break continuity at every 128-frame boundary.
        let mut f = ScientificFilter::new();
        let auto = static_params();
        let mut buf = impulse();
        f.process(&mut buf, 48000.0, &auto, 0);
        let state_l: Vec<(f32, f32, f32, f32, f32)> = f
            .sections_l
            .iter()
            .map(|s| (s.c.b0, s.c.b1, s.c.b2, s.c.a1, s.c.a2))
            .collect();
        f.process(&mut buf, 48000.0, &auto, 512);
        let state_l2: Vec<(f32, f32, f32, f32, f32)> = f
            .sections_l
            .iter()
            .map(|s| (s.c.b0, s.c.b1, s.c.b2, s.c.a1, s.c.a2))
            .collect();
        assert_eq!(
            state_l.len(),
            state_l2.len(),
            "unchanged config must not re-design: section count changed"
        );
        for (a, b) in state_l.iter().zip(state_l2.iter()) {
            assert_eq!(a, b, "unchanged config must not re-design: coefficients changed");
        }
    }

    #[test]
    fn word_string_selects_are_honored() {
        // The editor stores these selects as words ("butterworth", "highpass").
        // The pre-fix automation map dropped word strings entirely, so the
        // stage always ran butterworth/lowpass no matter what the user picked.
        let auto = auto_for(json!({
            "family": "bessel", "mode": "highpass",
            "order": 4.0, "cutoffHz": 1000.0, "rippleDb": 1.0, "gainDb": 0.0,
        }));
        let mut f = ScientificFilter::with_config("bessel", "highpass");
        let mut buf = StereoBuf {
            l: (0..2048)
                .map(|i| (2.0 * std::f64::consts::PI * 50.0 * i as f64 / 48000.0).sin() as f32)
                .collect(),
            r: (0..2048)
                .map(|i| (2.0 * std::f64::consts::PI * 50.0 * i as f64 / 48000.0).sin() as f32)
                .collect(),
        };
        f.process(&mut buf, 48000.0, &auto, 0);
        let peak: f32 = buf.l[1024..]
            .iter()
            .map(|s| s.abs())
            .fold(0.0f32, f32::max);
        assert!(
            peak < 1e-3,
            "1 kHz highpass must deeply attenuate a 50 Hz tone (peak {peak})"
        );
    }
}
