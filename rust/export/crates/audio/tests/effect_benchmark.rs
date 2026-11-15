//! Audio effects benchmark — the reproducible measurement harness for every
//! whitelisted native effect (`is_supported_kind`).
//!
//! It answers, per effect kind, with default parameters:
//!   * impulse probe  — output peak (dBFS) and measured latency (first
//!                      sample above −80 dBFS) vs. the rack's declared
//!                      latency,
//!   * sine probe     — 440 Hz steady-state output RMS/peak (dBFS),
//!   * silence probe  — maximum |output| (stability floor, dBFS),
//!   * noise probe    — deterministic white noise: all-finite check + RMS,
//!   * throughput     — mean wall time per render and ×RT (times real time).
//!
//! Run it (from anywhere in the repo):
//!   cargo test --manifest-path rust/export/Cargo.toml -p ner-audio \
//!       --test effect_benchmark -- --nocapture
//!
//! The run prints a table and writes `docs/bench/audio_effects_benchmark.json`
//! (hardware, profile and Defender status included — never quote these numbers
//! as clean, see docs/bench/BENCHMARK_NOTES.md).
//!
//! Honest limits: whole-buffer render (NOT the 128-frame streaming path),
//! default parameters, one deterministic fixture per probe. It measures DSP
//! throughput and basic correctness — not listening quality, not latency
//! under the device callback, not parameter-automation slop.

use std::collections::HashMap;
use std::time::Instant;

use ner_audio::rack::{self, StereoBuf};
use ner_protocol::snapshot::Effect;

const SR: f64 = 48000.0;
const IMPULSE_S: usize = SR as usize; // 1 s
const SINE_S: usize = (2.0 * SR) as usize; // 2 s
const SILENCE_S: usize = SR as usize; // 1 s
const NOISE_S: usize = (2.0 * SR) as usize; // 2 s
const RUNS: usize = 3;

fn to_dbfs(x: f32) -> f64 {
    if x <= 1e-9 {
        f64::NEG_INFINITY
    } else {
        20.0 * (x as f64).log10()
    }
}

fn rms_db(buf: &[f32]) -> f64 {
    if buf.is_empty() {
        return f64::NEG_INFINITY;
    }
    let sum: f64 = buf.iter().map(|s| (*s as f64) * (*s as f64)).sum();
    let rms = (sum / buf.len() as f64).sqrt();
    if rms <= 1e-9 {
        f64::NEG_INFINITY
    } else {
        20.0 * rms.log10()
    }
}

fn max_abs(buf: &[f32]) -> f32 {
    buf.iter().fold(0.0f32, |m, s| m.max(s.abs()))
}

/// Deterministic white noise via a 32-bit LCG — same stream every run, no RNG dep.
fn lcg_noise(n: usize, amp: f32) -> Vec<f32> {
    let mut state = 0x5DEECE66Du64;
    (0..n)
        .map(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let u = ((state >> 16) & 0x7FFF_FFFF) as f32 / 0x7FFF_FFFF as f32; // [0,1]
            (u - 0.5) * 2.0 * amp
        })
        .collect()
}

fn sine(n: usize, freq: f64, amp: f32) -> Vec<f32> {
    (0..n)
        .map(|i| (2.0 * std::f64::consts::PI * freq * i as f64 / SR).sin() as f32 * amp)
        .collect()
}

fn impulse(n: usize) -> Vec<f32> {
    let mut v = vec![0.0f32; n];
    v[0] = 1.0;
    v
}

/// Build a single-effect rack for `kind` with default parameters.
fn build_single(kind: &str, id: &str) -> Result<rack::Rack, String> {
    let effect = Effect {
        id: id.to_string(),
        kind: kind.to_string(),
        params: HashMap::new(),
        enabled: true,
    };
    rack::build_rack(std::slice::from_ref(&effect), id, &|e| {
        rack::EffectAutomation::collect(None, id, &e.id, &e.params)
    })
}

struct Row {
    kind: String,
    supported: bool,
    error: Option<String>,
    declared_latency_samples: Option<u64>,
    impulse_peak_dbfs: Option<f64>,
    impulse_latency_samples: Option<usize>,
    sine_out_rms_db: Option<f64>,
    sine_out_peak_dbfs: Option<f64>,
    silence_max_abs: Option<f32>,
    noise_all_finite: Option<bool>,
    noise_rms_db: Option<f64>,
    render_ms_mean: Option<f64>,
    times_rt: Option<f64>,
}

