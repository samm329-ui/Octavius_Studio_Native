//! Opt-in headless A/B harness for the active 4K preview path.
//!
//! Drives the REAL decoder (`MediaProviderCache` + streaming ffmpeg), preview
//! render (`render_frame_cancellable` on a GPU-enabled context), `PreviewRing`,
//! analysis tap and the ORPV-style delivery copy over the original 3840x2160
//! media. The loop is deliberately single-threaded: ring publish → take → tap
//! → ORPV copy → release, in the same order as the two production workers, so
//! the measurement is deterministic and cannot deadlock on worker shutdown.
//! No Tauri channel / WebView exists here: WebView2 paint, frontend GPU upload
//! and end-to-end first-present are explicitly UNMEASURED, not estimated.
//!
//! Run: OCTAVIUS_AB_MEDIA=<path-to-3840x2160.mp4> cargo test \
//!   --manifest-path apps/desktop/src-tauri/Cargo.toml --release --lib \
//!   ab_4k_live_path -- --ignored --nocapture

use crate::media_providers::MediaProviderCache;
use crate::preview_pipeline::{self, FrameControl, LastFrameTap, PreviewRing};
use crate::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn pct(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn line(name: &str, samples: &[u64]) {
    if samples.is_empty() {
        println!("  {name:>22}: n=0");
        return;
    }
    let mut s = samples.to_vec();
    s.sort_unstable();
    let mean = s.iter().sum::<u64>() as f64 / s.len() as f64;
    println!(
        "  {name:>22}: n={} mean={mean:.1}us p50={}us p95={}us max={}us",
        s.len(),
        pct(&s, 0.50),
        pct(&s, 0.95),
        *s.last().unwrap()
    );
}

#[test]
#[ignore = "opt-in 4K A/B benchmark; set OCTAVIUS_AB_MEDIA first"]
fn ab_4k_live_path() {
    let media = std::path::PathBuf::from(
        std::env::var("OCTAVIUS_AB_MEDIA").expect("set OCTAVIUS_AB_MEDIA to the 4K mp4"),
    );
    assert!(media.is_file(), "media file missing: {}", media.display());
    let edge: u32 = std::env::var("OCTAVIUS_AB_EDGE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(960);
    let frames: u64 = std::env::var("OCTAVIUS_AB_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30);
    let runs: usize = std::env::var("OCTAVIUS_AB_RUNS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let fps = 30.0_f64;
    let (out_w, out_h) = (480_u32, 270_u32);
    let src = media.file_name().unwrap().to_string_lossy().to_string();
    let dir = media.parent().unwrap().to_path_buf();

    // Same process-global decode clamp the live render loop publishes per tick.
    std::env::set_var("OCTAVIUS_PREVIEW_MAX_EDGE", edge.to_string());

    let mut project = octavius_core::model::create_empty_project("ab-4k");
    for seq in project.sequences.values_mut() {
        seq.canvas = octavius_core::model::CanvasSize {
            width: 3840,
            height: 2160,
        };
    }
    let track_id = project
        .sequences
        .values()
        .next()
        .and_then(|seq| {
            seq.track_ids.iter().find(|id| {
                project
                    .tracks
                    .get(*id)
                    .is_some_and(|t| t.track_type == octavius_core::model::TrackType::Video)
            })
        })
        .cloned()
        .expect("V1 track");
    let clip: octavius_core::model::Clip = serde_json::from_value(serde_json::json!({
        "id": "ab-clip",
        "type": "video",
        "trackId": track_id,
        "display": { "from": 0.0, "to": 30000.0 },
        "trim": { "from": 0.0, "to": 30000.0 },
        "details": { "src": src, "width": 3840, "height": 2160 },
    }))
    .expect("clip fixture");
    project
        .tracks
        .get_mut(&track_id)
        .unwrap()
        .clip_ids
        .push("ab-clip".to_string());
    project.clips.insert("ab-clip".to_string(), clip);

    let media_cache = Arc::new(MediaProviderCache::new(dir));
    let snapshot = Arc::new(
        preview_pipeline::build_snapshot(
            Arc::new(project),
            &media_cache,
            Duration::from_secs(30),
            None,
        )
        .expect("snapshot must build"),
    );
    let raster_scale = (edge as f64) / 3840.0_f64;
    let tap = LastFrameTap::new();
    let ring = PreviewRing::new();
    let mut ctx = octavius_playback::scene::PreviewRenderContext::new();
    ctx.set_readback_enabled(true);
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let mut all_render: Vec<u64> = Vec::new();
    let mut all_decode: Vec<u64> = Vec::new();
    let mut all_composite: Vec<u64> = Vec::new();
    let mut all_readback: Vec<u64> = Vec::new();
    let mut all_tap: Vec<u64> = Vec::new();
    let mut all_tap_snapshot: Vec<u64> = Vec::new();
    let mut all_peek: Vec<u64> = Vec::new();
    let mut all_orpv: Vec<u64> = Vec::new();
    let mut all_delivery: Vec<u64> = Vec::new();
    let mut total_bytes = 0_u64;
    let mut total_coalesced = 0_u64;
    let mut max_ready = 0_usize;
    let mut delivered = 0_u64;

    let run_wall = Instant::now();
    for run in 0..runs {
        eprintln!("[ab] run {run}/{runs}: {frames} frames, edge={edge}, scale={raster_scale}");
        let peek_provider = snapshot.providers.values().next().cloned();
        for i in 0..frames {
            let time_ms = (i as f64) * (1000.0 / fps);
            // Directly exercise the LIVE PEEK path where the memo clone lived
            // (Phase 2 change 2). Non-consuming; the renderer uses the same
            // provider below, which is exactly the production arrangement.
            if let Some(provider) = peek_provider.as_ref() {
                let pk = Instant::now();
                let _ = provider.try_get_frame_for("", time_ms);
                all_peek.push(pk.elapsed().as_micros() as u64);
            }
            let t0 = Instant::now();
            let rendered = preview_pipeline::render_frame_cancellable(
                &mut ctx,
                &snapshot,
                time_ms,
                out_w,
                out_h,
                fps,
                octavius_core::time::FrameRate::from_f64(fps),
                &cancel,
                raster_scale,
            );
            let render_us = t0.elapsed().as_micros() as u64;
            let Ok(Some((frame, timing))) = rendered else {
                eprintln!("[ab]   frame {i}: no frame / error");
                continue;
            };
            all_render.push(render_us);
            all_decode.push(timing.decode_us);
            all_composite.push(timing.composite_us);
            all_readback.push(timing.readback_us);

            let d0 = Instant::now();
            ring.publish(
                frame,
                FrameControl::new(i, (time_ms * 1000.0).round() as i64, 0, 0),
            )
            .expect("publish");
            let Some((frame, descriptor, coalesced)) = ring.take_latest() else {
                continue;
            };
            let slot = descriptor.slot();
            total_coalesced += coalesced;
            max_ready = max_ready.max(ring.ready_len());
            tap.tap(&frame, &descriptor);
            let tap_us = d0.elapsed().as_micros() as u64;
            // Directly exercise the analysis-readback snapshot (Phase 2
            // change 3): HEAD deep-copies the RGBA, current clones an Arc.
            let ts = Instant::now();
            let tapped = tap.snapshot();
            all_tap_snapshot.push(ts.elapsed().as_micros() as u64);
            std::hint::black_box(tapped);

            // Mirrors FrameStream::send_rgba's full message copy (header+pixels),
            // without a real Tauri channel.
            let o0 = Instant::now();
            let mut message = Vec::with_capacity(20 + frame.rgba.len());
            message.extend_from_slice(&[0u8; 20]);
            message.extend_from_slice(&frame.rgba);
            let orpv_us = o0.elapsed().as_micros() as u64;
            total_bytes += message.len() as u64;
            std::hint::black_box(message);
            ring.release(slot);

            all_tap.push(tap_us.saturating_sub(orpv_us));
            all_orpv.push(orpv_us);
            all_delivery.push(d0.elapsed().as_micros() as u64);
            delivered += 1;
            if i < 3 {
                eprintln!(
                    "[ab]   frame {i}: render={render_us}us decode={}us readback={}us tap={}us",
                    timing.decode_us, timing.readback_us, all_tap.last().unwrap()
                );
            }
        }
    }

    println!("=== 4K HEADLESS A/B — media={src} edge={edge} frames/run={frames} runs={runs} ===");
    println!("MEASURED (real decoder + GPU renderer + ring + tap + ORPV copy):");
    line("render total", &all_render);
    line("  decode (media)", &all_decode);
    line("  composite", &all_composite);
    line("  readback", &all_readback);
    line("live peek (memo path)", &all_peek);
    line("tap copy", &all_tap);
    line("tap snapshot (readback)", &all_tap_snapshot);
    line("ORPV message copy", &all_orpv);
    line("delivery total", &all_delivery);
    println!(
        "  frames delivered: {delivered} of {} requested; coalesced(drops)={total_coalesced}; max ring ready={max_ready}",
        frames * runs as u64
    );
    println!(
        "  measured copied bytes (ORPV sink): {:.1} MiB over {:?}",
        total_bytes as f64 / 1048576.0,
        run_wall.elapsed()
    );
    println!("UNMEASURED (not estimated here): WebView2 paint, frontend GPU upload,");
    println!("  end-to-end first-present, CPU/GPU utilisation, allocation count,");
    println!("  copy volume outside the instrumented ORPV sink.");
}
