use super::types::*;
use crate::dsp::{db_to_gain, rbj_coeffs, Biquad, BiquadType};

pub struct StandaloneFilter {
    f1_l: Biquad,
    f1_r: Biquad,
    f2_l: Biquad,
    f2_r: Biquad,
    last_cfg: (u8, f64, f64),
    /// Topology code captured from the string `mode` parameter at build time.
    /// `0 = lowpass, 1 = highpass, 2 = bandpass, 3 = notch` — same encoding as the numeric
    /// path. Re-reads exactly one `auto.params` lookup per block and falls back to this.
    mode_code: u8,
}

impl StandaloneFilter {
    pub fn new(sr: f64) -> Self {
        Self::with_mode_code(sr, 0)
    }
    /// Build with an explicit topology code (typically from the string `mode` param in the
    /// builder). The DSP coefficients are always derived from the numerical config read in
    /// `process`; this only seeds the topology when no numeric runtime override exists.
    pub fn with_mode_code(sr: f64, mode_code: u8) -> Self {
        Self {
            f1_l: Biquad::new(BiquadType::LowPass, 1000.0, 0.7071, 0.0, sr),
            f1_r: Biquad::new(BiquadType::LowPass, 1000.0, 0.7071, 0.0, sr),
            f2_l: Biquad::new(BiquadType::LowPass, 1000.0, 0.7071, 0.0, sr),
            f2_r: Biquad::new(BiquadType::LowPass, 1000.0, 0.7071, 0.0, sr),
            last_cfg: (0, 1000.0, 0.7071),
            mode_code,
        }
    }
}

impl Stage for StandaloneFilter {
    fn preroll_frames(&self, _auto: &EffectAutomation, sr: f64) -> u64 {
        (0.5 * sr) as u64 // biquad cascade reconstruction
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let n = buf.len();
        if n == 0 {
            return;
        }

        for start in (0..n).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(n);

            let mode_code = auto
                .params
                .get("mode")
                .map(|p| p.static_value as u8)
                .unwrap_or(self.mode_code);
            let cutoff = auto.value_freq("cutoffHz", t_ms, 1000.0).clamp(20.0, sr * 0.49);
            let q = auto.value("q", t_ms, 0.7071).clamp(0.1, 20.0);
            let slope = auto.params.get("slopeDb").map(|p| p.static_value).unwrap_or(12.0);
            let mix = (auto.value("mix", t_ms, 100.0) / 100.0).clamp(0.0, 1.0) as f32;
            let gain = db_to_gain(auto.value("gainDb", t_ms, 0.0));

            let cfg = (mode_code, cutoff, q);
            if cfg != self.last_cfg {
                self.last_cfg = cfg;
                let ty = match mode_code {
                    1 => BiquadType::HighPass,
                    2 => BiquadType::BandPass,
                    3 => BiquadType::Notch,
                    _ => BiquadType::LowPass,
                };
                let c = rbj_coeffs(ty, cutoff, q, 0.0, sr);
                self.f1_l.set_coeffs(c);
                self.f1_r.set_coeffs(c);
                self.f2_l.set_coeffs(c);
                self.f2_r.set_coeffs(c);
            }

            let use_second_stage = slope >= 18.0;

            for i in start..end {
                let dry_l = buf.l[i];
                let dry_r = buf.r[i];

                let mut wet_l = self.f1_l.tick(dry_l);
                let mut wet_r = self.f1_r.tick(dry_r);

                if use_second_stage {
                    wet_l = self.f2_l.tick(wet_l);
                    wet_r = self.f2_r.tick(wet_r);
                }

                wet_l *= gain;
                wet_r *= gain;

                buf.l[i] = dry_l * (1.0 - mix) + wet_l * mix;
                buf.r[i] = dry_r * (1.0 - mix) + wet_r * mix;
            }
        }
    }
}