fn bench_kind(kind: &str) -> Row {
    let id = format!("bench_{kind}");
    let mut row = Row {
        kind: kind.to_string(),
        supported: true,
        error: None,
        declared_latency_samples: None,
        impulse_peak_dbfs: None,
        impulse_latency_samples: None,
        sine_out_rms_db: None,
        sine_out_peak_dbfs: None,
        silence_max_abs: None,
        noise_all_finite: None,
        noise_rms_db: None,
        render_ms_mean: None,
        times_rt: None,
    };

    // Fresh rack per probe (builder config depends on probe only through
    // kind/params — one build proves buildability for all probes).
    let mut rack = match build_single(kind, &id) {
        Ok(r) => r,
        Err(e) => {
            row.supported = false;
            row.error = Some(e);
            return row;
        }
    };
    row.declared_latency_samples = Some(rack.latency_samples(SR) as u64);

    // --- impulse probe ---
    let src = impulse(IMPULSE_S);
    let mut buf = StereoBuf { l: src.clone(), r: src };
    if let Err(e) = rack.process(&mut buf, SR) {
        row.supported = false;
        row.error = Some(format!("impulse render failed: {e}"));
        return row;
    }
    let peak = max_abs(&buf.l).max(max_abs(&buf.r));
    row.impulse_peak_dbfs = Some(to_dbfs(peak));
    row.impulse_latency_samples = buf
        .l
        .iter()
        .chain(buf.r.iter())
        .position(|s| s.abs() > 1e-4);

    // --- sine probe (fresh rack: builder may be consumed by process) ---
    let mut rack = build_single(kind, &id).expect("rack rebuild");
    let src = sine(SINE_S, 440.0, 0.5);
    let mut buf = StereoBuf { l: src.clone(), r: src };
    let t0 = Instant::now();
    let render = rack.process(&mut buf, SR);
    let elapsed = t0.elapsed().as_secs_f64();
    if let Err(e) = render {
        row.supported = false;
        row.error = Some(format!("sine render failed: {e}"));
        return row;
    }
    row.sine_out_rms_db = Some(rms_db(&buf.l).max(rms_db(&buf.r)));
    row.sine_out_peak_dbfs = Some(to_dbfs(max_abs(&buf.l).max(max_abs(&buf.r))));

    // --- silence probe ---
    let mut rack = build_single(kind, &id).expect("rack rebuild");
    let mut buf = StereoBuf { l: vec![0.0; SILENCE_S], r: vec![0.0; SILENCE_S] };
    if let Err(e) = rack.process(&mut buf, SR) {
        row.supported = false;
        row.error = Some(format!("silence render failed: {e}"));
        return row;
    }
    row.silence_max_abs = Some(max_abs(&buf.l).max(max_abs(&buf.r)));

    // --- noise probe ---
    let mut rack = build_single(kind, &id).expect("rack rebuild");
    let src = lcg_noise(NOISE_S, 0.3);
    let mut buf = StereoBuf { l: src.clone(), r: src };
    if let Err(e) = rack.process(&mut buf, SR) {
        row.supported = false;
        row.error = Some(format!("noise render failed: {e}"));
        return row;
    }
    row.noise_all_finite = Some(buf.l.iter().chain(buf.r.iter()).all(|s| s.is_finite()));
    row.noise_rms_db = Some(rms_db(&buf.l).max(rms_db(&buf.r)));

    // --- throughput on the sine fixture, RUNS renders ---
    let mut best = f64::INFINITY;
    let mut total = 0.0f64;
    for _ in 0..RUNS {
        let mut rack = build_single(kind, &id).expect("rack rebuild");
        let src = sine(SINE_S, 440.0, 0.5);
        let mut buf = StereoBuf { l: src.clone(), r: src };
        let t0 = Instant::now();
        rack.process(&mut buf, SR).expect("throughput render");
        let dt = t0.elapsed().as_secs_f64();
        best = best.min(dt);
        total += dt;
    }
    let mean = total / RUNS as f64;
    row.render_ms_mean = Some(mean * 1000.0);
    row.times_rt = Some((SINE_S as f64 / SR) / mean);
    let _ = elapsed;
    let _ = best;
    row
}

/// Every kind the native rack implements — must stay aligned with
/// `builder::is_supported_kind` (the rack hard-fails unknown kinds).
const ALL_KINDS: &[&str] = &[
    "amplify-gain", "normalize", "loudness-normalize", "bass-treble", "parametric-eq",
    "graphic-eq", "compressor", "limiter", "noise-gate", "expander", "gate-expander",
    "de-esser", "de-hum", "noise-reduction", "pitch-shift", "de-click", "delay", "chorus",
    "flanger", "phaser", "multitap-delay", "analog-delay", "tube-compressor",
    "channel-mixer", "reverb", "stereo-tools", "speech-focus", "audio-saturation",
    "multiband-compressor", "scientific-filter", "standalone-filter", "dereverb",
    "fft-filter", "channel-volume", "notch-filter", "simple-eq", "distortion",
    "dynamics-rack", "vocal-enhancer", "binauralizer", "ambisonics-panner",
    "guitar-suite", "mastering", "surround-reverb",
];

