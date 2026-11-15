//! probe.rs — Effect curve probing: the single authority for the curve math
//! the effect-card graphs draw.
//!
//! The web UI owns layout and interaction only. These curves are functions of
//! the *parameter* set — they carry no signal measurement and are labeled MODEL
//! in the cards. They reuse `dsp::rbj_coeffs`, the exact coefficient builder
//! the biquad stages are built from, so the graph cannot drift away from the
//! processors (the previous TS mirror did).
//!
//! Point families (returned as `[x, y]` pairs):
//!   frequency-response kinds (bass-treble, parametric-eq, graphic-eq,
//!     scientific-filter, standalone-filter, fft-filter, de-hum, de-esser):
//!     x = frequency Hz (log-spaced across `[x_min, x_max]`), y = response dB
//!   dynamics-transfer kinds (compressor, tube-compressor, limiter, noise-gate,
//!     expander, gate-expander):
//!     x = input level dB (linear across `[x_min, x_max]`), y = output level dB
//!   waveshaper kinds (audio-saturation):
//!     x = input in [-1, 1] (linear), y = output in [-1, 1]
//!
//! Transfer curves are static approximations: envelope ballistics are not a
//! static mapping, and none are faked here — what is drawn is exactly what
//! this function computes.

use std::collections::HashMap;

use serde_json::Value;

use crate::dsp::{rbj_coeffs, BiquadCoeffs, BiquadType};

/// The native session sample rate (Tauri layer mirrors this for the tap).
pub const PROBE_SAMPLE_RATE: f64 = 48000.0;

fn nump(p: &HashMap<String, Value>, key: &str, fallback: f64) -> f64 {
    p.get(key)
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite())
        .unwrap_or(fallback)
}

fn boolp(p: &HashMap<String, Value>, key: &str, fallback: bool) -> bool {
    p.get(key).and_then(|v| v.as_bool()).unwrap_or(fallback)
}

fn strp(p: &HashMap<String, Value>, key: &str, fallback: &str) -> String {
    p.get(key).and_then(|v| v.as_str()).unwrap_or(fallback).to_string()
}

fn band_type_from_str(s: &str) -> Option<BiquadType> {
    match s {
        "lowpass" => Some(BiquadType::LowPass),
        "highpass" => Some(BiquadType::HighPass),
        "bandpass" => Some(BiquadType::BandPass),
        "lowshelf" => Some(BiquadType::LowShelf),
        "highshelf" => Some(BiquadType::HighShelf),
        "peaking" => Some(BiquadType::Peaking),
        "notch" => Some(BiquadType::Notch),
        "allpass" => Some(BiquadType::AllPass),
        _ => None,
    }
}

/// |H(e^jω)| in dB for one biquad at `freq`.
pub fn biquad_response_db(c: &BiquadCoeffs, freq: f64, sample_rate: f64) -> f64 {
    const PI2: f64 = 2.0 * std::f64::consts::PI;
    let clamped = freq.clamp(10.0, sample_rate * 0.45);
    let w = PI2 * clamped / sample_rate;
    let (cw1, cw2) = (w.cos(), (2.0 * w).cos());
    let (sw1, sw2) = (w.sin(), (2.0 * w).sin());
    let (b0, b1, b2) = (c.b0 as f64, c.b1 as f64, c.b2 as f64);
    let (a1, a2) = (c.a1 as f64, c.a2 as f64);
    let num_re = b0 + b1 * cw1 + b2 * cw2;
    let num_im = -(b1 * sw1 + b2 * sw2);
    let den_re = 1.0 + a1 * cw1 + a2 * cw2;
    let den_im = -(a1 * sw1 + a2 * sw2);
    let mag = num_re.hypot(num_im) / den_re.hypot(den_im).max(1e-12);
    20.0 * mag.max(1e-9).log10()
}

#[derive(Clone, Copy)]
pub struct BandSpec {
    pub ty: BiquadType,
    pub freq: f64,
    pub q: f64,
    pub gain_db: f64,
}

/// Cascade magnitude response (dB) of an EQ band set at `freq`.
pub fn eq_cascade_response_db(bands: &[BandSpec], freq: f64, sample_rate: f64) -> f64 {
    bands
        .iter()
        .map(|b| {
            biquad_response_db(
                &rbj_coeffs(b.ty, b.freq, b.q, b.gain_db, sample_rate),
                freq,
                sample_rate,
            )
        })
        .sum()
}

