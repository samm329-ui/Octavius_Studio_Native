use super::reverb_live::*;
use super::dereverb::*;
use super::dynamics::*;
use super::fft_filter::*;
use super::modulation_and_filters::*;
use super::multiband_compressor::*;
use super::restoration::*;
use super::scientific_filter::*;
use super::standalone_filter::*;
use super::time_effects::*;
use super::types::*;
use crate::dsp::{db_to_gain, Biquad, BiquadType};

pub struct Rack {
    /// Stages paired with their automation (index-aligned by construction)
    /// plus a diagnostic label (`"kind (effect id)"`) for hard-fail messages.
    pub stages: Vec<(Box<dyn Stage>, EffectAutomation, String)>,
    /// Telemetry: last block's per-stage gain reduction (dB, negative),
    /// index-aligned with `stages`. `None` for stages that don't reduce gain.
    /// Refreshed by `process_from` after every stage; consumers read it —
    /// it is never written back into params.
    pub gr_log: Vec<Option<f32>>,
}

/// Per-stage entry of a [`RackLatency`] report.
#[derive(Clone, Debug)]
pub struct RackLatencyStage {
    pub label: String,
    pub frames: usize,
    pub kind: LatencyKind,
}

/// Authoritative, integer-only cumulative latency report for one rack
/// (Batch 2B Stage E). For diagnostics/seek planning — see the per-field
/// semantics on the [`Stage`] trait.
#[derive(Clone, Debug, Default)]
pub struct RackLatency {
    pub stages: Vec<RackLatencyStage>,
    /// Sum of reported (algorithmic/lookahead/warm-up) latencies.
    pub total_frames: usize,
    /// Sum of direct-path compensation latencies (what ALC shifts by).
    pub compensation_frames: usize,
}

impl RackLatency {
    pub fn bypassed_or_zero(&self) -> bool {
        self.total_frames == 0 && self.compensation_frames == 0
    }
}

impl Rack {
    pub fn latency_report(&self, sr: f64) -> RackLatency {
        let mut rep = RackLatency::default();
        for (s, _, label) in &self.stages {
            let info = s.latency_info(sr);
            rep.total_frames += info.frames;
            rep.compensation_frames += s.compensation_latency_samples(sr);
            rep.stages.push(RackLatencyStage {
                label: label.clone(),
                frames: info.frames,
                kind: info.kind,
            });
        }
        rep
    }
    /// Sum of direct-path compensation latencies, integer frames. This is
    /// what track/clip latency compensation shifts by.
    pub fn compensation_latency_samples(&self, sr: f64) -> usize {
        self.stages
            .iter()
            .map(|(s, _, _)| s.compensation_latency_samples(sr))
            .sum()
    }
    /// How many frames of dry-source history this rack needs before processing
    /// from clip-local frame `at_local` for the result to be state-consistent
    /// with continuous playback. A stateful stage whose rate lane is animated
    /// (incremental phase accumulator) forces a full rebuild from frame 0.
    pub fn seek_window_frames(&self, sr: f64, at_local: u64) -> u64 {
        let mut window = 0u64;
        for (s, auto, _) in &self.stages {
            if s.rebuild_from_zero_on_seek(auto) {
                return at_local;
            }
            window = window.max(s.preroll_frames(auto, sr));
        }
        window
    }
    pub fn latency_samples(&self, sr: f64) -> usize {
        self.stages
            .iter()
            .map(|(s, _, _)| s.latency_samples(sr))
            .sum()
    }
    pub fn tail_seconds(&self, sr: f64) -> f64 {
        self.stages
            .iter()
            .map(|(s, a, _)| s.tail_seconds(a))
            .fold(0.0f64, f64::max)
            .max(0.0)
            .max({
                // silence unused-sr lint when no stage uses it
                let _ = sr;
                0.0
            })
    }
    pub fn is_empty(&self) -> bool {
        self.stages.is_empty()
    }
    /// Phase 1 hardening (reviewer contract): a stage that emits non-finite
    /// samples is FAULTY. The export FAILS LOUDLY (Err) instead of rendering
    /// poisoned audio — NaN latches downstream would otherwise produce
    /// permanently silent/corrupt files. Mirrors the preview's quarantine:
    /// preview keeps audio flowing with a UI banner; export produces NO FILE.
    pub fn process(&mut self, buf: &mut StereoBuf, sr: f64) -> Result<(), String> {
        self.process_from(buf, sr, 0)
    }
    /// Process a block whose first sample is at absolute frame `origin_frames`
    /// in the clip-local processed-PCM timeline. Used by the live streaming
    /// renderer; `process` stays whole-buffer with origin 0.
    pub fn process_block(
        &mut self,
        buf: &mut StereoBuf,
        sr: f64,
        origin_frames: u64,
    ) -> Result<(), String> {
        self.process_from(buf, sr, origin_frames)
    }
    fn process_from(
        &mut self,
        buf: &mut StereoBuf,
        sr: f64,
        origin_frames: u64,
    ) -> Result<(), String> {
        for (idx, (stage, auto, label)) in self.stages.iter_mut().enumerate() {
            stage.process(buf, sr, auto, origin_frames);
            self.gr_log[idx] = stage.gr_db();
            if buf.l.iter().any(|v| !v.is_finite()) || buf.r.iter().any(|v| !v.is_finite()) {
                return Err(format!(
                    "audio rack stage #{} ({label}) produced non-finite samples; \
                     export refused rather than rendering corrupt audio",
                    idx + 1
                ));
            }
        }
        Ok(())
    }
}

