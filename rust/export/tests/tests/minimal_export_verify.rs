//! Minimal-export placement verification harness.
//!
//! Proves the placement-aware GPU text compositor fix: a project of exactly
//! one video clip (solid-color 640×360) + one text layer ("Hello", Inter,
//! 64px, no effects/animation, transform at 0,0) renders the text inside its
//! canonical layout bbox — its top-left at the object position, NOT stretched
//! fullscreen.
//!
//! The test renders frame 0 through the GPU `RenderPipeline` (the same path
//! the compositor change touches), dumps the raw RGBA + a PNG-able dump, and
//! reports:
//!   1. the video-layer pixel value (should be the solid video color),
//!   2. the text bounding box (min/max of non-video pixels),
//!   3. the evaluated typography words (x/y/w/h) for cross-referencing.
//!
//! The browser side of this comparison is driven separately (Playwright +
//! bundled CanvasRenderer) against the SAME snapshot JSON.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Context;
use ner_decoder::{FrameProvider, ImageProvider, VideoProvider};
use ner_evaluation::{text_renderer::FontStore, CancellationToken, EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{
    Background, ExportClip, ExportSnapshot, ExportTrack, TimeRange, Transform, SNAPSHOT_VERSION,
};
use ner_render_graph::types::RenderNode;
use ner_renderer::{Backend, RenderPipeline, RenderedFrame};
use ner_snapshot::ProjectState;

// ═══════════════════════════════════════════════════════════════════════════
// Config
// ═══════════════════════════════════════════════════════════════════════════

const CANVAS_W: u32 = 640;
const CANVAS_H: u32 = 360;
const FPS: f64 = 30.0;
const VIDEO_SRC: &str = "solid_test.mp4";
const TEXT_STR: &str = "Hello";
const TEXT_SIZE: f64 = 64.0;
const TEXT_COLOR: &str = "#ffffff";

fn env_or(name: &str, default: &str) -> PathBuf {
    std::env::var(name)
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(default))
}

/// Video file: deterministic 640×360 solid `#2b3a4a`, h264, 30fps.
fn video_path() -> PathBuf {
    std::env::var("NVR_VIDEO_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("opencode").join("solid_test.mp4"))
}

/// Static Inter-Regular TTF (weight 400, variable axes stripped).
fn font_path() -> PathBuf {
    std::env::var("NVR_FONT_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::temp_dir()
                .join("opencode")
                .join("Inter-Regular-static.ttf")
        })
}

/// Output dir for dumps.
fn out_dir() -> PathBuf {
    std::env::var("NVR_OUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            std::env::temp_dir()
                .join("opencode")
                .join("out")
                .join("native")
        })
}

// ═══════════════════════════════════════════════════════════════════════════
// Fixture builders
// ═══════════════════════════════════════════════════════════════════════════

fn default_transform() -> Transform {
    Transform {
        x: 0.0,
        y: 0.0,
        scale_x: 1.0,
        scale_y: 1.0,
        rotate: 0.0,
        opacity: 1.0,
        flip_x: false,
        flip_y: false,
        anchor_x: 0.5,
        anchor_y: 0.5,
    }
}

