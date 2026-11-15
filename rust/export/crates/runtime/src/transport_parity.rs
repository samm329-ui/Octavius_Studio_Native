//! Transport-parity gate: legacy WS-coupled pipeline vs in-process library.
//!
//! This module tests the **mechanical extraction** of the export pipeline
//! from its WS-coupled implementation (`job::run_export_pipeline`) into the
//! in-process library (`pipeline::run_export_job`), not the editor/export
//! mathematics. Both sides consume the same crates (evaluation, renderer,
//! encoder, audio, muxer, snapshot, preflight, decoder); the gate fails if
//! the extraction changed observable behavior.
//!
//! Design rules (binding):
//! - Same snapshot in, same settings forced on both sides. The known
//!   CRF/bitrate product divergence is excluded by construction: the harness
//!   pins identical `ExportSettings` rather than comparing product defaults.
//! - Both sides build render state with the same constructor
//!   (`ProjectState::from_snapshot`), isolating pipeline-vs-pipeline.
//! - Transport concepts are excluded from comparison and asserted absent on
//!   the new side instead: no `download_url`, no WS envelopes, no service
//!   registration, no HTTP. Timestamps and durations are wall-clock and are
//!   never compared.
//! - Comparison is per fixture and per property. Deterministic fixtures use
//!   exact comparison; a bounded tolerance is allowed only for explicitly
//!   documented decoder nondeterminism, never as a blanket threshold.
//! - The old pipeline runs with no sockets: it takes broadcast/mpsc channels
//!   and a `LifecycleManager`, all constructed in-process. The WS/HTTP
//!   layers (`server`, `session`, `http_server`) are never started.
//! - Do not change the pipeline to make these tests pass; these tests expose
//!   whether the extraction changed existing behavior.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ner_decoder::{AudioProvider, FrameProvider, VideoProvider};
use ner_protocol::messages::{
    ColorRange, Container, ExportSettings, Quality, ServerMessage, VideoCodec,
};
use ner_protocol::snapshot::{
    Background, ExportClip, ExportKeyframeTrack, ExportSnapshot, ExportTrack, ExportTransition,
    Keyframe, TimeRange, Transform, SNAPSHOT_VERSION,
};
use ner_snapshot::ProjectState;
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;

use crate::events::{EventSink, LogRecord, Outcome, Progress};
use crate::job::run_export_pipeline;
use crate::lifecycle::LifecycleManager;
use crate::pipeline::{default_assets_dir, run_export_job, PipelineInput};

// ─── Terminal outcome (transport-neutral) ─────────────────────────────

/// Observable terminal state, stripped of transport envelopes, timestamps,
///
/// and free-text messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Terminal {
    Completed,
    Cancelled,
    Failed,
}

/// Map the legacy pipeline's `Result` to a terminal outcome, mirroring
/// `JobManager::submit`: cancellation reports CANCELLED even when the error
/// text differs; any other error is a failure. WS envelopes are transport
/// glue owned by the caller, so the mapping reads the `Result`, not them.
fn map_old_terminal(cancelled: bool, result_is_ok: bool) -> Terminal {
    if cancelled {
        Terminal::Cancelled
    } else if result_is_ok {
        Terminal::Completed
    } else {
        Terminal::Failed
    }
}

fn map_new_terminal(
    result: &Result<crate::pipeline::PipelineSummary, crate::error::ExportError>,
) -> Terminal {
    use crate::error::ExportError;
    match result {
        Ok(_) => Terminal::Completed,
        Err(ExportError::Cancelled) => Terminal::Cancelled,
        Err(_) => Terminal::Failed,
    }
}

// ─── Per-fixture tolerance (never blanket) ────────────────────────────

/// Allowed pixel divergence for one fixture. `Exact` is the default and the
/// requirement for every deterministic fixture. `Bounded` is permitted only
/// with a documented decoder-nondeterminism justification recorded on the
/// case that uses it. The variant is reserved for that purpose even while
/// every current fixture holds `Exact`.
#[derive(Debug, Clone, Copy)]
enum PixelTolerance {
    Exact,
    #[allow(dead_code)]
    Bounded {
        /// Maximum |a-b| per channel per byte.
        max_abs_diff: u8,
        /// Maximum number of differing bytes allowed (RGBA buffer).
        max_pixels: usize,
    },
}

/// Count differing bytes and the worst channel deviation between two
/// equal-length RGBA buffers.
fn count_pixel_diffs(a: &[u8], b: &[u8]) -> (usize, u8) {
    assert_eq!(a.len(), b.len(), "frame byte length must match");
    a.iter()
        .zip(b.iter())
        .fold((0, 0), |(bytes, worst), (&x, &y)| {
            let d = x.abs_diff(y);
            (bytes + usize::from(d > 0), worst.max(d))
        })
}

/// Peak absolute sample value; 0.0 for empty mixes.
fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()))
}

// ─── Harness sink (records everything; product `RecordingSink` drops logs) ─

