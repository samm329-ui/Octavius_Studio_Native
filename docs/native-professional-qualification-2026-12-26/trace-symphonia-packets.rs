use std::fs::File;
use symphonia::core::{codecs::DecoderOptions,
    formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};

fn main() {
    let path = std::env::args().nth(1).expect("media path");
    for gapless in [false, true] {
        let file = File::open(&path).unwrap();
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let options = FormatOptions { enable_gapless: gapless, ..Default::default() };
        let mut reader = symphonia::default::get_probe().format(
            &Hint::new(), stream, &options, &MetadataOptions::default()).unwrap().format;
        let track = reader.default_track().unwrap();
        let id = track.id;
        println!("gapless={gapless} track={id} params={:?}", track.codec_params);
        let mut decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default()).unwrap();
        for _ in 0..5 {
            let packet = reader.next_packet().unwrap();
            if packet.track_id() != id { continue; }
            let decoded = decoder.decode(&packet).unwrap();
            println!("ts={} dur={} trim_start={} trim_end={} decoded_frames={}",
                packet.ts(), packet.dur(), packet.trim_start, packet.trim_end, decoded.frames());
        }
    }
}