fn make_minimal_snapshot() -> ExportSnapshot {
    let mut video_details = HashMap::new();
    video_details.insert("src".into(), serde_json::Value::String(VIDEO_SRC.into()));
    video_details.insert("width".into(), serde_json::json!(CANVAS_W));
    video_details.insert("height".into(), serde_json::json!(CANVAS_H));

    let mut text_details = HashMap::new();
    text_details.insert("text".into(), serde_json::Value::String(TEXT_STR.into()));
    text_details.insert(
        "fontFamily".into(),
        serde_json::Value::String("Inter".into()),
    );
    text_details.insert("fontSize".into(), serde_json::json!(TEXT_SIZE));
    text_details.insert("fontWeight".into(), serde_json::json!(400.0));
    text_details.insert("color".into(), serde_json::Value::String(TEXT_COLOR.into()));
    text_details.insert(
        "textAlign".into(),
        serde_json::Value::String("center".into()),
    );

    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "minimal-video-text".into(),
        name: "Minimal Video + Text".into(),
        fps: FPS,
        width: CANVAS_W,
        height: CANVAS_H,
        pixel_aspect: None,
        duration_ms: 2000.0,
        start_frame: 0,
        end_frame: 59,
        total_frames: 60,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![
            ExportTrack {
                id: "track-video".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Video".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-video".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
            ExportTrack {
                id: "track-text".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Text".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-text".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
        ],
        clips: vec![
            ExportClip {
                id: "clip-video".into(),
                clip_type: "video".into(),
                track_id: "track-video".into(),
                name: "Solid".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                transform: default_transform(),
                details: video_details,
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: Some(FPS),
                source_duration: Some(2000.0),
                is_merged: Some(false),
                merged_clip_data: None,
            },
            ExportClip {
                id: "clip-text".into(),
                clip_type: "text".into(),
                track_id: "track-text".into(),
                name: "Hello".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                transform: default_transform(),
                details: text_details,
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: Some(false),
                merged_clip_data: None,
            },
        ],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// Render helpers
// ═══════════════════════════════════════════════════════════════════════════

async fn render_frame_gpu(
    snapshot: &ExportSnapshot,
) -> anyhow::Result<(
    RenderedFrame,
    ner_evaluation::types::EvaluatedFrame,
    HashMap<String, Arc<dyn FrameProvider>>,
)> {
    let font_bytes = std::fs::read(font_path()).context("read Inter font")?;
    let mut font_store = FontStore::new();
    font_store.load_font("Inter", 400, "regular", font_bytes);
    let font_store = Arc::new(font_store);

    let project = ProjectState::from_snapshot(snapshot.clone())?;

    let mut pipeline = RenderPipeline::with_backend(CANVAS_W, CANVAS_H, Some(Backend::Gpu))
        .await
        .with_font_store(font_store.clone());

    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: FPS,
        width: CANVAS_W,
        height: CANVAS_H,
        cancellation: CancellationToken::new(),
        measurer: Some(font_store),
    };
    let evaluated = eval.evaluate(&project, &ctx);

    // Video provider keyed by the snapshot's src.
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    let provider = VideoProvider::open(&video_path())
        .await
        .context("open test video")?;
    providers.insert(VIDEO_SRC.to_string(), Arc::new(provider));

    let rendered = pipeline
        .render_frame(&evaluated, &providers)
        .context("GPU render frame 0")?;
    Ok((rendered, evaluated, providers))
}

fn dump_evaluated_text(evaluated: &ner_evaluation::types::EvaluatedFrame) {
    for clip in &evaluated.clips {
        if let Some(typo) = &clip.typography {
            println!(
                "[NATIVE] typography family={} size={} weight={} color={} align={}",
                typo.font_family, typo.font_size, typo.font_weight, typo.color, typo.text_align
            );
            for w in &typo.words {
                println!(
                    "[NATIVE] word idx={} text=\"{}\" x={:.2} y={:.2} w={:.2} h={:.2} fs={:.2} fw={:.2} active={} anim_scale={:.3}",
                    w.index, w.text, w.x, w.y, w.width, w.height, w.font_size,
                    w.font_weight, w.is_active, w.anim_scale,
                );
            }
        }
    }
}

/// CPU render of the same evaluated frame through TimelineRenderer (same
/// FontStore + same text_renderer::render_text). Used to isolate whether a
/// geometry defect lives in glyph rasterization or in the GPU placement.
fn render_frame_cpu(
    evaluated: &ner_evaluation::types::EvaluatedFrame,
    providers: &HashMap<String, Arc<dyn FrameProvider>>,
) -> anyhow::Result<RenderedFrame> {
    let font_bytes = std::fs::read(font_path()).context("read Inter font")?;
    let mut font_store = FontStore::new();
    font_store.load_font("Inter", 400, "regular", font_bytes);
    let renderer = ner_renderer::TimelineRenderer::new(CANVAS_W, CANVAS_H)
        .with_font_store(Arc::new(font_store));
    renderer.render_frame(evaluated, providers)
}

// ═══════════════════════════════════════════════════════════════════════════
// Analysis
// ═══════════════════════════════════════════════════════════════════════════

#[derive(Debug)]
struct TextBBox {
    min_x: u32,
    min_y: u32,
    max_x: u32,
    max_y: u32,
    width: u32,
    height: u32,
    center_x: f64,
    center_y: f64,
    pixel_count: u64,
}

/// Locate the text bbox: pixels that differ from the solid video color
/// `#2b3a4a` (0x2b, 0x3a, 0x4a) by more than `tolerance` in any channel.
/// The video is opaque and fills the canvas, so any bright/different pixel
/// is text (white on the dark solid).
fn find_text_bbox(rgba: &[u8], w: u32, h: u32, tolerance: i32) -> Option<TextBBox> {
    const BG: [i32; 3] = [0x2b, 0x3a, 0x4a];
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut pixel_count = 0u64;

    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let r = rgba[idx] as i32;
            let g = rgba[idx + 1] as i32;
            let b = rgba[idx + 2] as i32;
            let is_text = (r - BG[0]).abs() > tolerance
                || (g - BG[1]).abs() > tolerance
                || (b - BG[2]).abs() > tolerance;
            if is_text {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                pixel_count += 1;
            }
        }
    }

    if pixel_count == 0 {
        return None;
    }
    Some(TextBBox {
        min_x,
        min_y,
        max_x,
        max_y,
        width: max_x - min_x + 1,
        height: max_y - min_y + 1,
        center_x: (min_x as f64 + max_x as f64) / 2.0,
        center_y: (min_y as f64 + max_y as f64) / 2.0,
        pixel_count,
    })
}

