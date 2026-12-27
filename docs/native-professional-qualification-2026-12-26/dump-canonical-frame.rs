use ner_decoder::{FrameProvider, PixelFormat, StreamingVideoProvider};
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let provider = StreamingVideoProvider::open_blocking(Path::new(&args[1]))?;
    let frame = provider.get_canonical_frame(0.0)?;
    assert_eq!(frame.descriptor.format, PixelFormat::Rgba16);
    assert_eq!(frame.descriptor.timestamp.as_ref().map(|t| t.pts), Some(0));
    println!("descriptor={:?}", frame.descriptor);
    if let Some(path) = args.get(3) {
        let working = frame.to_working()?;
        println!("working_descriptor={:?}", working.descriptor);
        std::fs::write(path, working.data)?;
    }
    std::fs::write(&args[2], frame.data)?;
    Ok(())
}
