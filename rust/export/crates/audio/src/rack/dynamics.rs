use super::types::*;
use crate::dsp::{db_to_gain, Biquad, BiquadType};

pub struct Gain {
    pub linked: bool,
}
impl Stage for Gain {
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        for start in (0..buf.len()).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(buf.len());
            if self.linked {
                let g = db_to_gain(auto.value("gainDb", t_ms, 0.0));
                for i in start..end {
                    buf.l[i] *= g;
                    buf.r[i] *= g;
                }
            } else {
                let gl = db_to_gain(auto.value("leftGainDb", t_ms, 0.0));
                let gr = db_to_gain(auto.value("rightGainDb", t_ms, 0.0));
                for i in start..end {
                    buf.l[i] *= gl;
                    buf.r[i] *= gr;
                }
            }
        }
    }
}

// EMPTY moved to types.rs

// ─── 5.3 EQ (bass-treble + parametric-eq share the biquad cascade) ─────────

pub struct EqCascade {
    /// (filter spec, current coeffs). Bands with `enabled == false` are
    /// skipped at build time; per-block updates re-coefficient when animated.
    pub bands: Vec<EqBand>,
}

pub struct EqBand {
    pub ty: BiquadType,
    pub param_freq: String,
    pub param_gain: String,
    pub param_q: String,
    pub default_freq: f64,
    pub default_gain: f64,
    pub default_q: f64,
    pub gain_is_db_param: bool,
    /// Per-channel state. A single shared Biquad would run the left channel's
    /// samples through one recursive history and then the right channel's
    /// through the same one — phase-garbage interleaving, not a stereo filter.
    pub filter_l: Biquad,
    pub filter_r: Biquad,
}

impl Stage for EqCascade {
    fn preroll_frames(&self, _auto: &EffectAutomation, sr: f64) -> u64 {
        // IIR sections ring at Q/(π f₀); 0.5 s covers every musical
        // resonance (τ ≤ 50 ms ⇒ ≥10 e-folds), reconstructing state.
        (0.5 * sr) as u64
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        for start in (0..buf.len()).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(buf.len());
            // Refresh coefficients per block (contract §7: smooth parameter
            // updates, per-block coefficient recompute — never per-sample).
            for band in self.bands.iter_mut() {
                // Frequency-domain: exponential (log-Hz) trajectory, matching
                // the editor's exponential AudioParam ramp for `freq` bindings.
                let f = auto.value_freq(&band.param_freq, t_ms, band.default_freq);
                let g = if band.gain_is_db_param {
                    auto.value(&band.param_gain, t_ms, band.default_gain)
                } else {
                    band.default_gain
                };
                let q = auto.value(&band.param_q, t_ms, band.default_q);
                let coeffs = crate::dsp::rbj_coeffs(band.ty, f, q, g, sr);
                band.filter_l.set_coeffs(coeffs);
                band.filter_r.set_coeffs(coeffs);
            }
            for i in start..end {
                let (mut s, mut s2) = (buf.l[i], buf.r[i]);
                for band in self.bands.iter_mut() {
                    s = band.filter_l.tick(s);
                    s2 = band.filter_r.tick(s2);
                }
                buf.l[i] = s;
                buf.r[i] = s2;
            }
        }
    }
}

// ─── 5.4 Compressor (contract §8 frozen math) ──────────────────────────────

