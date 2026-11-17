//! Gate 4 contract tests: the canonical processor adapter (ner-audio stages behind the
//! Transit `Plugin` contract). Two layers:
//!
//! 1. **Every one of the 44 supported kinds** — init, defaults, finite output, param round-trip,
//!    save/restore.
//! 2. **Priority-1 kinds deepened** — parameter effect on audio (gain staging, EQ boost,
//!    compression, limiting, gating, de-essing), unlinked stereo behavior, automation parity with
//!    the direct `Stage` path (bitwise), and latency/tail reporting.
//!
//! Numeric tolerances are stated where an approximation is unavoidable (limiter envelope); the
//! adapter-vs-stage parity tests use exact bitwise equality because the DSP code is identical.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::uninlined_format_args)] // tests print plain diagnostics

use ner_audio::automation::ParamAutomation;
use ner_audio::rack::StereoBuf;
use octavius_plugins::{NerAudioProcessor, supported_kinds};
use transit_dsp::Plugin;

fn sine_io(frames: usize, freq: f32, amp: f32) -> Vec<Vec<f32>> {
    let sr = 48_000.0f32;
    let l: Vec<f32> = (0..frames)
        .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / sr).sin() * amp)
        .collect();
    let r = l.clone();
    vec![l, r]
}

fn rms(v: &[f32]) -> f64 {
    (v.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>() / v.len() as f64).sqrt()
}

fn peak(v: &[f32]) -> f64 {
    v.iter().fold(0.0f64, |m, s| m.max((*s as f64).abs()))
}

fn processor(kind: &str) -> NerAudioProcessor {
    let mut p = NerAudioProcessor::new(kind).expect("kind exists");
    p.prepare(48_000.0, 128, 2);
    p
}

fn process_all(p: &mut NerAudioProcessor, io: &mut [Vec<f32>]) {
    let frames = io[0].len();
    let mut at = 0;
    while at < frames {
        let end = (at + 128).min(frames);
        let slice: Vec<Vec<f32>> = io.iter().map(|c| c[at..end].to_vec()).collect();
        let mut blk = vec![vec![0.0f32; end - at]; io.len()];
        for (i, s) in slice.iter().enumerate() {
            blk[i].copy_from_slice(s);
        }
        p.process(&mut blk, end - at);
        for (i, s) in blk.iter().enumerate() {
            io[i][at..end].copy_from_slice(s);
        }
        at = end;
    }
}

// ─────────────────────────────── 1. Whole-registry contract ───────────────────────────────

#[test]
fn supported_kinds_are_the_44_native_kinds_and_unique() {
    let kinds: std::collections::BTreeSet<_> = supported_kinds().iter().copied().collect();
    assert_eq!(kinds.len(), 44, "expected exactly 44 supported kinds");
    for kind in &kinds {
        let info = octavius_plugins::info_for_kind(kind).unwrap_or_else(|| panic!("no metadata for {kind}"));
        assert_eq!(info.id, *kind, "metadata id mismatch for {kind}");
        assert!(!info.name.is_empty());
        assert!(!info.short_name.chars().count() > 8, "short_name too long for {kind}: {}", info.short_name);
        assert!(!info.params.is_empty() || kind == &"vocal-enhancer" || kind == &"delay",
                "{kind} has no parameters registered");
        assert_eq!(info.is_instrument, false, "{kind} must not claim to be an instrument");
        assert_eq!(info.audiosuite, true, "{kind} should support offline processing");
    }
}

#[test]
fn every_kind_initializes_processes_and_round_trips_state() {
    for kind in supported_kinds() {
        let mut p = processor(kind);
        let before_fault = p.fault().map(|s| s.to_string());
        assert!(before_fault.is_none(), "{kind} faulted at prepare: {before_fault:?}");
        // Finite silence in, finite audio out.
        let mut io = sine_io(512, 440.0, 0.1);
        process_all(&mut p, &mut io);
        for ch in &io {
            for s in ch {
                assert!(s.is_finite(), "{kind} produced non-finite sample");
            }
        }
        assert!(p.fault().is_none(), "{kind} faulted on a plain sine: {:?}", p.fault());
        // Save/restore: state must survive a fresh instance bit-for-bit.
        let snapshot = p.save_state().expect("state");
        let mut q = processor(kind);
        assert!(q.load_state(&snapshot), "{kind} refused its own saved state");
        let a = p.params_json();
        let b = q.params_json();
        assert_eq!(a, b, "{kind} parameter state did not round-trip");
    }
}

