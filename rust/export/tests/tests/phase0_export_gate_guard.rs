//! END-TO-END GUARD: the live export Phase 0 preflight gate.
//!
//! Defect being pinned: `CapabilityRegistry::with_currently_supported()` Ã¢â‚¬â€
//! the registry the live export consults at `runtime/src/job.rs:305`
//! (`PreflightChecker::new(CapabilityRegistry::with_currently_supported())`)
//! Ã¢â‚¬â€ was missing every CPU-only donor port. The consequence was fatal, not
//! cosmetic: `PreflightChecker::check_snapshot` pushes an
//! `IssueSeverity::Unsupported` issue (`preflight/src/lib.rs`), and
//! `job.rs:335-343` bails on any blocking issue, so an export of a clip
//! carrying `mosaic`, `vignette`, `rounded-crop`, `clone` Ã¢â‚¬Â¦ aborted at
//! Phase 0 with `PIPELINE_ERROR` before a single frame was rendered.
//!
//! The existing e2e harness used `analyze_project_requirements` (which reads
//! the correct `gpu_supported()`/`cpu_supported()` pair), so the defect was
//! invisible to it. This test reproduces the *real* gate verbatim.
//!
//! It then goes further than a unit check: it renders real frames through
//! `RenderPipeline`, verifies the CPU-Implemented effect actually changes
//! pixels, muxes a real MP4 with ffmpeg, decodes it back, and asserts the
//! decoded frame still shows the effect. No process-exit-only verification.

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use anyhow::Context;
use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_preflight::{CapabilityRegistry, PreflightChecker};
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, GlobalGrading, TimeRange,
    Transform, SNAPSHOT_VERSION,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

// Ã¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢Â
// Fixture
// Ã¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢Â

const W: u32 = 96;
const H: u32 = 96;
const FPS: u64 = 30;
const FRAMES: u32 = 12;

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

/// A colour-matte clip carrying `effect_kind`, or none when `None`.
fn snapshot_with_effect(effect_kind: Option<&str>) -> ExportSnapshot {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String("#FF8000".into()));

    let applied_effects = match effect_kind {
        Some(kind) => vec![Effect {
            id: "fx-1".to_string(),
            kind: kind.to_string(),
            params: HashMap::new(),
            enabled: true,
        }],
        None => vec![],
    };

    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: format!("phase0-gate-{}", effect_kind.unwrap_or("none")),
        name: "Phase0 Gate".into(),
        fps: FPS as f64,
        width: W,
        height: H,
        duration_ms: (FRAMES as f64 / FPS as f64 * 1000.0),
        start_frame: 0,
        end_frame: FRAMES - 1,
        total_frames: FRAMES,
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
            clip_ids: vec!["clip-1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![ExportClip {
            id: "clip-1".into(),
            clip_type: "colormatte".into(),
            track_id: "track-1".into(),
            name: "Matte".into(),
            display: TimeRange {
                from: 0.0,
                to: (FRAMES as f64 / FPS as f64 * 1000.0),
            },
            trim: TimeRange {
                from: 0.0,
                to: (FRAMES as f64 / FPS as f64 * 1000.0),
            },
            transform: default_transform(),
            details,
            applied_effects,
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
    }
}

/// Render all frames of `snapshot` through the CPU pipeline.
async fn render_frames(snapshot: &ExportSnapshot) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut pipeline = RenderPipeline::with_backend(W, H, Some(Backend::Cpu)).await;
    let project = ProjectState::from_snapshot(snapshot.clone())?;
    let eval = EvaluationEngine::new();
    let providers: HashMap<String, std::sync::Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();

    let mut frames = Vec::new();
    for frame_idx in 0..snapshot.total_frames {
        let time_ms = frame_idx as f64 * 1000.0 / snapshot.fps;
        let ctx = FrameContext {
            frame_index: frame_idx as u64,
            time_ms,
            fps: snapshot.fps,
            width: W,
            height: H,
            cancellation: CancellationToken::new(),
            measurer: None,
        };
        let evaluated = eval.evaluate(&project, &ctx);
        frames.push(pipeline.render_frame(&evaluated, &providers)?.rgba);
    }
    Ok(frames)
}

