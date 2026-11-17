//! Loudness, true peak and level metering.
//!
//! Implements ITU-R BS.1770-4 K-weighting plus the R128/EBU-3342 descriptors
//! the editor exposes:
//!
//! - **momentary** — 400 ms mean square;
//! - **short-term** — 3 s mean square;
//! - **integrated** — 400 ms blocks / 100 ms hop, absolute gate −70 LUFS and
//!   relative gate 10 LU below the ungated loudness;
//! - **loudness range (LRA)** — 3 s blocks / 1 s hop, absolute −70 LUFS gate,
//!   relative gate 20 LU below integrated, 10th/95th percentile spread;
//! - **true peak (dBTP)** — 4× oversampled with a windowed-sinc interpolator.
//!
//! The K-weighting coefficients are DERIVED from the published analogue
//! parameters at any sample rate (the BS.1770 Annex 1 table is only defined for
//! 48 kHz). `k_weighting_matches_published_48k` pins the derivation to that
//! table, so every other rate is the same filter evaluated at its own rate
//! instead of the TS fallback's "skip the pre-filter below 48 kHz" shortcut.
//!
//! True peak is deliberately stronger than the historical TS approximation:
//! linear interpolation between two samples can never exceed both neighbours,
//! so `measureTruePeak` in the editor could not report an inter-sample overshoot
//! at all. The interpolator here reconstructs the band-limited waveform, which
//! is the only way an IS peak above 0 dBFS can be observed.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// BS.1770 block length (momentary).
pub const MOMENTARY_SECS: f64 = 0.4;
/// Block hop used by the integrated measurement.
pub const HOP_SECS: f64 = 0.1;
/// Short-term / LRA window.
pub const SHORT_TERM_SECS: f64 = 3.0;
/// LRA hop (EBU Tech 3342: 3 s window advanced in 1 s steps).
pub const LRA_HOP_SECS: f64 = 1.0;
pub const ABSOLUTE_GATE_LUFS: f64 = -70.0;
pub const RELATIVE_GATE_LU: f64 = 10.0;
pub const LRA_RELATIVE_GATE_LU: f64 = 20.0;
/// The `-0.691` offset in the BS.1770 loudness equation.
const LOUDNESS_OFFSET: f64 = -0.691;

/// A normalised biquad (`a0` folded into every coefficient).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Biquad {
    pub b0: f64,
    pub b1: f64,
    pub b2: f64,
    pub a1: f64,
    pub a2: f64,
}

impl Biquad {
    /// Transposed direct-form II — one multiply-add chain, stable under
    /// coefficient changes (measured in f64; the meters never leave the region).
    pub fn tick(&self, x: f64, z1: &mut f64, z2: &mut f64) -> f64 {
        let y = self.b0 * x + *z1;
        *z1 = self.b1 * x - self.a1 * y + *z2;
        *z2 = self.b2 * x - self.a2 * y;
        y
    }

    /// Magnitude response at `hz` (used by the numeric tests).
    pub fn magnitude_at(&self, hz: f64, sample_rate: f64) -> f64 {
        let w = 2.0 * PI * hz / sample_rate;
        let (c1, s1) = ((w).cos(), (w).sin());
        let (c2, s2) = ((2.0 * w).cos(), (2.0 * w).sin());
        let num_re = self.b0 + self.b1 * c1 + self.b2 * c2;
        let num_im = -(self.b1 * s1 + self.b2 * s2);
        let den_re = 1.0 + self.a1 * c1 + self.a2 * c2;
        let den_im = -(self.a1 * s1 + self.a2 * s2);
        num_re.hypot(num_im) / den_re.hypot(den_im).max(1e-12)
    }
}

