use ner_decoder::{CanonicalFetch, FrameProvider, GStreamerVideoProvider, PixelFormat};
use std::{path::Path, time::{Duration, Instant}};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let provider = GStreamerVideoProvider::open_blocking_with_timeout(
        Path::new(&args[1]), Duration::from_secs(15))?;
    let still = provider.get_canonical_frame(0.0)?;
    assert_eq!(still.descriptor.format, PixelFormat::Rgba16);
    assert_eq!(still.descriptor.timestamp.as_ref().map(|t| t.pts), Some(0));
    println!("still={:?}", still.descriptor);
    std::fs::write(&args[2], still.data)?;
    provider.prime_for_consumer("audit", 0.0);
    let start = Instant::now();
    loop {
        match provider.try_get_canonical_frame_for("audit", 0.0)? {
            CanonicalFetch::Frame(frame) => {
                assert_eq!(frame.descriptor.format, PixelFormat::Rgba16);
                assert_eq!(frame.descriptor.timestamp.as_ref().map(|t| t.pts), Some(0));
                println!("live={:?}", frame.descriptor);
                std::fs::write(&args[3], frame.data)?;
                break;
            }
            CanonicalFetch::NotReady if start.elapsed() < Duration::from_secs(5) => {
                std::thread::sleep(Duration::from_millis(20));
            }
            other => return Err(format!("live frame unavailable {other:?}").into()),
        }
    }
    Ok(())
}
