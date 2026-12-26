//! Bounded device-rate conversion for devices that cannot open at the session rate.
//! State belongs to one device callback and is discarded on a plan generation change.

use crate::pcm_ring::PcmRing;

const PHASES: usize = 256;
const MAX_RADIUS: usize = 96;

pub(crate) struct DeviceResampler {
    device_rate: u64,
    input_rate: u64,
    generation: Option<u64>,
    phase: u64,
    advance_remainder: u64,
    current: Option<([f32; 2], u64)>,
    radius: usize,
    coefficients: Box<[f32]>,
    history: [[f32; 2]; MAX_RADIUS],
    history_next: usize,
    history_count: usize,
}

impl DeviceResampler {
    pub(crate) fn new(input_rate: u32, device_rate: u32) -> Self {
        assert!(input_rate > 0 && device_rate > 0);
        // Coefficients are built on the device-opening thread. A fixed-size
        // history and a bounded polyphase filter keep the callback allocation-free.
        let ratio = f64::from(input_rate) / f64::from(device_rate);
        let radius = (16.0 * ratio.max(1.0)).ceil() as usize;
        assert!(radius <= MAX_RADIUS);
        let cutoff = (1.0 / ratio).min(1.0) * 0.95;
        let mut coefficients = Vec::with_capacity(PHASES * 2 * radius);
        for phase in 0..PHASES {
            let fraction = phase as f64 / PHASES as f64;
            let start = coefficients.len();
            let mut sum = 0.0;
            for tap in 0..2 * radius {
                let distance = tap as f64 + 1.0 - radius as f64 - fraction;
                let x = distance / radius as f64;
                let window = if x.abs() >= 1.0 {
                    0.0
                } else {
                    0.35875
                        + 0.48829 * (std::f64::consts::PI * x).cos()
                        + 0.14128 * (2.0 * std::f64::consts::PI * x).cos()
                        + 0.01168 * (3.0 * std::f64::consts::PI * x).cos()
                };
                let z = std::f64::consts::PI * cutoff * distance;
                let weight = cutoff * if z.abs() < 1e-12 { 1.0 } else { z.sin() / z } * window;
                coefficients.push(weight as f32);
                sum += weight;
            }
            for weight in &mut coefficients[start..] {
                *weight /= sum as f32;
            }
        }
        Self {
            device_rate: u64::from(device_rate),
            input_rate: u64::from(input_rate),
            generation: None,
            phase: 0,
            advance_remainder: 0,
            current: None,
            radius,
            coefficients: coefficients.into_boxed_slice(),
            history: [[0.0; 2]; MAX_RADIUS],
            history_next: 0,
            history_count: 0,
        }
    }

    pub(crate) fn held_frames(&self, generation: u64) -> u64 {
        u64::from(self.generation == Some(generation) && self.current.is_some())
    }