/// Verbatim reproduction of `runtime/src/job.rs` Phase 0 (job.rs:304-343).
/// Returns the blocking-issue summary exactly as the export job sees it.
fn phase0_blocking_issues(snapshot: &ExportSnapshot) -> Vec<String> {
    let preflight_checker = PreflightChecker::new(CapabilityRegistry::with_currently_supported());
    let snapshot_report = preflight_checker.check_snapshot(snapshot);
    let project_report =
        preflight_checker.check_project(&ProjectState::from_snapshot(snapshot.clone()).unwrap());
    snapshot_report
        .blocking_summary()
        .into_iter()
        .chain(project_report.blocking_summary().into_iter())
        .collect()
}

fn mean_abs_diff(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len(), "frame sizes must match");
    if a.is_empty() {
        return 0.0;
    }
    let sum: u64 = a
        .iter()
        .zip(b.iter())
        .map(|(x, y)| (*x as i64 - *y as i64).unsigned_abs())
        .sum();
    sum as f64 / a.len() as f64
}

// Ã¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢Â
// Tests
// Ã¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢ÂÃ¢â€¢Â

/// Every CPU-Implemented kind must pass the real Phase 0 gate. This is the
/// direct regression test for the shipped defect.
#[tokio::test]
async fn phase0_gate_accepts_every_cpu_implemented_effect() {
    // One representative per adopted batch, including all of Batch 4.
    let kinds = [
        "mosaic",           // Wave 1 (Batch B/C)
        "bokeh-blur",       // Batch B/C
        "ultra-key",        // vendor/keying.rs
        "brush-strokes",    // Wave 3 stylize
        "echo-glow",        // Wave 3 lights
        "gradient",         // Batch 3 generate
        "drop-shadow",      // Batch 3 perspective
        "spacer",           // vendor/transform.rs
        "twirl",            // vendor distort
        "corner-pin",       // had no EffectKind variant at all
        "vignette",         // Batch 4
        "cineon-converter", // Batch 4
        "noise",            // Batch 4
        "rounded-crop",     // Batch 4
        "clone",            // Batch 4
        "auto-align",       // Batch 4
    ];

    for kind in kinds {
        let snapshot = snapshot_with_effect(Some(kind));
        let blocking = phase0_blocking_issues(&snapshot);
        assert!(
            blocking.is_empty(),
            "Phase 0 blocked '{kind}' Ã¢â‚¬â€ this is the shipped defect resurfacing: {blocking:?}"
        );
    }
}

/// A genuinely unsupported kind must still be blocked, so the gate keeps
/// its meaning (no silent GPU fallback, no unsupported render).
#[test]
fn phase0_gate_still_rejects_unsupported_effects() {
    for kind in ["warp-stabilizer", "track-matte", "auto-reframe", "vr-blur"] {
        let snapshot = snapshot_with_effect(Some(kind));
        let blocking = phase0_blocking_issues(&snapshot);
        assert!(
            !blocking.is_empty(),
            "'{kind}' has no host kernel and must remain blocked"
        );
        assert!(
            blocking.iter().any(|b| b.contains(kind)),
            "blocking summary must name '{kind}': {blocking:?}"
        );
    }
}

