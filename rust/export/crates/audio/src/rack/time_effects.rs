use super::types::*;
use crate::dsp::{db_to_gain, fft, Biquad, BiquadType};

pub struct Delay {
    pub ping_pong: bool,
    // Persistent processing state — delay lines and in-loop filters survive
    // between process calls so the live path stays time- and phase-aligned.
    dl_l: Vec<f32>,
    dl_r: Vec<f32>,
    lo_l: Biquad,
    hi_l: Biquad,
    lo_r: Biquad,
    hi_r: Biquad,
    last_params: (f64, f64, f64, f64, f64),
}

impl Delay {
    pub fn new(ping_pong: bool) -> Self {
        Self {
            ping_pong,
            dl_l: Vec::new(),
            dl_r: Vec::new(),
            lo_l: Biquad::new(BiquadType::HighPass, 200.0, 0.7, 0.0, 48000.0),
            hi_l: Biquad::new(BiquadType::LowPass, 8000.0, 0.7, 0.0, 48000.0),
            lo_r: Biquad::new(BiquadType::HighPass, 200.0, 0.7, 0.0, 48000.0),
            hi_r: Biquad::new(BiquadType::LowPass, 8000.0, 0.7, 0.0, 48000.0),
            last_params: (f64::NAN, 0.0, 0.0, 0.0, 0.0),
        }
    }
}
impl Default for Delay {
    fn default() -> Self {
        Self::new(false)
    }
}
impl Stage for Delay {
    fn preroll_frames(&self, auto: &EffectAutomation, sr: f64) -> u64 {
        // Delay line content matters back to the maximum applied delay;
        // the feedback recursion decays as fb^n, so preroll covers
        // ceil(log(1e-2)/log(fb)) echo-lengths (bounded by 32 and the worker cap).
        let d = ((auto.value2("timeMs", 250.0).max(1.0) / 1000.0) * sr).ceil() as u64;
        let fb = (auto.value2("feedbackPct", 35.0) / 100.0).clamp(0.0, 0.95);
        let n = if fb <= 0.01 {
            1
        } else {
            ((1e-2f64).ln() / fb.ln()).ceil().clamp(1.0, 32.0) as u64
        };
        d.saturating_mul(n).clamp(1024, 192_000)
    }
    fn tail_seconds(&self, auto: &EffectAutomation) -> f64 {
        let fb = auto
            .params
            .get("feedbackPct")
            .map(|p| p.static_value)
            .unwrap_or(35.0)
            / 100.0;
        let t = auto
            .params
            .get("timeMs")
            .map(|p| p.static_value)
            .unwrap_or(250.0)
            / 1000.0;
        if fb >= 0.999 {
            return 4.0;
        }
        let iters = (0.001f64.ln()) / (fb.max(1e-3).ln());
        (t * iters).min(8.0)
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        // Persistent state: delay lines and in-loop filters live in `self`.
        let n = buf.len();
        let mut out_l = vec![0.0f32; n];
        let mut out_r = vec![0.0f32; n];
        let sr = sr.max(1.0);
        for i in 0..n {
            let t_ms = (origin_frames + i as u64) as f64 / sr * 1000.0;
            let time_ms = auto.value("timeMs", t_ms, 250.0);
            let fb_pct = auto.value("feedbackPct", t_ms, 35.0);
            let wet = (auto.value("wetPct", t_ms, 20.0) / 100.0) as f32;
            let dry = (auto.value("dryPct", t_ms, 100.0) / 100.0) as f32;
            // `lowCutHz`/`highCutHz` are `freq`-domain automation bindings.
            let lo_hz = auto.value_freq("lowCutHz", t_ms, 200.0);
            let hi_hz = auto.value_freq("highCutHz", t_ms, 8000.0);
            let fb = (fb_pct / 100.0).min(0.95) as f32;

            let d = ((time_ms / 1000.0) * sr) as usize;
            if (time_ms, fb_pct, lo_hz, hi_hz, wet as f64) != self.last_params {
                self.last_params = (time_ms, fb_pct, lo_hz, hi_hz, wet as f64);
                let c_lo = crate::dsp::rbj_coeffs(BiquadType::HighPass, lo_hz, 0.7, 0.0, sr);
                let c_hi = crate::dsp::rbj_coeffs(BiquadType::LowPass, hi_hz, 0.7, 0.0, sr);
                self.lo_l.set_coeffs(c_lo);
                self.hi_l.set_coeffs(c_hi);
                self.lo_r.set_coeffs(c_lo);
                self.hi_r.set_coeffs(c_hi);
            }

            let xl = buf.l[i];
            let xr = buf.r[i];
            // Read delayed sample (fractional ignored per-block: D quantized —
            // documented smooth-mode approximation for integer ring buffer).
            let echo_l = if d < self.dl_l.len() {
                self.dl_l[self.dl_l.len() - 1 - d]
            } else {
                0.0
            };
            let echo_r = if d < self.dl_r.len() {
                self.dl_r[self.dl_r.len() - 1 - d]
            } else {
                0.0
            };

            let filtered_l = self.hi_l.tick(self.lo_l.tick(echo_l));
            let filtered_r = self.hi_r.tick(self.lo_r.tick(echo_r));

            self.dl_l.push(
                xl + if self.ping_pong {
                    filtered_r * fb
                } else {
                    filtered_l * fb
                },
            );
            self.dl_r.push(
                xr + if self.ping_pong {
                    filtered_l * fb
                } else {
                    filtered_r * fb
                },
            );
            // Cap history: only the last 2s window matters.
            let max_len = (2.0 * sr) as usize;
            if self.dl_l.len() > max_len + 4 {
                self.dl_l.drain(0..4);
                self.dl_r.drain(0..4);
            }

            out_l[i] = dry * xl + wet * filtered_l;
            out_r[i] = dry * xr + wet * filtered_r;
        }
        buf.l = out_l;
        buf.r = out_r;
    }
}