pub struct Compressor {
    pub linked: bool,
    env_l: f32,
    env_r: f32,
    /// Block-worst gain reduction (dB, negative) — telemetry for GR meters.
    gr_last: f32,
}
impl Compressor {
    pub fn new() -> Self {
        Self {
            linked: true,
            env_l: 0.0,
            env_r: 0.0,
            gr_last: 0.0,
        }
    }
}
impl Default for Compressor {
    fn default() -> Self {
        Self::new()
    }
}
impl Stage for Compressor {
    fn preroll_frames(&self, auto: &EffectAutomation, sr: f64) -> u64 {
        let release_ms = auto.value2("releaseMs", 150.0).max(1.0);
        ((release_ms * 10.0) * 0.001 * sr).clamp(4800.0, 96_000.0) as u64
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let block_ms = BLOCK as f64 / sr * 1000.0;
        let mut gr_block: f32 = 0.0;
        for start in (0..buf.len()).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(buf.len());
            let threshold = auto.value("thresholdDb", t_ms, -18.0);
            let ratio = auto.value("ratio", t_ms, 4.0).max(1.0);
            let attack_ms = auto.value("attackMs", t_ms, 10.0);
            let release_ms = auto.value("releaseMs", t_ms, 100.0);
            let knee = auto.value("kneeDb", t_ms, 6.0);
            let makeup = auto.value("makeupGainDb", t_ms, 0.0);
            let input_gain = auto.value("inputGainDb", t_ms, 0.0);
            let mix = (auto.value("mix", t_ms, 100.0) / 100.0) as f32;

            let in_g = db_to_gain(input_gain);
            let atk = crate::dsp::coef_from_ms(attack_ms, sr as f32);
            let rel = crate::dsp::coef_from_ms(release_ms, sr as f32);
            let t = threshold;
            let w = knee;
            let one_minus = 1.0 - 1.0 / ratio;

            for i in start..end {
                let xl = buf.l[i] * in_g;
                let xr = buf.r[i] * in_g;
                // Envelope ballistics per channel (contract §8).
                let al = xl.abs();
                let ar = xr.abs();
                self.env_l = if al > self.env_l {
                    al + (self.env_l - al) * atk
                } else {
                    al + (self.env_l - al) * rel
                };
                self.env_r = if ar > self.env_r {
                    ar + (self.env_r - ar) * atk
                } else {
                    ar + (self.env_r - ar) * rel
                };

                let l_db = crate::dsp::amp_to_db(self.env_l);
                let r_db = crate::dsp::amp_to_db(self.env_r);
                let level = if self.linked { l_db.max(r_db) } else { l_db };
                let gr = gain_reduction(level, t, w, one_minus);
                let gr_right = if self.linked {
                    gr
                } else {
                    gain_reduction(r_db, t, w, one_minus)
                };
                let worst = gr.min(gr_right) as f32;
                if worst < gr_block {
                    gr_block = worst;
                }

                // Linked ⇒ identical gain on both channels (no image wander).
                let g = db_to_gain(gr + makeup) as f32;
                let (gl, grl) = if self.linked {
                    (g, g)
                } else {
                    let g2 = db_to_gain(gain_reduction(r_db, t, w, one_minus) + makeup) as f32;
                    (g, g2)
                };
                let dry = 1.0 - mix;
                buf.l[i] = mix * xl * gl + dry * xl;
                buf.r[i] = mix * xr * grl + dry * xr;
            }
        }
        let _ = block_ms;
        self.gr_last = gr_block.min(0.0);
    }
    fn gr_db(&self) -> Option<f32> {
        Some(self.gr_last)
    }
}

/// Gain reduction in dB (negative). Hard knee + soft-knee interpolation,
/// continuous at T ± W/2 (contract §8, frozen).
fn gain_reduction(level_db: f64, threshold_db: f64, knee_db: f64, one_minus_inv_ratio: f64) -> f64 {
    let t = threshold_db;
    let w = knee_db;
    if level_db <= t - w / 2.0 {
        return 0.0;
    }
    if level_db >= t + w / 2.0 {
        return -one_minus_inv_ratio * (level_db - t);
    }
    if w <= 1e-6 {
        return if level_db > t {
            -one_minus_inv_ratio * (level_db - t)
        } else {
            0.0
        };
    }
    -one_minus_inv_ratio * ((level_db - t + w / 2.0).powi(2) / (2.0 * w))
}

// ─── 5.6 Limiter (lookahead brickwall) ─────────────────────────────────────

