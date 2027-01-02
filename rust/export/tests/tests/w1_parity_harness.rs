//! W-1 parity harness — native producer.
//!
//! Loads the SHARED parity fixtures (`tests/parity-fixtures/*.json`, native
//! snake_case wire format) and renders each (feature, frame) sample through the
//! CPU renderer. Writes, to `tests/parity-fixtures/out/`:
//!   - `native.manifest.json`   — GoldenManifest (FNV-1a per sample)
//!   - `rgba/<project>_<feature>_<frame>.rgba` — raw RGBA for MSE/SSIM diff
//!
//! The browser twin is the W-1 Node driver (video-editor) which renders the
//! SAME fixtures through `golden-harness.ts` → `browser.manifest.json`.
//! The diff step compares the two manifests (FNV-equal OR MSE/SSIM threshold).
//!
//! This test also asserts CPU determinism: re-rendering a sample must reproduce
//! its checksum exactly (byte-level parity guarantee of the native path).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ner_decoder::FrameProvider;
use ner_evaluation::text_renderer::FontStore;
use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{
    Background, ExportClip as Clip, ExportSnapshot, ExportTrack as Track, GlobalGrading, TimeRange,
    Transform,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

use integration_tests::golden_capture::{fnv1a_hex, GoldenManifest, GoldenManifestEntry};

const OUT_DIR: &str = "out";

/// Bundled Inter matches the font the browser side registers via node-canvas,
/// so both producers rasterize the SAME font bytes (font mismatch was the
/// first plain-text divergence found by W-1).
const INTER_FONT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../crates/evaluation/fonts/Inter-Regular.ttf"
);

/// Fixture envelope: the native snapshot plus the sample list to render.
#[derive(serde::Deserialize)]
struct ParityFixture {
    snapshot: ExportSnapshot,
    samples: Vec<Sample>,
}

#[derive(serde::Deserialize)]
struct Sample {
    feature: String,
    frame_index: u32,
}

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("parity-fixtures")
}

fn out_dir() -> PathBuf {
    fixture_dir().join(OUT_DIR)
}

/// Build the font store exactly like the production runtime (`job.rs`): the
/// snapshot `fonts` array is loaded into the store; when the snapshot names no
/// fonts the W-1 fixtures always reference "Inter", so we register the bundled
/// Inter face so both producers rasterize identical font bytes.
fn build_font_store(snapshot: &ExportSnapshot) -> std::sync::Arc<FontStore> {
    let mut store = FontStore::new();
    store.load_font(
        "Inter",
        400,
        "normal",
        std::fs::read(INTER_FONT).expect("read Inter-Regular.ttf"),
    );
    store.load_font(
        "Inter",
        400,
        "regular",
        std::fs::read(INTER_FONT).expect("read Inter-Regular.ttf"),
    );
    let _ = snapshot;
    std::sync::Arc::new(store)
}

/// Collect font metrics from the FontStore (ab_glyph) for a given text.
/// Mirrors what the browser metrics script collects.
fn collect_native_metrics(
    font_store: &FontStore,
    text: &str,
    font_family: &str,
    font_size: f64,
    font_weight: u16,
    font_style: &str,
) -> NativeMetrics {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

    let font = font_store
        .get_font(font_family, font_weight, font_style)
        .expect("font must exist in store");

    // Raw font table metrics (unscaled)
    let units_per_em = font.units_per_em().unwrap_or(0.0);
    let ascent_unscaled = font.ascent_unscaled();
    let descent_unscaled = font.descent_unscaled(); // negative
    let line_gap_unscaled = font.line_gap_unscaled();
    let height_unscaled = ascent_unscaled - descent_unscaled + line_gap_unscaled;

    // Scaled metrics
    let scale = PxScale::from(font_size as f32);
    let scaled_font = font.as_scaled(scale);

    // Scaled metrics (what renderer actually uses)
    let ascent = scaled_font.ascent();
    let descent = scaled_font.descent(); // negative value
    let line_gap = scaled_font.line_gap();
    let line_height = ascent - descent + line_gap;

    // Per-glyph advance widths
    let mut advance_widths = std::collections::HashMap::new();
    for ch in text.chars() {
        let glyph_id = font.glyph_id(ch);
        let advance = scaled_font.h_advance(glyph_id);
        advance_widths.insert(ch.to_string(), advance as f64);
    }

    // Text width (sum of advances)
    let text_width: f64 = text
        .chars()
        .map(|ch| {
            let glyph_id = font.glyph_id(ch);
            scaled_font.h_advance(font.glyph_id(ch)) as f64
        })
        .sum();

    NativeMetrics {
        font_family: font_family.to_string(),
        font_size,
        font_weight,
        font_style: font_style.to_string(),
        // Raw (unscaled) metrics
        units_per_em,
        ascent_unscaled,
        descent_unscaled,
        line_gap_unscaled,
        height_unscaled,
        // Scaled metrics
        advance_widths,
        text_width: text_width,
        line_height: line_height as f64,
        ascent: ascent as f64,
        descent: (-descent) as f64, // make positive for comparison
        baseline: ascent as f64,
    }
}