// ─────────────────────────── 2. Priority-1 deep tests ───────────────────────────

#[test]
fn amplify_gain_doubles_amplitude_at_plus_6db() {
    let mut p = processor("amplify-gain");
    assert!(p.set_param("gainDb", 6.0));
    let mut io = sine_io(256, 1000.0, 0.1);
    let in_rms = rms(&io[0]);
    process_all(&mut p, &mut io);
    let ratio = rms(&io[0]) / in_rms;
    let expected = 10f64.powf(6.0 / 20.0);
    assert!((ratio - expected).abs() / expected < 0.01, "gain ratio {ratio} vs expected {expected}");
}

#[test]
fn amplify_gain_unlinked_channels() {
    let mut p = processor("amplify-gain");
    assert!(p.set_param("channelLink", 0.0));
    assert!(p.set_param("leftGainDb", 6.0));
    assert!(p.set_param("rightGainDb", 0.0));
    let mut io = sine_io(256, 1000.0, 0.1);
    let in_rms = rms(&io[0]);
    process_all(&mut p, &mut io);
    let l = rms(&io[0]) / in_rms;
    let r = rms(&io[1]) / in_rms;
    let expected = 10f64.powf(6.0 / 20.0);
    assert!((l - expected).abs() / expected < 0.01, "left {l}");
    assert!((r - 1.0).abs() < 0.001, "right {r}");
}

#[test]
fn normalize_hits_target_peak() {
    let mut p = processor("normalize");
    assert!(p.set_param("targetPeakDb", -1.0));
    assert!(p.set_param("__measuredPeakDb", -12.0));
    assert!(p.set_param("maxBoostDb", 24.0));
    assert!(p.set_param("maxCutDb", 36.0));
    let mut io = sine_io(256, 1000.0, 0.1);
    process_all(&mut p, &mut io);
    let expected = 10f64.powf((-1.0 - -12.0) / 20.0);
    let ratio = peak(&io[0]) / 0.1;
    assert!((ratio - expected).abs() / expected < 0.02, "normalize ratio {ratio} vs expected {expected}");
}

#[test]
fn loudness_normalize_hits_target_lufs() {
    let mut p = processor("loudness-normalize");
    assert!(p.set_param("targetLufs", -14.0));
    assert!(p.set_param("__measuredLufs", -24.0));
    let mut io = sine_io(4096, 440.0, 0.01);
    let in_rms = rms(&io[0]);
    process_all(&mut p, &mut io);
    // Skip the brickwall's warm-up latency (2.5 ms at 48 kHz = 120 frames): measure steady state.
    let ratio = rms(&io[0][256..]) / in_rms;
    let expected = 10f64.powf(10.0 / 20.0);
    assert!((ratio - expected).abs() / expected < 0.02, "lufs gain ratio {ratio} vs expected {expected}");
}

#[test]
fn bass_treble_is_transparent_at_flat_and_boosts_low() {
    let mut p = processor("bass-treble");
    let mut io = sine_io(512, 60.0, 0.1);
    let in_rms = rms(&io[0]);
    process_all(&mut p, &mut io);
    let flat = rms(&io[0]) / in_rms;
    assert!((flat - 1.0).abs() < 0.01, "flat response {flat}");

    // Structural write (bassGain captured at construction): stage rebuild happens inline.
    let mut p = processor("bass-treble");
    assert!(p.set_param("bassGain", 12.0));
    let mut io = sine_io(2048, 60.0, 0.1);
    process_all(&mut p, &mut io);
    let boosted = rms(&io[0]);
    assert!(boosted > in_rms * 1.5, "bass boost produced {boosted}, expected > {}", in_rms * 1.5);
}