// ─── Modulation: chorus / flanger / phaser ──────────────────────────────────
// Native offline mirrors of the preview WebAudio graphs (audio-effects.ts
// CHORUS/FLANGER/PHASER buildChain): dual/single LFO-modulated delay lines
// with explicit wet/dry mix (chorus/flanger), and an LFO-swept all-pass
// cascade with feedback (phaser). Donor algorithms live in
// filmcraft-main/crates/audio-dsp/src/effects/modulation.rs (ChorusFlanger,
// Flanger, Phaser); the offline stages reproduce the HOST graph topology so
// preview and export agree sample-for-sample up to float precision.

/// Fractional-delay read with linear interpolation (donor modulated delays
/// read with linear interp; `modulation.rs:1-3`).
pub(crate) fn delay_read_linear(line: &[f32], delay_samples: f64) -> f32 {
    if line.is_empty() || delay_samples <= 0.0 {
        return 0.0;
    }
    let pos = line.len() as f64 - 1.0 - delay_samples;
    if pos < 0.0 {
        return 0.0;
    }
    let i0 = pos.floor() as usize;
    let frac = (pos - i0 as f64) as f32;
    let v0 = line.get(i0).copied().unwrap_or(0.0);
    let v1 = line.get(i0 + 1).copied().unwrap_or(0.0);
    v0 + (v1 - v0) * frac
}

pub(crate) fn lfo_wave(triangle: bool, phase: f64) -> f32 {
    let p = phase.rem_euclid(1.0);
    if triangle {
        (2.0 * (2.0 * p - 1.0).abs() - 1.0) as f32
    } else {
        (std::f64::consts::TAU * p).sin() as f32
    }
}