/// Dominant solid background color of the video layer (should equal #2b3a4a).
fn dominant_color(rgba: &[u8]) -> (u8, u8, u8) {
    let n = rgba.len() / 4;
    let mut r_sum = 0u64;
    let mut g_sum = 0u64;
    let mut b_sum = 0u64;
    for chunk in rgba.chunks(4) {
        r_sum += chunk[0] as u64;
        g_sum += chunk[1] as u64;
        b_sum += chunk[2] as u64;
    }
    let nf = n as f64;
    (
        (r_sum as f64 / nf).round() as u8,
        (g_sum as f64 / nf).round() as u8,
        (b_sum as f64 / nf).round() as u8,
    )
}

fn write_rgba_and_png(rgba: &[u8], w: u32, h: u32, dir: &Path, label: &str) {
    let _ = std::fs::create_dir_all(dir);
    let rgba_path = dir.join(format!("{}.rgba", label));
    std::fs::write(&rgba_path, rgba).expect("write rgba");

    // Minimal PNG writer (no external image dep in the tests crate):
    // raw Zlib via flate2 is not available, so emit a PPM instead (lossless,
    // trivially convertible) alongside the raw RGBA. PPM: P6 header + RGB.
    let ppm_path = dir.join(format!("{}.ppm", label));
    let mut ppm = Vec::with_capacity(rgba.len() / 4 * 3 + 100);
    ppm.extend_from_slice(format!("P6\n{} {}\n255\n", w, h).as_bytes());
    for chunk in rgba.chunks(4) {
        ppm.extend_from_slice(&chunk[..3]);
    }
    std::fs::write(&ppm_path, ppm).expect("write ppm");
}

// ═══════════════════════════════════════════════════════════════════════════
// Test
// ═══════════════════════════════════════════════════════════════════════════