pub struct Limiter {
    lookahead_ms: f64,
    /// `true` for the live-streaming path (persistent backlog, true lookahead
    /// latency); `false` (default, export/offline) keeps the original
    /// whole-buffer `ext` implementation, byte-for-byte unchanged.
    streaming: bool,
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    pos: usize,
    env: f32,
    /// Block-worst gain reduction (dB, negative) — telemetry for GR meters.
    gr_last: f32,
    /// Streaming mode only: output backlog (frames not yet emitted). Starts
    /// with `lat` warm-up zeros and holds exactly `lat` entries at every call
    /// boundary; draining one entry per input frame is what makes the stage
    /// emit true-latency lookahead with a constant, self-terminating stream.
    backlog_l: std::collections::VecDeque<f32>,
    backlog_r: std::collections::VecDeque<f32>,
}
impl Limiter {
    pub fn new(lookahead_ms: f64, sr: f64) -> Self {
        let n = ((lookahead_ms / 1000.0) * sr).ceil().max(1.0) as usize;
        Self {
            lookahead_ms,
            streaming: false,
            delay_l: vec![0.0; n],
            delay_r: vec![0.0; n],
            pos: 0,
            env: 1.0,
            gr_last: 0.0,
            backlog_l: std::collections::VecDeque::new(),
            backlog_r: std::collections::VecDeque::new(),
        }
    }
    /// Live playback mode: true lookahead latency, persistent backlog with
    /// `lat` warm-up zeros; emits exactly `lat` frames later than the detector
    /// sees, like every brickwall limiter in live audio.
    pub fn streaming(lookahead_ms: f64, sr: f64) -> Self {
        let n = ((lookahead_ms / 1000.0) * sr).ceil().max(1.0) as usize;
        Self {
            lookahead_ms,
            streaming: true,
            delay_l: vec![0.0; n],
            delay_r: vec![0.0; n],
            pos: 0,
            env: 1.0,
            gr_last: 0.0,
            backlog_l: std::collections::VecDeque::from(vec![0.0; n]),
            backlog_r: std::collections::VecDeque::from(vec![0.0; n]),
        }
    }
}
impl Stage for Limiter {
    fn latency_samples(&self, sr: f64) -> usize {
        ((self.lookahead_ms / 1000.0) * sr).ceil() as usize
    }
    fn tail_seconds(&self, auto: &EffectAutomation) -> f64 {
        auto.params
            .get("releaseMs")
            .map(|p| p.static_value)
            .unwrap_or(100.0)
            / 1000.0
    }
    fn latency_info(&self, sr: f64) -> LatencyInfo {
        LatencyInfo {
            frames: self.latency_samples(sr),
            // Whole-buffer mode self-compensates via the zero-tail `ext[lat..]`
            // trick (direct path unshifted); streaming mode is true lookahead
            // latency on the direct path.
            kind: LatencyKind::Lookahead,
        }
    }
    fn compensation_latency_samples(&self, sr: f64) -> usize {
        if self.streaming {
            self.latency_samples(sr)
        } else {
            0
        }
    }
    fn preroll_frames(&self, auto: &EffectAutomation, sr: f64) -> u64 {
        // Envelope memory is release-dominated; ~48k frames (1 s) drives the
        // ballistics to <1e-3 of their long-run value for ≤100 ms releases.
        let release_ms = auto.value2("releaseMs", 100.0).max(1.0);
        ((release_ms * 10.0) * 0.001 * sr).clamp(4800.0, 96_000.0) as u64
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        self.gr_last = 0.0;
        if self.streaming {
            self.process_streaming(buf, sr, auto, origin_frames);
        } else {
            self.process_whole_buffer(buf, sr, auto, origin_frames);
        }
    }
    fn gr_db(&self) -> Option<f32> {
        Some(self.gr_last)
    }
}

