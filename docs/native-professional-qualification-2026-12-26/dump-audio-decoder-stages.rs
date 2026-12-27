use ner_audio::{AudioDecoderPolicy, AudioMixer};
use std::{fs::File, io::Write, path::Path};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let media = Path::new(&args[1]);
    let out = Path::new(&args[2]);
    let mixer = AudioMixer::new(48_000, 2);
    for stream in 0..2 {
        for (label, policy) in [("symphonia", AudioDecoderPolicy::SymphoniaOnly), ("ffmpeg", AudioDecoderPolicy::FfmpegOnly)] {
            for (range, start, end) in [("full", 0.0, Some(500.0)), ("range", 100.0, Some(300.0))] {
                let (audio, origin, report) = mixer.decode_audio_range_on_stream_with_policy(
                    media, start, end, policy, stream,
                ).unwrap();
                println!("stream={stream} backend={label} range={range} origin={origin} rate={} channels={} samples={} {report:?}", audio.sample_rate, audio.channels, audio.samples.len());
                let mut file = File::create(out.join(format!("{stream}-{label}-{range}.f32"))).unwrap();
                for sample in audio.samples { file.write_all(&sample.to_le_bytes()).unwrap(); }
            }
        }
    }
}