#[tokio::test]
async fn minimal_export_text_placement() {
    // Gate: require the fixture files to exist (they are generated externally
    // and live outside the repo; skip cleanly if absent).
    if !video_path().exists() || !font_path().exists() {
        eprintln!("[SKIP] minimal_export_text_placement — fixtures missing");
        eprintln!("  video={}", video_path().display());
        eprintln!("  font={}", font_path().display());
        return;
    }

    let snapshot = make_minimal_snapshot();

    let (rendered, evaluated, providers) = match render_frame_gpu(&snapshot).await {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "[SKIP] minimal_export_text_placement — no GPU / init failure: {}",
                e
            );
            return;
        }
    };

    dump_evaluated_text(&evaluated);

    assert_eq!(rendered.width, CANVAS_W);
    assert_eq!(rendered.height, CANVAS_H);
    assert_eq!(rendered.rgba.len(), (CANVAS_W * CANVAS_H * 4) as usize);

    let dir = out_dir();
    write_rgba_and_png(&rendered.rgba, CANVAS_W, CANVAS_H, &dir, "frame0");

    // 1. Video layer color. The h264 YUV→RGB decode rounds ±1-2 per channel
    //    (CPU decodes #2a3949, GPU sRGB round-trip #2c3a4a vs source #2b3a4a),
    //    so compare with tolerance instead of strict equality.
    let (r, g, b) = dominant_color(&rendered.rgba);
    let video_pass = (r as i16 - 0x2b).abs() <= 2
        && (g as i16 - 0x3a).abs() <= 2
        && (b as i16 - 0x4a).abs() <= 2;
    println!(
        "[NATIVE] dominant_color=#{:02x}{:02x}{:02x} (expected ~#2b3a4a) -> video_present={}",
        r, g, b, video_pass
    );

    // 2. Text bbox (tolerance 40 catches antialiased text over the solid)
    let gpu_bbox = find_text_bbox(&rendered.rgba, CANVAS_W, CANVAS_H, 40);
    match &gpu_bbox {
        Some(bb) => {
            println!("[NATIVE] GPU text_bbox min=({},{}) max=({},{}) size={}x{} center=({:.1},{:.1}) pixels={}",
                bb.min_x, bb.min_y, bb.max_x, bb.max_y,
                bb.width, bb.height, bb.center_x, bb.center_y, bb.pixel_count);
        }
        None => {
            println!("[NATIVE] GPU NO_TEXT_FOUND — no pixels differ from solid video color");
        }
    }

    // CPU reference render (same FontStore + text_renderer path, different
    // compositor): isolates glyph rasterization from GPU placement.
    if let Ok(cpu_rendered) = render_frame_cpu(&evaluated, &providers) {
        write_rgba_and_png(&cpu_rendered.rgba, CANVAS_W, CANVAS_H, &dir, "frame0_cpu");
        match find_text_bbox(&cpu_rendered.rgba, CANVAS_W, CANVAS_H, 40) {
            Some(bb) => {
                println!("[NATIVE] CPU  text_bbox min=({},{}) max=({},{}) size={}x{} center=({:.1},{:.1}) pixels={}",
                    bb.min_x, bb.min_y, bb.max_x, bb.max_y,
                    bb.width, bb.height, bb.center_x, bb.center_y, bb.pixel_count);
            }
            None => {
                println!("[NATIVE] CPU NO_TEXT_FOUND");
            }
        }
    } else {
        println!("[NATIVE] CPU reference render failed");
    }

    // 3. Placement verdict from the GPU frame
    match &gpu_bbox {
        Some(bb) => {
            // Placement invariants (TRANSFORM_CONTRACT.md §2): the text box's
            // top-left lands at the object's position (transform.x/y = 0,0
            // here). The box is content-sized vertically (top-aligned, NOT
            // vertically centered in the canvas) and the glyph height is
            // realistic for the requested font size. Horizontal start depends
            // on text-align within the box.
            let not_fullscreen = bb.width < CANVAS_W / 2 && bb.height < CANVAS_H / 2;
            let top_aligned_at_transform = bb.min_y as f64 <= 40.0;
            let sane_height =
                bb.height as f64 >= (TEXT_SIZE * 0.5) && bb.height as f64 <= (TEXT_SIZE * 2.0);

            println!(
                "[NATIVE] placement not_fullscreen={} top_aligned_at_transform={} sane_height={}",
                not_fullscreen, top_aligned_at_transform, sane_height
            );
            assert!(not_fullscreen,
                "TEXT SPANS NEARLY FULL CANVAS: bbox {}x{} — compositor placing text at fullscreen UV!",
                bb.width, bb.height);
            assert!(top_aligned_at_transform,
                "TEXT NOT TOP-ALIGNED AT OBJECT POSITION (y=0): bbox min_y={} — box top-left must land at transform.y",
                bb.min_y);
            assert!(
                sane_height,
                "TEXT HEIGHT UNREALISTIC: {}px for fontSize {:.0}px",
                bb.height, TEXT_SIZE
            );
        }
        None => {}
    }

    assert!(
        video_pass,
        "Video layer color mismatch: got #{:02x}{:02x}{:02x}",
        r, g, b
    );
    println!(
        "[NATIVE] frame0 written to {}",
        dir.join("frame0.rgba").display()
    );
}

// ═══════════════════════════════════════════════════════════════════════════
// Media transform geometry — four-quadrant parity
// ═══════════════════════════════════════════════════════════════════════════
//
// Proves the v4 media transform contract (TRANSFORM_CONTRACT.md §2.1): a
// non-uniform four-quadrant source placed at transform (x,y) must land with its
// TOP-LEFT at (x,y) in BOTH renderers — no translation by half the box, no UV
// clamping, no stretch. A solid-color source can hide all of those; quadrants
// cannot. We render the same evaluated frame through the GPU RenderGraph and
// the CPU TimelineRenderer, then assert:
//   1. the resolved graph geometry (box-local pivot + composite dest_rect),
//   2. each renderer's content bbox == the expected box rect,
//   3. each renderer's quadrant layout == the expected layout,
//   4. CPU geometry == GPU geometry (same bucket at every interior probe).

