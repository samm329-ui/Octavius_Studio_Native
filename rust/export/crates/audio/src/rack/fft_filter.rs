use super::types::*;
use crate::dsp::{db_to_gain, fft};

pub struct FftFilter {
    n: usize,
    hop: usize,
    in_buf_l: Vec<f32>,
    in_buf_r: Vec<f32>,
    out_buf_l: Vec<f32>,
    out_buf_r: Vec<f32>,
    window: Vec<f32>,
    /// 1 / Σ w² over the overlapping frames (COLA). Without it the flat
    /// response is silent by a factor of n/2 — dsp::fft's inverse already
    /// normalizes, so no extra 1/n belongs anywhere in this path.
    ola_scale: f32,
    // Preallocated STFT scratch (allocated at construction, never in process).
    re_l: Vec<f32>,
    im_l: Vec<f32>,
    re_r: Vec<f32>,
    im_r: Vec<f32>,
}

impl FftFilter {
    pub fn new() -> Self {
        let n = 1024;
        let hop = 256;
        let window: Vec<f32> = (0..n)
            .map(|i| {
                let w = 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / n as f64).cos();
                w.sqrt() as f32
            })
            .collect();
        // COLA: sum of w² over the overlapping frames (2.0 for sqrt-Hann at
        // hop = n/4). Computed from the actual window, never assumed.
        let cola = (0..hop)
            .map(|k| {
                (0..n)
                    .step_by(hop)
                    .map(|off| window[k + off] * window[k + off])
                    .sum::<f32>()
            })
            .fold(0.0f32, f32::max);
        Self {
            n,
            hop,
            in_buf_l: vec![0.0; n],
            in_buf_r: vec![0.0; n],
            out_buf_l: vec![0.0; n],
            out_buf_r: vec![0.0; n],
            window,
            ola_scale: 1.0 / cola,
            re_l: vec![0.0f32; n],
            im_l: vec![0.0f32; n],
            re_r: vec![0.0f32; n],
            im_r: vec![0.0f32; n],
        }
    }
}

impl Default for FftFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage for FftFilter {
    fn latency_samples(&self, _sr: f64) -> usize {
        self.n
    }
    fn latency_info(&self, _sr: f64) -> LatencyInfo {
        LatencyInfo {
            frames: self.n,
            kind: LatencyKind::Algorithmic,
        }
    }
    fn compensation_latency_samples(&self, _sr: f64) -> usize {
        self.n
    }
    fn preroll_frames(&self, _auto: &EffectAutomation, _sr: f64) -> u64 {
        self.n as u64 // STFT window history is finite — exact reconstruction
    }

    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let len = buf.len();
        if len == 0 {
            return;
        }

        let n = self.n;
        let hop = self.hop;
        let bins = n / 2 + 1;
        let scale = self.ola_scale;

        for start in (0..len).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(len);

            let low_gain = db_to_gain(auto.value("lowGainDb", t_ms, 0.0));
            let mid_gain = db_to_gain(auto.value("midGainDb", t_ms, 0.0));
            let high_gain = db_to_gain(auto.value("highGainDb", t_ms, 0.0));
            let mix = (auto.value("mix", t_ms, 100.0) / 100.0).clamp(0.0, 1.0) as f32;

            for i in start..end {
                let xl = buf.l[i];
                let xr = buf.r[i];

                self.in_buf_l.copy_within(1..n, 0);
                self.in_buf_l[n - 1] = xl;

                self.in_buf_r.copy_within(1..n, 0);
                self.in_buf_r[n - 1] = xr;

                let yl = self.out_buf_l[0];
                let yr = self.out_buf_r[0];

                self.out_buf_l.copy_within(1..n, 0);
                self.out_buf_l[n - 1] = 0.0;

                self.out_buf_r.copy_within(1..n, 0);
                self.out_buf_r[n - 1] = 0.0;

                if (origin_frames + i as u64) % hop as u64 == 0 {
                    let n = self.n;
                    let re_l = &mut self.re_l;
                    let im_l = &mut self.im_l;
                    let re_r = &mut self.re_r;
                    let im_r = &mut self.im_r;
                    im_l.iter_mut().for_each(|v| *v = 0.0);
                    im_r.iter_mut().for_each(|v| *v = 0.0);

                    for k in 0..n {
                        re_l[k] = self.in_buf_l[k] * self.window[k];
                        re_r[k] = self.in_buf_r[k] * self.window[k];
                    }

                    fft(re_l, im_l, false);
                    fft(re_r, im_r, false);

                    for k in 0..bins {
                        let f = k as f64 * sr / n as f64;
                        let g = if f < 500.0 {
                            low_gain
                        } else if f < 4000.0 {
                            mid_gain
                        } else {
                            high_gain
                        };

                        re_l[k] *= g;
                        im_l[k] *= g;
                        re_r[k] *= g;
                        im_r[k] *= g;

                        if k > 0 && k < n / 2 {
                            re_l[n - k] = re_l[k];
                            im_l[n - k] = -im_l[k];
                            re_r[n - k] = re_r[k];
                            im_r[n - k] = -im_r[k];
                        }
                    }

                    fft(re_l, im_l, true);
                    fft(re_r, im_r, true);

                    for k in 0..n {
                        self.out_buf_l[k] += re_l[k] * self.window[k] * scale;
                        self.out_buf_r[k] += re_r[k] * self.window[k] * scale;
                    }
                }

                buf.l[i] = xl * (1.0 - mix) + yl * mix;
                buf.r[i] = xr * (1.0 - mix) + yr * mix;
            }
        }
    }
}