impl Limiter {
    /// Lookahead engine: identical math in both paths (per-frame ops in the
    /// same order), so results are bit-identical wherever the stream is
    /// aligned the same way.
    #[inline]
    fn engine_step(
        &mut self,
        xl: f32,
        xr: f32,
        out_gain: f32,
        th_lin: f32,
        ceil_lin: f32,
        rel: f32,
    ) -> (f32, f32) {
        // Read-before-write ring: `dl` is the DELAYED sample (the one
        // being output at this step); the detector watches the
        // CURRENT input — the future relative to the output.
        let dl = self.delay_l[self.pos];
        let dr = self.delay_r[self.pos];
        self.delay_l[self.pos] = xl * out_gain;
        self.delay_r[self.pos] = xr * out_gain;
        self.pos = (self.pos + 1) % self.delay_l.len();

        // Peak detector on the LOOKAHEAD (input) signal.
        let peak = xl.abs().max(xr.abs());
        let target = if peak > th_lin { th_lin / peak } else { 1.0 };
        if target < self.env {
            self.env = target; // instant attack
        } else {
            self.env = target + (self.env - target) * rel;
        }
        let gr_db_now = if self.env > 1e-6 {
            20.0 * (self.env as f64).log10() as f32
        } else {
            -96.0
        };
        if gr_db_now < self.gr_last {
            self.gr_last = gr_db_now;
        }
        let mut gl = dl * self.env;
        let mut gr = dr * self.env;
        if gl > ceil_lin {
            gl = ceil_lin;
        } else if gl < -ceil_lin {
            gl = -ceil_lin;
        }
        if gr > ceil_lin {
            gr = ceil_lin;
        } else if gr < -ceil_lin {
            gr = -ceil_lin;
        }
        (gl, gr)
    }

    fn process_whole_buffer(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let lat = self.latency_samples(sr);
        // True lookahead structure (contract §17): the detector watches the
        // INPUT (pre-delay) copy — n samples ahead of the delayed signal —
        // so gain reduction begins BEFORE the transient reaches the output.
        // Tail zeros give the last samples their lookahead window; taking
        // out[lat..] keeps the output time-aligned with the input (the rack
        // self-compensates; the host needs no per-stage latency shift).
        let n = buf.len();
        let mut ext = StereoBuf {
            l: vec![0.0; n + lat],
            r: vec![0.0; n + lat],
        };
        ext.l[..n].copy_from_slice(&buf.l);
        ext.r[..n].copy_from_slice(&buf.r);

        for start in (0..ext.len()).step_by(BLOCK) {
            let t_ms = ((origin_frames + start as u64).saturating_sub(lat as u64)) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(ext.len());
            // Reviewer guardrail (§17): never allow a ceiling above 0 dBTP.
            let ceiling = auto.value("ceilingDb", t_ms, -1.0).min(0.0);
            let threshold = auto.value("thresholdDb", t_ms, -1.5).min(ceiling);
            let release_ms = auto.value("releaseMs", t_ms, 100.0);
            // Phase 4 parity fix: outputGainDb sits BEFORE the brickwall
            // (preview's inGain node) — applied to the INPUT like the
            // whole-buffer path does.
            let out_gain = db_to_gain(auto.value("outputGainDb", t_ms, 0.0)) as f32;
            let th_lin = db_to_gain(threshold);
            let ceil_lin = db_to_gain(ceiling);
            let rel = crate::dsp::coef_from_ms(release_ms, sr as f32);

            for i in start..end {
                let (gl, gr) = self.engine_step(ext.l[i], ext.r[i], out_gain, th_lin, ceil_lin, rel);
                ext.l[i] = gl;
                ext.r[i] = gr;
            }
        }
        buf.l.copy_from_slice(&ext.l[lat..]);
        buf.r.copy_from_slice(&ext.r[lat..]);
    }

    fn process_streaming(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        let lat = self.latency_samples(sr);
        let n = buf.len();
        // Streaming lookahead: the delayed signal exits `lat` frames behind
        // the detector's view — true lookahead latency, exactly like every
        // brickwall limiter in live audio. The whole-buffer path keeps the
        // export's offline zero-tail semantics; both call the same
        // `engine_step`, so per-frame DSP is identical — the timelines
        // differ by exactly `lat` frames of intentional, reported latency.
        for i in 0..n {
            let start = i - i % BLOCK; // internal 128-block boundary in this buffer
            let t_ms = ((origin_frames + start as u64).saturating_sub(lat as u64)) as f64 / sr * 1000.0;
            let ceiling = auto.value("ceilingDb", t_ms, -1.0).min(0.0);
            let threshold = auto.value("thresholdDb", t_ms, -1.5).min(ceiling);
            let release_ms = auto.value("releaseMs", t_ms, 100.0);
            let out_gain = db_to_gain(auto.value("outputGainDb", t_ms, 0.0)) as f32;
            let th_lin = db_to_gain(threshold);
            let ceil_lin = db_to_gain(ceiling);
            let rel = crate::dsp::coef_from_ms(release_ms, sr as f32);

            let (gl, gr) = self.engine_step(buf.l[i], buf.r[i], out_gain, th_lin, ceil_lin, rel);
            self.backlog_l.push_back(gl);
            self.backlog_r.push_back(gr);
        }
        for i in 0..n {
            buf.l[i] = self.backlog_l.pop_front().unwrap_or(0.0);
            buf.r[i] = self.backlog_r.pop_front().unwrap_or(0.0);
        }
    }
}