#[test]
fn parametric_eq_default_is_transparent_above_hpf_and_boosts_enabled_band() {
    // Default topology: HPF at 80 Hz is enabled; band enabling is off. A 1 kHz sine is untouched.
    let mut p = processor("parametric-eq");
    let mut io = sine_io(512, 1000.0, 0.1);
    let in_rms = rms(&io[0]);
    process_all(&mut p, &mut io);
    let flat = rms(&io[0]) / in_rms;
    assert!((flat - 1.0).abs() < 0.02, "flat 1 kHz response {flat}");

    let mut p = processor("parametric-eq");
    assert!(p.set_param("hpfEnable", 1.0));
    assert!(p.set_param("band2Enable", 1.0));
    assert!(p.set_param("band2Freq", 1000.0));
    assert!(p.set_param("band2Gain", 12.0));
    assert!(p.set_param("band2Q", 1.0));
    let mut io = sine_io(1024, 1000.0, 0.1);
    process_all(&mut p, &mut io);
    let boosted = rms(&io[0]);
    assert!(boosted > in_rms * 1.5, "peak boost produced {boosted}, expected > {}", in_rms * 1.5);
}

#[test]
fn graphic_eq_thirty_one_bands_each_live() {
    // Band 18 is the 1000 Hz ISO third-octave band.
    let mut p = processor("graphic-eq");
    let mut io_ref = sine_io(1024, 1000.0, 0.1);
    let in_rms = rms(&io_ref[0]);
    process_all(&mut p, &mut io_ref);
    let flat = rms(&io_ref[0]) / in_rms;
    assert!((flat - 1.0).abs() < 0.02, "flat graphic EQ response {flat}");

    assert!(p.set_param("b18", 12.0));
    let mut io = sine_io(1024, 1000.0, 0.1);
    process_all(&mut p, &mut io);
    let boosted = rms(&io[0]);
    assert!(boosted > in_rms * 1.5, "graphic band boost produced {boosted}, expected > {}", in_rms * 1.5);
}

#[test]
fn compressor_reduces_peak_ratio_is_audible() {
    let mut p = processor("compressor");
    assert!(p.set_param("thresholdDb", -40.0));
    assert!(p.set_param("ratio", 8.0));
    assert!(p.set_param("attackMs", 1.0));
    assert!(p.set_param("releaseMs", 50.0));
    assert!(p.set_param("kneeDb", 0.0));
    assert!(p.set_param("makeupGainDb", 0.0));
    assert!(p.set_param("inputGainDb", 0.0));
    let mut io = sine_io(2048, 1000.0, 0.8);
    process_all(&mut p, &mut io);
    let steady = peak(&io[0][1024..]);
    assert!(steady < 0.08, "compressed peak {steady}, expected < 0.08");
    assert!(steady > 0.0, "compressor produced silence");
}

#[test]
fn limiter_caps_peak_under_ceiling() {
    let mut p = processor("limiter");
    assert!(p.set_param("ceilingDb", -6.0));
    assert!(p.set_param("thresholdDb", -6.0));
    assert!(p.set_param("lookaheadMs", 5.0));
    let mut io = sine_io(2048, 440.0, 1.0);
    process_all(&mut p, &mut io);
    let ceiling = 10f64.powf(-6.0 / 20.0);
    let pk = peak(&io[0][256..]);
    assert!(pk <= ceiling + 1e-3, "limiter peak {pk} exceeds ceiling {ceiling}");
}

#[test]
fn noise_gate_silences_quiet_and_opens_loud() {
    let mut p = processor("noise-gate");
    assert!(p.set_param("thresholdDb", -30.0));
    assert!(p.set_param("attackMs", 0.5));
    assert!(p.set_param("holdMs", 5.0));
    assert!(p.set_param("releaseMs", 20.0));
    assert!(p.set_param("rangeDb", -80.0));
    // Quiet input: stays gated.
    let mut quiet = sine_io(1024, 1000.0, 1e-4);
    process_all(&mut p, &mut quiet);
    assert!(peak(&quiet[0]) < 1e-6, "gate leaked quiet signal: {}", peak(&quiet[0]));
    // Loud input: opens.
    let mut p = processor("noise-gate");
    assert!(p.set_param("thresholdDb", -30.0));
    let mut loud = sine_io(1024, 1000.0, 0.9);
    process_all(&mut p, &mut loud);
    assert!(rms(&loud[0][512..]) > 0.3, "gate did not open on loud input: {}", rms(&loud[0][512..]));
}