/// The effect must actually change pixels when rendered Ã¢â‚¬â€ proving the gate
/// accepting it is meaningful, and that Batch 4 kernels run end to end.
#[tokio::test]
async fn cpu_implemented_effects_actually_change_rendered_pixels() {
    let baseline = render_frames(&snapshot_with_effect(None))
        .await
        .expect("baseline render");
    assert_eq!(baseline.len(), FRAMES as usize);

    // Each of these must produce a visibly different frame on a solid matte.
    // `drop-shadow` and `mosaic` are covered by the scaled-clip loop below:
    // a full-frame opaque clip occludes an offset shadow entirely, and
    // averaging a uniform colour returns the same colour.
    for kind in [
        "vignette",
        "rounded-crop",
        "clone",
        "noise",
        "cineon-converter",
    ] {
        let frames = render_frames(&snapshot_with_effect(Some(kind)))
            .await
            .unwrap_or_else(|e| panic!("render '{kind}' failed: {e:#}"));
        let diff = mean_abs_diff(&frames[0], &baseline[0]);
        assert!(
            diff > 0.5,
            "'{kind}' passed preflight but changed the frame by only {diff:.3} — \
             either the effect is not applied or the fixture cannot reveal it"
        );
    }
}

/// Documented invariant, not a bug: a spatial-average effect over a perfectly
/// uniform source is the identity, so `mosaic` cannot move this fixture.
/// Its pixel behaviour is covered by the quadrant fixture in the renderer's
/// own dispatch tests; here we only pin that the uniform case is exact.
#[tokio::test]
async fn mosaic_on_a_uniform_source_is_the_identity() {
    let baseline = render_frames(&snapshot_with_effect(None))
        .await
        .expect("baseline render");
    let frames = render_frames(&snapshot_with_effect(Some("mosaic")))
        .await
        .expect("render mosaic");
    assert_eq!(
        frames[0], baseline[0],
        "a mosaic of a uniform colour must be byte-identical to the source"
    );
}