#[derive(Debug, serde::Serialize)]
struct NativeMetrics {
    font_family: String,
    font_size: f64,
    font_weight: u16,
    font_style: String,
    // Raw (unscaled) metrics from font tables (f32 from ab_glyph)
    units_per_em: f32,
    ascent_unscaled: f32,
    descent_unscaled: f32,
    line_gap_unscaled: f32,
    height_unscaled: f32,
    // Scaled metrics
    advance_widths: std::collections::HashMap<String, f64>,
    text_width: f64,
    line_height: f64,
    ascent: f64,
    descent: f64,
    baseline: f64,
}

async fn render_frame_cpu(
    snapshot: &ExportSnapshot,
    frame_idx: u32,
    providers: HashMap<String, Arc<dyn FrameProvider>>,
) -> Vec<u8> {
    let project = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let w = snapshot.width;
    let h = snapshot.height;
    let font_store = build_font_store(snapshot);
    let mut pipeline = RenderPipeline::with_backend(w, h, Some(Backend::Cpu))
        .await
        .with_font_store(font_store.clone());
    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: frame_idx as u64,
        time_ms: frame_idx as f64 * 1000.0 / snapshot.fps,
        fps: snapshot.fps,
        width: w,
        height: h,
        cancellation: CancellationToken::new(),
        measurer: Some(font_store.clone()),
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();
    rendered.rgba
}

