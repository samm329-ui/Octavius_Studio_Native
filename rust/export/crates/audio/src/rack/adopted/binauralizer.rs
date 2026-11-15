//! Filmcraft `Binauralizer` (special.rs): renders a stereo pair through a
//! head-related model — per-ear shadow low-pass (source-angle dependent) and
//! an interaural time difference (ITD) into a delayed, summed mix.
//! Adopted 2026-11-12. Param keys (`angle`, `head_size`, `mix`) match the
//! Filmcraft wire format verbatim.

use crate::rack::adopted::{DelayLine, Shadow, SPEED_OF_SOUND};
use crate::rack::types::{EffectAutomation, Stage, StereoBuf, BLOCK};


pub struct Binauralizer {
    lines: [DelayLine; 2],
    sh: [Shadow; 4], // near-L, far-L→R, near-R, far-R→L
    last_angle: Option<f32>,
    last_head_size: Option<f32>,
}

impl Binauralizer {
    pub fn new(sr: f64, _params: &std::collections::HashMap<String, serde_json::Value>) -> Self {
        let max = (0.002 * sr) as usize + 8;
        Self {
            lines: [DelayLine::new(max), DelayLine::new(max)],
            sh: [Shadow::default(), Shadow::default(), Shadow::default(), Shadow::default()],
            last_angle: None,
            last_head_size: None,
        }
    }

    fn redesign(&mut self, angle: f32, head_size: f32, sr: f64) {
        let a = head_size * 0.01 / 2.0;
        // Ears at ±90°: near ear sees the source at 90° − θ off its axis, the far ear 90° + θ.
        let near = Shadow::design(90.0 - angle, a, sr as f32);
        let far = Shadow::design(90.0 + angle, a, sr as f32);
        for (k, s) in self.sh.iter_mut().enumerate() {
            s.set_coeffs(if k % 2 == 0 { &near } else { &far });
        }
    }
}

impl Stage for Binauralizer {
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        for start in (0..buf.len()).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(buf.len());
            let angle = auto.value("angle", t_ms, 30.0) as f32;
            let head_size = auto.value("head_size", t_ms, 17.5) as f32;
            // Rebuild the shadow filters only on an actual change (per-block
            // redesign would wipe their state and click). `None` forces the
            // first block to design — NaN sentinel comparisons are always
            // false and would leave the filters at gain 0 forever.
            let changed = self.last_angle.map(|a| (a - angle).abs() > 1e-4).unwrap_or(true)
                || self.last_head_size.map(|a| (a - head_size).abs() > 1e-4).unwrap_or(true);
            if changed {
                self.redesign(angle, head_size, sr);
                self.last_angle = Some(angle);
                self.last_head_size = Some(head_size);
            }
            // ITD: path length difference along the +θ° azimuth chord of a sphere.
            let th = angle.to_radians();
            let itd = (head_size * 0.01 / 2.0) / SPEED_OF_SOUND * (th + th.sin()) * sr as f32;
            let mix = (auto.value("mix", t_ms, 100.0) / 100.0) as f32;
            for i in start..end {
                let (xl, xr) = (buf.l[i], buf.r[i]);
                self.lines[0].push(xl);
                self.lines[1].push(xr);
                let near_l = self.sh[0].tick(xl);
                let far_l = self.sh[1].tick(self.lines[0].read(itd));
                let near_r = self.sh[2].tick(xr);
                let far_r = self.sh[3].tick(self.lines[1].read(itd));
                let (bl, br) = (0.5 * (near_l + far_r), 0.5 * (near_r + far_l));
                buf.l[i] = xl + mix * (bl - xl);
                buf.r[i] = xr + mix * (br - xr);
            }
        }
    }
}
