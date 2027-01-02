use std::collections::HashMap;
use std::sync::Arc;

use ner_decoder::{FrameProvider, VideoFrame};
use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

use integration_tests::golden_capture::{
    compute_snapshot_hash, fnv1a_hex, native_dump_path, GoldenManifest, GoldenManifestEntry,
};

const W: u32 = 64;
const H: u32 = 64;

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

fn colormatte_clip(id: &str, color: &str, display: TimeRange) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String(color.into()));
    ExportClip {
        id: id.into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: format!("CM {}", id),
        display: display.clone(),
        trim: display,
        transform: default_transform(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

/// Build a snapshot for a named feature with a single clip and optional effect.
fn feature_snapshot(
    id: &str,
    clip: ExportClip,
    transition: Option<ExportTransition>,
) -> ExportSnapshot {
    ExportSnapshot {
        version: ner_protocol::snapshot::SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: id.into(),
        name: id.into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 200.0,
        start_frame: 0,
        end_frame: 5,
        total_frames: 6,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![clip.id.clone()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip],
        transitions: transition.map(|t| vec![t]).unwrap_or_default(),
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Render a single frame via the CPU renderer (deterministic; no GPU needed).
async fn render_frame_cpu(
    snapshot: &ExportSnapshot,
    frame_idx: u32,
    providers: HashMap<String, Arc<dyn FrameProvider>>,
) -> Vec<u8> {
    let project = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let w = snapshot.width;
    let h = snapshot.height;
    let mut pipeline = RenderPipeline::with_backend(w, h, Some(Backend::Cpu)).await;
    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: frame_idx as u64,
        time_ms: frame_idx as f64 * 1000.0 / snapshot.fps,
        fps: snapshot.fps,
        width: w,
        height: h,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();
    rendered.rgba
}

/// Render a (feature, frame) sample through the native CPU path and return the
/// FNV-1a checksum of the RGBA output.
fn capture_native_checksum(snapshot: &ExportSnapshot, feature: &str, frame_idx: u32) -> String {
    capture_native_checksum_with_providers(snapshot, feature, frame_idx, HashMap::new())
}

/// Same as `capture_native_checksum`, but allows supplying media providers
/// (required for video/image clips).
fn capture_native_checksum_with_providers(
    snapshot: &ExportSnapshot,
    feature: &str,
    frame_idx: u32,
    providers: HashMap<String, Arc<dyn FrameProvider>>,
) -> String {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let rgba = rt.block_on(render_frame_cpu(snapshot, frame_idx, providers));
    let hash = fnv1a_hex(&rgba);
    // Optionally dump RGBA so the browser harness can be diffed byte-for-byte.
    if std::env::var("NATIVE_DIAG").is_ok() {
        std::fs::create_dir_all(
            native_dump_path(&snapshot.id, feature, frame_idx)
                .parent()
                .unwrap(),
        )
        .ok();
        std::fs::write(native_dump_path(&snapshot.id, feature, frame_idx), &rgba).ok();
    }
    hash
}

fn add_entry(
    manifest: &mut GoldenManifest,
    snapshot: &ExportSnapshot,
    feature: &str,
    frame_idx: u32,
) {
    manifest.add(GoldenManifestEntry {
        project: snapshot.id.clone(),
        feature: feature.to_string(),
        frame_index: frame_idx,
        width: W,
        height: H,
        source: "native-cpu".to_string(),
        fnv1a: capture_native_checksum(snapshot, feature, frame_idx),
    });
}

// ═══════════════════════════════════════════════════════════════
// Golden-Frame Harness — native CPU reference checksums
// ═══════════════════════════════════════════════════════════════

#[test]
fn golden_harness_colormatte() {
    let snap = feature_snapshot(
        "golden-harness",
        colormatte_clip(
            "cm1",
            "#FF0000",
            TimeRange {
                from: 0.0,
                to: 200.0,
            },
        ),
        None,
    );
    let mut manifest = GoldenManifest {
        snapshot_hash: compute_snapshot_hash(&snap),
        project: snap.id.clone(),
        fps: snap.fps,
        entries: vec![],
    };
    add_entry(&mut manifest, &snap, "colormatte", 0);
    add_entry(&mut manifest, &snap, "colormatte", 3);

    // Native CPU rendering is deterministic: re-render must match the captured
    // checksum exactly (byte-level parity guarantee).
    let re_render = capture_native_checksum(&snap, "colormatte", 0);
    assert_eq!(
        manifest.entry_for("colormatte", 0).unwrap().fnv1a,
        re_render,
        "CPU render must be deterministic — same snapshot, same checksum"
    );
    // A static colormatte scene is identical at every frame.
    assert_eq!(
        manifest.entry_for("colormatte", 0).unwrap().fnv1a,
        manifest.entry_for("colormatte", 3).unwrap().fnv1a,
        "static colormatte frames must be identical"
    );

    println!(
        "[HARNESS] colormatte frame0={} frame3={}",
        manifest.entry_for("colormatte", 0).unwrap().fnv1a,
        manifest.entry_for("colormatte", 3).unwrap().fnv1a
    );
}

#[test]
fn golden_harness_brightness_effect() {
    let mut clip = colormatte_clip(
        "cm1",
        "#808080",
        TimeRange {
            from: 0.0,
            to: 200.0,
        },
    );
    clip.applied_effects = vec![Effect {
        id: "eff1".into(),
        kind: "brightness".into(),
        enabled: true,
        params: HashMap::from([("brightness".into(), serde_json::json!(50.0))]),
    }];
    let snap = feature_snapshot("golden-harness-brightness", clip, None);
    let hash = capture_native_checksum(&snap, "brightness", 0);

    // A brightness shift must change pixels vs the un-effected clip.
    let plain = feature_snapshot(
        "golden-harness-brightness",
        colormatte_clip(
            "cm1",
            "#808080",
            TimeRange {
                from: 0.0,
                to: 200.0,
            },
        ),
        None,
    );
    let plain_hash = capture_native_checksum(&plain, "plain", 0);
    assert_ne!(hash, plain_hash, "brightness effect must change output");
    println!("[HARNESS] brightness effect fnv1a={}", hash);
}

/// Synthetic solid-color media provider for video/image clips.
struct SolidProvider {
    width: u32,
    height: u32,
    r: u8,
    g: u8,
    b: u8,
}

impl FrameProvider for SolidProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<VideoFrame> {
        let mut data = vec![0u8; (self.width * self.height * 4) as usize];
        for chunk in data.chunks_mut(4) {
            chunk[0] = self.r;
            chunk[1] = self.g;
            chunk[2] = self.b;
            chunk[3] = 255;
        }
        Ok(VideoFrame {
            width: self.width,
            height: self.height,
            data,
            pts_ms: 0.0,
            synthetic: false,
        })
    }
}

/// A video clip that samples from a `src` key in providers (full-canvas, identity transform).
fn video_clip(id: &str, src: &str, display: TimeRange) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("src".into(), serde_json::Value::String(src.into()));
    details.insert("width".into(), serde_json::json!(W as f64));
    details.insert("height".into(), serde_json::json!(H as f64));
    ExportClip {
        id: id.into(),
        clip_type: "video".into(),
        track_id: "track-1".into(),
        name: format!("Video {}", id),
        display: display.clone(),
        trim: display,
        transform: default_transform(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

/// Build a typed provider map from a solid-color source.
fn solid_provider_map() -> HashMap<String, Arc<dyn FrameProvider>> {
    let mut m: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    m.insert(
        "solid".into(),
        Arc::new(SolidProvider {
            width: W,
            height: H,
            r: 255,
            g: 255,
            b: 255,
        }),
    );
    m
}

#[test]
fn golden_harness_mask_changes_pixels() {
    // Canonical mask shape (matches engine ClipMasks + native parser):
    // details.masks = { "masks": [ { type, x, y, width, height, inverted } ] }
    let mut clip = video_clip(
        "v1",
        "solid",
        TimeRange {
            from: 0.0,
            to: 200.0,
        },
    );
    clip.details.insert(
        "masks".into(),
        serde_json::json!({
            "masks": [{
                "type": "rectangle",
                "x": 0.5, "y": 0.5, "width": 0.5, "height": 1.0,
                "inverted": false,
            }]
        }),
    );
    let masked = feature_snapshot("golden-harness-mask", clip, None);
    let masked_hash =
        capture_native_checksum_with_providers(&masked, "mask", 0, solid_provider_map());

    let plain = feature_snapshot(
        "golden-harness-mask",
        video_clip(
            "v1",
            "solid",
            TimeRange {
                from: 0.0,
                to: 200.0,
            },
        ),
        None,
    );
    let plain_hash =
        capture_native_checksum_with_providers(&plain, "plain", 0, solid_provider_map());
    assert_ne!(masked_hash, plain_hash, "mask must change output");
    println!("[HARNESS] mask fnv1a={}", masked_hash);
}

// ═══════════════════════════════════════════════════════════════
// Regression project fixture
// ═══════════════════════════════════════════════════════════════

fn load_fixture(name: &str) -> ExportSnapshot {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name);
    assert!(path.exists(), "Fixture not found: {}", path.display());
    let data = std::fs::read_to_string(&path).expect("Failed to read fixture");
    serde_json::from_str(&data).expect("Failed to deserialize fixture")
}

/// The shared regression project must load, pass preflight validation, and
/// render deterministic golden frames through the native CPU path. This is the
/// "Regression project" checkbox in the Feature Completion Contract: every
/// release re-renders it and diffs the checksums against the manifest.
#[test]
fn golden_harness_regression_project() {
    let snap = load_fixture("regression_project.json");
    assert_eq!(
        snap.version, 2,
        "regression fixture must be a frozen v2 snapshot"
    );

    // Preflight gate: the fixture must pass structural validation (no silent drops).
    let validation = ner_preflight::validator::validate_snapshot(&snap);
    assert!(
        validation.valid,
        "regression fixture must pass preflight validation: {:?}",
        validation.structural_errors
    );

    // Render 3 spaced frames deterministically. Video clip needs the solid provider.
    let providers = solid_provider_map();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let frames = [0u32, 30, 60].map(|f| {
        let project = ProjectState::from_snapshot(snap.clone()).unwrap();
        let mut pipeline = rt.block_on(RenderPipeline::with_backend(
            snap.width,
            snap.height,
            Some(Backend::Cpu),
        ));
        let eval = EvaluationEngine::new();
        let ctx = FrameContext {
            frame_index: f as u64,
            time_ms: f as f64 * 1000.0 / snap.fps,
            fps: snap.fps,
            width: snap.width,
            height: snap.height,
            cancellation: CancellationToken::new(),
            measurer: None,
        };
        let evaluated = eval.evaluate(&project, &ctx);
        let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();
        (f, fnv1a_hex(&rendered.rgba))
    });

    for (f, hash) in &frames {
        println!("[HARNESS] regression frame{}={}", f, hash);
    }

    // Determinism: re-rendering the same frame must reproduce the checksum.
    let re = capture_native_checksum(&snap, "regression", 0);
    assert_eq!(
        frames[0].1, re,
        "regression render must be deterministic — same snapshot, same checksum"
    );
    assert_ne!(
        frames[0].1, frames[2].1,
        "animated regression project must differ between early and late frames"
    );
}