/// BS.1770 K-weighting: high shelf (+4 dB above ~1.7 kHz) then high-pass
/// (~38 Hz). Coefficients follow the standard's analogue parameters.
pub fn k_weighting(sample_rate: f64) -> [Biquad; 2] {
    let rate = sample_rate.max(1.0);
    // Stage 1 — high shelf.
    let f0 = 1681.974_450_955_533;
    let gain_db = 3.999_843_853_973_347;
    let q = 0.707_175_236_955_419_6;
    let k = (PI * f0 / rate).tan();
    let vh = 10f64.powf(gain_db / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b0: (vh + vb * k / q + k * k) / a0,
        b1: 2.0 * (k * k - vh) / a0,
        b2: (vh - vb * k / q + k * k) / a0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    };
    // Stage 2 — high pass.
    let f0 = 38.135_470_876_024_44;
    let q = 0.500_327_037_323_877_3;
    let k = (PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass = Biquad {
        b0: 1.0 / a0,
        b1: -2.0 / a0,
        b2: 1.0 / a0,
        a1: 2.0 * (k * k - 1.0) / a0,
        a2: (1.0 - k / q + k * k) / a0,
    };
    [shelf, high_pass]
}

/// BS.1770 channel weights (mono/stereo/5.1). LFE is 0 by specification.
pub fn channel_weights(channels: usize) -> Vec<f64> {
    match channels {
        1 => vec![1.0],
        2 => vec![1.0, 1.0],
        n if n >= 6 => {
            let mut w = vec![1.0, 1.0, 1.0, 0.0, 1.41, 1.41];
            w.resize(n, 1.0);
            w
        }
        n => vec![1.0; n],
    }
}

/// K-weighted gain-applied samples for one channel.
pub fn k_weighted(channel: &[f32], sample_rate: f64) -> Vec<f64> {
    let [shelf, hp] = k_weighting(sample_rate);
    let (mut z1a, mut z2a, mut z1b, mut z2b) = (0.0, 0.0, 0.0, 0.0);
    let mut out = Vec::with_capacity(channel.len());
    for &s in channel {
        let y = shelf.tick(s as f64, &mut z1a, &mut z2a);
        out.push(hp.tick(y, &mut z1b, &mut z2b));
    }
    out
}

fn to_lufs(mean_square: f64) -> f64 {
    if mean_square <= 0.0 {
        f64::NEG_INFINITY
    } else {
        LOUDNESS_OFFSET + 10.0 * mean_square.log10()
    }
}

/// Weighted mean square of `[start, end)` across channels.
fn weighted_ms(k: &[Vec<f64>], weights: &[f64], start: usize, end: usize) -> f64 {
    if end <= start {
        return 0.0;
    }
    let n = (end - start) as f64;
    let mut acc = 0.0;
    for (ch, w) in k.iter().zip(weights) {
        if *w == 0.0 {
            continue;
        }
        let hi = end.min(ch.len());
        if hi <= start {
            continue;
        }
        let mut sum = 0.0;
        for &s in &ch[start..hi] {
            sum += s * s;
        }
        acc += w * sum / n;
    }
    acc
}

fn frames_at(seconds: f64, sample_rate: f64) -> usize {
    (seconds * sample_rate).round().max(1.0) as usize
}

/// A loudness measurement set. Non-finite values (`-inf` for digital silence)
/// cross the wire as JSON `null`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Loudness {
    /// Last 400 ms (or the whole file when shorter).
    pub momentary_lufs: f64,
    /// Loudest 400 ms block in the file.
    pub momentary_max_lufs: f64,
    /// Last 3 s (or the whole file when shorter).
    pub short_term_lufs: f64,
    /// Gated integrated loudness.
    pub integrated_lufs: f64,
    /// EBU Tech 3342 loudness range in LU.
    pub loudness_range_lu: f64,
    /// Number of blocks that survived both gates.
    pub gated_blocks: usize,
    /// Total 400 ms blocks considered.
    pub total_blocks: usize,
    /// True when the source is shorter than one 400 ms block.
    pub short_source: bool,
}