pub struct MultitapDelay;
impl Stage for MultitapDelay {
    fn tail_seconds(&self, auto: &EffectAutomation) -> f64 {
        let mut tail = 0.0f64;
        for k in 1..=4 {
            let fb = auto
                .params
                .get(&format!("feedback{k}"))
                .map(|p| p.static_value)
                .unwrap_or(0.0)
                / 100.0;
            let t = auto
                .params
                .get(&format!("delay{k}Ms"))
                .map(|p| p.static_value)
                .unwrap_or(250.0 * k as f64)
                / 1000.0;
            if fb >= 0.999 {
                return 4.0;
            }
            if fb > 1e-3 {
                tail = tail.max(t * (0.001f64.ln()) / fb.ln());
            } else {
                tail = tail.max(t);
            }
        }
        tail.min(8.0)
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let n = buf.len();
        // 4 taps × 2 channels of delay lines (donor `lines[ch * TAPS + k]`).
        let mut lines: Vec<Vec<f32>> = vec![Vec::new(); 8];
        let mut out_l = vec![0.0f32; n];
        let mut out_r = vec![0.0f32; n];
        for start in (0..n).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(n);
            let mut tm = [0.0f64; 4];
            let mut fb = [0.0f32; 4];
            let mut lv = [0.0f32; 4];
            for k in 0..4 {
                tm[k] = auto.value(&format!("delay{}Ms", k + 1), t_ms, 250.0 * (k + 1) as f64);
                fb[k] = (auto.value(&format!("feedback{}", k + 1), t_ms, 0.0) / 100.0)
                    .clamp(0.0, 0.95) as f32;
                let l = auto.value(&format!("level{}Db", k + 1), t_ms, -6.0 - 3.0 * k as f64);
                lv[k] = if l <= -96.0 { 0.0 } else { db_to_gain(l) };
            }
            let mix = (auto.value("mixPct", t_ms, 50.0) / 100.0).clamp(0.0, 1.0) as f32;
            for i in start..end {
                let xl = buf.l[i];
                let xr = buf.r[i];
                let mut wet_l = 0.0f32;
                let mut wet_r = 0.0f32;
                for k in 0..4 {
                    let d = (tm[k] / 1000.0 * sr).max(0.0);
                    let yl = delay_read_linear(&lines[k * 2], d);
                    let yr = delay_read_linear(&lines[k * 2 + 1], d);
                    lines[k * 2].push(xl + fb[k] * yl);
                    lines[k * 2 + 1].push(xr + fb[k] * yr);
                    wet_l += lv[k] * yl;
                    wet_r += lv[k] * yr;
                }
                out_l[i] = xl + mix * (wet_l - xl);
                out_r[i] = xr + mix * (wet_r - xr);
                let max_len = (8.0 * sr) as usize + 8;
                for line in lines.iter_mut() {
                    if line.len() > max_len {
                        line.drain(0..4);
                    }
                }
            }
        }
        buf.l = out_l;
        buf.r = out_r;
    }
}

/// Tape-style delay with saturation in the loop (donor `AnalogDelay`,
/// `modulation.rs:345-443`): mode sets loop cutoff (Tape 6.5 kHz,
/// Tape-Tube 5 kHz, Analog 3.2 kHz) and saturation curve; spread offsets
/// the channels ±25%.
pub struct AnalogDelay {
    pub mode: usize,
}
impl Stage for AnalogDelay {
    fn tail_seconds(&self, auto: &EffectAutomation) -> f64 {
        let fb = auto
            .params
            .get("feedbackPct")
            .map(|p| p.static_value)
            .unwrap_or(40.0)
            / 100.0;
        let t = auto
            .params
            .get("delayMs")
            .map(|p| p.static_value)
            .unwrap_or(250.0)
            / 1000.0;
        if fb >= 1.999 {
            return 8.0;
        }
        // Saturating loop: bound by the linear estimate, capped.
        (t * (0.001f64.ln()) / fb.max(1e-3).ln()).min(8.0).max(t)
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let n = buf.len();
        let cutoff = [6500.0, 5000.0, 3200.0][self.mode.min(2)];
        let a = 1.0 - (-2.0 * std::f64::consts::PI * cutoff / sr).exp();
        let (mut yl_l, mut yl_r) = (0.0f64, 0.0f64);
        let mut dl_l: Vec<f32> = Vec::new();
        let mut dl_r: Vec<f32> = Vec::new();
        let mut out_l = vec![0.0f32; n];
        let mut out_r = vec![0.0f32; n];
        for start in (0..n).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(n);
            let delay_ms = auto.value("delayMs", t_ms, 250.0).clamp(5.0, 8000.0);
            let fb = (auto.value("feedbackPct", t_ms, 40.0) / 100.0).clamp(0.0, 2.0) as f32;
            let wet = (auto.value("wetPct", t_ms, 40.0) / 100.0).clamp(0.0, 1.0) as f32;
            let dry = (auto.value("dryPct", t_ms, 100.0) / 100.0).clamp(0.0, 1.0) as f32;
            let drive = (1.0 + 4.0 * auto.value("trashPct", t_ms, 0.0) / 100.0) as f32;
            let spread = (auto.value("spreadPct", t_ms, 0.0) / 100.0) as f32;
            let d = delay_ms / 1000.0 * sr;
            for i in start..end {
                let xl = buf.l[i];
                let xr = buf.r[i];
                // Donor side offsets: L −25%, R +25% scaled by spread.
                let dl = d * (1.0 - 0.25 * spread as f64);
                let dr = d * (1.0 + 0.25 * spread as f64);
                let yl = delay_read_linear(&dl_l, dl);
                let yr = delay_read_linear(&dl_r, dr);
                // Loop low-pass + drive + saturating curve per mode.
                yl_l += a * (yl as f64 - yl_l);
                yl_r += a * (yr as f64 - yl_r);
                let sat_l = match self.mode {
                    1 => (yl_l as f32 * drive + 0.2).tanh() - 0.2f32.tanh(),
                    2 => {
                        let c = yl_l as f32 * drive;
                        c / (1.0 + c.abs())
                    }
                    _ => (yl_l as f32 * drive).tanh(),
                } / drive;
                let sat_r = match self.mode {
                    1 => (yl_r as f32 * drive + 0.2).tanh() - 0.2f32.tanh(),
                    2 => {
                        let c = yl_r as f32 * drive;
                        c / (1.0 + c.abs())
                    }
                    _ => (yl_r as f32 * drive).tanh(),
                } / drive;
                dl_l.push(xl + fb * sat_l);
                dl_r.push(xr + fb * sat_r);
                out_l[i] = dry * xl + wet * yl;
                out_r[i] = dry * xr + wet * yr;
                let max_len = (12.0 * sr) as usize + 8;
                if dl_l.len() > max_len {
                    dl_l.drain(0..4);
                    dl_r.drain(0..4);
                }
            }
        }
        buf.l = out_l;
        buf.r = out_r;
    }
}

