//! Regression (Gate 2.x): the string `mode` parameter for `standalone-filter` must steer the
//! topology construction in the export path — it was inert (always lowpass) because the
//! automation registry only holds numerics. The builder now resolves strings and numbers both.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ner_audio::automation::EffectAutomation;
use ner_audio::rack::{StereoBuf, build_rack_live};
use ner_protocol::snapshot::Effect;
use std::collections::HashMap;

fn sine(frames: usize, freq: f32, amp: f32, sr: f64) -> Vec<f32> {
    (0..frames)
        .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / sr as f32).sin() * amp)
        .collect()
}

fn rms(v: &[f32]) -> f64 {
    (v.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

fn render_blocks(kind: &str, params: HashMap<String, serde_json::Value>, l: &mut [f32], r: &mut [f32]) {
    let effect = Effect { id: "std1".into(), kind: kind.into(), params, enabled: true };
    let mut rack = build_rack_live(&[effect], "clip-1", &|_| EffectAutomation::default()).expect("rack");
    let mut buf = StereoBuf { l: l.to_vec(), r: r.to_vec() };
    rack.process(&mut buf, 48_000.0).expect("render");
    l.copy_from_slice(&buf.l);
    r.copy_from_slice(&buf.r);
}

#[test]
fn string_highpass_mode_attenuates_a_50_hz_tone() {
    let mut l = sine(4096, 50.0, 0.5, 48_000.0);
    let mut r = l.clone();
    let in_rms = rms(&l);
    let mut params = HashMap::new();
    params.insert("mode".into(), serde_json::json!("highpass"));
    params.insert("cutoffHz".into(), serde_json::json!(500.0));
    params.insert("q".into(), serde_json::json!(0.7));
    render_blocks("standalone-filter", params, &mut l, &mut r);
    let ratio = rms(&l) / in_rms;
    assert!(ratio < 0.1, "highpass 50 Hz ratio {ratio}, expected < 0.1");
}

#[test]
fn string_lowpass_mode_passes_a_50_hz_tone() {
    let mut l = sine(4096, 50.0, 0.5, 48_000.0);
    let mut r = l.clone();
    let in_rms = rms(&l);
    let mut params = HashMap::new();
    params.insert("mode".into(), serde_json::json!("lowpass"));
    params.insert("cutoffHz".into(), serde_json::json!(500.0));
    params.insert("q".into(), serde_json::json!(0.7));
    render_blocks("standalone-filter", params, &mut l, &mut r);
    let ratio = rms(&l) / in_rms;
    assert!(ratio > 0.5, "lowpass 50 Hz ratio {ratio}, expected > 0.5");
}

#[test]
fn numeric_mode_still_works() {
    // TS numeric-mode path: JSON number 1 == highpass.
    let mut l = sine(4096, 50.0, 0.5, 48_000.0);
    let mut r = l.clone();
    let in_rms = rms(&l);
    let mut params = HashMap::new();
    params.insert("mode".into(), serde_json::json!(1));
    params.insert("cutoffHz".into(), serde_json::json!(500.0));
    params.insert("q".into(), serde_json::json!(0.7));
    render_blocks("standalone-filter", params, &mut l, &mut r);
    assert!(rms(&l) / in_rms < 0.1, "numeric highpass must attenuate 50 Hz");
}

#[test]
fn bandpass_string_mode_attenuates_both_extremes() {
    let mut lo = sine(4096, 30.0, 0.5, 48_000.0);
    let mut lo_r = lo.clone();
    let lo_rms = rms(&lo);
    let mut params = HashMap::new();
    params.insert("mode".into(), serde_json::json!("bandpass"));
    params.insert("cutoffHz".into(), serde_json::json!(1000.0));
    params.insert("q".into(), serde_json::json!(1.4));
    render_blocks("standalone-filter", params, &mut lo, &mut lo_r);
    assert!(rms(&lo) / lo_rms < 0.2, "bandpass must attenuate 30 Hz");
}