/// Measure momentary, short-term, integrated and LRA.
pub fn measure_loudness(channels: &[Vec<f32>], frames: usize, sample_rate: u32) -> Loudness {
    let sr = sample_rate.max(1) as f64;
    let weights = channel_weights(channels.len());
    let k: Vec<Vec<f64>> = channels.iter().map(|c| k_weighted(c, sr)).collect();
    let block = frames_at(MOMENTARY_SECS, sr);
    let hop = frames_at(HOP_SECS, sr).max(1);
    let short = frames_at(SHORT_TERM_SECS, sr);
    let short_source = frames < block;

    if frames == 0 {
        return Loudness {
            momentary_lufs: f64::NEG_INFINITY,
            momentary_max_lufs: f64::NEG_INFINITY,
            short_term_lufs: f64::NEG_INFINITY,
            integrated_lufs: f64::NEG_INFINITY,
            loudness_range_lu: 0.0,
            gated_blocks: 0,
            total_blocks: 0,
            short_source: true,
        };
    }

    // 400 ms blocks with 100 ms hop. A short source becomes one partial block.
    let mut block_lufs: Vec<f64> = Vec::new();
    if short_source {
        block_lufs.push(to_lufs(weighted_ms(&k, &weights, 0, frames)));
    } else {
        let mut start = 0usize;
        while start + block <= frames {
            block_lufs.push(to_lufs(weighted_ms(&k, &weights, start, start + block)));
            start += hop;
        }
        if block_lufs.is_empty() {
            block_lufs.push(to_lufs(weighted_ms(&k, &weights, 0, frames)));
        }
    }
    let total_blocks = block_lufs.len();
    let momentary_lufs = *block_lufs.last().unwrap_or(&f64::NEG_INFINITY);
    let momentary_max_lufs = block_lufs
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);

    // Gated integrated loudness.
    let abs_gated: Vec<f64> = block_lufs
        .iter()
        .copied()
        .filter(|l| l.is_finite() && *l >= ABSOLUTE_GATE_LUFS)
        .collect();
    let (integrated_lufs, gated_blocks) = if abs_gated.is_empty() {
        (f64::NEG_INFINITY, 0)
    } else {
        let mean_abs = mean_power(&abs_gated);
        let lufs_abs = to_lufs(mean_abs);
        let rel: Vec<f64> = abs_gated
            .iter()
            .copied()
            .filter(|l| *l >= lufs_abs - RELATIVE_GATE_LU)
            .collect();
        if rel.is_empty() {
            (lufs_abs, abs_gated.len())
        } else {
            (to_lufs(mean_power(&rel)), rel.len())
        }
    };

    // Short-term: the trailing 3 s window.
    let start = frames.saturating_sub(short);
    let short_term_lufs = to_lufs(weighted_ms(&k, &weights, start, frames));

    let loudness_range_lu = loudness_range(&k, &weights, frames, sr, integrated_lufs);

    Loudness {
        momentary_lufs,
        momentary_max_lufs,
        short_term_lufs,
        integrated_lufs,
        loudness_range_lu,
        gated_blocks,
        total_blocks,
        short_source,
    }
}

/// Mean of power values given loudness values (`10^((L + 0.691)/10)`).
fn mean_power(lufs_values: &[f64]) -> f64 {
    let sum: f64 = lufs_values
        .iter()
        .map(|l| 10f64.powf((l - LOUDNESS_OFFSET) / 10.0))
        .sum();
    sum / lufs_values.len().max(1) as f64
}

/// EBU Tech 3342 loudness range over 3 s / 1 s blocks.
fn loudness_range(
    k: &[Vec<f64>],
    weights: &[f64],
    frames: usize,
    sr: f64,
    integrated_lufs: f64,
) -> f64 {
    let window = frames_at(SHORT_TERM_SECS, sr);
    if frames < window {
        return 0.0;
    }
    let hop = frames_at(LRA_HOP_SECS, sr).max(1);
    let mut values = Vec::new();
    let mut start = 0usize;
    while start + window <= frames {
        let l = to_lufs(weighted_ms(k, weights, start, start + window));
        if l.is_finite() && l >= ABSOLUTE_GATE_LUFS {
            values.push(l);
        }
        start += hop;
    }
    if integrated_lufs.is_finite() {
        values.retain(|l| *l >= integrated_lufs - LRA_RELATIVE_GATE_LU);
    }
    if values.len() < 2 {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    percentile(&values, 0.95) - percentile(&values, 0.10)
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return 0.0;
    }
    let idx = ((n - 1) as f64 * p).round() as usize;
    sorted[idx.min(n - 1)]
}

// ─── True peak ──────────────────────────────────────────────────────────────

/// True peak in dBTP plus per-channel values.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TruePeak {
    pub peak_dbtp: f64,
    pub channel_dbtp: Vec<f64>,
    /// Number of samples that needed interpolation (the gate below).
    pub interpolated_samples: usize,
}