/// Tube-modeled compressor (donor `TubeCompressor`, `multiband.rs:533-621`):
/// RMS detector, 10 dB soft knee, program-dependent release, tanh
/// saturation (`tanh(kx)/k`, k = 1/2). Stereo-linked.

pub struct Reverb {
    pub room_size: String,
}
const ROOM_PRESETS: &[(&str, f64)] = &[
    ("room", 0.6),
    ("studio", 0.35),
    ("chamber", 1.1),
    ("hall", 2.4),
    ("cathedral", 5.5),
    ("plate", 1.8),
];

/// Deterministic IR — byte-exact mirror of node-factory.ts buildImpulseResponse.
fn build_ir(room_size: &str, decay_sec: f64, damping: f64, sr: f64) -> (Vec<f32>, Vec<f32>) {
    let preset_decay = ROOM_PRESETS
        .iter()
        .find(|(k, _)| *k == room_size)
        .map(|(_, d)| *d)
        .unwrap_or(0.6);
    let seconds = (if decay_sec > 0.0 {
        decay_sec
    } else {
        preset_decay
    })
    .clamp(0.05, 8.0);
    let len = ((sr * seconds) as usize).max(1);
    // xorshift32 — identical to the TS xorshift bit sequence.
    let mut seed: i32 = (0x9e37_79b9u32 ^ (len as u32)) as i32;
    let mut rand = move || -> f32 {
        seed ^= seed << 13;
        seed ^= ((seed as u32) >> 17) as i32;
        seed ^= seed << 5;
        ((seed as u32) as f32 / 4294967295.0) * 2.0 - 1.0
    };
    let damp = (1.0 - damping.clamp(0.0, 1.0) * 0.85) as f32;
    let mut l = Vec::with_capacity(len);
    let mut r = Vec::with_capacity(len);
    for ch in 0..2 {
        let mut lp = 0.0f32;
        let out = if ch == 0 { &mut l } else { &mut r };
        for i in 0..len {
            let t = i as f64 / len as f64;
            let env = (1.0 - t).powf(2.2) as f32;
            let nz = rand();
            lp += damp * (nz - lp);
            out.push((nz * 0.4 + lp * 0.6) * env);
        }
    }
    // Unit-energy normalization (the FilmCraft donor normalizes each channel
    // the same way): with an unnormalized IR, a convolution reboosts by
    // ~10 dB and hard-clips at default settings. The echo/decay SHAPE is
    // unchanged — only the level is brought to expectation.
    for buf in [&mut l, &mut r] {
        let e: f64 = buf.iter().map(|&v| (v as f64) * (v as f64)).sum();
        if e > 0.0 {
            let g = (1.0f64 / e.sqrt()) as f32;
            buf.iter_mut().for_each(|v| *v *= g);
        }
    }
    (l, r)
}

