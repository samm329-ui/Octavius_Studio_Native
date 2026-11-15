//! Streaming reverb: the same synthesized IR as the export path, convolved
//! with a uniform-partitioned overlap-save convolver that keeps per-channel
//! state between `process` calls. This is the LIVE backend (build_rack_live);
//! the export path keeps its whole-buffer convolver untouched.
//!
//! PART = 1024 frames: output partition m is complete once input partition m
//! is processed, so the wet branch carries PART frames (~21 ms @ 48 kHz) of
//! latency; the dry branch is transparent. Latency is reported via
//! `latency_samples`. The stage emits exactly n frames per call and never
//! emits uninitialized memory — before the first partition fills, wet zeros
//! are returned, as in any real convolver.
//!
//! Uniform partitioned convolution, overlap-save form:
//!   for each input partition X_m (1024 frames, zero-padded to 2048):
//!     for each IR partition q in 0..H:
//!       Y = IFFT(X_m * H_q)            // 2048 complex points
//!       acc[(m + q) % S][t] += Y[1024 + t]   // t in 0..1024
//!     partition m of output is now complete (all X_j, j ≤ m contributed):
//!       drain acc segment m % S into the output FIFO, zero the segment.
//!   S = H + 1 segments; all live output partitions coexist without aliasing.
//!
//! Wet/dry gains are read per block from automation, so live parameter edits
//! (the mailbox) apply at the next block boundary without rebuilding the IR
//! or the convolution state.

use super::types::*;
use crate::dsp::fft;
use std::collections::VecDeque;

const PART: usize = 1024;
const NFFT: usize = 2048;

pub struct ReverbLive {
    pub room_size: String,
    ir_l: Vec<f32>,
    ir_r: Vec<f32>,
    specs_l: Vec<(Vec<f32>, Vec<f32>)>,
    specs_r: Vec<(Vec<f32>, Vec<f32>)>,
    in_l: Vec<f32>,
    in_r: Vec<f32>,
    partitions_fed: usize,
    acc_l: Vec<f64>,
    acc_r: Vec<f64>,
    seg_count: usize,
    out_l: VecDeque<f32>,
    out_r: VecDeque<f32>,
    pre_delay_rem: usize,
    built: bool,
}

const ROOM_PRESETS: &[(&str, f64)] = &[
    ("room", 0.6),
    ("studio", 0.35),
    ("chamber", 1.1),
    ("hall", 2.4),
    ("cathedral", 5.5),
    ("plate", 1.8),
];

/// Deterministic IR — byte-exact mirror of the export convolver's builder.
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
    // xorshift32 — identical bit sequence to the TS reference.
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
    // Unit-energy normalization (mirrors time_effects::build_ir): unnormalized
    // IR reboosts by ~10 dB and hard-clips at default settings.
    for buf in [&mut l, &mut r] {
        let e: f64 = buf.iter().map(|&v| (v as f64) * (v as f64)).sum();
        if e > 0.0 {
            let g = (1.0f64 / e.sqrt()) as f32;
            buf.iter_mut().for_each(|v| *v *= g);
        }
    }
    (l, r)
}

/// All 2N-point partition spectra of the IR, computed once at build time.
fn spectrum_of(ir: &[f32]) -> Vec<(Vec<f32>, Vec<f32>)> {
    let h = ir.len().div_ceil(PART);
    let mut out = Vec::with_capacity(h);
    for q in 0..h {
        let start = q * PART;
        let mut re = [0.0f32; NFFT];
        let im = [0.0f32; NFFT];
        let n = (ir.len() - start).min(PART);
        re[..n].copy_from_slice(&ir[start..start + n]);
        let mut re_v = re.to_vec();
        let mut im_v = im.to_vec();
        fft(&mut re_v, &mut im_v, false);
        out.push((re_v, im_v));
    }
    out
}

impl ReverbLive {
    pub fn new(room_size: &str) -> Self {
        Self {
            room_size: room_size.to_string(),
            ir_l: Vec::new(),
            ir_r: Vec::new(),
            specs_l: Vec::new(),
            specs_r: Vec::new(),
            in_l: Vec::with_capacity(PART),
            in_r: Vec::with_capacity(PART),
            partitions_fed: 0,
            acc_l: Vec::new(),
            acc_r: Vec::new(),
            seg_count: 0,
            out_l: VecDeque::with_capacity(PART * 4),
            out_r: VecDeque::with_capacity(PART * 4),
            pre_delay_rem: 0,
            built: false,
        }
    }

    fn ensure(&mut self, sr: f64, auto: &EffectAutomation) {
        if self.built {
            return;
        }
        let decay = auto.value2("decaySec", 1.8);
        let damping = auto.value2("damping", 40.0) / 100.0;
        let pre_ms = auto.value2("preDelayMs", 20.0);
        let (ir_l, ir_r) = build_ir(&self.room_size, decay, damping, sr);
        self.specs_l = spectrum_of(&ir_l);
        self.specs_r = spectrum_of(&ir_r);
        self.seg_count = self.specs_l.len().max(1) + 1;
        let seg_len = self.seg_count * PART;
        self.acc_l = vec![0.0; seg_len];
        self.acc_r = vec![0.0; seg_len];
        self.pre_delay_rem = ((pre_ms / 1000.0) * sr).round() as usize;
        self.ir_l = ir_l;
        self.ir_r = ir_r;
        self.built = true;
    }

