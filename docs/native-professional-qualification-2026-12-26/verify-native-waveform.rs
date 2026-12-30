// Compare native per-channel waveform buckets with independently generated PCM.
use ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform;
use std::path::Path;

fn sample(n: usize) -> [i16; 2] {
    if n % 997 == 0 { return [i16::MIN, i16::MAX]; }
    let v = if n % 97 == 0 { 24000 } else { ((n * 137 % 16001) as i32 - 8000) as i16 };
    [v, -v]
}

fn fixture(path: &Path, rate: u32, frames: usize) {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + frames as u32 * 4).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(frames as u32 * 4).to_le_bytes());
    for n in 0..frames {
        for v in sample(n) { bytes.extend_from_slice(&v.to_le_bytes()); }
    }
    std::fs::write(path, bytes).unwrap();
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new fixture directory"));
    std::fs::create_dir(&dir).unwrap();
    for rate in [44_100u32, 48_000] {
        let path = dir.join(format!("anti-phase-{rate}.wav"));
        fixture(&path, rate, rate as usize);
        let start = 1234usize;
        let end = 10007usize;
        let level = decode_range_to_channel_waveform(
            &path, start as f64 / rate as f64, end as f64 / rate as f64, 1000, &|| false,
        ).unwrap();
        assert_eq!(level.source_start_frame, start as u64);
        assert_eq!(level.sample_rate, rate);
        assert_eq!(level.channels, 2);
        let width = (rate as f64 / 1000.0).round() as usize;
        assert_eq!(level.frames_per_bucket, width as u64);
        let mut max_extrema_error = 0.0_f32;
        let mut max_rms_error = 0.0_f32;
        let mut max_pcm_reference_difference = 0.0_f32;
        let mut min_observed = 0.0_f32;
        let mut cursor = start;
        for bucket in &level.buckets {
            let count = width.min(end - cursor);
            assert!(count > 0);
            for channel in 0..2 {
                let values: Vec<f32> = (cursor..cursor + count)
                    .map(|n| sample(n)[channel] as f32 / 32767.0).collect();
                let min = values.iter().copied().reduce(f32::min).unwrap();
                let max = values.iter().copied().reduce(f32::max).unwrap();
                let rms = (values.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / count as f64).sqrt() as f32;
                assert_eq!(bucket[channel].sample_frames, count as u64);
                max_extrema_error = max_extrema_error.max((bucket[channel].min-min).abs()).max((bucket[channel].max-max).abs());
                max_rms_error = max_rms_error.max((bucket[channel].rms()-rms).abs());
                min_observed = min_observed.min(bucket[channel].min);
                for n in cursor..cursor + count {
                    max_pcm_reference_difference = max_pcm_reference_difference.max(
                        (sample(n)[channel] as f32 / 32767.0 - sample(n)[channel] as f32 / 32768.0).abs()
                    );
                }
            }
            cursor += count;
        }
        assert_eq!(cursor, end);
        println!("rate={rate} source_start={} frames={} width={width} buckets={} extrema_error={max_extrema_error:.9} rms_error={max_rms_error:.9} pcm_reference_difference={max_pcm_reference_difference:.9} min_observed={min_observed:.9}",
            level.source_start_frame, end-start, level.buckets.len());
        assert!(max_extrema_error < 0.00001 && max_rms_error < 0.00001);
        assert!(decode_range_to_channel_waveform(&path, 0.0, 0.1, 1000, &|| true).is_err());

        // The decoder issues a second bounded request after 32 seconds.
        let long_path = dir.join(format!("long-{rate}.wav"));
        fixture(&long_path, rate, rate as usize * 33);
        let long_start = rate as usize / 8;
        let long_end = long_start + rate as usize * 32 + 91;
        let long = decode_range_to_channel_waveform(
            &long_path, long_start as f64 / rate as f64, long_end as f64 / rate as f64, 10, &|| false,
        ).unwrap();
        assert_eq!(long.source_start_frame, long_start as u64);
        let mut pos = long_start;
        let mut max_error = 0.0_f32;
        for bucket in &long.buckets {
            let count = (long.frames_per_bucket as usize).min(long_end - pos);
            assert!(count > 0);
            for channel in 0..2 {
                let mut min = f32::INFINITY;
                let mut max = f32::NEG_INFINITY;
                let mut energy = 0.0_f64;
                for n in pos..pos + count {
                    let value = sample(n)[channel] as f32 / 32767.0;
                    min = min.min(value);
                    max = max.max(value);
                    energy += f64::from(value).powi(2);
                }
                assert_eq!(bucket[channel].sample_frames, count as u64);
                let rms = (energy / count as f64).sqrt() as f32;
                max_error = max_error.max((min - bucket[channel].min).abs())
                    .max((max - bucket[channel].max).abs()).max((rms - bucket[channel].rms()).abs());
            }
            pos += count;
        }
        println!("long_rate={rate} frames={} buckets={} max_error={max_error:.9}", pos-long_start, long.buckets.len());
        assert_eq!(pos, long_end);
        assert!(max_error < 0.00001);
    }
}