    /// Produce one device frame and its source advance in 1/256 session frames.
    /// No allocation or waiting is possible. The device configuration limits the
    /// maximum number of input frames traversed per call.
    pub(crate) fn next(&mut self, ring: &PcmRing, generation: u64) -> Option<([f32; 2], u64)> {
        if self.generation != Some(generation) {
            self.generation = Some(generation);
            self.phase = 0;
            self.advance_remainder = 0;
            self.current = None;
            self.history_next = 0;
            self.history_count = 0;
        }
        if self.current.is_none() {
            self.current = ring.read_frame_with_rate();
        }
        let (sample, _) = self.current?;
        let crossings = (self.phase + self.input_rate) / self.device_rate;
        let ends_on_boundary = (self.phase + self.input_rate) % self.device_rate == 0;
        let required = if ends_on_boundary {
            crossings.saturating_sub(1)
        } else {
            crossings
        };
        if ring.occupancy_frames() < required {
            return None;
        }
        let phase = (self.phase * PHASES as u64 / self.device_rate) as usize;
        let taps = 2 * self.radius;
        let weights = &self.coefficients[phase * taps..(phase + 1) * taps];
        let mut output = [0.0f32; 2];
        let mut last = sample;
        let mut future_available = true;
        for (tap, &weight) in weights.iter().enumerate() {
            let offset = tap as isize + 1 - self.radius as isize;
            let frame = if offset < 0 {
                let lag = (-offset as usize).min(self.history_count);
                if lag == 0 {
                    sample
                } else {
                    self.history[(self.history_next + MAX_RADIUS - lag) % MAX_RADIUS]
                }
            } else if offset == 0 {
                sample
            } else {
                if future_available {
                    match ring.peek_frame_at(offset as usize - 1) {
                        Some(frame) => last = frame,
                        None => future_available = false,
                    }
                }
                last
            };
            output[0] += frame[0] * weight;
            output[1] += frame[1] * weight;
        }
        let mut remaining = self.input_rate;
        let mut advance = self.advance_remainder;
        while remaining > 0 {
            let (frame, rate) = self.current?;
            let step = remaining.min(self.device_rate - self.phase);
            advance += rate * step;
            self.phase += step;
            remaining -= step;
            if self.phase == self.device_rate {
                self.phase = 0;
                self.history[self.history_next] = frame;
                self.history_next = (self.history_next + 1) % MAX_RADIUS;
                self.history_count = (self.history_count + 1).min(MAX_RADIUS);
                self.current = ring.read_frame_with_rate();
            }
        }
        self.advance_remainder = advance % self.device_rate;
        Some((output, advance / self.device_rate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_rate_and_preserves_exact_source_advance() {
        let ring = PcmRing::new(256);
        let mut pcm = Vec::new();
        for i in 0..200 {
            pcm.extend([i as f32, i as f32]);
        }
        ring.write_block_at_rate(&pcm, 512);
        let mut converter = DeviceResampler::new(48_000, 44_100);
        let mut advance = 0;
        for i in 0..90 {
            let (frame, delta) = converter.next(&ring, 1).unwrap();
            if i > 32 {
                assert!((frame[0] - i as f32 * 48_000.0 / 44_100.0).abs() < 0.01);
            }
            advance += delta;
        }
        assert_eq!(advance, 90 * 48_000 * 512 / 44_100);
    }

    #[test]
    fn generation_change_discards_held_sample_and_fraction() {
        let ring = PcmRing::new(8);
        ring.write_block(&[1.0; 8]);
        let mut converter = DeviceResampler::new(48_000, 96_000);
        assert!((converter.next(&ring, 1).unwrap().0[0] - 1.0).abs() < 1e-5);
        ring.flush();
        ring.write_block(&[9.0; 8]);
        assert!((converter.next(&ring, 2).unwrap().0[0] - 9.0).abs() < 1e-5);
        assert!((converter.next(&ring, 2).unwrap().0[0] - 9.0).abs() < 1e-5);
    }

    #[test]
    fn downsampling_rejects_frequencies_above_device_nyquist() {
        fn rms(frequency: f64) -> f64 {
            let ring = PcmRing::new(4096);
            let pcm: Vec<_> = (0..4096)
                .flat_map(|i| {
                    let sample =
                        (std::f64::consts::TAU * frequency * i as f64 / 48_000.0).sin() as f32;
                    [sample, sample]
                })
                .collect();
            ring.write_block(&pcm);
            let mut converter = DeviceResampler::new(48_000, 24_000);
            let energy: f64 = (0..1800)
                .filter_map(|i| {
                    let (sample, _) = converter.next(&ring, 1).unwrap();
                    (i >= 64).then_some(f64::from(sample[0]).powi(2))
                })
                .sum();
            (energy / (1800 - 64) as f64).sqrt()
        }
        assert!(rms(1_000.0) > 0.69);
        assert!(rms(18_000.0) < 0.005);
    }
}