// ─── 5.5 Gate / Expander ────────────────────────────────────────────────────

pub struct GateExpander {
    pub mode: GateMode,
    pub(crate) gain: f32,
    pub(crate) env: f32,
    pub(crate) open: bool,
    pub(crate) hold_frames: usize,
}
pub enum GateMode {
    Gate,
    Expander,
}
impl Stage for GateExpander {
    fn preroll_frames(&self, auto: &EffectAutomation, sr: f64) -> u64 {
        let release_ms = auto.value2("releaseMs", 250.0).max(1.0);
        ((release_ms * 10.0) * 0.001 * sr).clamp(4800.0, 96_000.0) as u64
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        for start in (0..buf.len()).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(buf.len());
            let threshold = auto.value("thresholdDb", t_ms, -45.0);
            let range = auto.value("rangeDb", t_ms, -60.0);
            let attack_ms = auto.value("attackMs", t_ms, 5.0);
            let release_ms = auto.value("releaseMs", t_ms, 150.0);
            let hold_ms = auto.value2("holdMs", 50.0);
            let hysteresis = auto.value2("hysteresisDb", 3.0);
            // Reviewer guardrail (§17): ratio < 1 would BOOST quiet material.
            let ratio = auto.value("ratio", t_ms, 2.0).max(1.0);
            let atk = crate::dsp::coef_from_ms(attack_ms, sr as f32);
            let rel = crate::dsp::coef_from_ms(release_ms, sr as f32);
            let open_th = db_to_gain(threshold) as f32;
            let close_th = open_th * db_to_gain(-hysteresis) as f32;
            let floor = db_to_gain(range) as f32;
            let hold_n = (hold_ms / 1000.0 * sr) as usize;

            for i in start..end {
                let abs = buf.l[i].abs().max(buf.r[i].abs());
                self.env = if abs > self.env {
                    abs
                } else {
                    abs + (self.env - abs) * 0.999
                };
                let target: f32 = match self.mode {
                    GateMode::Gate => {
                        if self.open {
                            if self.env < close_th {
                                if self.hold_frames < hold_n {
                                    self.hold_frames += 1;
                                } else {
                                    self.open = false;
                                }
                            } else {
                                self.hold_frames = 0;
                            }
                        } else if self.env > open_th {
                            self.open = true;
                            self.hold_frames = 0;
                        }
                        if self.open {
                            1.0
                        } else {
                            floor
                        }
                    }
                    GateMode::Expander => {
                        // Downward expansion: gain = (env/T)^(ratio−1), floored.
                        if self.env >= open_th {
                            1.0
                        } else if self.env <= 1e-8 {
                            floor
                        } else {
                            let g = (self.env / open_th).powf((ratio - 1.0) as f32);
                            g.max(floor)
                        }
                    }
                };
                let c = if target > self.gain { atk } else { rel };
                self.gain = target + (self.gain - target) * c;
                buf.l[i] *= self.gain;
                buf.r[i] *= self.gain;
            }
        }
    }
}

// ─── 5.10 De-esser ──────────────────────────────────────────────────────────

