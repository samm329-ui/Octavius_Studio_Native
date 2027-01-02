//! Opt-in integration proof for the approved GStreamer seam.
//!
//! This does NOT replace the playback controller, AudioSession clock, GPU
//! executor, effects pipeline or ORPV delivery. It proves the one boundary the
//! integration changes: GStreamer-decoded RGBA reaches the SAME render path the
//! editor uses, produces a paintable PNG, and can be published to PreviewRing.
//!
//! Run with the GStreamer SDK `bin` on PATH *before process start* (Windows
//! import loading), the SDK plugin path exported, and the opt-in flag set:
//!
//! ```powershell
//! $sdk='C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64'
//! $ff='D:\Octavius_Studio_Native\apps\desktop\src-tauri\ffmpeg-9.0.2-essentials_build\bin'
//! $env:PATH="$sdk\bin;$ff;$env:PATH"
//! $env:GST_PLUGIN_PATH="$sdk\lib\gstreamer-1.0"
//! $env:GST_PLUGIN_SCANNER_1_0="$sdk\libexec\gstreamer-1.0\gst-plugin-scanner.exe"
//! $env:OCTAVIUS_FFMPEG="$ff\ffmpeg.exe"
//! $env:OCTAVIUS_FFPROBE="$ff\ffprobe.exe"
//! $env:OCTAVIUS_GSTREAMER_TEST='1'
//! cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml \
//!   --test gstreamer_preview_integration -- --nocapture --test-threads=1
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ner_decoder::{FrameProvider, GStreamerVideoProvider};
use octavius_tauri_shell::preview_pipeline::{
    render_frame, FrameControl, PreviewRing, RenderSnapshot,
};

const W: u32 = 320;
const H: u32 = 240;
const FPS: f64 = 30.0;
const SRC: &str = "clip.mp4";

fn enabled() -> bool {
    std::env::var("OCTAVIUS_GSTREAMER_TEST")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn configure_plugins() {
    let sdk = PathBuf::from(r"C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64");
    std::env::set_var("GST_PLUGIN_PATH", sdk.join(r"lib\gstreamer-1.0"));
    std::env::set_var(
        "GST_PLUGIN_SCANNER_1_0",
        sdk.join(r"libexec\gstreamer-1.0\gst-plugin-scanner.exe"),
    );
}

fn fixture() -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../verify/parity/media/clip.mp4");
    assert!(path.is_file(), "missing committed clip: {}", path.display());
    path
}

fn project_with_clip() -> octavius_core::model::Project {
    let mut project = octavius_core::model::create_empty_project("gstreamer-seam");
    for seq in project.sequences.values_mut() {
        seq.canvas = octavius_core::model::CanvasSize {
            width: W,
            height: H,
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
        .expect("empty project must have a video track");
    let clip: octavius_core::model::Clip = serde_json::from_value(serde_json::json!({
        "id": "c1",
        "type": "video",
        "trackId": track_id,
        "display": { "from": 0.0, "to": 2000.0 },
        "trim": { "from": 0.0, "to": 2000.0 },
        "details": { "src": SRC, "width": W, "height": H },
    }))
    .expect("clip fixture");
    project
        .tracks
        .get_mut(&track_id)
        .expect("V1 track")
        .clip_ids
        .push("c1".to_string());
    project.clips.insert("c1".to_string(), clip);
    project
}

fn mean_luma(rgba: &[u8]) -> f64 {
    let pixels = (W * H) as usize;
    rgba.chunks_exact(4)
        .map(|px| (px[0] as f64 + px[1] as f64 + px[2] as f64) / 3.0)
        .sum::<f64>()
        / pixels as f64
}

fn differing_pixels(a: &[u8], b: &[u8]) -> usize {
    a.chunks_exact(4)
        .zip(b.chunks_exact(4))
        .filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| p.abs_diff(*q) > 16))
        .count()
}

fn paintable_png(rgba: &[u8]) -> Vec<u8> {
    let mut png = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png, W, H);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(rgba).expect("png image data");
    }
    png
}

#[test]
fn gstreamer_frames_reach_render_ring_and_paintable_png() {
    if !enabled() {
        return;
    }
    configure_plugins();

    let path = fixture();
    let provider = GStreamerVideoProvider::open_blocking_with_timeout(&path, Duration::from_secs(10))
        .expect("open committed clip with the GStreamer provider");

    let project = project_with_clip();
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        ner_evaluation::provider_key_for(SRC, "c1"),
        Arc::new(provider) as Arc<dyn FrameProvider>,
    );

    let snapshot = Arc::new(RenderSnapshot {
        project_epoch: uuid::Uuid::nil(),
        revision: 0,
        complete: true,
        project: Arc::new(project.clone()),
        state: Arc::new(octavius_playback::scene::project_to_state(&Arc::new(
            project,
        ))),
        required_sources: vec![SRC.to_string()],
        providers: Arc::new(providers),
        font_store: Arc::new(ner_renderer::FontStore::new()),
        font_key: vec![],
    });

    let early = render_frame(&snapshot, 100.0, W, H, FPS).expect("render at 100 ms");
    let late = render_frame(&snapshot, 1500.0, W, H, FPS).expect("render at 1500 ms");

    assert_eq!((early.width, early.height), (W, H));
    assert_eq!(early.rgba.len(), (W * H * 4) as usize);
    let luma = mean_luma(&early.rgba);
    assert!(
        luma > 60.0,
        "GStreamer pixels must reach the editor renderer (mean luma {luma:.1})"
    );

    let changed = differing_pixels(&early.rgba, &late.rgba);
    assert!(
        changed * 100 >= (W * H) as usize * 2,
        "frames at 100 ms and 1500 ms must differ: only {changed} pixels changed; \
         a frozen frame means the provider ignored the requested time"
    );

    let png = paintable_png(&late.rgba);
    assert_eq!(&png[1..4], b"PNG", "the delivered frame must encode as a real PNG");

    let ring = PreviewRing::new();
    let frame_index = late.key.frame_index;
    let slot = ring
        .publish(late, FrameControl::new(frame_index, 1_500_000, 0, 0))
        .expect("publish rendered GStreamer frame to PreviewRing")
        .slot();
    let (taken, _, _) = ring.take_latest().expect("PreviewRing must hand off the frame");
    assert_eq!((taken.width, taken.height), (W, H));
    assert!(ring.release(slot));
}