/// Taps on each side of the interpolation point.
const TP_HALF_TAPS: usize = 12;
/// Total taps per phase: the ±half window plus the sample under the point.
const TP_TAPS: usize = TP_HALF_TAPS * 2 + 1;
/// Oversampling factor (BS.1770-4 requires ≥ 4×).
pub const TP_OVERSAMPLE: usize = 4;

/// Phase `p` coefficients for the fractional offsets `p/4`, normalised so a
/// constant signal interpolates to itself. Built once per call: evaluating the
/// windowed sinc per tap per sample costs two transcendental calls per
/// multiply, which made a 60 s file take 13 s instead of 0.4 s.
type Polyphase = [[f64; TP_TAPS]; TP_OVERSAMPLE];

fn polyphase_table() -> Polyphase {
    let mut table = [[0.0f64; TP_TAPS]; TP_OVERSAMPLE];
    for (p, phase) in table.iter_mut().enumerate().skip(1) {
        let frac = p as f64 / TP_OVERSAMPLE as f64;
        let mut sum = 0.0;
        for (k, coeff) in phase.iter_mut().enumerate() {
            let w = tp_kernel(frac - (k as i64 - TP_HALF_TAPS as i64) as f64);
            *coeff = w;
            sum += w;
        }
        if sum.abs() > 1e-12 {
            for coeff in phase.iter_mut() {
                *coeff /= sum;
            }
        }
    }
    table
}

fn sinc(u: f64) -> f64 {
    if u.abs() < 1e-9 {
        1.0
    } else {
        let p = PI * u;
        p.sin() / p
    }
}

/// Hann-tapered sinc kernel; `u` is the distance from the interpolation point
/// to the source sample, in samples.
fn tp_kernel(u: f64) -> f64 {
    let half = TP_HALF_TAPS as f64;
    if u.abs() >= half {
        return 0.0;
    }
    sinc(u) * 0.5 * (1.0 + (PI * u / half).cos())
}

/// Reconstruct the band-limited value one phase away from sample `base`.
/// Edge taps that fall outside the buffer are dropped and the remaining
/// weights re-normalised, so the first/last samples stay DC-correct.
fn interpolate_phase(x: &[f32], base: i64, phase: &[f64; TP_TAPS]) -> f64 {
    let mut acc = 0.0;
    let mut wsum = 0.0;
    for (k, &w) in phase.iter().enumerate() {
        let idx = base + k as i64 - TP_HALF_TAPS as i64;
        if idx < 0 || idx as usize >= x.len() {
            continue;
        }
        acc += x[idx as usize] as f64 * w;
        wsum += w;
    }
    if wsum.abs() > 1e-12 {
        acc / wsum
    } else {
        0.0
    }
}

/// Reconstruct at arbitrary fractional position (verification helper: the
/// gating test checks the table path against a direct evaluation).
#[cfg(test)]
fn interpolate(x: &[f32], t: f64) -> f64 {
    let base = t.floor();
    let frac = t - base;
    let mut acc = 0.0;
    let mut wsum = 0.0;
    for k in -(TP_HALF_TAPS as i64)..=(TP_HALF_TAPS as i64) {
        let idx = base as i64 + k;
        if idx < 0 || idx as usize >= x.len() {
            continue;
        }
        let w = tp_kernel(frac - k as f64);
        acc += x[idx as usize] as f64 * w;
        wsum += w;
    }
    if wsum.abs() > 1e-12 {
        acc / wsum
    } else {
        0.0
    }
}

fn db(x: f64) -> f64 {
    if x > 0.0 {
        20.0 * x.log10()
    } else {
        f64::NEG_INFINITY
    }
}

/// 4× oversampled true peak.
///
/// Only intervals whose two endpoints reach half the channel's sample peak are
/// interpolated: a band-limited reconstruction cannot overshoot more than a few
/// dB above its local samples, so this gate cannot hide a true peak while it
/// keeps quiet passages (and long silent stretches) cheap. The ungated path is
/// pinned by `gating_matches_full_interpolation`.
pub fn true_peak(channels: &[Vec<f32>]) -> TruePeak {
    true_peak_with_gate(channels, 0.5)
}

