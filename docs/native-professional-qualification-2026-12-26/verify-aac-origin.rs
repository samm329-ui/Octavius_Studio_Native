use ner_audio::{AudioDecoderPolicy, AudioMixer};
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let mixer = AudioMixer::new(48_000, 2);
    for (stream, rate) in [(0, 44_100usize), (1, 48_000usize)] {
        let reference = std::fs::read(root.join(format!("reference-{stream}.f32"))).unwrap();
        let reference: Vec<f32> = reference.chunks_exact(4)
            .map(|v| f32::from_le_bytes(v.try_into().unwrap())).collect();
        for policy in [AudioDecoderPolicy::Auto, AudioDecoderPolicy::FfmpegOnly] {
            for (start, end) in [(0usize, 500usize), (100, 300)] {
                let (audio, origin, report) = mixer.decode_audio_range_on_stream_with_policy(
                    &root.join("streams.m4a"), start as f64, Some(end as f64), policy, stream,
                ).unwrap();
                assert_eq!(audio.sample_rate as usize, rate);
                assert_eq!(audio.channels, 1);
                assert_eq!(origin, start as f64);
                let first = start * rate / 1000;
                let count = (end - start) * rate / 1000;
                assert_eq!(audio.samples.len(), count);
                assert!(reference.len() >= first + count);
                let max_error = audio.samples.iter().zip(&reference[first..first + count])
                    .map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
                println!("stream={stream} policy={policy:?} range={start}..{end} {report:?} max_error={max_error}");
                assert!(max_error <= 0.000001);
            }
        }
    }
}