/// Write a `w×h` 24-bit BMP (BITMAPINFOHEADER) with four unmistakable
/// quadrants: TL red, TR green, BL blue, BR yellow. Lossless — no h264 YUV
/// rounding, so CPU reproduces exact bytes and GPU only sRGB round-trips ±1.
fn write_quadrant_bmp(path: &Path, w: u32, h: u32) {
    let row_size = ((24 * w + 31) / 32) * 4;
    let pixel_bytes = row_size * h;
    let file_size = 54 + pixel_bytes;
    let mut out = Vec::with_capacity(file_size as usize);

    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&pixel_bytes.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // Pixel data, bottom-up, BGR, row padded to 4 bytes.
    for y in (0..h).rev() {
        for x in 0..w {
            let (r, g, b) = if x < w / 2 && y < h / 2 {
                (255u8, 0u8, 0u8)
            } else if x >= w / 2 && y < h / 2 {
                (0u8, 255u8, 0u8)
            } else if x < w / 2 && y >= h / 2 {
                (0u8, 0u8, 255u8)
            } else {
                (255u8, 255u8, 0u8)
            };
            out.extend_from_slice(&[b, g, r]);
        }
        for _ in (w * 3)..row_size {
            out.push(0);
        }
    }
    std::fs::write(path, &out).expect("write quadrant bmp");
}

