//! FFT spectrum analysis.
//!
//! One short-time window of the (channel-averaged) signal, Hann-windowed and
//! transformed with the existing `ner_audio::dsp::fft` radix-2 routine. The
//! output is normalised for the window's coherent gain so a full-scale sine
//! reads 0 dBFS at its bin, which is the scale every UI graph already uses
//! (`AnalyserNode.getFloatFrequencyData` is in dB too, though its window and
//! averaging are implementation-defined — see `AnalysisNotes`).
//!
//! Deliberately stateless: the caller owns the persistent buffer, exactly like
//! the browser engine's per-clip buffers. `apply_smoothing` is provided so the
//! native result can be averaged across frames the way the analyser does
//! (`smoothingTimeConstant`), without the DSP crate keeping hidden state.

use serde::{Deserialize, Serialize};

use crate::dsp::fft;

/// Magnitude spectrum in dBFS, one entry per bin `0..=fft_size/2`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spectrum {
    pub fft_size: usize,
    pub bin_count: usize,
    pub bin_hz: f64,
    /// Window start in seconds, after clamping/zero-padding.
    pub start_sec: f64,
    /// True when the source was shorter than `fft_size` and got zero-padded.
    pub zero_padded: bool,
    pub magnitude_db: Vec<f32>,
}

impl Spectrum {
    pub fn bin_hz_at(&self, index: usize) -> f64 {
        index as f64 * self.bin_hz
    }

    /// Loudest bin and its dB value. `None` for an empty spectrum.
    pub fn dominant(&self) -> Option<(f64, f32)> {
        let (idx, &db) = self
            .magnitude_db
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))?;
        Some((self.bin_hz_at(idx), db))
    }
}

/// Periodic Hann window (`2πi/N`), the standard choice for short-time FFT.
pub fn hann(len: usize) -> Vec<f32> {
    if len <= 1 {
        return vec![1.0; len];
    }
    (0..len)
        .map(|i| {
            let x = 2.0 * std::f64::consts::PI * i as f64 / len as f64;
            (0.5 - 0.5 * x.cos()) as f32
        })
        .collect()
}

/// True when `n` is a usable radix-2 length.
pub fn is_power_of_two(n: usize) -> bool {
    n >= 2 && n.is_power_of_two()
}

/// Analyse one window starting at `start_frame` (clamped into the source).
///
/// `fft_size` must be a power of two; anything else yields `None` (the caller
/// sees a typed absence rather than a silently wrong spectrum).
pub fn spectrum_at(
    channels: &[Vec<f32>],
    frames: usize,
    sample_rate: u32,
    start_frame: usize,
    fft_size: usize,
) -> Option<Spectrum> {
    if channels.is_empty() || fft_size == 0 || !is_power_of_two(fft_size) {
        return None;
    }
    let max_start = frames.saturating_sub(fft_size);
    let start = start_frame.min(max_start);
    let zero_padded = frames < fft_size;

    let mono = mono_window(channels, frames, start, fft_size);
    let window = hann(fft_size);
    let coherent_gain: f64 = window.iter().map(|w| *w as f64).sum();

    let mut re = vec![0.0f32; fft_size];
    let mut im = vec![0.0f32; fft_size];
    for i in 0..fft_size {
        re[i] = mono[i] * window[i];
    }
    fft(&mut re, &mut im, false);

    let bin_count = fft_size / 2 + 1;
    let mut magnitude_db = Vec::with_capacity(bin_count);
    for k in 0..bin_count {
        let mag = (re[k] as f64).hypot(im[k] as f64);
        // Full-scale sine ⇒ 0 dB: |X[k]| = cos_gain·N/4, double it, divide by
        // the window sum (cos_gain·N).
        let scale = if k == 0 || k == bin_count - 1 {
            1.0
        } else {
            2.0
        };
        let amplitude = scale * mag / coherent_gain.max(1e-12);
        magnitude_db.push(if amplitude > 0.0 {
            (20.0 * amplitude.log10()) as f32
        } else {
            -160.0
        });
    }

    Some(Spectrum {
        fft_size,
        bin_count,
        bin_hz: sample_rate as f64 / fft_size as f64,
        start_sec: start as f64 / sample_rate.max(1) as f64,
        zero_padded,
        magnitude_db,
    })
}

/// Spectrum of the window centred on `position_sec` (clamped into the source).
pub fn spectrum_at_sec(
    channels: &[Vec<f32>],
    frames: usize,
    sample_rate: u32,
    position_sec: f64,
    fft_size: usize,
) -> Option<Spectrum> {
    let centre = (position_sec.max(0.0) * sample_rate.max(1) as f64) as usize;
    let start = centre.saturating_sub(fft_size / 2);
    spectrum_at(channels, frames, sample_rate, start, fft_size)
}

/// Channel-averaged window, zero-padded past the end.
fn mono_window(channels: &[Vec<f32>], frames: usize, start: usize, len: usize) -> Vec<f32> {
    let n = channels.len().max(1) as f32;
    let mut out = vec![0.0f32; len];
    for (i, slot) in out.iter_mut().enumerate() {
        let frame = start + i;
        if frame >= frames {
            break;
        }
        let mut acc = 0.0f32;
        for ch in channels {
            acc += ch.get(frame).copied().unwrap_or(0.0);
        }
        *slot = acc / n;
    }
    out
}

