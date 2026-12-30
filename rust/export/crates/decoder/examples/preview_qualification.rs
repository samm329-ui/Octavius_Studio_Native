//! Controlled decoder probe. Run with one PNG or video path as the argument.
//! This exercises the decoder independently of rendering and presentation.
use ner_decoder::{FrameProvider, GStreamerVideoProvider, ImageProvider};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::time::Duration;
use std::sync::{Arc, atomic::AtomicBool};

fn main() -> anyhow::Result<()> {
    let arg = std::env::args_os()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("expected media path"))?;
    let path = Path::new(&arg);
    let image = path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("png"));
    let provider: Box<dyn FrameProvider> = if image {
        Box::new(ImageProvider::open(path)?)
    } else {
        Box::new(GStreamerVideoProvider::open_blocking_with_timeout(
            path,
            Duration::from_secs(15),
        )?)
    };
    println!(
        "opened={} dimensions={:?}",
        if image { "png" } else { "gstreamer" },
        provider.dimensions()
    );
    let times: Vec<f64> = {
        let supplied: Vec<_> = std::env::args().skip(2).filter_map(|s| s.parse().ok()).collect();
        if supplied.is_empty() { vec![0.0, 1000.0, 2000.0] } else { supplied }
    };
    for time_ms in times {
        match provider.get_frame(time_ms) {
            Ok(frame) => {
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                frame.data.hash(&mut hash);
                let nonblack = frame
                    .data
                    .chunks_exact(4)
                    .filter(|p| p[0] != 0 || p[1] != 0 || p[2] != 0)
                    .count();
                println!("requested_ms={time_ms} pts_ms={} width={} height={} bytes={} synthetic={} nonblack={} hash={}",
                    frame.pts_ms, frame.width, frame.height, frame.data.len(), frame.synthetic, nonblack, hash.finish());
            }
            Err(error) => println!("requested_ms={time_ms} decode_failed={error:#}"),
        }
        if !image {
            let result = provider.decode_still_for("qualification", time_ms,
                Arc::new(AtomicBool::new(false)), Arc::new(Default::default()), Duration::from_secs(5));
            match result {
                Ok(frame) => println!("still_requested_ms={time_ms} pts_ms={} size={}x{} bytes={} synthetic={}",
                    frame.pts_ms, frame.width, frame.height, frame.data.len(), frame.synthetic),
                Err(error) => println!("still_requested_ms={time_ms} decode_failed={error:#}"),
            }
        }
    }
    Ok(())
}