/// 31-band third-octave graphic EQ composite response (20 Hz … 20 kHz).
/// Bands past the end of `gains` default to 0 dB (legacy 30-band arrays are
/// accepted and evaluate to a finite response).
pub fn graphic_eq_response_db(bands: &[f64], freq: f64, sample_rate: f64) -> f64 {
    const FREQS: [f64; 31] = [
        20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0,
        500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0,
        8000.0, 10000.0, 12500.0, 16000.0, 20000.0,
    ];
    let p = 2.0_f64.powf(1.0 / 3.0);
    let q = p.sqrt() / (p - 1.0);
    let mut total = 0.0;
    for (i, &f) in FREQS.iter().enumerate() {
        let gain = bands.get(i).copied().unwrap_or(0.0);
        if gain.abs() < 0.01 {
            continue;
        }
        total += biquad_response_db(
            &rbj_coeffs(BiquadType::Peaking, f, q, gain, sample_rate),
            freq,
            sample_rate,
        );
    }
    total
}

/// Harmonic-notch comb response (dips at base_freq × 1..N).
pub fn dehum_response_db(
    base_freq: f64,
    harmonics: u32,
    reduction_db: f64,
    notch_q: f64,
    freq: f64,
    sample_rate: f64,
) -> f64 {
    let mut total = 0.0;
    for h in 1..=harmonics {
        let f0 = base_freq * h as f64;
        if f0 > 18000.0 {
            break;
        }
        let c = rbj_coeffs(
            BiquadType::Peaking,
            f0,
            notch_q,
            -reduction_db.min(36.0),
            sample_rate,
        );
        total += biquad_response_db(&c, freq, sample_rate);
    }
    total
}

/// Sibilance-band attenuation curve of the de-esser bell.
pub fn deesser_response_db(
    freq_hz: f64,
    reduction_db: f64,
    bandwidth_oct: f64,
    freq: f64,
    sample_rate: f64,
) -> f64 {
    let p = 2.0_f64.powf(bandwidth_oct / 2.0);
    let q = p.sqrt() / (p - 1.0).max(0.1);
    let c = rbj_coeffs(BiquadType::Peaking, freq_hz, q, reduction_db, sample_rate);
    biquad_response_db(&c, freq, sample_rate)
}

/// Soft-knee compressor transfer (dB in → dB out).
pub fn compressor_transfer_db(in_db: f64, threshold_db: f64, ratio: f64, knee_db: f64) -> f64 {
    let r = ratio.max(1.0);
    if r <= 1.0 {
        return in_db;
    }
    let knee_start = threshold_db - knee_db / 2.0;
    let knee_end = threshold_db + knee_db / 2.0;
    if in_db < knee_start {
        return in_db;
    }
    if in_db > knee_end {
        return knee_end + (in_db - knee_end) / r;
    }
    let t = (in_db - knee_start) / (knee_end - knee_start).max(1e-9);
    let blended = 1.0 + (1.0 / r - 1.0) * t;
    knee_start + (in_db - knee_start) * blended
}

/// Lookahead limiter transfer: unity below the threshold, pinned at the ceiling.
pub fn limiter_transfer_db(in_db: f64, threshold_db: f64, ceiling_db: f64) -> f64 {
    if in_db <= threshold_db {
        return in_db;
    }
    ceiling_db.max(in_db.min(threshold_db))
}

/// Downward expander transfer.
pub fn expander_transfer_db(in_db: f64, threshold_db: f64, ratio: f64) -> f64 {
    let r = ratio.max(1.0);
    if in_db < threshold_db {
        r * in_db - (r - 1.0) * threshold_db
    } else {
        in_db
    }
}

/// Noise gate transfer: unity above threshold, `range_db` floor below it.
pub fn gate_transfer_db(in_db: f64, threshold_db: f64, range_db: f64) -> f64 {
    if in_db >= threshold_db {
        in_db
    } else {
        in_db + range_db
    }
}

/// Tube compressor transfer: soft quadratic knee, progressive compression.
pub fn tube_compressor_transfer_db(in_db: f64, threshold_db: f64, ratio: f64) -> f64 {
    let r = ratio.max(1.0);
    let thr_lo = threshold_db - 5.0;
    if in_db <= thr_lo {
        return in_db;
    }
    let thr_hi = threshold_db + 5.0;
    if in_db >= thr_hi {
        let excess = in_db - thr_hi;
        return thr_hi + excess / r;
    }
    let t = (in_db - thr_lo) / 10.0;
    let compression_ratio = 1.0 + (r - 1.0) * t * t;
    thr_lo + (in_db - thr_lo) / compression_ratio
}

/// Unified soft-knee compressor path including input/makeup gain and mix.
pub fn compressor_transfer_with_mix(
    in_db: f64,
    threshold_db: f64,
    ratio: f64,
    knee_db: f64,
    input_gain_db: f64,
    makeup_gain_db: f64,
    mix_pct: f64,
) -> f64 {
    let x = in_db + input_gain_db;
    let processed = compressor_transfer_db(x, threshold_db, ratio, knee_db) + makeup_gain_db;
    let mix = (mix_pct / 100.0).clamp(0.0, 1.0);
    x + mix * (processed - x)
}