impl Stage for Reverb {
    fn tail_seconds(&self, auto: &EffectAutomation) -> f64 {
        let decay = auto
            .params
            .get("decaySec")
            .map(|p| p.static_value)
            .unwrap_or(1.8);
        let pre = auto
            .params
            .get("preDelayMs")
            .map(|p| p.static_value)
            .unwrap_or(20.0)
            / 1000.0;
        pre + decay
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, _origin_frames: u64) {
        let decay = auto.value2("decaySec", 1.8);
        let damping = auto.value2("damping", 40.0) / 100.0;
        let pre_ms = auto.value2("preDelayMs", 20.0);
        let wet = (auto.value2("wetPct", 25.0) / 100.0) as f32;
        let dry = (auto.value2("dryPct", 100.0) / 100.0) as f32;
        let (ir_l, ir_r) = build_ir(&self.room_size, decay, damping, sr);
        let pre = ((pre_ms / 1000.0) * sr) as usize;
        let wet_l = convolve(&buf.l, &ir_l, pre);
        let wet_r = convolve(&buf.r, &ir_r, pre);
        for i in 0..buf.len() {
            buf.l[i] = dry * buf.l[i] + wet * wet_l[i];
            buf.r[i] = dry * buf.r[i] + wet * wet_r[i];
        }
    }
}

/// Uniform partitioned overlap-save convolution (contract §14: partition
/// 1024, shared FFT, f64 accumulation). Returns the wet signal for
/// `input.len()` samples, with `pre_delay` folded into the input indexing.
fn convolve(input: &[f32], ir: &[f32], pre_delay: usize) -> Vec<f32> {
    const PART: usize = 1024;
    if input.is_empty() || ir.is_empty() {
        return vec![0.0; input.len()];
    }
    let parts_in = (pre_delay + input.len()).div_ceil(PART);
    let parts_ir = ir.len().div_ceil(PART);
    let n = PART * 2; // 2× zero pad → linear (not circular) convolution
    let mut acc = vec![0.0f64; parts_in * PART + PART];

    // Precompute IR partition spectra once.
    let mut ir_specs: Vec<(Vec<f32>, Vec<f32>)> = Vec::with_capacity(parts_ir);
    for q in 0..parts_ir {
        let mut re = vec![0.0f32; n];
        let mut im = vec![0.0f32; n];
        for i in 0..PART {
            let idx = q * PART + i;
            if idx < ir.len() {
                re[i] = ir[idx];
            }
        }
        fft(&mut re, &mut im, false);
        ir_specs.push((re, im));
    }

    let mut in_re = vec![0.0f32; n];
    let mut in_im = vec![0.0f32; n];
    for p in 0..parts_in {
        // Build + FFT this input partition (pre-delay folded into indexing).
        in_re.iter_mut().for_each(|v| *v = 0.0);
        in_im.iter_mut().for_each(|v| *v = 0.0);
        for i in 0..PART {
            let src = p * PART + i;
            if src >= pre_delay {
                in_re[i] = input.get(src - pre_delay).copied().unwrap_or(0.0);
            }
        }
        fft(&mut in_re, &mut in_im, false);

        for (q, (ir_re, ir_im)) in ir_specs.iter().enumerate() {
            let b = p as i64 - q as i64;
            if b < 0 {
                break; // partitions beyond the output start contribute nothing
            }
            let mut pr = in_re.clone();
            let mut pi = in_im.clone();
            for k in 0..n {
                let re = in_re[k] * ir_re[k] - in_im[k] * ir_im[k];
                let im = in_re[k] * ir_im[k] + in_im[k] * ir_re[k];
                pr[k] = re;
                pi[k] = im;
            }
            fft(&mut pr, &mut pi, true);
            // Overlap-save: the LAST PART samples are the valid linear part.
            let base = (b as usize) * PART;
            for (i, slot) in pr.iter().skip(PART).enumerate() {
                if base + i < acc.len() {
                    acc[base + i] += *slot as f64;
                }
            }
        }
    }
    acc.iter().take(input.len()).map(|v| *v as f32).collect()
}

// ─── 5.2 Peak normalize (measured in builder) ──────────────────────────────