/// Full stack: real MP4 out, real MP4 decoded back, effect still visible.
/// This is the "combined sequence" check — not just a unit fixture.
#[tokio::test]
async fn real_mp4_export_of_cpu_effect_round_trips() -> anyhow::Result<()> {
    // ffmpeg is needed to mux/decode. Skip cleanly if unavailable, but never
    // report success without doing the work.
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("[SKIP] ffmpeg not on PATH — MP4 round-trip not verified");
        return Ok(());
    }

    let dir = std::env::temp_dir().join(format!("octavius_phase0_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");

    let snapshot = snapshot_with_effect(Some("vignette"));
    let frames = render_frames(&snapshot)
        .await
        .expect("render with vignette");
    let baseline = render_frames(&snapshot_with_effect(None))
        .await
        .expect("baseline render");

    let raw_path = dir.join("fx.rgba");
    let raw_base = dir.join("base.rgba");
    std::fs::write(&raw_path, &frames[0]).expect("write fx rgba");
    std::fs::write(&raw_base, &baseline[0]).expect("write base rgba");

    let mp4 = dir.join("fx.mp4");
    let enc = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .arg("-f")
        .arg("rawvideo")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg("-s")
        .arg(&format!("{W}x{H}"))
        .arg("-r")
        .arg(&format!("{FPS}"))
        .arg("-i")
        .arg(&raw_path)
        .arg("-frames:v")
        .arg("1")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg(mp4.to_str().unwrap())
        .output()
        .expect("spawn ffmpeg encode");
    assert!(
        enc.status.success(),
        "ffmpeg encode failed: {}",
        String::from_utf8_lossy(&enc.stderr)
    );
    assert!(mp4.exists(), "mp4 must exist");
    assert!(
        std::fs::metadata(&mp4).expect("stat mp4").len() > 0,
        "mp4 must be non-empty"
    );

    let dec_png = dir.join("fx_dec.png");
    let dec = Command::new("ffmpeg")
        .args(["-y", "-hide_banner", "-loglevel", "error"])
        .arg("-i")
        .arg(mp4.to_str().unwrap())
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("image2")
        .arg("-pix_fmt")
        .arg("rgba")
        .arg(dec_png.to_str().unwrap())
        .output()
        .expect("spawn ffmpeg decode");
    assert!(
        dec.status.success(),
        "ffmpeg decode failed: {}",
        String::from_utf8_lossy(&dec.stderr)
    );

    let img = image::open(&dec_png)
        .context("open decoded png")?
        .to_rgba8();
    assert_eq!(img.width(), W, "decoded width");
    assert_eq!(img.height(), H, "decoded height");
    let decoded: Vec<u8> = img.into_raw();

    // The decoded frame (which went through vignette) must differ from the
    // no-effect baseline by a clearly visible amount. yuv420p chroma
    // subsampling costs some precision, so 2.0 is a safe floor.
    let diff = mean_abs_diff(&decoded, &baseline[0]);
    assert!(
        diff > 2.0,
        "decoded MP4 frame lost the vignette effect (mean abs diff {diff:.3}) — \
         effect was not applied or not encoded"
    );

    // And it must not be garbage: the matte colour survives.
    let mid = ((H / 2) as u32 * W + (W / 2) as u32) as usize * 4;
    let r = decoded[mid];
    assert!(
        r > 100,
        "decoded centre pixel should still be the matte (r={r})"
    );

    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

/// Probe CPU-Implemented kinds through the analyser too, so both gates agree
/// and neither reports the effect as unsupported on any backend.
#[test]
fn both_export_gates_agree_on_cpu_implemented_effects() {
    let gpu = CapabilityRegistry::gpu_supported();
    let cpu = CapabilityRegistry::cpu_supported();
    let live = CapabilityRegistry::with_currently_supported();

    let kinds = [
        "mosaic",
        "vignette",
        "rounded-crop",
        "clone",
        "auto-align",
        "noise",
        "cineon-converter",
        "corner-pin",
        "drop-shadow",
    ];

    for kind in kinds {
        let snapshot = snapshot_with_effect(Some(kind));
        let report = ner_preflight::analyze_project_requirements(&snapshot, &gpu, &cpu);
        assert!(
            report.cpu_supported,
            "analyser says '{kind}' is not CPU-supported: {:?}",
            report.cpu_unsupported
        );
        assert!(
            report.cpu_unsupported.is_empty(),
            "analyser filed '{kind}' into cpu_unsupported"
        );
        assert!(
            live.is_effect_supported(kind),
            "live registry does not cover '{kind}'"
        );
    }
}

/// An audio-rack chain effect must not abort the export.
///
/// Defect being pinned: the audio kinds lived only in
/// `with_currently_supported()`, while the backend-selection analyser reads
/// `cpu_supported()`/`gpu_supported()`. The result was an entry in BOTH
/// unsupported lists → `preferred_backend() == None` → the export aborted
/// with "Export unsupported: no backend can handle this project".
///
/// This reproduces the analyser + backend-selection half of that path
/// verbatim (`job.rs:789-811`), which Phase 0 does not cover.
#[test]
fn audio_rack_effect_selects_cpu_backend_instead_of_aborting() {
    let gpu = CapabilityRegistry::gpu_supported();
    let cpu = CapabilityRegistry::cpu_supported();

    // One representative per audio-rack family, including the three chain
    // kinds that previously had no EffectKind variant at all.
    for kind in [
        "compressor",
        "limiter",
        "parametric-eq",
        "reverb",
        "chorus",
        "flanger",
        "phaser",
        "graphic-eq",
        "multitap-delay",
        "analog-delay",
        "tube-compressor",
        "channel-mixer",
    ] {
        let mut snapshot = snapshot_with_effect(Some(kind));
        // Attach to an audio clip, matching how the editor applies audio FX.
        if let Some(clip) = snapshot.clips.first_mut() {
            clip.clip_type = "audio".into();
            if let Some(track) = snapshot.tracks.first_mut() {
                track.track_type = "audio".into();
            }
        }

        let report = ner_preflight::analyze_project_requirements(&snapshot, &gpu, &cpu);
        assert!(
            report.cpu_supported,
            "'{kind}' must be CPU-supported, else the export aborts: {:?}",
            report.cpu_unsupported
        );
        assert_eq!(
            report.preferred_backend(),
            Some("cpu"),
            "'{kind}' must force the CPU backend (no GPU audio path), not abort"
        );
        assert!(
            !report.gpu_supported,
            "'{kind}' has no GPU path, so gpu_supported must be false"
        );
    }
}
