//! Log-frequency spectrogram tiles for the timeline. Samples remain native.
use rustfft::{num_complex::Complex, FftPlanner};

/// Quantized [-95, 0] dB values, column-major, with high frequencies at the top.
/// Each start is a frame offset into the interleaved input.
pub fn columns(
    samples: &[f32],
    channels: usize,
    sample_rate: u32,
    starts: &[usize],
    fft_size: usize,
    rows: usize,
) -> Vec<u8> {
    if channels == 0 || sample_rate == 0 || rows == 0
        || !matches!(fft_size, 1024 | 2048 | 4096 | 8192)
    {
        return Vec::new();
    }
    let frames = samples.len() / channels;
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(fft_size);
    let window: Vec<f32> = (0..fft_size)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / fft_size as f32).cos())
        .collect();
    let bins: Vec<Option<usize>> = (0..rows)
        .map(|y| {
            let frequency = 20.0 * (16000.0_f64 / 20.0).powf(1.0 - y as f64 / rows as f64);
            if frequency > f64::from(sample_rate) / 2.0 {
                None
            } else {
                let bin = (frequency * fft_size as f64 / f64::from(sample_rate)) as usize;
                Some(bin.min(fft_size / 2 - 1))
            }
        })
        .collect();
    let mut input = vec![Complex::new(0.0_f32, 0.0); fft_size];
    let mut out = Vec::with_capacity(starts.len().saturating_mul(rows));
    for &start in starts {
        for (i, value) in input.iter_mut().enumerate() {
            let frame = start.saturating_add(i);
            let mono = if frame < frames {
                let offset = frame * channels;
                samples[offset..offset + channels].iter().sum::<f32>() / channels as f32
            } else {
                0.0
            };
            *value = Complex::new(mono * window[i], 0.0);
        }
        fft.process(&mut input);
        for bin in &bins {
            let db = bin.map_or(-95.0, |i| {
                (20.0 * input[i].norm().max(1e-9).log10()).clamp(-95.0, 0.0)
            });
            out.push(((db + 95.0) * (255.0 / 95.0)).round() as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_and_tone_have_expected_shape_and_energy() {
        let silent = columns(&vec![0.0; 2048], 2, 48_000, &[0, 500], 1024, 64);
        assert_eq!(silent.len(), 128);
        assert!(silent.iter().all(|&v| v == 0));
        let tone: Vec<f32> = (0..2048)
            .map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / 48_000.0).sin() * 0.01)
            .collect();
        let result = columns(&tone, 1, 48_000, &[0], 1024, 64);
        assert!(result.iter().any(|&v| v > 100));
        assert!(columns(&tone, 1, 48_000, &[0], 1000, 64).is_empty());
    }
}