/// Whether [`build_rack`] has a native implementation for `kind`.
///
/// One clip can carry effects from BOTH domains — a video clip's visual
/// effects live beside any audio effects on its embedded sound. The audio
/// mixer uses this to keep the audio kinds and drop the visual ones instead
/// of hard-failing the mix. Keep the list aligned with `build_rack`.
pub fn is_supported_kind(kind: &str) -> bool {
    matches!(
        kind,
        "amplify-gain"
            | "normalize"
            | "loudness-normalize"
            | "bass-treble"
            | "parametric-eq"
            | "compressor"
            | "limiter"
            | "noise-gate"
            | "expander"
            | "gate-expander"
            | "de-esser"
            | "de-hum"
            | "noise-reduction"
            | "pitch-shift"
            | "de-click"
            | "delay"
            | "chorus"
            | "flanger"
            | "phaser"
            | "graphic-eq"
            | "multitap-delay"
            | "analog-delay"
            | "tube-compressor"
            | "channel-mixer"
            | "reverb"
            | "stereo-tools"
            | "speech-focus"
            | "audio-saturation"
            | "multiband-compressor"
            | "scientific-filter"
            | "standalone-filter"
            | "dereverb"
            | "fft-filter"
            | "channel-volume"
            | "notch-filter"
            | "simple-eq"
            | "distortion"
            | "dynamics-rack"
            | "vocal-enhancer"
            | "binauralizer"
            | "ambisonics-panner"
            | "guitar-suite"
            | "mastering"
            | "surround-reverb"
    )
}