    /// Process one completed input partition through both channels' convolvers.
    fn process_partition(&mut self, left: bool) {
        let (specs, in_buf, acc) = if left {
            (&self.specs_l, &self.in_l, &mut self.acc_l)
        } else {
            (&self.specs_r, &self.in_r, &mut self.acc_r)
        };
        let m = self.partitions_fed;
        let mut re = [0.0f32; NFFT];
        let im = [0.0f32; NFFT];
        re[..PART].copy_from_slice(in_buf);
        let mut re_v = re.to_vec();
        let mut im_v = im.to_vec();
        fft(&mut re_v, &mut im_v, false);
        for (q, h_spec) in specs.iter().enumerate() {
            let out_part = m + q;
            let mut pr = re_v.clone();
            let mut pi = im_v.clone();
            for k in 0..NFFT {
                let rr = re_v[k] * h_spec.0[k] - im_v[k] * h_spec.1[k];
                let ii = re_v[k] * h_spec.1[k] + im_v[k] * h_spec.0[k];
                pr[k] = rr;
                pi[k] = ii;
            }
            fft(&mut pr, &mut pi, true);
            // Linear convolution of two zero-padded PART-sample sequences
            // spans two output blocks: the first PART samples belong to
            // partition `out_part`, the remaining PART-1 to `out_part + 1`.
            // Both halves must be accumulated — dropping the first half
            // makes the whole output vanish (the old code kept only the
            // second half and attributed it to the wrong partition).
            let first_seg = out_part % self.seg_count;
            let second_seg = (out_part + 1) % self.seg_count;
            for (i, slot) in pr.iter().enumerate() {
                if i < PART {
                    acc[first_seg * PART + i] += *slot as f64;
                } else if i - PART < PART - 1 {
                    acc[second_seg * PART + (i - PART)] += *slot as f64;
                }
            }
        }
    }

    /// Drain one completed output partition into the FIFO.
    fn drain_partition(&mut self, left: bool, m: usize) {
        let (acc, fifo) = if left {
            (&mut self.acc_l, &mut self.out_l)
        } else {
            (&mut self.acc_r, &mut self.out_r)
        };
        let seg_idx = m % self.seg_count;
        let base = seg_idx * PART;
        for i in 0..PART {
            fifo.push_back(acc[base + i] as f32);
            acc[base + i] = 0.0;
        }
    }

    #[inline]
    fn feed_frame(&mut self, in_l: f32, in_r: f32) {
        self.in_l.push(in_l);
        self.in_r.push(in_r);
        if self.in_l.len() == PART {
            debug_assert_eq!(self.in_r.len(), PART);
            self.process_partition(true);
            self.process_partition(false);
            let m = self.partitions_fed;
            self.drain_partition(true, m);
            self.drain_partition(false, m);
            self.partitions_fed += 1;
            self.in_l.clear();
            self.in_r.clear();
        }
    }
}

impl Stage for ReverbLive {
    fn latency_samples(&self, _sr: f64) -> usize {
        PART // wet path latency; dry is transparent
    }
    fn latency_info(&self, _sr: f64) -> LatencyInfo {
        LatencyInfo {
            frames: PART,
            // Wet branch carries the latency; the direct (dry) path is
            // transparent — compensation latency stays 0.
            kind: LatencyKind::Algorithmic,
        }
    }
    fn preroll_frames(&self, auto: &EffectAutomation, sr: f64) -> u64 {
        // Linear convolution: state at time t depends only on the last
        // IR-length of input, so preroll of the full IR length reconstructs
        // bit-exactly (worker caps the window at SEEK_PREROLL_MAX).
        let preset = ROOM_PRESETS
            .iter()
            .find(|(k, _)| *k == self.room_size)
            .map(|(_, d)| *d)
            .unwrap_or(0.6);
        let decay = auto.value2("decaySec", 1.8);
        let seconds = (if decay > 0.0 { decay } else { preset }).clamp(0.05, 8.0);
        (sr * seconds) as u64
    }

    fn tail_seconds(&self, auto: &EffectAutomation) -> f64 {
        let decay = auto.value2("decaySec", 1.8);
        let pre = auto.value2("preDelayMs", 20.0) / 1000.0;
        pre + decay
    }

    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        self.ensure(sr, auto);
        let n = buf.len();
        if n == 0 {
            return;
        }
        for i in 0..n {
            let t_ms = (origin_frames as f64 + i as f64) / sr * 1000.0;
            let wet = (auto.value("wetPct", t_ms, 25.0) / 100.0).clamp(0.0, 1.0) as f32;
            let dry = (auto.value("dryPct", t_ms, 100.0) / 100.0).clamp(0.0, 1.0) as f32;
            let in_pre_delay = self.pre_delay_rem > 0;
            if in_pre_delay {
                self.pre_delay_rem -= 1;
            }
            // During pre-delay, feed zeros to the wet path; dry passes cleanly.
            let con_in_l = if in_pre_delay { 0.0 } else { buf.l[i] };
            let con_in_r = if in_pre_delay { 0.0 } else { buf.r[i] };
            self.feed_frame(con_in_l, con_in_r);
            let wet_l = self.out_l.pop_front().unwrap_or(0.0);
            let wet_r = self.out_r.pop_front().unwrap_or(0.0);
            buf.l[i] = buf.l[i] * dry + wet_l * wet;
            buf.r[i] = buf.r[i] * dry + wet_r * wet;
        }
    }
}