/// `gate_ratio == 0.0` disables the early-out and interpolates every interval
/// (used by `gating_matches_full_interpolation` to prove the gate is exact).
fn true_peak_with_gate(channels: &[Vec<f32>], gate_ratio: f64) -> TruePeak {
    let table = polyphase_table();
    let mut channel_dbtp = Vec::with_capacity(channels.len());
    let mut interpolated_samples = 0usize;
    for ch in channels {
        let sample_peak = ch.iter().fold(0.0f32, |m, s| m.max(s.abs())) as f64;
        let mut best = sample_peak;
        if sample_peak > 0.0 {
            let gate = sample_peak * gate_ratio;
            for i in 0..ch.len().saturating_sub(1) {
                let a = ch[i].abs() as f64;
                let b = ch[i + 1].abs() as f64;
                if a.max(b) < gate {
                    continue;
                }
                interpolated_samples += 1;
                // Interior samples use the full tap window directly: the table
                // is normalised per phase, so no re-normalisation (and no
                // division) is needed. Only the first/last `half` samples take
                // the clipped-edge path.
                let half = TP_HALF_TAPS as i64;
                if i as i64 >= half && (i as i64) + half < ch.len() as i64 {
                    let span = &ch[(i as i64 - half) as usize..=(i as i64 + half) as usize];
                    for phase in table.iter().skip(1) {
                        let mut acc = 0.0;
                        for (k, &w) in phase.iter().enumerate() {
                            acc += span[k] as f64 * w;
                        }
                        let v = acc.abs();
                        if v > best {
                            best = v;
                        }
                    }
                    continue;
                }
                for phase in table.iter().skip(1) {
                    let v = interpolate_phase(ch, i as i64, phase).abs();
                    if v > best {
                        best = v;
                    }
                }
            }
        }
        channel_dbtp.push(db(best));
    }
    TruePeak {
        peak_dbtp: channel_dbtp
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max),
        channel_dbtp,
        interpolated_samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn sine(frames: usize, hz: f64, amp: f64) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                let t = i as f64 / SR as f64;
                (2.0 * PI * hz * t).sin() as f32 * amp as f32
            })
            .collect()
    }

    /// The derivation must reproduce the BS.1770-4 Annex 1 table exactly at
    /// 48 kHz — that table is the specification other meters are checked
    /// against, and it is the only rate it is published for.
    #[test]
    fn k_weighting_matches_published_48k_coefficients() {
        let [shelf, hp] = k_weighting(48_000.0);
        assert!((shelf.b0 - 1.53512485958697).abs() < 1e-9, "{shelf:?}");
        assert!((shelf.b1 - -2.69169618940638).abs() < 1e-9);
        assert!((shelf.b2 - 1.19839281085285).abs() < 1e-9);
        assert!((shelf.a1 - -1.69065929318241).abs() < 1e-9);
        assert!((shelf.a2 - 0.73248077421585).abs() < 1e-9);
        // Stage 2 is published normalised as b = [1, -2, 1] with the gain in a0.
        assert!((hp.b1 / hp.b0 + 2.0).abs() < 1e-12);
        assert!((hp.b2 / hp.b0 - 1.0).abs() < 1e-12);
        assert!((hp.a1 - -1.99004745483398).abs() < 1e-9, "{hp:?}");
        assert!((hp.a2 - 0.99007225036621).abs() < 1e-9);
    }

    #[test]
    fn k_weighting_is_flat_at_1khz_and_boosted_high() {
        let [shelf, hp] = k_weighting(48_000.0);
        let gain_1k = shelf.magnitude_at(1000.0, 48_000.0) * hp.magnitude_at(1000.0, 48_000.0);
        assert!(
            (20.0 * gain_1k.log10()).abs() < 1.0,
            "K-weighting must be ≈0 dB at 1 kHz, got {:.2} dB",
            20.0 * gain_1k.log10()
        );
        let gain_10k = shelf.magnitude_at(10_000.0, 48_000.0) * hp.magnitude_at(10_000.0, 48_000.0);
        assert!(
            20.0 * gain_10k.log10() > 3.5,
            "the shelf must lift 10 kHz by ~4 dB, got {:.2}",
            20.0 * gain_10k.log10()
        );
        // The high-pass kills DC.
        assert!(hp.magnitude_at(1.0, 48_000.0) < 0.01);
    }

    /// End-to-end numeric check: measured LUFS must equal the analytic value
    /// computed from the filter's own magnitude response at 1 kHz.
    #[test]
    fn stereo_1khz_tone_matches_the_analytic_loudness() {
        let seconds = 5.0;
        let frames = (SR as f64 * seconds) as usize;
        let amp = 0.1; // -20 dBFS
        let left = sine(frames, 1000.0, amp);
        let right = left.clone();

        let [shelf, hp] = k_weighting(SR as f64);
        let gain = shelf.magnitude_at(1000.0, SR as f64) * hp.magnitude_at(1000.0, SR as f64);
        let per_channel_ms = (amp / 2f64.sqrt() * gain).powi(2);
        let expected = LOUDNESS_OFFSET + 10.0 * (2.0 * per_channel_ms).log10();

        let l = measure_loudness(&[left, right], frames, SR);
        assert!(
            (l.integrated_lufs - expected).abs() < 0.3,
            "integrated {:.2} LUFS, analytic {expected:.2}",
            l.integrated_lufs
        );
        assert!((l.momentary_lufs - l.integrated_lufs).abs() < 0.1);
        assert!((l.short_term_lufs - l.integrated_lufs).abs() < 0.1);
        assert!(
            (-21.5..=-19.5).contains(&l.integrated_lufs),
            "a -20 dBFS stereo tone must land near -20 LUFS, got {:.2}",
            l.integrated_lufs
        );
        assert!(
            l.loudness_range_lu < 0.01,
            "a steady tone has no range, got {}",
            l.loudness_range_lu
        );
    }

    #[test]
    fn silence_is_negative_infinity_and_gates_out() {
        let frames = SR as usize;
        let l = measure_loudness(&[vec![0.0; frames], vec![0.0; frames]], frames, SR);
        assert!(l.integrated_lufs.is_infinite() && l.integrated_lufs < 0.0);
        assert_eq!(0, l.gated_blocks);
        assert!(l.total_blocks > 0, "blocks are still enumerated");
    }

    #[test]
    fn very_short_source_uses_one_partial_block() {
        let frames = 4800; // 100 ms
        let l = measure_loudness(&[sine(frames, 1000.0, 0.5)], frames, SR);
        assert!(l.short_source);
        assert_eq!(1, l.total_blocks);
        assert!(l.momentary_lufs.is_finite());
    }

    /// The relative gate must exclude a much quieter section, so integrated
    /// loudness follows the programme level rather than the average.
    #[test]
    fn integrated_gates_out_the_quiet_section() {
        let frames = SR as usize * 4;
        let mut data = sine(frames / 2, 1000.0, 0.1);
        data.extend(sine(frames / 2, 1000.0, 0.001)); // -60 dBFS
        let l = measure_loudness(&[data.clone()], frames, SR);
        let loud_only = measure_loudness(&[sine(frames / 2, 1000.0, 0.1)], frames / 2, SR);
        assert!(
            (l.integrated_lufs - loud_only.integrated_lufs).abs() < 0.5,
            "quiet half must be gated out: {:.2} vs {:.2}",
            l.integrated_lufs,
            loud_only.integrated_lufs
        );
        assert!(l.gated_blocks < l.total_blocks);
    }

    /// LRA is the 10–95 percentile spread of gated short-term values: a 15 LU
    /// level change must show up as roughly 15 LU of range.
    #[test]
    fn loudness_range_reports_a_level_change_inside_the_gate() {
        let frames = SR as usize * 16;
        let mut data = sine(frames / 2, 1000.0, 0.1); // -20 dBFS
        data.extend(sine(frames / 2, 1000.0, 0.0178)); // -35 dBFS
        let l = measure_loudness(&[data], frames, SR);
        assert!(
            (l.loudness_range_lu - 15.0).abs() < 3.0,
            "expected ~15 LU range, got {:.2}",
            l.loudness_range_lu
        );
    }

    #[test]
    fn short_term_follows_the_recent_level_more_than_integrated() {
        // 8 s at -17 dBFS then 4 s at -9 dBFS. Both sections stay inside the
        // 10 LU relative gate, so integrated averages them while the trailing
        // 3 s short-term window only sees the loud tail.
        let quiet = sine(SR as usize * 8, 1000.0, 0.2);
        let loud = sine(SR as usize * 4, 1000.0, 0.5);
        let mut data = quiet;
        data.extend(loud);
        let frames = data.len();
        let l = measure_loudness(&[data], frames, SR);
        assert!(
            l.short_term_lufs > l.integrated_lufs + 3.0,
            "short-term {:.1} must follow the loud tail above integrated {:.1}",
            l.short_term_lufs,
            l.integrated_lufs
        );
    }

    #[test]
    fn true_peak_never_reads_below_the_sample_peak() {
        let data = sine(4096, 997.0, 0.9);
        let sample_peak = data.iter().fold(0.0f32, |m, s| m.max(s.abs())) as f64;
        let tp = true_peak(&[data]);
        assert!(tp.peak_dbtp >= db(sample_peak) - 1e-9);
    }

    /// The inter-sample-peak fixture: a quarter-rate sine at 45° phase has
    /// samples at ±0.707·A but an actual peak of A. Linear interpolation (the
    /// historical TS "true peak") cannot see this; true reconstruction must.
    #[test]
    fn true_peak_detects_an_inter_sample_peak() {
        let frames = 4800;
        let amp = 0.5;
        let data: Vec<f32> = (0..frames)
            .map(|i| {
                let t = i as f64 / SR as f64;
                ((2.0 * PI * 12_000.0 * t) + PI / 4.0).sin() as f32 * amp as f32
            })
            .collect();
        let sample_peak = data.iter().fold(0.0f32, |m, s| m.max(s.abs())) as f64;
        let tp = true_peak(&[data]);
        let overshoot_db = tp.peak_dbtp - db(sample_peak);
        assert!(
            (overshoot_db - 3.01).abs() < 0.4,
            "expected a 3.01 dB inter-sample overshoot, got {overshoot_db:.2} dB \
             (sample {:.2} dBFS, TP {:.2} dBTP)",
            db(sample_peak),
            tp.peak_dbtp
        );
        assert!(
            tp.peak_dbtp < 0.0 && tp.peak_dbtp > -6.5,
            "true peak must sit just under 0 dBTP: {:.2}",
            tp.peak_dbtp
        );
        assert!(tp.interpolated_samples > 0);
    }

    /// The interpolation gate must not change the answer, only the cost.
    #[test]
    fn gating_matches_full_interpolation() {
        // Quiet lead-in (below half the peak) plus a loud 11 kHz burst: the
        // gate must skip the quiet interval and still report the same peak.
        let mut data = sine(2048, 11_000.0, 0.02);
        data.extend(sine(2048, 11_000.0, 0.8));
        let gated = true_peak(&[data.clone()]);
        let ungated = true_peak_with_gate(&[data.clone()], 0.0);
        assert_eq!(gated.peak_dbtp, ungated.peak_dbtp);
        assert!(ungated.interpolated_samples > gated.interpolated_samples);
        let mut full = 0.0f64;
        for i in 0..data.len() - 1 {
            for p in 1..TP_OVERSAMPLE {
                let t = i as f64 + p as f64 / TP_OVERSAMPLE as f64;
                full = full.max(interpolate(&data, t).abs());
            }
        }
        let sample_peak = data.iter().fold(0.0f32, |m, s| m.max(s.abs())) as f64;
        assert!((gated.peak_dbtp - db(full.max(sample_peak))).abs() < 1e-6);
    }

    #[test]
    fn true_peak_of_silence_is_negative_infinity() {
        let tp = true_peak(&[vec![0.0; 128]]);
        assert!(tp.peak_dbtp.is_infinite() && tp.peak_dbtp < 0.0);
        assert_eq!(0, tp.interpolated_samples);
    }

    #[test]
    fn channel_weights_follow_bs1770() {
        assert_eq!(vec![1.0], channel_weights(1));
        assert_eq!(vec![1.0, 1.0], channel_weights(2));
        assert_eq!(0.0, channel_weights(6)[3], "LFE is excluded");
        assert_eq!(1.41, channel_weights(6)[4]);
    }
}