/// Nonlinear waveshaper saturation curve: input [-1, 1] → output [-1, 1].
pub fn waveshaper_curve(x: f64, drive: f64) -> f64 {
    let d = drive.max(0.1);
    let norm = d.tanh();
    let out = if norm > 1e-6 { (d * x).tanh() / norm } else { x };
    out.clamp(-1.0, 1.0)
}

/// Resolve the parametric-eq band list (mirrors the automation-time band set:
/// HPF first, then shelves and peaks when their `*Enable` switches are set).
fn collect_eq_bands(kind: &str, p: &HashMap<String, Value>) -> Vec<BandSpec> {
    let mut out = Vec::new();
    match kind {
        "bass-treble" => {
            out.push(BandSpec { ty: BiquadType::LowShelf, freq: nump(p, "bassFreq", 120.0), q: 1.0, gain_db: nump(p, "bassGain", 0.0) });
            out.push(BandSpec { ty: BiquadType::HighShelf, freq: nump(p, "trebleFreq", 8000.0), q: 1.0, gain_db: nump(p, "trebleGain", 0.0) });
        }
        "parametric-eq" => {
            if boolp(p, "hpfEnable", true) {
                out.push(BandSpec { ty: BiquadType::HighPass, freq: nump(p, "hpfFreq", 80.0), q: nump(p, "hpfQ", 0.7), gain_db: 0.0 });
            }
            const PREFIXES: [(&str, &str, BiquadType); 6] = [
                ("lowShelf", "lowshelf", BiquadType::LowShelf),
                ("band1", "peaking", BiquadType::Peaking),
                ("band2", "peaking", BiquadType::Peaking),
                ("band3", "peaking", BiquadType::Peaking),
                ("band4", "peaking", BiquadType::Peaking),
                ("highShelf", "highshelf", BiquadType::HighShelf),
            ];
            for (prefix, fallback_ty, default_ty) in PREFIXES {
                if !boolp(p, &format!("{prefix}Enable"), false) {
                    continue;
                }
                let ty = band_type_from_str(&strp(p, &format!("{prefix}Type"), fallback_ty))
                    .unwrap_or(default_ty);
                let shelf = matches!(ty, BiquadType::LowShelf | BiquadType::HighShelf);
                let gain_db = match ty {
                    BiquadType::LowShelf | BiquadType::HighShelf | BiquadType::Peaking => {
                        nump(p, &format!("{prefix}Gain"), 0.0)
                    }
                    _ => 0.0,
                };
                let q = if shelf { 1.0 } else { nump(p, &format!("{prefix}Q"), 1.0) };
                out.push(BandSpec {
                    ty,
                    freq: nump(p, &format!("{prefix}Freq"), 1000.0),
                    q,
                    gain_db,
                });
            }
        }
        "standalone-filter" => {
            let mode = strp(p, "mode", "0");
            let ty = match mode.as_str() {
                "1" => BiquadType::HighPass,
                "2" => BiquadType::BandPass,
                "3" => BiquadType::Notch,
                _ => BiquadType::LowPass,
            };
            let count = if strp(p, "slopeDb", "12") == "24" { 2 } else { 1 };
            for _ in 0..count {
                out.push(BandSpec { ty, freq: nump(p, "cutoffHz", 1000.0), q: nump(p, "q", 0.7071), gain_db: 0.0 });
            }
        }
        "scientific-filter" => {
            let mode = strp(p, "mode", "lowpass");
            let ty = band_type_from_str(&mode).unwrap_or(BiquadType::LowPass);
            let order = nump(p, "order", 4.0).round().clamp(1.0, 12.0);
            let count = (order / 2.0).ceil() as usize;
            for i in 0..count {
                out.push(BandSpec { ty, freq: nump(p, "cutoffHz", 1000.0), q: 0.7071 + i as f64 * 0.2, gain_db: 0.0 });
            }
        }
        "fft-filter" => {
            out.push(BandSpec { ty: BiquadType::LowShelf, freq: 500.0, q: 1.0, gain_db: nump(p, "lowGainDb", 0.0) });
            out.push(BandSpec { ty: BiquadType::Peaking, freq: 1500.0, q: 0.8, gain_db: nump(p, "midGainDb", 0.0) });
            out.push(BandSpec { ty: BiquadType::HighShelf, freq: 4000.0, q: 1.0, gain_db: nump(p, "highGainDb", 0.0) });
        }
        _ => {}
    }
    out
}