/// Whether [`ner_audio::rack::build_rack`] can stream this effect in
/// 128-frame blocks with correct persistent state (Batch 2B Stage B).
///
/// Block-safe = all DSP state lives in the stage struct and every per-block
/// decision depends only on absolute clip-local frame parity with a
/// whole-buffer render (proven by the Stage A parity harness for the kinds
/// below at 128-frame-aligned grids). The 128-cadence stages (graphic-eq,
/// speech-focus, scientific-filter: biquad banks rebuilt, or sections
/// redesigned, per internal 128-frame block) are bit-exact at aligned grids
/// and remain excluded whenever the streaming grid could ever desynchronize
/// from 128 frames. Everything not listed stays on the whole-clip fallback.
pub fn is_live_safe_kind(kind: &str) -> bool {
    matches!(
        kind,
        "amplify-gain"
            | "normalize"
            | "bass-treble"
            | "parametric-eq"
            | "compressor"
            | "noise-gate"
            | "expander"
            | "gate-expander"
            | "de-esser"
            | "de-hum"
            | "graphic-eq"
            | "channel-mixer"
            | "stereo-tools"
            | "audio-saturation"
            | "multiband-compressor"
            | "scientific-filter"
            | "standalone-filter"
            | "fft-filter"
            | "dereverb"
            | "speech-focus"
            // Stage C: refactored to persistent, streaming-ready state.
            | "delay"
            | "chorus"
            | "flanger"
            | "phaser"
            | "limiter"
            | "reverb"
            // Stage D: newly migrated persistent streaming backends.
            | "tube-compressor"
            | "loudness-normalize"
            | "channel-volume"
            | "notch-filter"
            | "simple-eq"
            | "distortion"
            | "dynamics-rack"
            | "vocal-enhancer"
            | "ambisonics-panner"
            | "guitar-suite"
    )
}

/// Build the processing rack for one clip. Effects run in clip order.
/// `auto_for` supplies the per-effect automation (from keyframesByClip).
/// Measurement-driven effects (normalize / loudness-normalize) read their
/// measured values from `__measuredPeakDb`/`__measuredLufs` params — the
/// caller injects them exactly like the TS host does.
///
/// HARD FAIL rule (contract §58 / reviewer lock): an effect kind with no
/// native implementation is an ERROR, never a silent skip — exporting
/// something different from what the user edited must be impossible.
/// (Preflight rejects non-whitelisted kinds earlier; this is the last line.)
pub fn build_rack(
    effects: &[ner_protocol::snapshot::Effect],
    clip_id: &str,
    auto_for: &dyn Fn(&ner_protocol::snapshot::Effect) -> EffectAutomation,
) -> Result<Rack, String> {
    build_rack_impl(effects, clip_id, auto_for, false)
}

/// Same as [`build_rack`] but builds stages suitable for the live streaming
/// path (persistent racks ticking every 128-frame block). Currently this
/// selects the streaming convolver for `reverb`; everything else is identical
/// to [`build_rack`].
pub fn build_rack_live(
    effects: &[ner_protocol::snapshot::Effect],
    clip_id: &str,
    auto_for: &dyn Fn(&ner_protocol::snapshot::Effect) -> EffectAutomation,
) -> Result<Rack, String> {
    build_rack_impl(effects, clip_id, auto_for, true)
}

/// Mode-code resolution for standalone-filter. Accepts BOTH numeric JSON (the TS numeric-mode  |1|2|3 world) and string values (the TS string-select world); an unparseable/absent value falls back to 0 (lowpass, the incumbent default).
fn mode_code(params: &std::collections::HashMap<String, serde_json::Value>) -> u8 {
    match params.get("mode") {
        Some(serde_json::Value::String(s)) => match s.to_ascii_lowercase().as_str() {
            "highpass" | "high-pass" | "hpf" => 1,
            "bandpass" | "band-pass" | "bpf" => 2,
            "notch" | "bandstop" | "band-stop" | "bsf" => 3,
            other => other.trim().parse::<u8>().ok().map(|n| n.min(3)).unwrap_or(0),
        },
        Some(serde_json::Value::Number(n)) => n.as_f64().map(|f| f.clamp(0.0, 3.0) as u8).unwrap_or(0),
        _ => 0,
    }
}