pub struct TubeCompressor {
    ms: f32,
    env: f32,
    slow: f32,
}
impl TubeCompressor {
    pub fn new() -> Self {
        Self {
            ms: 0.0,
            env: 0.0,
            slow: 0.0,
        }
    }
}
impl Default for TubeCompressor {
    fn default() -> Self {
        Self::new()
    }
}
impl Stage for TubeCompressor {
    fn preroll_frames(&self, auto: &EffectAutomation, sr: f64) -> u64 {
        // The 1.5 s `slow` ballistic converges slowly; preroll 2 s of history.
        let _ = auto;
        (2.0 * sr) as u64
    }
    fn process(&mut self, buf: &mut StereoBuf, sr: f64, auto: &EffectAutomation, origin_frames: u64) {
        fn coef_ms(ms: f64, sr: f64) -> f32 {
            if ms <= 0.0 {
                0.0
            } else {
                (-1.0 / (ms * 0.001 * sr)).exp() as f32
            }
        }
        // Donor static curve with a quadratic soft knee (dynamics.rs:21-30).
        fn curve(x: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
            let d = x - threshold;
            if knee > 0.0 && 2.0 * d.abs() <= knee {
                x + (1.0 / ratio - 1.0) * (d + knee / 2.0).powi(2) / (2.0 * knee)
            } else if d > 0.0 {
                threshold + d / ratio
            } else {
                x
            }
        }
        let n = buf.len();
        let mut ms = self.ms;
        let mut env = self.env;
        let mut slow = self.slow;
        // Donor rms average coefficient: coef(5 ms).
        let slow_c = coef_ms(1500.0, sr);
        for start in (0..n).step_by(BLOCK) {
            let t_ms = (origin_frames + start as u64) as f64 / sr * 1000.0;
            let end = (start + BLOCK).min(n);
            let t = auto.value("thresholdDb", t_ms, -20.0) as f32;
            let r = auto.value("ratio", t_ms, 4.0).max(1.0) as f32;
            let att = coef_ms(auto.value("attackMs", t_ms, 10.0), sr);
            let rel = coef_ms(auto.value("releaseMs", t_ms, 100.0), sr);
            let rms_c = coef_ms(5.0, sr);
            let out_g = db_to_gain(auto.value("outputDb", t_ms, 0.0));
            for i in start..end {
                let sq = buf.l[i].max(buf.r[i]).max(-buf.l[i]).max(-buf.r[i]);
                let sq = sq * sq;
                ms = rms_c * ms + (1.0 - rms_c) * sq;
                if ms < 1e-30 {
                    ms = 0.0;
                }
                let l = 10.0 * ms.max(1e-20).log10();
                let target = curve(l, t, r, 10.0) - l;
                slow = slow_c * slow + (1.0 - slow_c) * env;
                if slow.abs() < 1e-7 {
                    slow = 0.0;
                }
                let rel = rel + (slow / -20.0).clamp(0.0, 1.0) * (1.0 - rel) * 0.5;
                // Donor smooth(): falling = attack, rising = release.
                let c = if target < env {
                    att
                } else {
                    rel.min(0.999_999)
                };
                env = c * env + (1.0 - c) * target;
                if env.abs() < 1e-7 {
                    env = 0.0;
                }
                let g = db_to_gain(env as f64);
                for ch in [&mut buf.l, &mut buf.r] {
                    let y = ch[i] * g;
                    ch[i] = (0.5 * y).tanh() / 0.5 * out_g;
                }
            }
        }
        self.ms = ms;
        self.env = env;
        self.slow = slow;
    }
}

/// 2×2 channel mixer with polarity (donor `ChannelMixer`, `special.rs:22`).

pub struct StaticGain {
    pub gain: f32,
}
impl Stage for StaticGain {
    fn process(&mut self, buf: &mut StereoBuf, _sr: f64, _auto: &EffectAutomation, _origin_frames: u64) {
        for v in buf.l.iter_mut() {
            *v *= self.gain;
        }
        for v in buf.r.iter_mut() {
            *v *= self.gain;
        }
    }
}

/// Per-channel peak-normalize (normalize parity). Linked mode carries the
/// same gain on both channels; unlinked carries independent L/R gains
/// computed from per-channel measured peaks (TS `normalizeChannelsTogether`).
pub struct Normalize {
    pub gain_l: f32,
    pub gain_r: f32,
}
impl Stage for Normalize {
    fn process(&mut self, buf: &mut StereoBuf, _sr: f64, _auto: &EffectAutomation, _origin_frames: u64) {
        for v in buf.l.iter_mut() {
            *v *= self.gain_l;
        }
        for v in buf.r.iter_mut() {
            *v *= self.gain_r;
        }
    }
}

// ─── 5.14 Loudness normalize (BS.1770 simplified, 48k coefficients) ───────