#[test]
fn audio_effects_benchmark() {
    println!("\n=== OCRAVIUS NATIVE AUDIO EFFECTS BENCHMARK ===");
    println!("probes: impulse 1.0s · sine 440Hz 2.0s · silence 1.0s · noise 2.0s — 48 kHz stereo, default params\n");

    let rows: Vec<Row> = ALL_KINDS.iter().map(|k| bench_kind(k)).collect();

    println!(
        "{:24} | {:4} | {:9} | {:6} | {:8} | {:8} | {:8} | {:8} | {:9}",
        "kind", "ok?", "lat(smp)", "imp pk", "sin rms", "sil max", "finite", "ms/2s", "×RT"
    );
    println!("{:-<24}-+-{:-<4}-+-{:-<9}-+-{:-<6}-+-{:-<8}-+-{:-<8}-+-{:-<8}-+-{:-<8}-+-{:-<9}",
        "", "", "", "", "", "", "", "", "");
    for r in &rows {
        let fmt = |v: Option<f64>| v.map(|x| format!("{x:8.2}")).unwrap_or_else(|| "     —  ".into());
        let sil = r.silence_max_abs.map(|x| format!("{x:8.2e}")).unwrap_or_else(|| "     —  ".into());
        let lat = r.impulse_latency_samples.map(|x| x.to_string()).unwrap_or_else(|| "—".into());
        let fin = r.noise_all_finite.map(|b| if b { "yes" } else { "NO!" }).unwrap_or("—");
        println!(
            "{:24} | {:4} | {:>9} | {} | {} | {} | {:8} | {} | {}",
            r.kind,
            if r.supported { "yes" } else { "FAIL" },
            lat,
            fmt(r.impulse_peak_dbfs),
            fmt(r.sine_out_rms_db),
            sil,
            fin,
            fmt(r.render_ms_mean),
            r.times_rt.map(|t| format!("{t:.1}×")).unwrap_or_else(|| "—".into()),
        );
        if let Some(e) = &r.error {
            println!("     ↳ {e}");
        }
    }

    // JSON archive — never quote as clean: Defender active, profile recorded.
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0);
    let json = serde_json::json!({
        "tool": "ner-audio effect benchmark (tests/effect_benchmark.rs)",
        "date_unix": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
        "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "defender": "active (exclusion not permitted)",
        "hardware": { "cores": cores, "os": std::env::consts::OS, "arch": std::env::consts::ARCH },
        "sample_rate": 48000,
        "probes": {
            "impulse_s": 1.0, "sine_s": 2.0, "sine_freq_hz": 440.0, "silence_s": 1.0,
            "noise_s": 2.0, "noise_amplitude": 0.3, "runs": RUNS, "path": "whole-buffer (not 128-frame streaming)"
        },
        "rows": rows.iter().map(|r| serde_json::json!({
            "kind": r.kind,
            "supported": r.supported,
            "error": r.error,
            "declared_latency_samples": r.declared_latency_samples,
            "impulse_peak_dbfs": r.impulse_peak_dbfs,
            "impulse_latency_samples": r.impulse_latency_samples,
            "sine_out_rms_db": r.sine_out_rms_db,
            "sine_out_peak_dbfs": r.sine_out_peak_dbfs,
            "silence_max_abs": r.silence_max_abs,
            "noise_all_finite": r.noise_all_finite,
            "noise_rms_db": r.noise_rms_db,
            "render_ms_mean": r.render_ms_mean,
            "times_rt": r.times_rt,
        })).collect::<Vec<_>>(),
    });
    if let Ok(cur) = std::env::current_dir() {
        if let Some(bench_dir) = cur.ancestors().find_map(|p| {
            let d = p.join("docs").join("bench");
            if d.is_dir() { Some(d) } else { None }
        }) {
            let target = bench_dir.join("audio_effects_benchmark.json");
            let mut json_str = serde_json::to_string_pretty(&json).expect("json");
            json_str.push('\n');
            std::fs::write(&target, json_str).expect("write benchmark json");
            println!("\nbenchmark JSON written to {}", target.display());
        }
    }

    // Fail loudly if any supported effect crashed — measurement must be honest.
    let failed: Vec<&str> = rows.iter().filter(|r| !r.supported).map(|r| r.kind.as_str()).collect();
    assert!(failed.is_empty(), "effects that failed to render: {failed:?}");
}
