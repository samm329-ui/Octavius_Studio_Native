// Capture the export provider's default and explicit full-size frame boundaries.
use ner_decoder::{FrameProvider, PreviewDecodeConfig, StreamingVideoProvider};
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let source = PathBuf::from(args.next().expect("source video"));
    let output = PathBuf::from(args.next().expect("new output directory"));
    std::fs::create_dir(&output).unwrap();
    for full in [false, true] {
        let provider = StreamingVideoProvider::open_blocking(&source).unwrap();
        provider.set_sequential_fetch(true);
        let (width, height) = provider.dimensions();
        if full {
            provider.set_decode_config(PreviewDecodeConfig::with_output_box(width, height));
        }
        let frame = provider.get_frame(0.0).unwrap();
        let name = if full { "full" } else { "default" };
        assert!(!frame.synthetic);
        assert_eq!(frame.data.len(), frame.width as usize * frame.height as usize * 4);
        println!("{name}: source={width}x{height} frame={}x{} pts_ms={} bytes={} config={:?}",
            frame.width, frame.height, frame.pts_ms, frame.data.len(), provider.decode_config());
        std::fs::write(output.join(format!("{name}.rgba")), &frame.data).unwrap();
    }
}