#[derive(Debug, Default)]
struct HarnessSink {
    progress: parking_lot::Mutex<Vec<Progress>>,
    outcomes: parking_lot::Mutex<Vec<Outcome>>,
    logs: parking_lot::Mutex<Vec<LogRecord>>,
}

impl EventSink for HarnessSink {
    fn on_progress(&self, progress: Progress) {
        self.progress.lock().push(progress);
    }
    fn on_log(&self, record: LogRecord) {
        self.logs.lock().push(record);
    }
    fn on_outcome(&self, outcome: Outcome) {
        self.outcomes.lock().push(outcome);
    }
}

// ─── Shared inputs (identical on both sides) ──────────────────────────

const W: u32 = 64;
const H: u32 = 64;
const FPS: u32 = 30;

fn parity_settings() -> ExportSettings {
    ExportSettings {
        width: W,
        height: H,
        fps: FPS,
        codec: VideoCodec::H264,
        container: Container::Mp4,
        quality: Quality::High,
        color_range: ColorRange::Full,
        ..Default::default()
    }
}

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

fn colormatte_clip(id: &str, color: &str, from: f64, to: f64) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String(color.into()));
    ExportClip {
        id: id.into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: format!("CM {id}"),
        display: TimeRange { from, to },
        trim: TimeRange {
            from: 0.0,
            to: to - from,
        },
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

fn video_track(clip_ids: Vec<String>) -> ExportTrack {
    ExportTrack {
        id: "track-1".into(),
        track_type: "video".into(),
        group: String::new(),
        name: "Video".into(),
        order: 0,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids,
        format: None,
        solo: false,
        effects: vec![],
    }
}

fn base_snapshot(id: &str, total_frames: u32, duration_ms: f64) -> ExportSnapshot {
    ExportSnapshot {
        version: SNAPSHOT_VERSION,
        evaluator_version: 1,
        scene_revision: 1,
        id: id.into(),
        name: format!("parity {id}"),
        fps: FPS as f64,
        width: W,
        height: H,
        duration_ms,
        start_frame: 0,
        end_frame: total_frames,
        total_frames,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![],
        clips: vec![],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: Default::default(),
        master_volume: 1.0,
    }
}

/// Red 2-frame colormatte (mirrors `end_to_end_test::make_colormatte_snapshot`).
fn colormatte_snapshot() -> ExportSnapshot {
    let mut snapshot = base_snapshot("colormatte", 2, 66.0);
    snapshot.tracks = vec![video_track(vec!["clip-1".into()])];
    snapshot.clips = vec![colormatte_clip("clip-1", "#FF0000", 0.0, 66.0)];
    snapshot
}

/// Text overlay over the colormatte base. `fonts` stays empty so both sides
/// resolve the bundled Inter fallback deterministically (no downloads).
fn text_snapshot() -> ExportSnapshot {
    let mut snapshot = colormatte_snapshot();
    snapshot.id = "text".into();
    let mut details = HashMap::new();
    details.insert(
        "fontFamily".into(),
        serde_json::Value::String("Arial".into()),
    );
    details.insert("text".into(), serde_json::Value::String("parity".into()));
    details.insert("fontSize".into(), serde_json::Value::from(24.0));
    snapshot.clips.push(ExportClip {
        id: "clip-text".into(),
        clip_type: "text".into(),
        track_id: "track-1".into(),
        name: "Text Overlay".into(),
        display: TimeRange {
            from: 0.0,
            to: 66.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 66.0,
        },
        transform: default_transform(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    });
    snapshot.tracks[0].clip_ids.push("clip-text".into());
    snapshot
}

/// Red → blue dissolve BETWEEN (6 frames at 30fps over a 200ms window).
fn transition_snapshot() -> ExportSnapshot {
    let mut snapshot = base_snapshot("transition", 6, 200.0);
    snapshot.tracks = vec![video_track(vec!["out".into(), "inc".into()])];
    snapshot.clips = vec![
        colormatte_clip("out", "#FF0000", 0.0, 100.0),
        colormatte_clip("inc", "#0000FF", 100.0, 200.0),
    ];
    snapshot.transitions = vec![ExportTransition {
        id: "t1".into(),
        kind: "cross-dissolve".into(),
        family: "dissolve".into(),
        shader: "cross-dissolve".into(),
        outgoing_clip_id: "out".into(),
        incoming_clip_id: Some("inc".into()),
        duration_ms: 66.0,
        alignment: "center".into(),
        easing: "linear".into(),
        params: HashMap::new(),
        resolved_controls: HashMap::new(),
        reverse: false,
        placement: Some("BETWEEN".into()),
    }];
    snapshot
}

/// Opacity keyframes 1.0 → 0.0 → 1.0 across 4 frames (linear interpolation).
fn keyframed_snapshot() -> ExportSnapshot {
    let mut snapshot = base_snapshot("keyframes", 4, 133.0);
    snapshot.tracks = vec![video_track(vec!["clip-1".into()])];
    snapshot.clips = vec![colormatte_clip("clip-1", "#00FF00", 0.0, 133.0)];
    let mut properties = HashMap::new();
    properties.insert(
        "opacity".to_string(),
        ExportKeyframeTrack {
            property: "opacity".into(),
            keyframes: vec![
                Keyframe {
                    id: "k1".into(),
                    time: 0.0,
                    value: 1.0,
                    interpolation: "linear".into(),
                    handles: None,
                    outgoing_interpolation: None,
                    incoming_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
                Keyframe {
                    id: "k2".into(),
                    time: 66.0,
                    value: 0.0,
                    interpolation: "linear".into(),
                    handles: None,
                    outgoing_interpolation: None,
                    incoming_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
                Keyframe {
                    id: "k3".into(),
                    time: 133.0,
                    value: 1.0,
                    interpolation: "linear".into(),
                    handles: None,
                    outgoing_interpolation: None,
                    incoming_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
            ],
            default_value: 1.0,
            value_type_name: Some("number".into()),
        },
    );
    snapshot
        .keyframes_by_clip
        .insert("clip-1".into(), properties);
    snapshot
}

// ─── Side drivers ─────────────────────────────────────────────────────

struct SideOutput {
    terminal: Terminal,
    /// New side: caller-chosen path. Old side: path parsed from the
    /// `ExportCompleted` WS JSON (never the `download_url`).
    output_path: PathBuf,
    /// Rendered frame indices observed on the progress channel, in order.
    progress_frames: Vec<u64>,
    /// Old side only: completion ids delivered (exactly-once check).
    completions: Vec<String>,
    /// Old side only: raw WS JSON strings (envelope presence check).
    cmd_json: Vec<String>,
    /// Debug text of a pipeline-level error (transport glue maps it; the
    /// harness records it for failure diagnostics, never compares it).
    error_text: Option<String>,
}

fn drain_mpsc(rx: &mut mpsc::Receiver<String>) -> Vec<String> {
    let mut out = Vec::new();
    while let Ok(msg) = rx.try_recv() {
        out.push(msg);
    }
    out
}

/// Drive the legacy pipeline in-process (no sockets) and collect its
/// observable terminal state.
async fn run_old_side(
    snapshot: ExportSnapshot,
    settings: ExportSettings,
    job_id: &str,
    cancel: CancellationToken,
) -> SideOutput {
    let (progress_tx, mut progress_rx) = broadcast::channel(512);
    let (completion_tx, mut completion_rx) = broadcast::channel(8);
    let (log_tx, _) = broadcast::channel(512);
    let (cmd_tx, mut cmd_rx) = mpsc::channel(128);
    let lifecycle = Arc::new(LifecycleManager::new(300));

    let result = run_export_pipeline(
        job_id.to_string(),
        snapshot,
        settings,
        progress_tx,
        completion_tx,
        log_tx,
        cmd_tx,
        cancel.clone(),
        false,
        lifecycle,
    )
    .await;

    let mut progress_frames = Vec::new();
    while let Ok(p) = progress_rx.try_recv() {
        progress_frames.push(p.frame_index);
    }
    let cmd_json = drain_mpsc(&mut cmd_rx);

    let mut completed_path: Option<PathBuf> = None;
    for msg in &cmd_json {
        if let Ok(ServerMessage::ExportCompleted(done)) = serde_json::from_str::<ServerMessage>(msg)
        {
            completed_path = Some(PathBuf::from(done.output_path));
        }
    }

    // Exactly-once: one completion id, then silence (bounded wait so a
    // missing completion fails instead of hanging the suite).
    let mut completions = Vec::new();
    while let Ok(recv) =
        tokio::time::timeout(Duration::from_millis(200), completion_rx.recv()).await
    {
        match recv {
            Ok(id) => completions.push(id),
            Err(_) => break,
        }
    }

    let terminal = map_old_terminal(cancel.is_cancelled(), result.is_ok());
    // Completion delivery is transport-glue responsibility (`JobManager`
    // owns it in production, `ExportService::settle` on the new side), so on
    // the error path the harness records — but does not require — it. The
    // success path must still deliver exactly one completion.
    if result.is_ok() {
        assert_eq!(
            completions,
            vec![job_id.to_string()],
            "old pipeline success must deliver exactly one completion"
        );
        // Pin the legacy transport concept being retired: the WS envelope
        // carries a `download_url` the new side must never emit (negative
        // assertions cover the new side; this documents the old contract).
        let has_download_url = cmd_json.iter().any(|msg| {
            serde_json::from_str::<serde_json::Value>(msg)
                .ok()
                .and_then(|v| v.get("download_url").cloned())
                .and_then(|u| u.as_str().map(|s| !s.is_empty()))
                .unwrap_or(false)
        });
        assert!(
            has_download_url,
            "old success must carry a download_url envelope"
        );
    }

    SideOutput {
        terminal,
        output_path: completed_path.unwrap_or_default(),
        progress_frames,
        completions,
        cmd_json,
        error_text: result.err().map(|e| format!("{e:#}")),
    }
}

/// Drive the new in-process pipeline and collect the same observables.
async fn run_new_side(
    snapshot: ExportSnapshot,
    settings: ExportSettings,
    job_id: &str,
    output_path: PathBuf,
    sink: &HarnessSink,
    cancel: &CancellationToken,
) -> SideOutput {
    let state = ProjectState::from_snapshot(snapshot.clone()).expect("valid fixture snapshot");
    let input = PipelineInput {
        job_id: job_id.to_string(),
        snapshot,
        state,
        settings,
        assets_dir: default_assets_dir(),
        output_path: output_path.clone(),
        diagnostic: false,
        matte_provider: None,
    };
    let result = run_export_job(input, sink, cancel).await;
    let progress_frames = sink.progress.lock().iter().map(|p| p.frame_index).collect();
    SideOutput {
        terminal: map_new_terminal(&result),
        output_path,
        progress_frames,
        completions: vec![],
        cmd_json: vec![],
        error_text: result.err().map(|e| e.to_string()),
    }
}

// ─── Decoded-artifact comparison ──────────────────────────────────────

struct Artifacts {
    frames: Vec<Vec<u8>>,
    width: u32,
    height: u32,
    audio: Option<Vec<f32>>,
    sample_rate: Option<u32>,
    channels: Option<u16>,
}

/// Decode every frame of an exported mp4 plus its audio track. Panics (not
/// silent skips) when the file cannot be opened: a missing output is a
/// parity finding, never an excuse.
fn decode_artifacts(path: &Path, total_frames: u32, fps: u32) -> Artifacts {
    let video = VideoProvider::open_blocking(path)
        .unwrap_or_else(|e| panic!("decode output video {}: {e}", path.display()));
    let (width, height) = video.dimensions();
    let frames = (0..total_frames)
        .map(|i| {
            let time_ms = (f64::from(i) / f64::from(fps)) * 1000.0;
            video
                .get_frame(time_ms)
                .unwrap_or_else(|e| panic!("decode frame {i} of {}: {e}", path.display()))
                .data
        })
        .collect();
    let (audio, sample_rate, channels) = match AudioProvider::open(path) {
        Ok(provider) => {
            let decoded = provider.decoded();
            (
                Some(decoded.data.clone()),
                Some(decoded.sample_rate),
                Some(decoded.channels),
            )
        }
        Err(_) => (None, None, None),
    };
    Artifacts {
        frames,
        width,
        height,
        audio,
        sample_rate,
        channels,
    }
}

fn assert_frames_match(case: &str, tolerance: PixelTolerance, old: &Artifacts, new: &Artifacts) {
    assert_eq!(
        (old.width, old.height),
        (new.width, new.height),
        "{case}: dimensions"
    );
    assert_eq!(old.frames.len(), new.frames.len(), "{case}: frame count");
    for (i, (a, b)) in old.frames.iter().zip(new.frames.iter()).enumerate() {
        match tolerance {
            PixelTolerance::Exact => assert!(
                a == b,
                "{case}: frame {i} differs ({} of {} bytes differ)",
                a.iter().zip(b.iter()).filter(|(x, y)| x != y).count(),
                a.len()
            ),
            PixelTolerance::Bounded {
                max_abs_diff,
                max_pixels,
            } => {
                let (pixels, worst) = count_pixel_diffs(a, b);
                assert!(
                    pixels <= max_pixels && worst <= max_abs_diff,
                    "{case}: frame {i} outside declared bound \
                     (pixels={pixels} max {max_pixels}, worst={worst} max {max_abs_diff})"
                );
            }
        }
    }
}

fn assert_audio_match(case: &str, old: &Artifacts, new: &Artifacts) {
    assert_eq!(
        old.audio.is_some(),
        new.audio.is_some(),
        "{case}: audio presence"
    );
    assert_eq!(old.sample_rate, new.sample_rate, "{case}: sample rate");
    assert_eq!(old.channels, new.channels, "{case}: channels");
    if let (Some(a), Some(b)) = (&old.audio, &new.audio) {
        assert_eq!(
            a.len(),
            b.len(),
            "{case}: sample count (peaks {}/{})",
            peak(a),
            peak(b)
        );
        assert!(
            a == b,
            "{case}: PCM differs (old peak {}, new peak {})",
            peak(a),
            peak(b)
        );
    }
}

/// Run one fixture through both pipelines and compare decoded artifacts.
/// Wall-clock durations and log text are never compared.
async fn assert_side_parity(
    case: &str,
    tolerance: PixelTolerance,
    snapshot: ExportSnapshot,
    total_frames: u32,
    workdir: &Path,
) {
    let settings = parity_settings();
    let old_id = format!("parity-old-{case}");
    let new_id = format!("parity-new-{case}");
    let new_output = workdir.join(format!("{new_id}.mp4"));

    let old = run_old_side(
        snapshot.clone(),
        settings.clone(),
        &old_id,
        CancellationToken::new(),
    )
    .await;
    let sink = HarnessSink::default();
    let new = run_new_side(
        snapshot,
        settings,
        &new_id,
        new_output.clone(),
        &sink,
        &CancellationToken::new(),
    )
    .await;

    assert_eq!(
        old.terminal,
        Terminal::Completed,
        "{case}: old side terminal ({:?})",
        old.error_text
    );
    assert_eq!(
        new.terminal,
        Terminal::Completed,
        "{case}: new side terminal ({:?})",
        new.error_text
    );
    assert_eq!(
        old.completions,
        vec![old_id.clone()],
        "{case}: old exactly-once completion"
    );
    assert_eq!(
        sink.outcomes.lock().len(),
        0,
        "{case}: run_export_job delivers no Outcome (service owns it)"
    );

    assert!(
        old.output_path.as_os_str().len() > 0,
        "{case}: old output path present"
    );
    assert!(new_output.exists(), "{case}: new output exists");
    for path in [&old.output_path, &new_output] {
        let size = std::fs::metadata(path)
            .unwrap_or_else(|e| panic!("{case}: stat {}: {e}", path.display()))
            .len();
        assert!(
            size > 1000,
            "{case}: {} too small ({size}b)",
            path.display()
        );
    }

    let old_art = decode_artifacts(&old.output_path, total_frames, FPS);
    let new_art = decode_artifacts(&new_output, total_frames, FPS);
    assert_frames_match(case, tolerance, &old_art, &new_art);
    assert_audio_match(case, &old_art, &new_art);

    assert!(
        !old.progress_frames.is_empty(),
        "{case}: old progress observed"
    );
    assert!(
        !new.progress_frames.is_empty(),
        "{case}: new progress observed"
    );
}

// ─── Pure-helper tests (anti-vacuity: the comparator must catch drift) ─

#[test]
fn terminal_mapping_matches_submit_semantics() {
    // Mirrors `JobManager::submit`: a cancelled token reports CANCELLED even
    // when the pipeline error text differs; envelopes are glue, the Result
    // plus the token decide.
    assert_eq!(map_old_terminal(true, false), Terminal::Cancelled);
    assert_eq!(map_old_terminal(true, true), Terminal::Cancelled);
    assert_eq!(map_old_terminal(false, false), Terminal::Failed);
    assert_eq!(map_old_terminal(false, true), Terminal::Completed);
}

#[test]
fn pixel_diff_counter_catches_single_byte_mutation() {
    // If the comparator ever becomes a stub that always passes, this fails.
    let a = vec![10u8, 20, 30, 40];
    let same = vec![10u8, 20, 30, 40];
    let mutated = vec![10u8, 20, 31, 40];
    assert_eq!(count_pixel_diffs(&a, &same), (0, 0));
    assert_eq!(count_pixel_diffs(&a, &mutated), (1, 1));
}

#[test]
fn peak_measures_loudest_sample() {
    assert_eq!(peak(&[]), 0.0);
    assert_eq!(peak(&[0.25, -0.5, 0.1]), 0.5);
}

// ─── Synthetic matrix (exact) ─────────────────────────────────────────

async fn with_workdir(case: &str) -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix(&format!("parity-{case}-"))
        .tempdir()
        .expect("workdir")
}

#[tokio::test]
async fn parity_colormatte_is_exact() {
    let dir = with_workdir("colormatte").await;
    assert_side_parity(
        "colormatte",
        PixelTolerance::Exact,
        colormatte_snapshot(),
        2,
        dir.path(),
    )
    .await;
}

#[tokio::test]
async fn parity_text_is_exact() {
    let dir = with_workdir("text").await;
    assert_side_parity(
        "text",
        PixelTolerance::Exact,
        text_snapshot(),
        2,
        dir.path(),
    )
    .await;
}

#[tokio::test]
async fn parity_transition_is_exact() {
    let dir = with_workdir("transition").await;
    assert_side_parity(
        "transition",
        PixelTolerance::Exact,
        transition_snapshot(),
        6,
        dir.path(),
    )
    .await;
}

#[tokio::test]
async fn parity_keyframes_is_exact() {
    let dir = with_workdir("keyframes").await;
    assert_side_parity(
        "keyframes",
        PixelTolerance::Exact,
        keyframed_snapshot(),
        4,
        dir.path(),
    )
    .await;
}

/// Unknown transition kinds must be handled identically on both sides.
/// `"dissolve"` is a blend-mode name, not a transition kind (the valid kind
/// is `cross-dissolve`): whatever each pipeline does with it — degrade or
/// block — the extraction must not have changed the answer.
#[tokio::test]
async fn unknown_transition_kind_agrees() {
    let dir = with_workdir("unknown-kind").await;
    let mut snapshot = transition_snapshot();
    snapshot.id = "unknown-kind".into();
    if let Some(t) = snapshot.transitions.get_mut(0) {
        t.kind = "dissolve".into();
        t.shader = "dissolve".into();
    }
    let settings = parity_settings();
    let old = run_old_side(
        snapshot.clone(),
        settings.clone(),
        "parity-old-unknown-kind",
        CancellationToken::new(),
    )
    .await;
    let sink = HarnessSink::default();
    let new = run_new_side(
        snapshot,
        settings,
        "parity-new-unknown-kind",
        dir.path().join("parity-new-unknown-kind.mp4"),
        &sink,
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(
        old.terminal, new.terminal,
        "unknown-kind handling diverged (old={:?} {:?}, new={:?} {:?})",
        old.terminal, old.error_text, new.terminal, new.error_text
    );
}

// ─── Media matrix (real decode/mux; generated deterministic sources) ─
///
/// Sources are synthesized with ffmpeg (`testsrc` video + `sine` audio):
/// fully deterministic inputs exercising the real decode → mix → mux path.
/// Skipped with a loud message (not silently) when ffmpeg is unavailable.

fn generate_media_assets(dir: &Path) -> (PathBuf, PathBuf) {
    let ffmpeg = ner_decoder::find_ffmpeg().expect("ffmpeg for fixture generation");
    let video = dir.join("parity-video.mp4");
    let audio = dir.join("parity-audio.wav");
    for (args, out) in [
        (
            vec![
                "-y",
                "-f",
                "lavfi",
                "-i",
                "testsrc=size=64x64:rate=30:duration=1",
                "-c:v",
                "mpeg4",
                "-pix_fmt",
                "yuv420p",
            ],
            &video,
        ),
        (
            vec![
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=1",
                "-ar",
                "44100",
                "-ac",
                "2",
                "-c:a",
                "pcm_s16le",
            ],
            &audio,
        ),
    ] {
        let status = std::process::Command::new(&ffmpeg)
            .args(&args)
            .arg(out)
            .status()
            .unwrap_or_else(|e| panic!("run ffmpeg for {}: {e}", out.display()));
        assert!(
            status.success(),
            "ffmpeg fixture generation failed for {}",
            out.display()
        );
        assert!(
            std::fs::metadata(out).map(|m| m.len()).unwrap_or(0) > 1000,
            "fixture too small: {}",
            out.display()
        );
    }
    (video, audio)
}

fn media_snapshot(video_src: &Path, audio_src: &Path) -> ExportSnapshot {
    let mut snapshot = base_snapshot("media", FPS, 1000.0);
    snapshot.tracks = vec![
        video_track(vec!["v1".into()]),
        ExportTrack {
            id: "track-2".into(),
            track_type: "audio".into(),
            group: String::new(),
            name: "Audio".into(),
            order: 1,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["a1".into()],
            format: None,
            solo: false,
            effects: vec![],
        },
    ];
    let mut video_details = HashMap::new();
    video_details.insert(
        "src".into(),
        serde_json::Value::String(video_src.to_string_lossy().into_owned()),
    );
    let mut audio_details = HashMap::new();
    audio_details.insert(
        "src".into(),
        serde_json::Value::String(audio_src.to_string_lossy().into_owned()),
    );
    let span = TimeRange {
        from: 0.0,
        to: 1000.0,
    };
    snapshot.clips = vec![
        ExportClip {
            id: "v1".into(),
            clip_type: "video".into(),
            track_id: "track-1".into(),
            name: "Parity video".into(),
            display: span.clone(),
            trim: span.clone(),
            transform: default_transform(),
            details: video_details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        },
        ExportClip {
            id: "a1".into(),
            clip_type: "audio".into(),
            track_id: "track-2".into(),
            name: "Parity audio".into(),
            display: span.clone(),
            trim: span.clone(),
            transform: default_transform(),
            details: audio_details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        },
    ];
    snapshot
}

#[tokio::test]
async fn parity_media_video_audio_is_exact() {
    if ner_decoder::find_ffmpeg().is_err() {
        eprintln!("SKIP parity_media_video_audio_is_exact: ffmpeg not on PATH");
        return;
    }
    let dir = with_workdir("media").await;
    let (video, audio) = generate_media_assets(dir.path());
    // Exact until observed otherwise: deterministic sources through
    // deterministic code must decode bit-identically. If this ever fails on
    // decoder nondeterminism, the failure — not a blanket tolerance — decides
    // the documented per-fixture bound.
    assert_side_parity(
        "media",
        PixelTolerance::Exact,
        media_snapshot(&video, &audio),
        FPS,
        dir.path(),
    )
    .await;
}

/// Pre-cancelled token maps to Cancelled on the legacy side (covers the
/// cancel branch of the old terminal mapping without the timing of a
/// mid-run cancel).
#[tokio::test]
async fn precancelled_token_maps_to_cancelled() {
    let token = CancellationToken::new();
    token.cancel();
    let out = run_old_side(
        colormatte_snapshot(),
        parity_settings(),
        "parity-probe-precancel",
        token,
    )
    .await;
    assert_eq!(out.terminal, Terminal::Cancelled);
}

/// Immediate `JobManager::cancel` (fired before the spawned task renders)
/// reports CANCELLED exactly once.
#[tokio::test]
async fn immediate_manager_cancel_reports_cancelled() {
    use crate::job::JobManager;
    use ner_protocol::messages::ExportSubmit;
    let mut manager = JobManager::new();
    let (progress_tx, _) = broadcast::channel(512);
    let (completion_tx, mut completion_rx) = broadcast::channel(8);
    let (log_tx, _) = broadcast::channel(512);
    let (cmd_tx, mut cmd_rx) = mpsc::channel(256);
    manager.submit(
        ExportSubmit {
            job_id: "parity-probe-immediate".into(),
            schema_version: 1,
            project_snapshot: cancel_snapshot(),
            export_settings: parity_settings(),
            diagnostic: false,
        },
        progress_tx,
        completion_tx,
        log_tx,
        cmd_tx,
        Arc::new(LifecycleManager::new(300)),
    );
    manager.cancel("parity-probe-immediate");
    let got = tokio::time::timeout(Duration::from_secs(60), completion_rx.recv()).await;
    let cmd = drain_mpsc(&mut cmd_rx);
    let codes: Vec<String> = cmd
        .iter()
        .filter_map(|m| serde_json::from_str::<ServerMessage>(m).ok())
        .map(|m| match m {
            ServerMessage::ExportFailed(f) => format!("failed:{}", f.error_code),
            ServerMessage::ExportCompleted(_) => "completed".to_string(),
            _ => "other".to_string(),
        })
        .collect();
    assert!(
        matches!(got, Ok(Ok(_))),
        "completion must arrive, got {got:?}"
    );
    assert!(
        codes.iter().any(|c| c == "failed:CANCELLED"),
        "immediate cancel must report CANCELLED, got {codes:?}"
    );
}

// ─── Cancellation (real control mechanisms, not tokens alone) ────────
//
// The old and new sides genuinely differ here: `JobManager::cancel` clears
// the active job and fires the token; `ExportService::cancel` fires the
// token and the completing task settles exactly once. The gate asserts the
// observable behavior agrees: terminal Cancelled, one terminal delivery,
// no partial output left behind.

/// 2000-frame colormatte: the render loop runs for seconds, so polling for
/// frame 10 before cancelling guarantees a mid-run cancel deterministically
/// (no sleep-then-hope race with a fast machine).
fn cancel_snapshot() -> ExportSnapshot {
    let mut snapshot = base_snapshot("cancel", 2000, 66666.0);
    snapshot.tracks = vec![video_track(vec!["clip-1".into()])];
    snapshot.clips = vec![colormatte_clip("clip-1", "#FF0000", 0.0, 66666.0)];
    snapshot
}

fn legacy_output_for(job_id: &str) -> PathBuf {
    std::env::temp_dir()
        .join("native-export")
        .join(format!("{job_id}.mp4"))
}

/// Mid-run cancel through the real control mechanisms. The pipelines are
/// CPU-bound with almost no yield points, so this test requires a
/// multi-thread runtime: on a current-thread runtime the render loop would
/// monopolize the single thread and the cancel could never land mid-run
/// (production runs multi-threaded under Tauri, so this matches reality).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cancel_mid_run_agrees_and_settles_once() {
    use crate::job::JobManager;
    use crate::service::{ExportService, JobStatus, SubmitRequest};
    use ner_protocol::messages::ExportSubmit;

    let dir = with_workdir("cancel").await;
    let settings = parity_settings();
    let snapshot = cancel_snapshot();

    // Old side through the real `JobManager` (spawns, then cancel).
    // The legacy output path is job-id-fixed under %TEMP%, so remove any
    // leftover from an earlier run first: presence afterwards must prove
    // THIS run left a partial file, not a stale one.
    let _ = std::fs::remove_file(legacy_output_for("parity-old-cancel"));
    let mut manager = JobManager::new();
    let (progress_tx, mut progress_rx) = broadcast::channel(1024);
    let (completion_tx, mut completion_rx) = broadcast::channel(8);
    let (log_tx, _) = broadcast::channel(512);
    let (cmd_tx, mut cmd_rx) = mpsc::channel(256);
    let lifecycle = Arc::new(LifecycleManager::new(300));
    manager.submit(
        ExportSubmit {
            job_id: "parity-old-cancel".into(),
            schema_version: 1,
            project_snapshot: snapshot.clone(),
            export_settings: settings.clone(),
            diagnostic: false,
        },
        progress_tx,
        completion_tx,
        log_tx,
        cmd_tx,
        lifecycle,
    );
    // Wait for the render loop to reach frame 10 (deadline-guarded), then
    // cancel mid-run. A terminal arriving first is an honest failure, not a
    // skip: the fixture must outlast the poll loop.
    let t0 = tokio::time::Instant::now();
    let deadline = t0 + Duration::from_secs(60);
    loop {
        if tokio::time::Instant::now() >= deadline {
            panic!("old job never reached frame 10 within 60s");
        }
        match tokio::time::timeout(Duration::from_millis(500), progress_rx.recv()).await {
            Ok(Ok(p)) if p.frame_index >= 10 => break,
            Ok(Ok(_)) => continue,
            Ok(Err(_)) => panic!("old progress channel closed before frame 10"),
            Err(_) => continue,
        }
    }
    eprintln!("parity-old-cancel: frame 10 observed at {:?}", t0.elapsed());
    manager.cancel("parity-old-cancel");

    let mut old_completions = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(Duration::from_millis(200), completion_rx.recv()).await {
            Ok(Ok(id)) => {
                old_completions.push(id);
                break;
            }
            Ok(Err(_)) => break,
            Err(_) => continue,
        }
    }
    assert_eq!(old_completions, vec!["parity-old-cancel".to_string()]);
    // No second delivery: silence (timeout) or a dropped sender both prove
    // nothing further is pending; a second id would fail here.
    match tokio::time::timeout(Duration::from_millis(500), completion_rx.recv()).await {
        Err(_) => {}
        Ok(Ok(id)) => panic!("old cancel delivered more than one completion: {id}"),
        Ok(Err(_)) => {}
    }
    let old_cmd = drain_mpsc(&mut cmd_rx);
    let old_cancelled = old_cmd.iter().any(|msg| {
        serde_json::from_str::<ServerMessage>(msg)
            .ok()
            .map(|m| matches!(m, ServerMessage::ExportFailed(f) if f.error_code == "CANCELLED"))
            .unwrap_or(false)
    });
    assert!(
        old_cancelled,
        "old cancel must report ExportFailed CANCELLED"
    );
    assert!(
        !legacy_output_for("parity-old-cancel").exists(),
        "old cancel must leave no partial output"
    );

    // New side through the real `ExportService` (submit, cancel, settle).
    let service = ExportService::new();
    let sink: Arc<HarnessSink> = Arc::new(HarnessSink::default());
    let new_output = dir.path().join("parity-new-cancel.mp4");
    let state = ProjectState::from_snapshot(snapshot.clone()).expect("valid fixture snapshot");
    let id = service
        .submit(
            SubmitRequest {
                snapshot,
                state,
                settings,
                assets_dir: default_assets_dir(),
                output_path: new_output.clone(),
                diagnostic: false,
            },
            sink.clone(),
        )
        .expect("submit accepts first job");
    tokio::time::sleep(Duration::from_millis(100)).await;
    // Same determinism rule: observe frame 10 in the sink, then cancel.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        if tokio::time::Instant::now() >= deadline {
            panic!("new job never reached frame 10 within 60s");
        }
        let seen = sink.progress.lock().iter().any(|p| p.frame_index >= 10);
        if seen {
            break;
        }
        if matches!(
            service.status(&id),
            Some(JobStatus::Completed { .. }) | Some(JobStatus::Failed { .. })
        ) {
            panic!("new job finished before cancel could land");
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(service.cancel(&id), "cancel must hit the running job");
    let mut terminal = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
    while tokio::time::Instant::now() < deadline {
        match service.status(&id) {
            Some(s) if s == JobStatus::Cancelled => {
                terminal = Some(s);
                break;
            }
            Some(JobStatus::Completed { .. }) | Some(JobStatus::Failed { .. }) => {
                panic!(
                    "new job finished instead of cancelling: {:?}",
                    service.status(&id)
                )
            }
            _ => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    assert_eq!(terminal, Some(JobStatus::Cancelled));
    assert!(
        !new_output.exists(),
        "new cancel must leave no partial output"
    );
    {
        let outcomes = sink.outcomes.lock();
        assert_eq!(outcomes.len(), 1, "exactly one terminal outcome");
        assert!(
            matches!(&outcomes[0], Outcome::Cancelled { job_id } if job_id == &id),
            "outcome must be Cancelled, got {:?}",
            outcomes[0]
        );
    }
}

// ─── Negative assertions (transport stays out of the new side) ────────

#[tokio::test]
async fn new_side_emits_no_transport_concepts() {
    let dir = with_workdir("negative").await;
    let settings = parity_settings();
    let sink = HarnessSink::default();
    let new_output = dir.path().join("parity-new-negative.mp4");
    let new = run_new_side(
        colormatte_snapshot(),
        settings,
        "parity-new-negative",
        new_output,
        &sink,
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(new.terminal, Terminal::Completed);
    for record in sink.logs.lock().iter() {
        for banned in ["download_url", "ws://", "service.json", "ExportCompleted"] {
            assert!(
                !record.message.contains(banned),
                "new-side log mentions transport concept {banned:?}: {}",
                record.message
            );
        }
    }
    let path_str = new.output_path.to_string_lossy();
    assert!(
        !path_str.starts_with("http"),
        "output is a path, not a URL: {path_str}"
    );
}