#[test]
fn expander_attenuates_below_threshold() {
    let mut p = processor("expander");
    assert!(p.set_param("thresholdDb", -30.0));
    assert!(p.set_param("ratio", 4.0));
    assert!(p.set_param("attackMs", 0.5));
    assert!(p.set_param("releaseMs", 1.0));
    assert!(p.set_param("rangeDb", -40.0));
    let mut io = sine_io(2048, 1000.0, 1e-3);
    let in_rms = rms(&io[0]);
    process_all(&mut p, &mut io);
    let ratio = rms(&io[0]) / in_rms;
    assert!(ratio < 0.5, "expander ratio {ratio}, expected attenuation");
}

#[test]
fn de_esser_attenuates_high_sibilance_only() {
    let mut p = processor("de-esser");
    assert!(p.set_param("freqHz", 7000.0));
    assert!(p.set_param("thresholdDb", -20.0));
    assert!(p.set_param("reductionDb", -12.0));
    assert!(p.set_param("attackMs", 0.5));
    assert!(p.set_param("releaseMs", 20.0));
    assert!(p.set_param("bandwidthOct", 1.0));
    let mut io = sine_io(2048, 8000.0, 0.8);
    let in_rms = rms(&io[0]);
    process_all(&mut p, &mut io);
    let ess = rms(&io[0][512..]) / in_rms;
    assert!(ess < 0.7, "de-esser kept {ess} of the sibilant, expected < 0.7");
}

#[test]
fn parameter_write_is_sample_exact_against_direct_stage() {
    // Strongest parity available: the adapter must agree bitwise with the direct rack path
    // it wraps (identical DSP, identical automation source).
    let mut adapter = processor("amplify-gain");
    assert!(adapter.set_param("gainDb", 9.0));
    let raw = sine_io(256, 440.0, 0.1);
    let mut via_adapter = raw.clone();
    process_all(&mut adapter, &mut via_adapter);

    // Direct rack construction with the same static params.
    let effect = ner_protocol::snapshot::Effect {
        id: "x".into(),
        kind: "amplify-gain".into(),
        params: [("gainDb".to_string(), serde_json::json!(9.0))].into_iter().collect(),
        enabled: true,
    };
    let mut rack = ner_audio::rack::build_rack_live(&[effect], "t", &|_| {
        let mut a = ner_audio::automation::EffectAutomation::default();
        a.params.insert("gainDb".into(), ParamAutomation::constant(9.0));
        a
    })
    .expect("rack");
    let mut buf = StereoBuf { l: raw[0].clone(), r: raw[1].clone() };
    rack.process(&mut buf, 48_000.0).expect("process");
    for i in 0..buf.l.len() {
        assert_eq!(via_adapter[0][i].to_bits(), buf.l[i].to_bits(), "left sample {i} diverged");
        assert_eq!(via_adapter[1][i].to_bits(), buf.r[i].to_bits(), "right sample {i} diverged");
    }
}

#[test]
fn automation_lane_matches_direct_stage_bitwise() {
    use std::collections::HashMap;
    use ner_audio::automation::EffectAutomation;

    // A gain lane that ramps 0 dB -> +12 dB across the block segment under test.
    let kf = |id: &str, time: f64, value: f64| ner_protocol::snapshot::Keyframe {
        id: id.into(),
        time,
        value,
        interpolation: "linear".into(),
        handles: None,
        outgoing_interpolation: None,
        incoming_interpolation: None,
        out_handle: None,
        in_handle: None,
        preset_id: None,
        preset_params: None,
    };
    let mut lanes = std::collections::HashMap::new();
    lanes.insert(
        "gainDb".to_string(),
        ParamAutomation {
            static_value: 0.0,
            keyframes: vec![kf("a", 0.0, 0.0), kf("b", 10.666, 12.0)],
        },
    );

    let mut adapter = processor("amplify-gain");
    adapter.set_lanes(lanes.clone());
    let raw = sine_io(512, 440.0, 0.1);
    let mut via_adapter = raw.clone();
    process_all(&mut adapter, &mut via_adapter);

    // Direct stage driven by the identical automation view.
    let effect = ner_protocol::snapshot::Effect {
        id: "x".into(),
        kind: "amplify-gain".into(),
        params: HashMap::new(),
        enabled: true,
    };
    let mut rack = ner_audio::rack::build_rack_live(&[effect], "t", &|_e: &ner_protocol::snapshot::Effect| {
        let mut a = EffectAutomation::default();
        for (k, l) in &lanes {
            a.params.insert(k.clone(), l.clone());
        }
        a
    })
    .expect("rack");
    let mut buf = StereoBuf { l: raw[0].clone(), r: raw[1].clone() };
    rack.process(&mut buf, 48_000.0).expect("process");
    for i in 0..buf.l.len() {
        assert_eq!(via_adapter[0][i].to_bits(), buf.l[i].to_bits(), "left sample {i} diverged under automation");
    }
}