fn response_db(kind: &str, p: &HashMap<String, Value>, freq: f64, sample_rate: f64) -> f64 {
    match kind {
        "graphic-eq" => {
            let mut gains = Vec::with_capacity(31);
            for i in 0..=30 {
                gains.push(nump(p, &format!("b{i}"), 0.0));
            }
            graphic_eq_response_db(&gains, freq, sample_rate) + nump(p, "masterGainDb", 0.0)
        }
        "de-hum" => dehum_response_db(
            nump(p, "baseFreq", 60.0),
            nump(p, "harmonics", 4.0).round().clamp(0.0, 64.0) as u32,
            nump(p, "reductionDb", 12.0),
            nump(p, "notchQ", 18.0),
            freq,
            sample_rate,
        ),
        "de-esser" => deesser_response_db(
            nump(p, "freqHz", 6500.0),
            nump(p, "reductionDb", -8.0),
            nump(p, "bandwidthOct", 1.0),
            freq,
            sample_rate,
        ),
        _ => {
            let bands = collect_eq_bands(kind, p);
            if bands.is_empty() {
                0.0
            } else {
                eq_cascade_response_db(&bands, freq, sample_rate)
            }
        }
    }
}

fn dynamics_db(kind: &str, p: &HashMap<String, Value>, in_db: f64) -> f64 {
    match kind {
        "compressor" => compressor_transfer_with_mix(
            in_db,
            nump(p, "thresholdDb", -18.0),
            nump(p, "ratio", 4.0),
            nump(p, "kneeDb", 6.0),
            nump(p, "inputGainDb", 0.0),
            nump(p, "makeupGainDb", 0.0),
            nump(p, "mix", 100.0),
        ),
        "tube-compressor" => {
            tube_compressor_transfer_db(in_db, nump(p, "thresholdDb", -18.0), nump(p, "ratio", 4.0))
        }
        // Static brickwall approximation: output gain (inGain, before the
        // limiter) then the ceiling clip. Envelope ballistics are not static.
        "limiter" => {
            let pre = in_db + nump(p, "outputGainDb", 0.0);
            pre.min(nump(p, "ceilingDb", -1.0))
        }
        "noise-gate" => gate_transfer_db(
            in_db,
            nump(p, "thresholdDb", -18.0),
            nump(p, "rangeDb", -60.0),
        ),
        "expander" | "gate-expander" => {
            expander_transfer_db(in_db, nump(p, "thresholdDb", -18.0), nump(p, "ratio", 2.0))
        }
        _ => f64::NAN,
    }
}

const RESPONSE_KINDS: &[&str] = &[
    "bass-treble",
    "parametric-eq",
    "graphic-eq",
    "scientific-filter",
    "standalone-filter",
    "fft-filter",
    "de-hum",
    "de-esser",
];
const DYNAMICS_KINDS: &[&str] = &[
    "compressor",
    "tube-compressor",
    "limiter",
    "noise-gate",
    "expander",
    "gate-expander",
];

/// Compute the curve points for `kind`. `points` is clamped to [2, 1024].
/// Frequency-response kinds are log-spaced; others linearly spaced.
pub fn effect_curve(
    kind: &str,
    params: &HashMap<String, Value>,
    x_min: f64,
    x_max: f64,
    points: usize,
) -> Result<Vec<[f64; 2]>, String> {
    if !x_min.is_finite() || !x_max.is_finite() || (x_max - x_min).abs() < 1e-9 {
        return Err("effect curve: x range must be finite and non-degenerate".into());
    }
    let points = points.clamp(2, 1024);
    let is_response = RESPONSE_KINDS.contains(&kind);
    let is_dynamics = DYNAMICS_KINDS.contains(&kind);
    let is_shaper = kind == "audio-saturation";
    if !is_response && !is_dynamics && !is_shaper {
        if kind == "multiband-compressor" {
            return Err("multiband-compressor has no transfer curve (crossover view)".into());
        }
        return Err(format!("effect kind '{kind}' has no curve probe"));
    }
    let sample = |i: usize| -> f64 {
        let t = i as f64 / (points - 1) as f64;
        if is_response {
            x_min * (x_max / x_min).powf(t)
        } else {
            x_min + (x_max - x_min) * t
        }
    };
    let mut out = Vec::with_capacity(points);
    for i in 0..points {
        let x = sample(i);
        let y = if is_response {
            response_db(kind, params, x, PROBE_SAMPLE_RATE)
        } else if is_dynamics {
            dynamics_db(kind, params, x)
        } else {
            waveshaper_curve(x, nump(params, "drive", 20.0) / 10.0)
        };
        if !y.is_finite() {
            return Err(format!("effect curve '{kind}' produced non-finite value at x={x}"));
        }
        out.push([x, y]);
    }
    Ok(out)
}