fn build_rack_impl(
    effects: &[ner_protocol::snapshot::Effect],
    clip_id: &str,
    auto_for: &dyn Fn(&ner_protocol::snapshot::Effect) -> EffectAutomation,
    live: bool,
) -> Result<Rack, String> {
    let mut stages: Vec<(Box<dyn Stage>, EffectAutomation, String)> = Vec::new();

    for effect in effects {
        if !effect.is_enabled() {
            continue;
        }
        let params = &effect.params;
        let auto = auto_for(effect);
        let label = format!("{} (effect {})", effect.kind, effect.id);
        let stage: Box<dyn Stage> = match effect.kind.as_str() {
            "amplify-gain" => {
                let linked = pb(params, "channelLink", true);
                Box::new(Gain { linked })
            }
            "normalize" => {
                let target = pj(params, "targetPeakDb", -1.0);
                let max_boost = pj(params, "maxBoostDb", 24.0);
                let max_cut = pj(params, "maxCutDb", 36.0);
                let linked = pb(params, "normalizeChannelsTogether", true);
                let gain_for = |measured: f64| {
                    let raw = target - measured;
                    db_to_gain(raw.clamp(-max_cut, max_boost))
                };
                if linked {
                    let g = gain_for(pj(params, "__measuredPeakDb", -6.0));
                    Box::new(Normalize { gain_l: g, gain_r: g })
                } else {
                    // Unlinked: independent per-channel gains (TS parity).
                    // Measurement injection supplies per-channel peaks in
                    // the session path; export injection does too. Missing
                    // per-channel values fall back to the linked measurement.
                    let linked_meas = pj(params, "__measuredPeakDb", -6.0);
                    let gl = gain_for(pj(params, "__measuredPeakL", linked_meas));
                    let gr = gain_for(pj(params, "__measuredPeakR", linked_meas));
                    Box::new(Normalize { gain_l: gl, gain_r: gr })
                }
            }
            "loudness-normalize" => {
                let measured = pj(params, "__measuredLufs", -18.0);
                Box::new(LoudnessNormalize::new(measured, 48000.0))
            }
            "bass-treble" => Box::new(EqCascade {
                bands: vec![
                    eq_band(
                        BiquadType::LowShelf,
                        "bassFreq",
                        "bassGain",
                        120.0,
                        pj(params, "bassGain", 0.0),
                        0.707,
                    ),
                    eq_band(
                        BiquadType::HighShelf,
                        "trebleFreq",
                        "trebleGain",
                        8000.0,
                        pj(params, "trebleGain", 0.0),
                        0.707,
                    ),
                ],
            }),
            "parametric-eq" => {
                let mut bands: Vec<EqBand> = Vec::new();
                if pb(params, "hpfEnable", true) {
                    bands.push(EqBand {
                        ty: BiquadType::HighPass,
                        param_freq: "hpfFreq".into(),
                        param_gain: String::new(),
                        param_q: "hpfQ".into(),
                        default_freq: pj(params, "hpfFreq", 80.0),
                        default_gain: 0.0,
                        default_q: pj(params, "hpfQ", 0.7),
                        gain_is_db_param: false,
                        filter_l: Biquad::new(
                            BiquadType::HighPass,
                            pj(params, "hpfFreq", 80.0),
                            pj(params, "hpfQ", 0.7),
                            0.0,
                            48000.0,
                        ),
                        filter_r: Biquad::new(
                            BiquadType::HighPass,
                            pj(params, "hpfFreq", 80.0),
                            pj(params, "hpfQ", 0.7),
                            0.0,
                            48000.0,
                        ),
                    });
                }
                for (prefix, default_freq) in [
                    ("lowShelf", 120.0),
                    ("band1", 500.0),
                    ("band2", 1500.0),
                    ("band3", 4000.0),
                    ("band4", 9000.0),
                    ("highShelf", 12000.0),
                ] {
                    if !pb(params, &format!("{prefix}Enable"), false) {
                        continue;
                    }
                    let ty = match ps(params, &format!("{prefix}Type"), "peaking").as_str() {
                        "lowshelf" => BiquadType::LowShelf,
                        "highshelf" => BiquadType::HighShelf,
                        "notch" => BiquadType::Notch,
                        "bandpass" => BiquadType::BandPass,
                        "lowpass" => BiquadType::LowPass,
                        _ => BiquadType::Peaking,
                    };
                    let f0 = pj(params, &format!("{prefix}Freq"), default_freq);
                    let g0 = pj(params, &format!("{prefix}Gain"), 0.0);
                    let q0 = pj(params, &format!("{prefix}Q"), 1.0);
                    bands.push(EqBand {
                        ty,
                        param_freq: format!("{prefix}Freq"),
                        param_gain: format!("{prefix}Gain"),
                        param_q: format!("{prefix}Q"),
                        default_freq: f0,
                        default_gain: g0,
                        default_q: q0,
                        gain_is_db_param: true,
                        filter_l: Biquad::new(ty, f0, q0, g0, 48000.0),
                        filter_r: Biquad::new(ty, f0, q0, g0, 48000.0),
                    });
                }
                if bands.is_empty() {
                    // No enabled bands — the effect is a no-op; skip the stage.
                    continue;
                }
                Box::new(EqCascade { bands })
            }
            "compressor" => Box::new(Compressor::new()),
            "limiter" => {
                if live {
                    // True-latency streaming mode for the live path.
                    Box::new(Limiter::streaming(pj(params, "lookaheadMs", 5.0), 48000.0))
                } else {
                    Box::new(Limiter::new(pj(params, "lookaheadMs", 5.0), 48000.0))
                }
            }
            "noise-gate" => Box::new(GateExpander {
                mode: GateMode::Gate,
                gain: 0.0,
                env: 0.0,
                open: false,
                hold_frames: 0,
            }),
            "expander" | "gate-expander" => {
                let mode = if effect.kind == "expander" || ps(params, "mode", "gate") == "expander"
                {
                    GateMode::Expander
                } else {
                    GateMode::Gate
                };
                Box::new(GateExpander {
                    mode,
                    gain: 1.0,
                    env: 0.0,
                    open: false,
                    hold_frames: 0,
                })
            }
            "de-esser" => Box::new(DeEsser {
                det_l: Biquad::new(
                    BiquadType::HighPass,
                    pj(params, "freqHz", 6500.0),
                    1.0,
                    0.0,
                    48000.0,
                ),
                det_r: Biquad::new(
                    BiquadType::HighPass,
                    pj(params, "freqHz", 6500.0),
                    1.0,
                    0.0,
                    48000.0,
                ),
                env: 0.0,
                gr: 1.0,
                last_freq: f64::NAN,
            }),
            "de-hum" => {
                let base = ps(params, "baseFreq", "60").parse::<f64>().unwrap_or(60.0);
                let harmonics = pj(params, "harmonics", 4.0) as usize;
                let q = pj(params, "notchQ", 18.0);
                let notches = (1..=harmonics)
                    .map(|h| base * h as f64)
                    .take_while(|f| *f <= 18000.0)
                    .map(|f| Biquad::new(BiquadType::Notch, f, q, 0.0, 48000.0))
                    .collect();
                Box::new(DeHum { notches })
            }
            "noise-reduction" => Box::new(NoiseReduction),
            "pitch-shift" => Box::new(PitchShift),
            "de-click" => Box::new(DeClick {
                max_click_ms: pj(params, "maxClickMs", 5.0),
            }),
            "delay" => Box::new(Delay::new(pb(params, "pingPong", false))),
            // Modulation (native offline mirrors of the preview graphs).
            "chorus" => Box::new(Chorus::new(
                ps(params, "waveform", "sine") == "triangle",
                pj(params, "depthPct", 30.0) / 100.0 * 5.0,
                pj(params, "spreadMs", 8.0),
            )),
            "flanger" => Box::new(Flanger::new(
                ps(params, "waveform", "sine") == "triangle",
                pj(params, "phaseDeg", 90.0) / 360.0,
            )),
            "phaser" => Box::new(Phaser::new(
                ps(params, "stages", "4")
                    .parse::<usize>()
                    .unwrap_or(4)
                    .clamp(2, 8),
                pj(params, "centerHz", 800.0).clamp(40.0, 20000.0),
                pj(params, "spread", 50.0) / 50.0,
            )),
            "graphic-eq" => Box::new(GraphicEq {
                // Canonical frontend contract is 31 bands (b0..b30 +
                // masterGainDb; ISO standard 20 Hz to 20 kHz).
                band_count: 31,
            }),
            "multitap-delay" => Box::new(MultitapDelay),
            "analog-delay" => Box::new(AnalogDelay {
                mode: match ps(params, "mode", "tape").as_str() {
                    "tape-tube" => 1,
                    "analog" => 2,
                    _ => 0,
                },
            }),
            "tube-compressor" => Box::new(TubeCompressor::new()),
            "channel-mixer" => Box::new(ChannelMixer),
            "reverb" => {
                let room_size = ps(params, "roomSize", "room");
                if live {
                    Box::new(ReverbLive::new(&room_size))
                } else {
                    Box::new(Reverb { room_size })
                }
            }
            "stereo-tools" => Box::new(StereoTools),
            "speech-focus" => Box::new(SpeechFocus::new()),
            "audio-saturation" => Box::new(Saturation::with_mode(ps(params, "mode", "soft-clip"))),
            "multiband-compressor" => Box::new(MultibandCompressor::new(48000.0)),
            "scientific-filter" => Box::new(ScientificFilter::with_config(
                &ps(params, "family", "butterworth"),
                &ps(params, "mode", "lowpass"),
            )),
            "standalone-filter" => Box::new(StandaloneFilter::with_mode_code(
                48000.0,
                mode_code(params),
            )),
            "dereverb" => Box::new(DeReverb::new()),
            "fft-filter" => Box::new(FftFilter::new()),
            "channel-volume" => Box::new(crate::rack::adopted::ChannelVolume::new(48000.0, params)),
            "notch-filter" => Box::new(crate::rack::adopted::NotchFilter::new(48000.0, params)),
            "simple-eq" => Box::new(crate::rack::adopted::SimpleEq::new(48000.0, params)),
            "distortion" => Box::new(crate::rack::adopted::Distortion::new(48000.0, params)),
            "dynamics-rack" => Box::new(crate::rack::adopted::DynamicsRack::new(48000.0, params)),
            "vocal-enhancer" => Box::new(crate::rack::adopted::VocalEnhancer::new(48000.0, params)),
            "ambisonics-panner" => Box::new(crate::rack::adopted::AmbisonicsPanner::new(48000.0, params)),
            "binauralizer" => Box::new(crate::rack::adopted::Binauralizer::new(48000.0, params)),
            "guitar-suite" => Box::new(crate::rack::adopted::GuitarSuite::new(48000.0, params)),
            "mastering" => Box::new(crate::rack::adopted::Mastering::new(48000.0, params)),
            "surround-reverb" => Box::new(crate::rack::adopted::SurroundReverb::new(48000.0, params)),
            other => {
                // Hard fail (contract): no native implementation → no export.
                return Err(format!(
                    "audio effect '{}' has no native implementation (clip {}); \
                     export refused rather than silently dropping the effect",
                    other, clip_id
                ));
            }
        };
        stages.push((stage, auto, label));
    }

    let gr_log = vec![None; stages.len()];
    Ok(Rack { stages, gr_log })
}

#[allow(clippy::too_many_arguments)]
fn eq_band(
    ty: BiquadType,
    freq_param: &str,
    gain_param: &str,
    default_freq: f64,
    default_gain: f64,
    default_q: f64,
) -> EqBand {
    EqBand {
        ty,
        param_freq: freq_param.to_string(),
        param_gain: gain_param.to_string(),
        param_q: String::new(),
        default_freq,
        default_gain,
        default_q,
        gain_is_db_param: false,
        filter_l: Biquad::new(ty, default_freq, default_q, default_gain, 48000.0),
        filter_r: Biquad::new(ty, default_freq, default_q, default_gain, 48000.0),
    }
}