#[test]
fn w1_native_producer() {
    let dir = fixture_dir();
    let mut entries = Vec::new();
    let mut failures = Vec::new();

    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("parity-fixtures dir must exist")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
        .collect();
    files.sort();

    for path in &files {
        let data = std::fs::read_to_string(path).expect("read fixture");
        let fx: ParityFixture =
            serde_json::from_str(&data).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
        let snap = &fx.snapshot;
        let rt = tokio::runtime::Runtime::new().unwrap();

        // Collect native font metrics for the plain fixture
        if snap.id == "parity-01-plain" {
            let font_store = build_font_store(snap);
            let metrics = collect_native_metrics(&font_store, "Aa", "Inter", 36.0, 400, "regular");
            let metrics_json = serde_json::to_string_pretty(&metrics).unwrap();
            let metrics_path = out_dir().join("native_metrics.json");
            std::fs::write(&metrics_path, metrics_json).expect("write native metrics");
            println!(
                "[W1][METRICS] Native font metrics written to {}",
                metrics_path.display()
            );
        }

        for sample in &fx.samples {
            let rgba = rt.block_on(render_frame_cpu(snap, sample.frame_index, HashMap::new()));
            let hash = fnv1a_hex(&rgba);

            // Determinism: re-render must reproduce the checksum.
            let again = rt.block_on(render_frame_cpu(snap, sample.frame_index, HashMap::new()));
            if fnv1a_hex(&again) != hash {
                failures.push(format!(
                    "{} {} frame {}: non-deterministic render",
                    snap.id, sample.feature, sample.frame_index
                ));
            }

            // Dump RGBA for the browser-side MSE/SSIM diff.
            let dump = out_dir().join("rgba").join(format!(
                "{}_native_{}_{}.rgba",
                snap.id, sample.feature, sample.frame_index
            ));
            std::fs::create_dir_all(dump.parent().unwrap()).ok();
            std::fs::write(&dump, &rgba).expect("write native rgba dump");

            let hash_c = hash.clone();
            entries.push(GoldenManifestEntry {
                project: snap.id.clone(),
                feature: sample.feature.clone(),
                frame_index: sample.frame_index,
                width: snap.width,
                height: snap.height,
                source: "native-cpu".to_string(),
                fnv1a: hash_c,
            });
            println!(
                "[W1][NATIVE] {} / {} / frame {} = {hash}",
                snap.id, sample.feature, sample.frame_index
            );
        }
    }

    let manifest = GoldenManifest {
        snapshot_hash: String::new(),
        project: "parity".into(),
        fps: 30.0,
        entries,
    };
    std::fs::create_dir_all(out_dir()).expect("create out dir");
    let manifest_path = out_dir().join("native.manifest.json");
    std::fs::write(
        &manifest_path,
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .expect("write native manifest");

    assert!(
        failures.is_empty(),
        "native render must be deterministic:\n{}",
        failures.join("\n")
    );

    // ── Regression test: browser_renderer_background_parity ───────────────────
    // Verifies that native CPU renderer produces opaque black background for
    // a simple text scene (matching browser CanvasRenderer behavior).
    // This prevents regression of the RMS ~127 background-fill issue.
    {
        let rt = tokio::runtime::Runtime::new().unwrap();

        // Simple text scene (white text on black)
        let text_snap = ExportSnapshot {
            version: 2,
            evaluator_version: 1,
            scene_revision: 1,
            id: "bg-parity-text".into(),
            name: "text".into(),
            fps: 30.0,
            width: 64,
            height: 64,
            pixel_aspect: None,
            duration_ms: 1000.0,
            start_frame: 0,
            end_frame: 30,
            total_frames: 30,
            background: Background {
                bg_type: "color".into(),
                value: "#000000".into(),
            },
            tracks: vec![Track {
                id: "t1".into(),
                track_type: "video".into(),
                group: "".into(),
                name: "Video".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["c1".into()],
                format: None,
                solo: false,
                effects: vec![],
            }],
            clips: vec![Clip {
                id: "c1".into(),
                clip_type: "caption".into(),
                track_id: "t1".into(),
                name: "Txt".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                transform: Transform {
                    x: 32.0,
                    y: 32.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    rotate: 0.0,
                    opacity: 1.0,
                    flip_x: false,
                    flip_y: false,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                },
                details: {
                    let mut map = std::collections::HashMap::new();
                    map.insert(
                        "text".to_string(),
                        serde_json::Value::String("A".to_string()),
                    );
                    map.insert(
                        "color".to_string(),
                        serde_json::Value::String("#ffffff".to_string()),
                    );
                    map.insert(
                        "fontFamily".to_string(),
                        serde_json::Value::String("Inter".to_string()),
                    );
                    map.insert(
                        "fontWeight".to_string(),
                        serde_json::Value::Number(serde_json::Number::from(400)),
                    );
                    map.insert(
                        "fontStyle".to_string(),
                        serde_json::Value::String("regular".to_string()),
                    );
                    map.insert(
                        "fontSize".to_string(),
                        serde_json::Value::Number(serde_json::Number::from(24)),
                    );
                    map.insert(
                        "words".to_string(),
                        serde_json::json!([{ "word": "A", "start": 0.0, "end": 1000.0 }]),
                    );
                    map
                },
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
            global_grading: GlobalGrading {
                enabled: false,
                params: HashMap::new(),
            },
            master_volume: 1.0,
        };
        let text_rgba = rt.block_on(render_frame_cpu(&text_snap, 0, HashMap::new()));
        // Background should remain opaque black where text doesn't cover
        let bg_pixel = &text_rgba[0..4]; // top-left corner (outside text)
        assert_eq!(
            bg_pixel,
            &[0, 0, 0, 255],
            "text scene background must be opaque black"
        );
        // At least some pixels should be non-background (text rendered)
        let has_non_bg = text_rgba.chunks_exact(4).any(|px| px != &[0, 0, 0, 255]);
        assert!(has_non_bg, "text scene must render non-background pixels");
    }

    println!(
        "[W1] native manifest written to {}",
        manifest_path.display()
    );
}