/// One-pole smoothing across frames: `out = prev·k + cur·(1-k)`.
///
/// `k = 0` is "no smoothing" (fresh every frame), `k → 1` holds the previous
/// frame. Mirrors the analyser's `smoothingTimeConstant` semantics so a native
/// frame sequence can be fed to the existing graph renderers unchanged.
pub fn apply_smoothing(previous: &[f32], current: &[f32], k: f32) -> Vec<f32> {
    let k = k.clamp(0.0, 1.0);
    current
        .iter()
        .enumerate()
        .map(|(i, cur)| {
            let prev = previous.get(i).copied().unwrap_or(*cur);
            prev * k + cur * (1.0 - k)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const SR: u32 = 48_000;

    fn sine(frames: usize, hz: f64, amp: f32) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                let t = i as f64 / SR as f64;
                (2.0 * PI * hz * t).sin() as f32 * amp
            })
            .collect()
    }

    /// A sinusoid exactly on FFT bin `bin`: the only case where a windowed
    /// FFT reports the analytic amplitude without scalloping loss.
    fn bin_sine(frames: usize, fft_size: usize, bin: usize, amp: f32) -> Vec<f32> {
        sine(frames, bin as f64 * SR as f64 / fft_size as f64, amp)
    }

    #[test]
    fn full_scale_sine_reads_zero_dbfs_at_its_bin() {
        let fft_size = 4096;
        let data = bin_sine(fft_size * 4, fft_size, 85, 1.0);
        let s = spectrum_at(&[data], fft_size * 4, SR, 0, fft_size).expect("spectrum");
        let (hz, db) = s.dominant().expect("dominant bin");
        // bin 85 → 85 × 48000/4096 = 996.09 Hz.
        assert!((hz - 996.09375).abs() < 1e-6, "dominant bin {hz} Hz");
        assert!(
            db.abs() < 0.05,
            "a bin-centred full-scale sine must read 0 dBFS, got {db}"
        );
    }

    #[test]
    fn off_bin_sine_shows_hann_scalloping_loss() {
        // 1000 Hz is 0.33 bins off the nearest bin: Hann scalloping costs at
        // most 1.42 dB, so the peak must stay within that of 0 dBFS.
        let fft_size = 4096;
        let data = sine(fft_size, 1000.0, 1.0);
        let s = spectrum_at(&[data], fft_size, SR, 0, fft_size).expect("spectrum");
        let (_, db) = s.dominant().expect("dominant");
        assert!((-1.5..=0.05).contains(&db), "scalloping window violated: {db}");
    }

    #[test]
    fn half_scale_sine_reads_minus_six_db() {
        let fft_size = 2048;
        let data = bin_sine(fft_size, fft_size, 42, 0.5);
        let s = spectrum_at(&[data], fft_size, SR, 0, fft_size).expect("spectrum");
        let (_, db) = s.dominant().expect("dominant");
        assert!(
            (db + 6.0206).abs() < 0.05,
            "half amplitude must read −6.02 dBFS, got {db}"
        );
    }

    #[test]
    fn dc_offset_lands_in_bin_zero() {
        let fft_size = 1024;
        let data = vec![0.25f32; fft_size];
        let s = spectrum_at(&[data], fft_size, SR, 0, fft_size).expect("spectrum");
        assert!(
            (s.magnitude_db[0] + 12.0412).abs() < 0.2,
            "DC of 0.25 must be -12.04 dBFS, got {}",
            s.magnitude_db[0]
        );
        // Hann spreads a DC component into bins 0 and ±1, so bin 1 ties with
        // bin 0 at the same amplitude under the `2× non-DC` convention. The
        // requirement is that nothing BELOW DC is louder.
        let peak = s.magnitude_db.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            s.magnitude_db[0] >= peak - 1e-3,
            "DC must be the loudest bin, got {} vs {peak}",
            s.magnitude_db[0]
        );
    }

    #[test]
    fn silence_sits_at_the_floor() {
        let s = spectrum_at(&[vec![0.0; 256]], 256, SR, 0, 256).expect("spectrum");
        assert!(s.magnitude_db.iter().all(|&db| db <= -159.0));
    }

    #[test]
    fn window_is_clamped_into_the_source() {
        let data = sine(1000, 500.0, 0.5);
        let s = spectrum_at(&[data], 1000, SR, 99_999, 512).expect("spectrum");
        // max_start = 1000 - 512 = 488 frames.
        assert!((s.start_sec - 488.0 / SR as f64).abs() < 1e-9);
        assert!(!s.zero_padded);
    }

    #[test]
    fn short_source_is_zero_padded_and_flagged() {
        let data = sine(300, 1000.0, 1.0);
        let s = spectrum_at(&[data], 300, SR, 0, 1024).expect("spectrum");
        assert!(s.zero_padded);
        assert_eq!(1024 / 2 + 1, s.bin_count);
    }

    #[test]
    fn rejects_non_power_of_two_sizes() {
        assert!(spectrum_at(&[vec![0.1; 64]], 64, SR, 0, 1000).is_none());
        assert!(spectrum_at(&[vec![0.1; 64]], 64, SR, 0, 0).is_none());
        assert!(is_power_of_two(1024) && !is_power_of_two(1023));
    }

    #[test]
    fn channel_average_cancels_opposite_phase() {
        let fft_size = 512;
        let a = sine(fft_size, 1000.0, 0.5);
        let b: Vec<f32> = a.iter().map(|s| -s).collect();
        let s = spectrum_at(&[a, b], fft_size, SR, 0, fft_size).expect("spectrum");
        assert!(
            s.dominant().expect("dominant").1 < -150.0,
            "opposite-phase channels average to silence"
        );
    }

    #[test]
    fn smoothing_moves_toward_the_current_frame() {
        let prev = [0.0f32, 10.0, 20.0];
        let cur = [10.0f32, 10.0, 0.0];
        let half = apply_smoothing(&prev, &cur, 0.5);
        assert_eq!(vec![5.0, 10.0, 10.0], half);
        assert_eq!(cur.to_vec(), apply_smoothing(&prev, &cur, 0.0));
        assert_eq!(prev.to_vec(), apply_smoothing(&prev, &cur, 1.0));
    }
}
