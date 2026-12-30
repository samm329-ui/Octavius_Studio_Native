use ner_decoder::{DecodeTimeline, FrameProvider, GStreamerVideoProvider, PreviewDecodeConfig};
use std::{path::Path, sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}},
    time::{Duration, Instant}};

fn measure(p: &GStreamerVideoProvider, mode: &str, trial: usize, target: f64, cancel_ms: Option<u64>) {
    let timeline = Arc::new(DecodeTimeline::with_diagnostics());
    let cancel = Arc::new(AtomicBool::new(false));
    let done = Arc::new(AtomicBool::new(false));
    let cancel_at = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let thread = cancel_ms.map(|ms| {
        let (c, d, at) = (cancel.clone(), done.clone(), cancel_at.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            if !d.load(Ordering::Acquire) {
                at.store(start.elapsed().as_micros() as u64, Ordering::Release);
                c.store(true, Ordering::Release);
            }
        })
    });
    let result = p.decode_still_for("qualification", target, cancel, timeline.clone(), Duration::from_secs(5));
    let elapsed = start.elapsed().as_micros();
    done.store(true, Ordering::Release);
    if let Some(t) = thread { t.join().unwrap(); }
    let requested = cancel_at.load(Ordering::Acquire);
    let (outcome, pts) = match result {
        Ok(f) => ("frame", format!("{:.3}", f.pts_ms)),
        Err(_) => ("error", String::new()),
    };
    let stages = timeline.diagnostic_stages().iter().map(|s|
        format!("{}@{}:{}", s.stage, s.elapsed_us, s.detail.as_deref().unwrap_or("").replace(['\t','\n'], " ")))
        .collect::<Vec<_>>().join("|");
    println!("{mode}\t{trial}\t{target:.3}\t{elapsed}\t{outcome}\t{pts}\t{requested}\t{stages}");
}

fn main() {
    let path = std::env::args().nth(1).expect("media path");
    let path = Path::new(&path);
    let geometry_probe = std::env::var_os("OCT_PROBE_REBUILD").is_some();
    println!("mode\ttrial\ttarget_ms\telapsed_us\toutcome\tpts_ms\tcancel_at_us\tstages");
    for (trial, target) in [500_f64, 850., 1200., 1550., 1900., 2250., 2600., 2950., 3300., 3650., 4000., 4350.].into_iter().enumerate() {
        let modes: &[&str] = if geometry_probe { &["cold", "near", "far", "rebuild"] } else { &["cold", "near", "far"] };
        for &mode in modes {
            let start = Instant::now();
            let p = GStreamerVideoProvider::open_blocking_with_timeout(path, Duration::from_secs(5)).unwrap();
            let open_us = start.elapsed().as_micros();
            eprintln!("provider_open mode={mode} trial={trial} us={open_us}");
            if geometry_probe {
                p.set_still_decode_config(PreviewDecodeConfig::with_output_box(640, 360));
            }
            if mode == "rebuild" {
                p.set_still_decode_config(PreviewDecodeConfig::with_output_box(320, 180));
                let _ = p.decode_still_for("prime", target, Arc::new(AtomicBool::new(false)),
                    Arc::new(DecodeTimeline::default()), Duration::from_secs(5));
                p.set_still_decode_config(PreviewDecodeConfig::with_output_box(640, 360));
            }
            if mode == "near" || mode == "far" {
                let prime = if mode == "near" { (target - 50.).max(0.) } else { (target + 1200.).min(4900.) };
                let _ = p.decode_still_for("prime", prime, Arc::new(AtomicBool::new(false)),
                    Arc::new(DecodeTimeline::default()), Duration::from_secs(5));
            }
            measure(&p, mode, trial, target, None);
            measure(&p, "memo", trial, target, None);
        }
    }
    for trial in 0..6 {
        let p = GStreamerVideoProvider::open_blocking_with_timeout(path, Duration::from_secs(5)).unwrap();
        measure(&p, "cancel_cold", trial, 2500. + trial as f64 * 100., Some(if trial % 2 == 0 { 10 } else { 50 }));
    }
}