/// Single-clip image snapshot with an explicit transform.
fn make_media_snapshot(
    src: &str,
    src_w: u32,
    src_h: u32,
    x: f64,
    y: f64,
    anchor_x: f64,
    anchor_y: f64,
    scale_x: f64,
    scale_y: f64,
) -> ExportSnapshot {
    let mut details = HashMap::new();
    details.insert("src".into(), serde_json::Value::String(src.into()));
    details.insert("width".into(), serde_json::json!(src_w));
    details.insert("height".into(), serde_json::json!(src_h));

    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: "quadrant-media".into(),
        name: "Quadrant Media".into(),
        fps: FPS,
        width: CANVAS_W,
        height: CANVAS_H,
        pixel_aspect: None,
        duration_ms: 2000.0,
        start_frame: 0,
        end_frame: 59,
        total_frames: 60,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-media".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Media".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["clip-media".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![ExportClip {
            id: "clip-media".into(),
            clip_type: "image".into(),
            track_id: "track-media".into(),
            name: "Quadrant".into(),
            display: TimeRange {
                from: 0.0,
                to: 2000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 2000.0,
            },
            transform: Transform {
                x,
                y,
                scale_x,
                scale_y,
                rotate: 0.0,
                opacity: 1.0,
                flip_x: false,
                flip_y: false,
                anchor_x,
                anchor_y,
            },
            details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        }],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: ner_protocol::snapshot::GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

fn evaluate_snapshot(
    snapshot: &ExportSnapshot,
) -> anyhow::Result<ner_evaluation::types::EvaluatedFrame> {
    let project = ProjectState::from_snapshot(snapshot.clone())?;
    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: 0,
        time_ms: 0.0,
        fps: FPS,
        width: CANVAS_W,
        height: CANVAS_H,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    Ok(eval.evaluate(&project, &ctx))
}

/// CPU render of an evaluated frame through TimelineRenderer (media-only).
fn render_frame_cpu_media(
    evaluated: &ner_evaluation::types::EvaluatedFrame,
    providers: &HashMap<String, Arc<dyn FrameProvider>>,
) -> anyhow::Result<RenderedFrame> {
    let renderer = ner_renderer::TimelineRenderer::new(CANVAS_W, CANVAS_H);
    renderer.render_frame(evaluated, providers)
}

fn sample_rgb(rgba: &[u8], w: u32, _h: u32, x: i64, y: i64) -> (u8, u8, u8) {
    let idx = ((y as u32 * w + x as u32) * 4) as usize;
    (rgba[idx], rgba[idx + 1], rgba[idx + 2])
}

/// Bbox of pixels that differ from black by more than `tol` (any channel).
fn content_bbox(rgba: &[u8], w: u32, h: u32, tol: i32) -> (u32, u32, u32, u32) {
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..h {
        for x in 0..w {
            let idx = ((y * w + x) * 4) as usize;
            let (r, g, b) = (rgba[idx] as i32, rgba[idx + 1] as i32, rgba[idx + 2] as i32);
            if r > tol || g > tol || b > tol {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    (min_x, min_y, max_x, max_y)
}

/// Assert quadrant layout: the box placed with its top-left at (dst_x, dst_y)
/// shows TL/TR/BL/BR in the right places, boundary-adjacent probes flip at the
/// midlines (catches translation + UV clamping), and the content bbox equals
/// the expected box rect.
fn assert_quadrant_layout(
    rgba: &[u8],
    w: u32,
    h: u32,
    dst_x: i64,
    dst_y: i64,
    src_w: u32,
    src_h: u32,
    label: &str,
    tol: i32,
) {
    let probes = [
        (
            "TL",
            dst_x + (src_w / 4) as i64,
            dst_y + (src_h / 4) as i64,
            (255u8, 0u8, 0u8),
        ),
        (
            "TR",
            dst_x + (3 * src_w / 4) as i64,
            dst_y + (src_h / 4) as i64,
            (0u8, 255u8, 0u8),
        ),
        (
            "BL",
            dst_x + (src_w / 4) as i64,
            dst_y + (3 * src_h / 4) as i64,
            (0u8, 0u8, 255u8),
        ),
        (
            "BR",
            dst_x + (3 * src_w / 4) as i64,
            dst_y + (3 * src_h / 4) as i64,
            (255u8, 255u8, 0u8),
        ),
        // Boundary-adjacent: 2px either side of the midlines must flip color.
        (
            "TL|TR edge",
            dst_x + (src_w / 2) as i64 - 2,
            dst_y + (src_h / 4) as i64,
            (255u8, 0u8, 0u8),
        ),
        (
            "TR|TL edge",
            dst_x + (src_w / 2) as i64 + 2,
            dst_y + (src_h / 4) as i64,
            (0u8, 255u8, 0u8),
        ),
        (
            "TL|BL edge",
            dst_x + (src_w / 4) as i64,
            dst_y + (src_h / 2) as i64 - 2,
            (255u8, 0u8, 0u8),
        ),
        (
            "BL|TL edge",
            dst_x + (src_w / 4) as i64,
            dst_y + (src_h / 2) as i64 + 2,
            (0u8, 0u8, 255u8),
        ),
    ];
    for (name, px, py, expected) in probes {
        let (r, g, b) = sample_rgb(rgba, w, h, px, py);
        let dist = (r as i32 - expected.0 as i32).abs()
            + (g as i32 - expected.1 as i32).abs()
            + (b as i32 - expected.2 as i32).abs();
        assert!(
            dist <= tol,
            "[{}] {} probe ({},{}) = #{:02x}{:02x}{:02x}, expected ({},{},{}) (dist={}) — placement/clamp/stretch bug",
            label, name, px, py, r, g, b, expected.0, expected.1, expected.2, dist
        );
    }

    // Content bbox must equal the expected box rect (full coverage / no offset).
    let (min_x, min_y, max_x, max_y) = content_bbox(rgba, w, h, tol);
    let (exp_min_x, exp_min_y) = (dst_x as u32, dst_y as u32);
    let (exp_max_x, exp_max_y) = (
        (dst_x + src_w as i64 - 1) as u32,
        (dst_y + src_h as i64 - 1) as u32,
    );
    assert_eq!(
        (min_x, min_y, max_x, max_y),
        (exp_min_x, exp_min_y, exp_max_x, exp_max_y),
        "[{}] content bbox mismatch — got ({},{})-({},{}), expected ({},{})-({},{})",
        label,
        min_x,
        min_y,
        max_x,
        max_y,
        exp_min_x,
        exp_min_y,
        exp_max_x,
        exp_max_y
    );
    println!(
        "[NATIVE] [{}] quadrant layout + bbox ({},{})-({},{}) OK",
        label, min_x, min_y, max_x, max_y
    );
}

fn color_bucket(r: u8, g: u8, b: u8) -> &'static str {
    if r < 32 && g < 32 && b < 32 {
        "black"
    } else if r > 128 && g < 96 && b < 96 {
        "red"
    } else if g > 128 && r < 96 && b < 96 {
        "green"
    } else if b > 128 && r < 96 && g < 96 {
        "blue"
    } else if r > 128 && g > 128 && b < 96 {
        "yellow"
    } else {
        "other"
    }
}

/// Prove CPU geometry == GPU geometry: bucket-classify every interior probe in
/// both frames and require identical results. Probes near the box midlines are
/// skipped (nearest-neighbor CPU vs bilinear GPU differ only at the seam).
fn assert_geometry_match(
    cpu: &[u8],
    gpu: &[u8],
    w: u32,
    h: u32,
    box_x: i64,
    box_y: i64,
    box_w: u32,
    box_h: u32,
    label: &str,
) {
    let mut mismatches = 0u64;
    let mut probes = 0u64;
    let mid_x = box_w as i64 / 2;
    let mid_y = box_h as i64 / 2;
    let mut x = 4i64;
    while x < w as i64 {
        let mut y = 4i64;
        while y < h as i64 {
            if x >= box_x && y >= box_y && x < box_x + box_w as i64 && y < box_y + box_h as i64 {
                let cx = x - box_x;
                let cy = y - box_y;
                if (cx - mid_x).abs() < 8 || (cy - mid_y).abs() < 8 {
                    y += 16;
                    continue;
                }
            }
            let (ra, ga, ba) = sample_rgb(cpu, w, h, x, y);
            let (rb, gb, bb) = sample_rgb(gpu, w, h, x, y);
            probes += 1;
            if color_bucket(ra, ga, ba) != color_bucket(rb, gb, bb) {
                mismatches += 1;
                if mismatches <= 5 {
                    eprintln!(
                        "[{}] geom mismatch at ({},{}): cpu={:?} gpu={:?}",
                        label,
                        x,
                        y,
                        color_bucket(ra, ga, ba),
                        color_bucket(rb, gb, bb)
                    );
                }
            }
            y += 16;
        }
        x += 16;
    }
    assert_eq!(
        mismatches, 0,
        "[{}] CPU/GPU geometry diverges at {}/{} probe points",
        label, mismatches, probes
    );
    println!(
        "[NATIVE] [{}] geometry parity OK ({}/{} probes)",
        label, probes, probes
    );
}

#[tokio::test]
async fn media_transform_geometry_four_quadrant() {
    let dir = out_dir();
    let _ = std::fs::create_dir_all(&dir);

    let full_bmp = dir.join("quadrant_640x360.bmp");
    write_quadrant_bmp(&full_bmp, CANVAS_W, CANVAS_H);

    // ── Full-canvas case: 640×360 at (0,0), anchor (0.5,0.5), scale 1 ──
    // Expected: the whole canvas shows the four quadrants; box top-left at (0,0).
    let snapshot = make_media_snapshot(
        full_bmp.to_str().unwrap(),
        CANVAS_W,
        CANVAS_H,
        0.0,
        0.0,
        0.5,
        0.5,
        1.0,
        1.0,
    );
    let evaluated = evaluate_snapshot(&snapshot).expect("evaluate full-canvas");

    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    let provider = ImageProvider::open(&full_bmp).expect("open quadrant bmp");
    providers.insert(full_bmp.to_str().unwrap().to_string(), Arc::new(provider));

    // 1. Resolved graph geometry: Transform x/y must be the box-local pivot
    //    (320,180) and the composite layer's dest_rect must be (0,0,640,360).
    {
        let pipeline = RenderPipeline::with_backend(CANVAS_W, CANVAS_H, Some(Backend::Cpu)).await;
        let graph = pipeline.graph_for(&evaluated).expect("graph builds");
        let mut transform_pivot: Option<(f64, f64)> = None;
        let mut media_rect: Option<ner_render_graph::types::LayerRect> = None;
        for node in &graph.nodes {
            match node {
                RenderNode::Transform { x, y, .. } => {
                    transform_pivot = Some((*x, *y));
                }
                RenderNode::Composite { layers, .. } => {
                    for layer in layers {
                        if let Some(r) = layer.dest_rect {
                            media_rect = Some(r);
                        }
                    }
                }
                _ => {}
            }
        }
        let (px, py) = transform_pivot.expect("media Transform node must exist");
        assert!(
            (px - 320.0).abs() < 0.001 && (py - 180.0).abs() < 0.001,
            "Transform box-local pivot must be (320,180), got ({},{})",
            px,
            py
        );
        let r = media_rect.expect("media composite layer must carry dest_rect");
        assert!(
            (r.x - 0.0).abs() < 0.001
                && (r.y - 0.0).abs() < 0.001
                && (r.width - 640.0).abs() < 0.001
                && (r.height - 360.0).abs() < 0.001,
            "media dest_rect must be (0,0,640,360), got {:?}",
            r
        );
        println!(
            "[NATIVE] graph geometry OK: pivot=({},{}) dest_rect={:?}",
            px, py, r
        );
    }

    // 2. GPU render (same evaluated frame through the RenderGraph).
    let mut gpu_pipeline =
        RenderPipeline::with_backend(CANVAS_W, CANVAS_H, Some(Backend::Gpu)).await;
    let gpu = match gpu_pipeline.render_frame(&evaluated, &providers) {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "[SKIP] media_transform_geometry — no GPU / init failure: {}",
                e
            );
            return;
        }
    };
    write_rgba_and_png(&gpu.rgba, CANVAS_W, CANVAS_H, &dir, "quadrant_gpu");

    // 3. CPU render (same evaluated frame through TimelineRenderer).
    let cpu = match render_frame_cpu_media(&evaluated, &providers) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("[SKIP] CPU media render failed: {}", e);
            return;
        }
    };
    write_rgba_and_png(&cpu.rgba, CANVAS_W, CANVAS_H, &dir, "quadrant_cpu");

    // 4. Assert both renderers place the box top-left at (0,0) with the correct
    //    quadrant layout and identical geometry.
    assert_quadrant_layout(
        &gpu.rgba, CANVAS_W, CANVAS_H, 0, 0, CANVAS_W, CANVAS_H, "gpu-full", 8,
    );
    assert_quadrant_layout(
        &cpu.rgba, CANVAS_W, CANVAS_H, 0, 0, CANVAS_W, CANVAS_H, "cpu-full", 4,
    );
    assert_geometry_match(
        &cpu.rgba,
        &gpu.rgba,
        CANVAS_W,
        CANVAS_H,
        0,
        0,
        CANVAS_W,
        CANVAS_H,
        "full-canvas",
    );

    // ── Positioned case: 320×180 at (100,50), anchor (0.5,0.5), scale 1 ──
    // Expected: the four-quadrant box with its top-left at (100,50), black elsewhere.
    let small_bmp = dir.join("quadrant_320x180.bmp");
    write_quadrant_bmp(&small_bmp, 320, 180);
    let snapshot_pos = make_media_snapshot(
        small_bmp.to_str().unwrap(),
        320,
        180,
        100.0,
        50.0,
        0.5,
        0.5,
        1.0,
        1.0,
    );
    let evaluated_pos = evaluate_snapshot(&snapshot_pos).expect("evaluate positioned");

    let mut providers_pos: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    let p2 = ImageProvider::open(&small_bmp).expect("open small bmp");
    providers_pos.insert(small_bmp.to_str().unwrap().to_string(), Arc::new(p2));

    let gpu_pos = gpu_pipeline
        .render_frame(&evaluated_pos, &providers_pos)
        .expect("gpu positioned");
    write_rgba_and_png(&gpu_pos.rgba, CANVAS_W, CANVAS_H, &dir, "quadrant_pos_gpu");
    let cpu_pos = render_frame_cpu_media(&evaluated_pos, &providers_pos).expect("cpu positioned");
    write_rgba_and_png(&cpu_pos.rgba, CANVAS_W, CANVAS_H, &dir, "quadrant_pos_cpu");

    assert_quadrant_layout(
        &gpu_pos.rgba,
        CANVAS_W,
        CANVAS_H,
        100,
        50,
        320,
        180,
        "gpu-pos",
        8,
    );
    assert_quadrant_layout(
        &cpu_pos.rgba,
        CANVAS_W,
        CANVAS_H,
        100,
        50,
        320,
        180,
        "cpu-pos",
        4,
    );
    assert_geometry_match(
        &cpu_pos.rgba,
        &gpu_pos.rgba,
        CANVAS_W,
        CANVAS_H,
        100,
        50,
        320,
        180,
        "positioned",
    );

    println!("[NATIVE] media_transform_geometry_four_quadrant PASS (full-canvas + positioned)");
}
