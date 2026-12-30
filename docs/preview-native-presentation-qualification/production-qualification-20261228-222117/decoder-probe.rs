use ner_decoder::{GStreamerVideoProvider, FrameProvider, DecodeTimeline};
use std::{path::Path, sync::{Arc, atomic::AtomicBool}, time::{Duration, Instant}};
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let p = GStreamerVideoProvider::open_blocking_with_timeout(Path::new(&path), Duration::from_secs(5)).unwrap();
    for t in [2738.75, 6638.75, 3778.75, 5758.75, 4538.75, 5138.75, 1855.0, 3549.07, 3988.91, 7639.28, 1000.0, 6000.0, 2500.0, 0.0, 3778.75, 5758.75] {
        let start = Instant::now();
        let r = p.decode_still_for("qualification", t, Arc::new(AtomicBool::new(false)), Arc::new(DecodeTimeline::default()), Duration::from_secs(5));
        match r { Ok(f) => println!("request_ms={t:.2} pts_ms={:.2} elapsed_ms={:.1} frame", f.pts_ms, start.elapsed().as_secs_f64()*1000.0),
          Err(e) => println!("request_ms={t:.2} elapsed_ms={:.1} error={e:#}",start.elapsed().as_secs_f64()*1000.0) }
    }
}
