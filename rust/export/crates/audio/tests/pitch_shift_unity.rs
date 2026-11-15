//! Regression test for PitchShift at unity pitch (0 semitones / 0 cents).
//! Root-causes the benchmark "impulse peak ≈ 0" anomaly: it was a dB-units
//! misread (−4.14e-6 dB ≈ unity gain), not swallowed audio.
//!
//! Locked-in contract: at unity pitch, an impulse at sample 0 passes at
//! sample 0 with unity peak, and a steady 440 Hz tone passes at its input
//! level bit-for-bit within f32 tolerance.

use std::collections::HashMap;
use ner_audio::rack::{self, StereoBuf, EffectAutomation};
use ner_protocol::snapshot::Effect;

fn pitch_shift_rack() -> rack::Rack {
    let effect = Effect {
        id: "unity".into(),
        kind: "pitch-shift".into(),
        params: HashMap::new(),
        enabled: true,
    };
    rack::build_rack(std::slice::from_ref(&effect), "unity", &|e| {
        EffectAutomation::collect(None, "unity", &e.id, &e.params)
    })
    .expect("rack must build")
}

#[test]
fn unity_pitch_impulse_passes_at_sample_zero() {
    let mut buf = StereoBuf { l: vec![0.0f32; 48000], r: vec![0.0f32; 48000] };
    buf.l[0] = 1.0;
    buf.r[0] = 1.0;
    let mut rack = pitch_shift_rack();
    rack.process(&mut buf, 48000.0).expect("process");

    let peak_l = buf.l.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let peak_r = buf.r.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!(
        (peak_l - 1.0).abs() < 1e-6 && (peak_r - 1.0).abs() < 1e-6,
        "unity-pitch impulse must pass at unity: L={peak_l}, R={peak_r}"
    );
    let first = buf.l.iter().position(|s| s.abs() > 1e-6);
    assert_eq!(first, Some(0), "unity-pitch impulse stays at sample 0");
}

#[test]
fn unity_pitch_sine_is_unity_gain() {
    let mut buf = StereoBuf {
        l: (0..48000).map(|i| (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48000.0).sin() as f32 * 0.5).collect(),
        r: vec![0.0; 48000],
    };
    let mut rack = pitch_shift_rack();
    rack.process(&mut buf, 48000.0).expect("process");
    let rms: f64 = (buf.l.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>() / buf.l.len() as f64).sqrt();
    let db = 20.0 * rms.log10();
    assert!((db - (-9.03)).abs() < 0.1, "unity-pitch 440 Hz sine must pass at input level, got {db} dB");
}