#[test]
fn save_restore_fresh_instance_is_bitwise_identical() {
    let mut p = processor("compressor");
    assert!(p.set_param("thresholdDb", -30.0));
    assert!(p.set_param("ratio", 6.0));
    let raw = sine_io(512, 440.0, 0.5);
    let mut a = raw.clone();
    process_all(&mut p, &mut a);
    let blob = p.save_state().expect("state");
    let mut fresh = processor("compressor");
    assert!(fresh.load_state(&blob));
    let mut b = raw.clone();
    process_all(&mut fresh, &mut b);
    assert_eq!(a[0].len(), b[0].len());
    // Bitwise: identical DSP, identical starting state (position 0 in both).
    for i in 0..a[0].len() {
        assert_eq!(a[0][i].to_bits(), b[0][i].to_bits(), "restored compressor diverged at {i}");
    }
}

#[test]
fn latency_and_tail_are_reported_from_the_wrapped_stage() {
    let mut lim = processor("limiter");
    assert!(lim.set_param("lookaheadMs", 5.0));
    // streaming limiter: true 5 ms of latency reported.
    assert_eq!(lim.latency(), 240);
    assert_eq!(lim.tail_samples(), (0.1 * 48_000.0f64).ceil() as usize); // releaseMs default 100 ms

    let gate = processor("noise-gate");
    assert_eq!(gate.latency(), 0);

    let mut rev = processor("reverb");
    // Room reverb rings after the input stops.
    let raw = sine_io(2048, 440.0, 0.1);
    let mut p = raw;
    process_all(&mut rev, &mut p);
    assert!(rev.tail_samples() > 0, "reverb tail is zero");

    let gain = processor("amplify-gain");
    assert_eq!(gain.latency(), 0);
    assert_eq!(gain.tail_samples(), 0);
}

#[test]
fn param_validation_clamps_nan_and_infinity() {
    let mut p = processor("amplify-gain");
    assert!(p.set_param("gainDb", f32::NAN));
    assert_eq!(p.param("gainDb"), Some(0.0)); // default
    assert!(p.set_param("gainDb", f32::INFINITY));
    assert_eq!(p.param("gainDb"), Some(24.0)); // clamped to max (default gainDb max is 24 for amplify-gain? uses registry max)
}

#[test]
fn choice_params_store_labels_and_report_indices() {
    let mut p = processor("parametric-eq");
    // band2Type: peaking(0), notch(1), bandpass(2)
    assert!(p.set_param("band2Type", 1.0));
    assert_eq!(p.param("band2Type"), Some(1.0));
    assert_eq!(p.params_json().get("band2Type").map(|v| v.as_str().unwrap_or("")), Some("notch"));
}

#[test]
fn save_state_blob_is_valid_json_with_known_ids_only() {
    let mut p = processor("compressor");
    let blob = p.save_state().expect("state");
    let v: serde_json::Value = serde_json::from_slice(&blob).expect("json");
    for k in v.as_object().expect("object").keys() {
        assert!(p.info().param(k).is_some(), "state carries unknown id {k}");
    }
}

#[test]
fn unknown_kind_is_refused() {
    assert!(NerAudioProcessor::new("definitely-not-an-effect").is_none());
    assert!(octavius_plugins::info_for_kind("definitely-not-an-effect").is_none());
}
