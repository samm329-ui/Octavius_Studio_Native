use super::types::*;
use crate::dsp::{db_to_gain, fft};

pub struct DeReverb {
    n: usize,
    hop: usize,
    delay_frames: usize,
    // Per channel history and buffers
    in_buf_l: Vec<f32>,
    in_buf_r: Vec<f32>,
    out_buf_l: Vec<f32>,
    out_buf_r: Vec<f32>,
    psd_l: Vec<f32>,
    psd_r: Vec<f32>,
    hist_psd_l: Vec<f32>,
    hist_psd_r: Vec<f32>,
    hist_pos: usize,
    window: Vec<f32>,
    /// 1 / Σ w² over the overlapping frames (COLA). Without it the flat
    /// response is silent by a factor of n/2.
    ola_scale: f32,
    // Preallocated STFT scratch (allocated at construction, never in process).
    re_l: Vec<f32>,
    im_l: Vec<f32>,
    re_r: Vec<f32>,
    im_r: Vec<f32>,
}

impl DeReverb {
    pub fn new() -> Self {
        let n = 1024;
        let hop = 256;
        let bins = n / 2 + 1;
        // 50ms reverberation delay: 0.05 * 48000 / 256 ~= 9 frames
        let delay_frames = 9;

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
            delay_frames,
            in_buf_l: vec![0.0; n],
            in_buf_r: vec![0.0; n],
            out_buf_l: vec![0.0; n],
            out_buf_r: vec![0.0; n],
            psd_l: vec![0.0; bins],
            psd_r: vec![0.0; bins],
            hist_psd_l: vec![0.0; bins * delay_frames],
            hist_psd_r: vec![0.0; bins * delay_frames],
            hist_pos: 0,
            window,
            ola_scale: 1.0 / cola,
            re_l: vec![0.0f32; n],
            im_l: vec![0.0f32; n],
            re_r: vec![0.0f32; n],
            im_r: vec![0.0f32; n],
        }
    }
}

impl Default for DeReverb {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage for DeReverb {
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
        self.n as u64 // STFT + PSD history window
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

            let amount = (auto.value("reductionDb", t_ms, 6.0) / 24.0).clamp(0.0, 1.0) as f32;
            let rt60 = auto.value("rt60", t_ms, 1.2).clamp(0.2, 5.0) as f32;
            let mix = (auto.value("mix", t_ms, 100.0) / 100.0).clamp(0.0, 1.0) as f32;

            // Decay factor per delay window
            let delta = 3.0 * (10.0f32.ln()) / rt60;
            let td = self.delay_frames as f32 * hop as f32 / sr as f32;
            let decay = (-2.0 * delta * td).exp();
            let floor_gain = db_to_gain(-18.0 * amount as f64);

            for i in start..end {
                let xl = buf.l[i];
                let xr = buf.r[i];

                // Shift input buffer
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

                    let hist_offset = self.hist_pos * bins;

                    for k in 0..bins {
                        let mag_sq_l = re_l[k] * re_l[k] + im_l[k] * im_l[k];
                        let mag_sq_r = re_r[k] * re_r[k] + im_r[k] * im_r[k];

                        // Smooth current PSD
                        self.psd_l[k] = 0.7 * self.psd_l[k] + 0.3 * mag_sq_l;
                        self.psd_r[k] = 0.7 * self.psd_r[k] + 0.3 * mag_sq_r;

                        // Estimate late reverb from history
                        let late_reverb_l = self.hist_psd_l[hist_offset + k] * decay;
                        let late_reverb_r = self.hist_psd_r[hist_offset + k] * decay;

                        self.hist_psd_l[hist_offset + k] = self.psd_l[k];
                        self.hist_psd_r[hist_offset + k] = self.psd_r[k];

                        // Spectral subtraction gain
                        let gl = ((self.psd_l[k] - amount * late_reverb_l) / (self.psd_l[k] + 1e-10))
                            .clamp(floor_gain, 1.0);
                        let gr = ((self.psd_r[k] - amount * late_reverb_r) / (self.psd_r[k] + 1e-10))
                            .clamp(floor_gain, 1.0);

                        re_l[k] *= gl;
                        im_l[k] *= gl;
                        re_r[k] *= gr;
                        im_r[k] *= gr;

                        if k > 0 && k < n / 2 {
                            re_l[n - k] = re_l[k];
                            im_l[n - k] = -im_l[k];
                            re_r[n - k] = re_r[k];
                            im_r[n - k] = -im_r[k];
                        }
                    }

                    self.hist_pos = (self.hist_pos + 1) % self.delay_frames;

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
