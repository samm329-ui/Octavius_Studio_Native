// Both the library (test-only inclusion) and the legacy binary re-export the
// canonical pipeline at their crate root, so this alias resolves in both
// targets.
use crate::pipeline as pipe;

use crate::export_diag;
use crate::lifecycle::LifecycleManager;
use anyhow::Context;
use ner_audio::AudioMixer;
use ner_decoder::AssetStore;
use ner_evaluation::{CancellationToken as EvalCancellationToken, EvaluationEngine, FrameContext};
use ner_muxer::Mp4Muxer;
use ner_preflight::{analyze_project_requirements, CapabilityRegistry, PreflightChecker};
use ner_protocol::messages::*;
use ner_protocol::snapshot::ExportSnapshot;
use ner_renderer::{rendered_frame_into_canonical_at, Backend, FontStore, RenderPipeline};
use ner_snapshot::ProjectState;
use std::sync::{Arc, OnceLock};
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info};

pub struct JobManager {
    active_job: Option<(String, CancellationToken)>,
}

impl JobManager {
    pub fn new() -> Self {
        Self { active_job: None }
    }

    pub fn submit(
        &mut self,
        submit: ExportSubmit,
        progress_tx: broadcast::Sender<ExportProgress>,
        completion_tx: broadcast::Sender<String>,
        log_tx: broadcast::Sender<ExportLog>,
        cmd_tx: mpsc::Sender<String>,
        lifecycle: Arc<LifecycleManager>,
    ) {
        let job_id = submit.job_id.clone();
        let cancellation = CancellationToken::new();
        self.active_job = Some((job_id.clone(), cancellation.clone()));
        info!("Export job submitted: {}", job_id);

        tokio::spawn(async move {
            if let Err(e) = run_export_pipeline(
                job_id.clone(),
                submit.project_snapshot,
                submit.export_settings,
                progress_tx,
                completion_tx.clone(),
                log_tx,
                cmd_tx.clone(),
                cancellation.clone(),
                submit.diagnostic,
                lifecycle,
            )
            .await
            {
                // Cancellation sends ExportFailed(CANCELLED), not ExportCompleted
                if cancellation.is_cancelled() {
                    info!("Export cancelled: {}", job_id);
                    let failed = ExportFailed {
                        job_id: job_id.clone(),
                        error_code: "CANCELLED".into(),
                        message: "Export was cancelled".into(),
                        recoverable: false,
                    };
                    if let Ok(json) = serde_json::to_string(&ServerMessage::ExportFailed(failed)) {
                        let _ = cmd_tx.send(json).await;
                    }
                    let _ = completion_tx.send(job_id);
                    return;
                }
                error!("Export failed: {}", e);
                let failed = ExportFailed {
                    job_id: job_id.clone(),
                    error_code: "PIPELINE_ERROR".into(),
                    message: format!("Export failed: {}", e),
                    recoverable: false,
                };
                if let Ok(json) = serde_json::to_string(&ServerMessage::ExportFailed(failed)) {
                    let _ = cmd_tx.send(json).await;
                }
                let _ = completion_tx.send(job_id);
            }
        });
    }

    pub fn cancel(&mut self, job_id: &str) {
        if let Some((id, token)) = &self.active_job {
            if id == job_id {
                token.cancel();
                self.active_job = None;
                info!("Export cancel requested: {}", job_id);
            }
        }
    }
}

/// Compute output path â€” runtime owns the filesystem.
fn compute_output_path(job_id: &str) -> String {
    let dir = std::env::temp_dir().join("native-export");
    std::fs::create_dir_all(&dir).ok();
    dir.join(format!("{}.mp4", job_id))
        .to_string_lossy()
        .into_owned()
}

/// HTTP port configured at startup â€” used by compute_download_url.
static HTTP_PORT: OnceLock<u16> = OnceLock::new();

/// Set the HTTP file server port (called from main.rs before accepting connections).
pub fn set_http_port(port: u16) {
    HTTP_PORT.set(port).ok();
}

pub(crate) fn get_http_port() -> u16 {
    HTTP_PORT.get().copied().unwrap_or(9877)
}

/// Compute download URL for the browser to fetch the file.
fn compute_download_url(job_id: &str) -> String {
    let port = HTTP_PORT.get().copied().unwrap_or(9877);
    format!("http://127.0.0.1:{}/exports/{}.mp4", port, job_id)
}

/// Track which subsystems were reached during export for DIAGNOSTIC SUMMARY.
#[derive(Default)]
struct DiagReached {
    env: bool,
    runtime_enter: bool,
    evaluation_enter: bool,
    evaluation_exit: bool,
    renderer_enter: bool,
    renderer_exit: bool,
    encoder_enter: bool,
    encoder_exit: bool,
    runtime_exit: bool,
}

impl DiagReached {
    fn print_summary(&self, job_id: &str) {
        let check = |v: bool| if v { "âœ“" } else { "âœ—" };
        tracing::info!("========== DIAGNOSTIC SUMMARY ==========");
        tracing::info!("Job: {}", job_id);
        tracing::info!("ENV        {}", check(self.env));
        tracing::info!(
            "Runtime    {} {}",
            check(self.runtime_enter),
            check(self.runtime_exit)
        );
        tracing::info!(
            "Evaluation {} {}",
            check(self.evaluation_enter),
            check(self.evaluation_exit)
        );
        tracing::info!(
            "Renderer   {} {}",
            check(self.renderer_enter),
            check(self.renderer_exit)
        );
        tracing::info!(
            "Encoder    {} {}",
            check(self.encoder_enter),
            check(self.encoder_exit)
        );

        // Find first failing boundary
        let first_fail = if !self.env {
            Some("ENV â†’ Runtime")
        } else if !self.runtime_enter {
            Some("Startup â†’ Runtime ENTER")
        } else if !self.evaluation_enter {
            Some("Runtime â†’ Evaluation")
        } else if !self.evaluation_exit {
            Some("Evaluation (internal)")
        } else if !self.renderer_enter {
            Some("Evaluation â†’ Renderer")
        } else if !self.renderer_exit {
            Some("Renderer (internal)")
        } else if !self.encoder_enter {
            Some("Renderer â†’ Encoder")
        } else if !self.encoder_exit {
            Some("Encoder (internal)")
        } else if !self.runtime_exit {
            Some("Encoder â†’ Runtime EXIT")
        } else {
            None
        };

        if let Some(boundary) = first_fail {
            tracing::info!("First failing boundary: {}", boundary);
            tracing::info!("Pipeline Reachability: FAILED");
        } else {
            tracing::info!("Pipeline Reachability: VERIFIED");
        }
        tracing::info!("========================================");
    }
}

/// Test-only visibility for the transport-parity gate (`transport_parity`):
/// the differential harness drives the legacy pipeline in-process without
/// sockets. No behavior change; the WS/HTTP layers stay excluded.
pub(crate) async fn run_export_pipeline(
    job_id: String,
    snapshot: ExportSnapshot,
    settings: ExportSettings,
    progress_tx: broadcast::Sender<ExportProgress>,
    completion_tx: broadcast::Sender<String>,
    log_tx: broadcast::Sender<ExportLog>,
    cmd_tx: mpsc::Sender<String>,
    cancellation: CancellationToken,
    diagnostic: bool,
    lifecycle: Arc<LifecycleManager>,
) -> anyhow::Result<()> {
    // Unconditional set (not set-true-if-diag): a previous diagnostic job must
    // not leak process-global diag mode into this job.
    if diagnostic {
        tracing::info!("[DIAG] Per-job diagnostic mode enabled for job {}", job_id);
    }
    export_diag::set_diagnostic_per_job(diagnostic);

    // â”€â”€â”€ Phase 0 fixture capture (diagnostic, opt-in) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
    // When NER_DUMP_SNAPSHOT is set, serialize the RAW incoming snapshot to
    // disk so failing properties can be inspected at their true source
    // (editor â†’ snapshot), not guessed at the renderer. This is the prerequisite
    // to fixing property-resolution bugs: before patching native, prove whether
    // the editor actually sent the value. Output dir overridable via
    // NER_FIXTURE_DIR (default: tests/fixtures, resolved against CWD).
    if std::env::var("NER_DUMP_SNAPSHOT").is_ok() {
        match serde_json::to_string_pretty(&snapshot) {
            Ok(json) => {
                let dir = std::env::var("NER_FIXTURE_DIR")
                    .unwrap_or_else(|_| "tests/fixtures".to_string());
                if let Err(e) = std::fs::create_dir_all(&dir) {
                    tracing::warn!("[FIXTURE] failed to create fixture dir {}: {}", dir, e);
                } else {
                    let path =
                        std::path::Path::new(&dir).join(format!("raw-snapshot-{}.json", job_id));
                    match std::fs::write(&path, json) {
                        Ok(_) => {
                            tracing::info!("[FIXTURE] wrote raw snapshot -> {}", path.display())
                        }
                        Err(e) => {
                            tracing::warn!("[FIXTURE] failed to write {}: {}", path.display(), e)
                        }
                    }
                }
            }
            Err(e) => tracing::warn!("[FIXTURE] failed to serialize snapshot: {}", e),
        }
    }

    // UNCONDITIONAL â€” always fires, proves env var is visible to runtime process
    tracing::info!(
        "[DIAG-ENV] EXPORT_DIAG={:?} pid={}",
        std::env::var("EXPORT_DIAG"),
        std::process::id(),
    );

    // Keep the lifecycle idle timer alive through the (potentially long)
    // preflight/decode/font-download phases â€” see the per-frame call below.
    lifecycle.record_activity();

    // â”€â”€â”€ EXPORT JOB TIMELINE â”€â”€â”€
    tracing::info!(
        "[EXPORT_TIMELINE] job={} export_job_started at {:?}",
        job_id,
        std::time::Instant::now()
    );
    // Check if assets directory exists at job start
    let assets_dir_check = std::env::temp_dir().join("native-export").join("assets");
    tracing::info!(
        "[EXPORT_TIMELINE] assets_dir_exists_at_job_start={}",
        assets_dir_check.exists()
    );

    let total_frames = snapshot.total_frames as u64;
    let fps = settings.fps;
    // EA-02: authoritative exact rational rate for all timing below.
    let (fps_num, fps_den) = settings.frame_rate_rational();
    let start_time = std::time::Instant::now();
    let mut output_path = compute_output_path(&job_id);
    let mut download_url = compute_download_url(&job_id);

    // Initialize diagnostic state and channel
    let mut diag = export_diag::ExportDiagnosticState::new();
    export_diag::init_diag(log_tx.clone(), job_id.clone());

    // Subsystem reachability tracking for DIAGNOSTIC SUMMARY
    let mut diag_reached = DiagReached::default();

    info!(
        "Starting export: {} frames at {}fps ({}x{}) â†’ {}",
        total_frames, fps, settings.width, settings.height, output_path
    );

    // Phase 0: Preflight â€” validate snapshot and check capability support before any work
    let preflight_checker = PreflightChecker::new(CapabilityRegistry::with_currently_supported());
    let snapshot_report = preflight_checker.check_snapshot(&snapshot);
    let project_report =
        preflight_checker.check_project(&ProjectState::from_snapshot(snapshot.clone())?);

    let blocking_issues: Vec<String> = snapshot_report
        .blocking_summary()
        .into_iter()
        .chain(project_report.blocking_summary().into_iter())
        .collect();
    let warnings: Vec<String> = snapshot_report
        .warning_summary()
        .into_iter()
        .chain(project_report.warning_summary().into_iter())
        .collect();

    send_log(
        &log_tx,
        &job_id,
        None,
        "preflight",
        LogLevel::Info,
        &format!(
            "[PREFLIGHT] blocking={} warnings={}",
            blocking_issues.len(),
            warnings.len()
        ),
    )
    .await;

    if !blocking_issues.is_empty() {
        let msg = format!(
            "Preflight check failed with {} blocking issue(s): {}",
            blocking_issues.len(),
            blocking_issues.join("; ")
        );
        send_log(&log_tx, &job_id, None, "preflight", LogLevel::Error, &msg).await;
        anyhow::bail!("{}", msg);
    }

    if !warnings.is_empty() {
        send_log(
            &log_tx,
            &job_id,
            None,
            "preflight",
            LogLevel::Warning,
            &format!(
                "[PREFLIGHT-WARN] {} warning(s): {}",
                warnings.len(),
                warnings.join("; ")
            ),
        )
        .await;
    }

    send_log(
        &log_tx,
        &job_id,
        None,
        "preflight",
        LogLevel::Info,
        "[PREFLIGHT-PASS] Preflight check passed â€” proceeding to export",
    )
    .await;

    // Phase 0b: Transition capability gate.
    //
    // Fails LOUDLY and aborts the entire job before a single frame is rendered
    // if any transition kind in the snapshot is not natively supported. This
    // replaces the previous silent cross-dissolve degradation, which corrupted
    // exports by rendering an entirely different (approximated) transition.
    {
        let report = ner_evaluation::capability_report();
        if let Ok(json) = serde_json::to_string(&report) {
            send_log(
                &log_tx,
                &job_id,
                None,
                "capability",
                LogLevel::Info,
                &format!("[CAPABILITY-REPORT] {}", json),
            )
            .await;
        }

        // PRA-03 fail-closed gate (shared with the shell pipeline): every
        // transition must be parity-verified for export. Anything else
        // aborts in preflight below — it never reaches dispatch, where
        // normalize_transition_kind would substitute cross-dissolve.
        let blockers = ner_evaluation::export_transition_blockers(
            snapshot.transitions.iter().map(|t| {
                let location_ms = snapshot
                    .clips
                    .iter()
                    .find(|c| c.id == t.outgoing_clip_id)
                    .map(|c| c.display.from);
                (t.id.as_str(), t.kind.as_str(), location_ms)
            }),
        );

        // Supersedes the former NEVER-FAIL degrade contract: an approximation
        // must never be reported as a successful export of the user's edit.
        if !blockers.is_empty() {
            for b in &blockers {
                send_log(
                    &log_tx,
                    &job_id,
                    None,
                    "capability",
                    LogLevel::Error,
                    &format!("[TRANSITION-REJECT] {b}"),
                )
                .await;
            }
            anyhow::bail!(
                "Preflight check failed with {} blocking issue(s): {}",
                blockers.len(),
                blockers.join("; ")
            );
        }
    }

    // Phase 1: Preparing â€” decode all assets
    send_progress(
        &progress_tx,
        &job_id,
        JobState::Preparing,
        0.0,
        0,
        total_frames,
        "Decoding assets",
    )
    .await;

    send_log(
        &log_tx,
        &job_id,
        None,
        "preparing",
        LogLevel::Info,
        "Starting asset decoding",
    )
    .await;

    let assets_dir = std::env::temp_dir().join("native-export").join("assets");
    let mut asset_store = AssetStore::new(assets_dir.clone());
    asset_store.preload_paths(&snapshot);

    // â”€â”€â”€ STEP 1: Asset Directory Verification â”€â”€â”€
    if assets_dir.exists() {
        let entries: Vec<String> = std::fs::read_dir(&assets_dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .take(10)
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let total = std::fs::read_dir(&assets_dir)
            .map(|rd| rd.count())
            .unwrap_or(0);
        tracing::info!(
            "[ASSET_DIR] path={:?} exists=true entries={} sample={:?}",
            assets_dir,
            total,
            entries
        );
    } else {
        tracing::info!("[ASSET_DIR] path={:?} exists=false", assets_dir);
    }

    // â”€â”€â”€ STEP 2: Specific Asset Verification â”€â”€â”€
    // Check all runtime://sha256 URIs in the snapshot
    for clip in &snapshot.clips {
        if let Some(src) = clip.details.get("src").and_then(|s| s.as_str()) {
            if src.starts_with("runtime://sha256:") {
                let hash = src.strip_prefix("runtime://sha256:").unwrap_or("");
                let file_path = assets_dir.join(hash);
                let exists = file_path.exists();
                let size = if exists {
                    std::fs::metadata(&file_path).map(|m| m.len()).unwrap_or(0)
                } else {
                    0
                };
                tracing::info!(
                    "[ASSET_CHECK] uri={} exists={} size={} path={:?}",
                    src,
                    exists,
                    size,
                    file_path
                );
            }
        }
    }

    // DIAGNOSTIC: Report asset resolution status
    let total_clips = snapshot.clips.len();
    let clips_with_src: Vec<_> = snapshot
        .clips
        .iter()
        .filter(|c| {
            c.details
                .get("src")
                .and_then(|s| s.as_str())
                .map(|s| !s.is_empty())
                .unwrap_or(false)
        })
        .collect();
    let blob_url_count = clips_with_src
        .iter()
        .filter(|c| {
            let src = c.details.get("src").and_then(|s| s.as_str()).unwrap_or("");
            src.starts_with("blob:")
        })
        .count();
    let runtime_uri_count = clips_with_src
        .iter()
        .filter(|c| {
            let src = c.details.get("src").and_then(|s| s.as_str()).unwrap_or("");
            src.starts_with("runtime://sha256:")
        })
        .count();
    let file_path_count = clips_with_src
        .iter()
        .filter(|c| {
            let src = c.details.get("src").and_then(|s| s.as_str()).unwrap_or("");
            !src.starts_with("blob:") && !src.starts_with("runtime://sha256:")
        })
        .count();

    send_log(&log_tx, &job_id, None, "diagnostic", LogLevel::Info,
        &format!("[VERIFY-1] Assets: {} total clips, {} with src ({} blob URLs, {} runtime URIs, {} file paths)",
            total_clips, clips_with_src.len(), blob_url_count, runtime_uri_count, file_path_count))
    .await;

    if blob_url_count > 0 {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Warning,
            &format!(
                "[VERIFY-1-FAIL] {} clips still have blob: URLs â€” upload/rewrite may have failed",
                blob_url_count
            ),
        )
        .await;
    } else if runtime_uri_count > 0 || file_path_count > 0 {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Info,
            "[VERIFY-1-PASS] No blob: URLs in snapshot â€” asset upload/rewrite succeeded",
        )
        .await;
    }

    if cancellation.is_cancelled() {
        anyhow::bail!("Export cancelled");
    }

    // Phase 2: Decoding audio
    send_progress(
        &progress_tx,
        &job_id,
        JobState::Decoding,
        5.0,
        0,
        total_frames,
        "Decoding audio",
    )
    .await;

    let start_frame = u64::from(snapshot.start_frame);
    // PRA-02: stream audio windows to a temp raw file (bounded RAM) instead
    // of materializing the whole-timeline mix + slicing it.
    struct TempAudioFile(std::path::PathBuf);
    impl Drop for TempAudioFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let audio_mixer = AudioMixer::new(48000, 2);
    let audio_raw_path = std::env::temp_dir()
        .join("native-export")
        .join(format!("audio-stream-{job_id}.f32le"));
    if let Some(parent) = audio_raw_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let audio_sample_count: usize;
    let audio_temp: Option<TempAudioFile>;
    {
        use std::io::Write as _;
        let file = std::fs::File::create(&audio_raw_path)?;
        let mut writer = std::io::BufWriter::new(file);
        let stats = audio_mixer.render_audio_streaming(
            &snapshot,
            &assets_dir,
            Some((start_frame, u64::from(snapshot.end_frame), fps_num, fps_den)),
            ner_audio::adaptive_audio_window_frames(
                ner_protocol::resource_pressure::current_pressure_tier(),
            ),
            &|| cancellation.is_cancelled(),
            &mut |chunk: &[f32]| {
                let mut bytes = Vec::with_capacity(chunk.len() * 4);
                for s in chunk {
                    bytes.extend_from_slice(&s.to_le_bytes());
                }
                writer
                    .write_all(&bytes)
                    .map_err(|e| anyhow::anyhow!(e))
            },
        );
        drop(writer);
        match stats {
            Ok(st) => {
                // AU-3: same contract as the pipeline path — audio-only
                // render failures fail the job by name; video-embedded
                // gaps are named warnings; zero frames with audio clips
                // present is an explicit failure, never silent success.
                if !st.failures.is_empty() {
                    let _ = std::fs::remove_file(&audio_raw_path);
                    let names = st
                        .failures
                        .iter()
                        .map(|f| f.describe())
                        .collect::<Vec<_>>()
                        .join("; ");
                    let msg = format!("Audio clips failed to render: {names}");
                    send_log(&log_tx, &job_id, None, "audio", LogLevel::Error, &msg).await;
                    anyhow::bail!("{msg}");
                }
                for w in &st.warnings {
                    send_log(
                        &log_tx,
                        &job_id,
                        None,
                        "audio",
                        LogLevel::Warning,
                        &format!("Audio warning: {}", w.describe()),
                    )
                    .await;
                }
                if st.frames_written == 0
                    && snapshot.clips.iter().any(|c| c.clip_type == "audio")
                {
                    let _ = std::fs::remove_file(&audio_raw_path);
                    let msg =
                        "Audio mix produced zero frames although the timeline has audio clips";
                    send_log(&log_tx, &job_id, None, "audio", LogLevel::Error, msg).await;
                    anyhow::bail!("{msg}");
                }
                audio_sample_count = st.frames_written as usize;
                if st.frames_written > 0 {
                    audio_temp = Some(TempAudioFile(audio_raw_path.clone()));
                } else {
                    let _ = std::fs::remove_file(&audio_raw_path);
                    audio_temp = None;
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(&audio_raw_path);
                let msg = format!("Audio mixing failed: {e}");
                send_log(&log_tx, &job_id, None, "audio", LogLevel::Error, &msg).await;
                anyhow::bail!("{}", msg);
            }
        }
    }

    if cancellation.is_cancelled() {
        anyhow::bail!("Export cancelled");
    }

    // Phase 3: Rendering frames
    // Renderer is created after font download (below).
    // Streaming encode (Phase 6): frames pipe straight into ffmpeg as they
    // render — this path previously buffered every frame in RAM.
    let mut muxer_base =
        Mp4Muxer::new_with_frame_rate(settings.width, settings.height, fps_num, fps_den);
    // D9: signal SAR only for storage-faithful exports (see pipeline.rs).
    if settings.width == snapshot.width && settings.height == snapshot.height {
        if let Some(pa) = snapshot.pixel_aspect {
            muxer_base = muxer_base.with_pixel_aspect(pa.num, pa.den);
        }
    }
    let muxer = muxer_base
        .try_with_settings(&settings)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let is_sequence = muxer.is_sequence();
    let mut sequence_stage = None;
    let mut sequence_pattern = None;
    if is_sequence {
        let parent = std::path::Path::new(&output_path).parent().context("sequence parent")?;
        let destination = parent.join(format!("{job_id}-sequence"));
        let stage = tempfile::Builder::new().prefix(".octavius-sequence-").tempdir_in(parent)?;
        sequence_pattern = Some(stage.path().join(format!("frame-%06d.{}", muxer.profile().extension())));
        output_path = destination.to_string_lossy().into_owned();
        // The legacy HTTP server serves single MP4 files only.
        download_url.clear();
        sequence_stage = Some(stage);
    }
    let mut stream: Option<ner_muxer::StreamHandle> = None;
    let mut sequence_stream: Option<ner_muxer::SequenceStreamHandle> = None;
    if is_sequence {
        sequence_stream = Some(muxer.begin_sequence_stream(sequence_pattern.as_ref().unwrap())?);
    } else {
        stream = Some(match &audio_temp {
            Some(f) => muxer.begin_stream_with_audio_file(&f.0, 48000, 2, &output_path, false)?,
            None => muxer.begin_stream(None, &output_path, false)?,
        });
    }

    send_progress(
        &progress_tx,
        &job_id,
        JobState::Rendering,
        10.0,
        0,
        total_frames,
        "Rendering timeline",
    )
    .await;

    // Convert snapshot to ProjectState once before the loop
    let project = ProjectState::from_snapshot(snapshot.clone())?;
    let eval_engine = EvaluationEngine::new();
    // Per-job index identity: this engine never outlives this job's
    // immutable project state (see `index_revision_for_job`).
    let index_revision = crate::pipeline::index_revision_for_job(&job_id);
    let evaluation = eval_engine.bind_snapshot(&project, index_revision);

    // â”€â”€â”€ PROPERTY TRACE: per-job session (always-on, plan Â§10) â”€â”€â”€
    // Begin a fresh compact trace and record the Snapshot stage for every
    // Text/Caption clip: each registered feature -> Resolved/Defaulted, plus
    // any unregistered `details` key -> Unsupported.
    ner_forensic::property_trace::begin_job(&job_id);
    for clip in &project.clips {
        if matches!(
            clip.clip_type,
            ner_snapshot::ClipType::Text | ner_snapshot::ClipType::Caption
        ) {
            ner_evaluation::diag::trace_snapshot(&clip.id, clip);
        }
    }

    // â”€â”€â”€ SNAPSHOT URL AUDIT â”€â”€â”€
    // Classify every clip source to understand what the runtime receives
    let mut blob_count = 0u32;
    let mut runtime_count = 0u32;
    let mut https_count = 0u32;
    let mut file_count = 0u32;
    let mut other_count = 0u32;
    let mut no_src_count = 0u32;
    for clip in &snapshot.clips {
        match clip.details.get("src").and_then(|s| s.as_str()) {
            Some(src) if src.starts_with("blob:") => blob_count += 1,
            Some(src) if src.starts_with("runtime://sha256:") => runtime_count += 1,
            Some(src) if src.starts_with("https://") || src.starts_with("http://") => {
                https_count += 1
            }
            Some(src) if src.starts_with("/") || src.contains(":\\") => file_count += 1,
            Some(_) => other_count += 1,
            None => no_src_count += 1,
        }
    }
    tracing::info!(
        "[SNAPSHOT_AUDIT] total_clips={} blob={} runtime={} https={} file={} other={} no_src={}",
        snapshot.clips.len(),
        blob_count,
        runtime_count,
        https_count,
        file_count,
        other_count,
        no_src_count
    );
    // Log first 5 clip sources for detailed inspection
    for (i, clip) in snapshot.clips.iter().take(5).enumerate() {
        let src_info = clip
            .details
            .get("src")
            .and_then(|s| s.as_str())
            .map(|s| {
                let display = if s.len() > 80 { &s[..80] } else { s };
                format!("src={}", display)
            })
            .unwrap_or_else(|| "src=<missing>".to_string());
        tracing::info!(
            "[SNAPSHOT_CLIP] idx={} id={} type={:?} {}",
            i,
            clip.id,
            clip.clip_type,
            src_info
        );
    }

    // Stage 2: Snapshot Summary
    export_diag::log_snapshot_summary(&job_id, &snapshot, &project).await;

    // DIAGNOSTIC: Log snapshot â†’ project state conversion
    let track_count = project.tracks.len();
    let clip_count = project.clips.len();
    let transition_count = project.transitions.len();
    let keyframe_track_count = project.keyframe_tracks.len();
    let font_count = project.fonts.len();

    send_log(&log_tx, &job_id, None, "diagnostic", LogLevel::Info,
        &format!("[SNAPSHOT] tracks={} clips={} transitions={} keyframe_tracks={} fonts={} total_frames={}",
            track_count, clip_count, transition_count, keyframe_track_count, font_count,
            snapshot.total_frames))
    .await;

    let media_clips: Vec<_> = project
        .clips
        .iter()
        .filter(|c| {
            matches!(
                c.clip_type,
                ner_snapshot::ClipType::Video | ner_snapshot::ClipType::Image
            )
        })
        .collect();
    let text_clips: Vec<_> = project
        .clips
        .iter()
        .filter(|c| {
            matches!(
                c.clip_type,
                ner_snapshot::ClipType::Text | ner_snapshot::ClipType::Caption
            )
        })
        .collect();
    let adjustment_clips: Vec<_> = project
        .clips
        .iter()
        .filter(|c| c.clip_type == ner_snapshot::ClipType::Adjustment)
        .collect();
    let colormatte_clips: Vec<_> = project
        .clips
        .iter()
        .filter(|c| c.clip_type == ner_snapshot::ClipType::ColorMatte)
        .collect();
    let merged_clips: Vec<_> = project
        .clips
        .iter()
        .filter(|c| c.clip_type == ner_snapshot::ClipType::Merged)
        .collect();
    let has_crop = project
        .clips
        .iter()
        .filter(|c| c.details.contains_key("cropTop"))
        .count();
    let has_effects = project
        .clips
        .iter()
        .filter(|c| !c.effects.is_empty())
        .count();

    send_log(&log_tx, &job_id, None, "diagnostic", LogLevel::Info,
        &format!("[PROJECT_STATE] media={} text={} adjustment={} colormatte={} merged={} has_crop={} has_effects={}",
            media_clips.len(), text_clips.len(), adjustment_clips.len(),
            colormatte_clips.len(), merged_clips.len(), has_crop, has_effects))
    .await;

    // â”€â”€ Font loading â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
    // Download and cache only the fonts actually used by text/caption clips.
    // The shared builder lives in ner-renderer so the native preview player
    // and the export pipeline load identical font sets (preview/export parity).
    let used_families = ner_renderer::fonts::used_families_for(&project.clips);
    let fonts_clone = project.fonts.clone();
    let font_store = std::sync::Arc::new(
        tokio::task::spawn_blocking(move || {
            let cache_dir = std::env::temp_dir()
                .join("native-export")
                .join("font-cache");
            ner_renderer::fonts::build_font_store(&fonts_clone, &used_families, &cache_dir)
        })
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("[FONT] Font download task failed: {}", e);
            FontStore::new()
        }),
    );

    send_log(
        &log_tx,
        &job_id,
        None,
        "diagnostic",
        LogLevel::Info,
        &format!("[FONT_STORE] fonts_loaded={}", font_store.font_count()),
    )
    .await;

    // Capability-aware backend selection using the authoritative analyzer.
    // The analyzer checks every semantic requirement against both backend
    // registries and reports which features each backend cannot handle.
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);

    let prefer_backend = match report.preferred_backend() {
        Some("gpu") => None,
        Some("cpu") if report.gpu_gaps_are_per_frame_cpu_capabilities() => {
            tracing::info!(
                "[BACKEND] CPU-only transitions/effects — hybrid: GPU session, CPU frames only where those kinds are visible. Reasons: {}",
                report.gpu_reasons.join("; ")
            );
            send_log(
                &log_tx,
                &job_id,
                None,
                "backend_selection",
                LogLevel::Info,
                &format!(
                    "[BACKEND-SELECTION] hybrid routing: GPU session, CPU compositor only for the \
                     frames of transitions without a WGSL shader. Reasons: {}",
                    report.gpu_reasons.join("; ")
                ),
            )
            .await;
            None
        }
        Some("cpu") => Some(Backend::Cpu),
        Some(other) => {
            tracing::warn!(
                "[BACKEND] Unrecognized preferred backend '{}', falling back to None",
                other
            );
            None
        }
        None => {
            let err_msg = format!(
                "Export unsupported: no backend can handle this project.\nGPU: {}\nCPU: {}",
                report.gpu_reasons.join("; "),
                report.cpu_reasons.join("; ")
            );
            tracing::error!("[BACKEND] {}", err_msg);
            return Err(anyhow::anyhow!(err_msg));
        }
    };

    if !report.gpu_supported && prefer_backend.is_some() {
        tracing::info!(
            "[BACKEND] GPU executor insufficient for project features â€” forcing CPU backend"
        );
        send_log(
            &log_tx,
            &job_id,
            None,
            "backend_selection",
            LogLevel::Info,
            &format!(
                "[BACKEND-SELECTION] GPU executor lacks support for required features â€” forcing CPU backend. Reasons: {}",
                report.gpu_reasons.join("; ")
            ),
        )
        .await;
    }

    let rendering_profile = settings.rendering_profile;
    let mut pipeline = RenderPipeline::with_backend_profile(
        settings.width,
        settings.height,
        prefer_backend,
        rendering_profile,
    )
    .await
    .map_err(|error| {
        anyhow::anyhow!(
            "rendering profile '{rendering_profile}' unsupported: {error:#}"
        )
    })?
    .with_font_store(font_store.clone());

    let selected_backend = if pipeline.has_gpu() { "GPU" } else { "CPU" };
    send_log(
        &log_tx,
        &job_id,
        None,
        "diagnostic",
        LogLevel::Info,
        &format!(
            "[BACKEND] Pipeline initialized: backend={} (gpu_supported={} cpu_supported={})",
            selected_backend, report.gpu_supported, report.cpu_supported
        ),
    )
    .await;

    // Parity gate: CPU has no faithful implementation for overlay/distortion/
    // perspective families (chroma leaks etc.). Running those on CPU would
    // silently degrade to cross-dissolve â€” the user sees black/weird transitions.
    // Fail loudly so the preview/export mismatch is never silent.
    if !pipeline.has_gpu() {
        let cpu_needs_gpu: Vec<String> = project
            .transitions
            .iter()
            .filter(|t| {
                !ner_evaluation::types::is_cpu_implemented_transition_kind(&t.kind)
                    && ner_evaluation::types::is_rendered_transition_kind(&t.kind)
            })
            .map(|t| format!("{} ({})", t.kind, t.id))
            .collect();
        if !cpu_needs_gpu.is_empty() {
            let msg = format!(
                "Export requires GPU for transition kinds [{}] â€” CPU fallback would silently degrade (black/weird). Enable GPU or replace those transitions. Hint: dip-to-black/white, push/slide/wipe work on CPU; chroma-leak/flare/whip/cross-zoom etc. require GPU.",
                cpu_needs_gpu.join(", ")
            );
            tracing::error!("[BACKEND] {}", msg);
            send_log(&log_tx, &job_id, None, "diagnostic", LogLevel::Error, &msg).await;
            anyhow::bail!(msg);
        }
    }

    // Stage 1: Export Session
    let backend_reason = if report.gpu_supported {
        "All features supported".to_string()
    } else {
        format!("GPU lacks: {}", report.gpu_reasons.join(", "))
    };
    export_diag::log_export_session(
        &job_id,
        &snapshot,
        &settings,
        selected_backend,
        &backend_reason,
        &output_path,
    )
    .await;

    // Stage 4: Capability Report
    export_diag::log_capability_report(&job_id, &report, selected_backend).await;

    // Stage 4b: Text Feature Coverage
    export_diag::log_text_feature_coverage(&job_id, &project).await;

    // Stage 5: ProjectState
    export_diag::log_project_state(&job_id, &project).await;

    // Build the provider map for all clip sources before rendering.
    //
    // The map is keyed by each CLIP's provider key, not by the file: the
    // renderer resolves the clip's own decoder cursor first, and two clips of
    // one file that CONFLICT (overlapping, or joined by a transition) get
    // independent cursors. See `provider_map` for why sharing one cursor
    // there is the wrong-picture failure mode.
    let provider_build = crate::provider_map::build_provider_map(&mut asset_store, &project).await;
    let providers = provider_build.providers;
    let provider_ok = provider_build.cursors_opened as u32;
    let provider_fail = provider_build.failed.len() as u32;

    send_log(
        &log_tx,
        &job_id,
        None,
        "diagnostic",
        LogLevel::Info,
        &format!(
            "[VERIFY-2] Providers: {} cursor(s) created, {} source(s) failed",
            provider_ok, provider_fail
        ),
    )
    .await;

    // Stage 3: Asset Validation
    export_diag::log_asset_validation(&job_id, &snapshot, &providers).await;

    if provider_fail > 0 {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Warning,
            &format!(
                "[VERIFY-2-FAIL] {} assets could not be decoded",
                provider_fail
            ),
        )
        .await;
    } else if provider_ok > 0 {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Info,
            "[VERIFY-2-PASS] All assets decoded successfully",
        )
        .await;
    } else {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Warning,
            "[VERIFY-2-WARN] No providers created â€” export may produce empty frames",
        )
        .await;
    }

    // SUBSYSTEM PROBE: Runtime ENTER (frame 0 only)
    diag_reached.env = true;
    diag_reached.runtime_enter = true;
    tracing::info!("[DIAG] job={} frame=0 RUNTIME ENTER", job_id);

    for frame_idx in 0..total_frames {
        // Keep the lifecycle idle timer from killing the process mid-export.
        // Activity is only otherwise recorded on INBOUND websocket messages,
        // and the browser sends nothing while the export streams progress
        // outward â€” so a long render would otherwise trip idle_timeout and
        // `std::process::exit(0)`, dropping the socket with code 1006.
        lifecycle.record_activity();

        if frame_idx % 10 == 0 && cancellation.is_cancelled() {
            anyhow::bail!("Export cancelled");
        }

        let percent = 10.0 + (frame_idx as f64 / total_frames as f64) * 70.0;

        if frame_idx % 10 == 0 || frame_idx == total_frames - 1 {
            send_progress(
                &progress_tx,
                &job_id,
                JobState::Rendering,
                percent,
                frame_idx,
                total_frames,
                "Rendering timeline",
            )
            .await;
        }

        // G-A: evaluation is absolute-timeline-time based; offset by start_frame
        let time_ms = pipe::frame_time_ms(start_frame, frame_idx, fps_num, fps_den);

        // DIAG: log complete timing chain
        info!(
            "[DIAG_TIME] frame={} timeline_ms={:.2} fps={} total_frames={}",
            frame_idx, time_ms, fps, total_frames
        );

        let ctx = FrameContext {
            frame_index: frame_idx,
            time_ms,
            fps: f64::from(fps_num) / f64::from(fps_den.max(1)),
            width: settings.width,
            height: settings.height,
            cancellation: EvalCancellationToken::new(),
            measurer: Some(font_store.clone()),
        };

        // â”€â”€â”€ PER-FRAME TIMING â”€â”€â”€
        let should_log_timing = frame_idx == 0 || frame_idx % 15 == 0;

        let t_eval = std::time::Instant::now();
        let evaluated = evaluation.evaluate(&ctx);
        let eval_ms = t_eval.elapsed().as_millis();
        diag_reached.evaluation_enter = true;
        diag_reached.evaluation_exit = true;

        // TYPOGRAPHY PROPERTY TRACE (diag only): rebuild the exact render graph
        // the pipeline will render and compare every canonical typography/
        // caption property across Snapshot â†’ Evaluator â†’ RenderGraph, flagging
        // any value that is lost or drifts. Observational only â€” never renders.
        if export_diag::diag_enabled() && (frame_idx == 0 || frame_idx % 15 == 0) {
            if let Ok(diag_graph) = pipeline.graph_for(&evaluated) {
                export_diag::log_typography_property_trace(
                    &job_id,
                    frame_idx,
                    &project,
                    &evaluated,
                    &diag_graph,
                )
                .await;
            }
        }

        let t_render = std::time::Instant::now();
        let rendered = pipeline.render_frame(&evaluated, &providers)?;
        let render_ms = t_render.elapsed().as_millis();
        diag_reached.renderer_enter = true;
        diag_reached.renderer_exit = true;

        let canonical = rendered_frame_into_canonical_at(
            rendered, start_frame.checked_add(frame_idx).ok_or_else(|| anyhow::anyhow!("timeline frame overflow"))?,
            frame_idx, fps_num, fps_den,
        )?;

        let t_encode = std::time::Instant::now();
        // Explicit RGBA8 delivery boundary (exact-length handles reject
        // any padded buffer instead of prefix-truncating it).
        let converted: Vec<u8>;
        let rgba8: &[u8] = if canonical.descriptor.is_renderer_rgba8() {
            &canonical.data
        } else {
            converted = canonical
                .to_rgba8_srgb_straight()
                .map_err(|e| anyhow::anyhow!("canonical frame rejected: {e}"))?
                .data;
            &converted
        };
        match (stream.as_mut(), sequence_stream.as_mut()) {
            (Some(handle), _) => handle.write_frame(rgba8)?,
            (None, Some(seq)) => seq.write_frame(rgba8)?,
            (None, None) => anyhow::bail!("no encoder stream configured for this export"),
        }
        let encode_ms = t_encode.elapsed().as_millis();
        diag_reached.encoder_enter = true;
        diag_reached.encoder_exit = true;

        if should_log_timing {
            info!(
                "[FRAME_TIMING] frame={} eval_ms={} render_ms={} encode_ms={} total_ms={} rgba_bytes={}",
                frame_idx, eval_ms, render_ms, encode_ms,
                eval_ms + render_ms + encode_ms,
                canonical.data.len(),
            );
        }

        // â”€â”€â”€ STEP 6: Verification Frame Dump (conditional on EXPORT_DIAG) â”€â”€â”€
        // Saves native output frames for visual comparison against the preview.
        // Only active when EXPORT_DIAG=1 or EXPORT_VERIFY=1 to avoid file I/O
        // during normal exports.
        let verify_enabled = std::env::var("EXPORT_DIAG")
            .map(|v| v == "1")
            .unwrap_or(false)
            || std::env::var("EXPORT_VERIFY")
                .map(|v| v == "1")
                .unwrap_or(false);
        if verify_enabled && (frame_idx == 0 || frame_idx % 60 == 0) {
            let diag_dir = std::env::temp_dir()
                .join("native-export")
                .join("diag-frames");
            let _ = std::fs::create_dir_all(&diag_dir);
            let path = diag_dir.join(format!("frame_{}.rgba", frame_idx));
            match std::fs::write(&path, &canonical.data) {
                Ok(()) => tracing::info!("[DIAG_FRAME] wrote frame {} to {:?}", frame_idx, path),
                Err(e) => {
                    tracing::warn!("[DIAG_FRAME] failed to write frame {}: {:?}", frame_idx, e)
                }
            }
        }

        // â”€â”€â”€ STEP 7: Encoder Boundary â”€â”€â”€
        if frame_idx == 0 {
            let expected_bytes = (canonical.width() * canonical.height() * 4) as usize;
            tracing::info!(
                "[ENCODER_INPUT] frame=0 width={} height={} bytes={} expected={} match={}",
                canonical.width(),
                canonical.height(),
                canonical.data.len(),
                expected_bytes,
                canonical.data.len() == expected_bytes
            );
        }

        // Stage 13: Frame Finalization
        export_diag::log_frame_final(
            frame_idx,
            time_ms,
            &canonical.data,
            canonical.width(),
            canonical.height(),
            &mut diag,
        );
    }

    // SUBSYSTEM PROBE: Runtime EXIT
    diag_reached.runtime_exit = true;
    tracing::info!("[DIAG] job={} RUNTIME EXIT frames={}", job_id, total_frames);

    // Print DIAGNOSTIC SUMMARY
    diag_reached.print_summary(&job_id);
    // Diag reachability is per-job; clear the process-global flag so a later
    // non-diagnostic job never inherits diag logging.
    export_diag::set_diagnostic_per_job(false);

    info!("Rendered {} frames", total_frames);

    send_log(
        &log_tx,
        &job_id,
        Some(total_frames),
        "rendering",
        LogLevel::Info,
        &format!("Rendered {} frames", total_frames),
    )
    .await;

    send_log(
        &log_tx,
        &job_id,
        None,
        "diagnostic",
        LogLevel::Info,
        &format!(
            "[VERIFY-3] Renderer produced {} frames ({}x{})",
            total_frames, settings.width, settings.height
        ),
    )
    .await;

    if total_frames > 0 {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Info,
            "[VERIFY-3-PASS] Frame rendering succeeded",
        )
        .await;
    } else {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Warning,
            "[VERIFY-3-FAIL] No frames rendered â€” output will be empty",
        )
        .await;
    }

    // Phase 4: Encoding (readback complete)
    send_progress(
        &progress_tx,
        &job_id,
        JobState::Readback,
        80.0,
        total_frames,
        total_frames,
        "Readback complete",
    )
    .await;

    send_progress(
        &progress_tx,
        &job_id,
        JobState::Encoding,
        82.0,
        total_frames,
        total_frames,
        "Encoding video",
    )
    .await;

    let encode_start = std::time::Instant::now();

    // Phase 5: Muxing
    if cancellation.is_cancelled() {
        anyhow::bail!("Export cancelled");
    }

    send_progress(
        &progress_tx,
        &job_id,
        JobState::Muxing,
        85.0,
        total_frames,
        total_frames,
        "Creating MP4",
    )
    .await;

    let encode_elapsed = encode_start.elapsed().as_millis();

    send_log(
        &log_tx,
        &job_id,
        None,
        "diagnostic",
        LogLevel::Info,
        &format!(
            "[ENCODE] frames={} encode_time_ms={} size={}x{} fps={}",
            total_frames, encode_elapsed, settings.width, settings.height, fps
        ),
    )
    .await;

    info!(
        "[EXPORT] Writing MP4 to: '{}' ({} frames, audio={} samples)",
        output_path, total_frames, audio_sample_count
    );

    let mux_start = std::time::Instant::now();
    let mut sequence_size = 0u64;

    match (stream.take(), sequence_stream.take()) {
        (Some(handle), _) => {
            handle.finish(&cancellation)?;
        }
        (None, Some(seq)) => {
            let written = seq.finish(&cancellation)?;
            if written as u64 != total_frames {
                anyhow::bail!(
                    "sequence file count {written} does not match rendered frames {total_frames}"
                );
            }
            if cancellation.is_cancelled() { anyhow::bail!("export cancelled"); }
            let pattern = sequence_pattern.as_ref().context("sequence pattern")?;
            let files = ner_muxer::sequence_files(pattern, muxer.profile().extension());
            if files.len() as u64 != total_frames || files.iter().any(|f| std::fs::metadata(f).map_or(true, |m| !m.is_file() || m.len() == 0)) {
                anyhow::bail!("sequence contains missing or empty frames");
            }
            sequence_size = files.iter().map(|f| std::fs::metadata(f).map_or(0, |m| m.len())).sum();
            ner_muxer::publish_sequence_directory(sequence_stage.take().context("sequence staging")?, std::path::Path::new(&output_path))?;
        }
        (None, None) => anyhow::bail!("no encoder stream configured for this export"),
    }

    let mux_elapsed = mux_start.elapsed().as_millis();

    // DIAGNOSTIC: Verify output file
    let output_exists = std::path::Path::new(&output_path).exists();
    let output_size = if is_sequence {
        sequence_size
    } else if output_exists {
        std::fs::metadata(&output_path)
            .map(|m| m.len())
            .unwrap_or(0)
    } else {
        0
    };

    // Stage 16: Mux Summary
    export_diag::log_mux_summary(
        total_frames as usize,
        audio_sample_count,
        &output_path,
        output_size,
        mux_elapsed,
    );

    send_log(
        &log_tx,
        &job_id,
        None,
        "diagnostic",
        LogLevel::Info,
        &format!(
            "[MUX] mux_time_ms={} output_exists={} output_size={}",
            mux_elapsed, output_exists, output_size
        ),
    )
    .await;

    send_log(
        &log_tx,
        &job_id,
        None,
        "diagnostic",
        LogLevel::Info,
        &format!(
            "[VERIFY-4] Muxer output: exists={}, size={} bytes, path={}",
            output_exists, output_size, output_path
        ),
    )
    .await;

    if output_exists && output_size > 1000 {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Info,
            "[VERIFY-4-PASS] MP4 file created successfully",
        )
        .await;
    } else if output_exists {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Warning,
            &format!(
                "[VERIFY-4-WARN] MP4 file exists but very small ({} bytes) â€” may be invalid",
                output_size
            ),
        )
        .await;
    } else {
        send_log(
            &log_tx,
            &job_id,
            None,
            "diagnostic",
            LogLevel::Error,
            "[VERIFY-4-FAIL] MP4 file does not exist after mux",
        )
        .await;
    }

    // Phase 6: Done
    let elapsed = start_time.elapsed().as_millis() as u64;
    send_progress(
        &progress_tx,
        &job_id,
        JobState::Completed,
        100.0,
        total_frames,
        total_frames,
        "Export complete",
    )
    .await;

    send_log(
        &log_tx,
        &job_id,
        Some(total_frames),
        "muxing",
        LogLevel::Info,
        &format!("Export completed in {}ms", elapsed),
    )
    .await;

    info!("Export completed in {}ms: {}", elapsed, output_path);

    // Export diagnostic summary
    send_log(&log_tx, &job_id, None, "diagnostic", LogLevel::Info,
        &format!("[EXPORT_DIAGNOSTIC_SUMMARY] job={} frames={} size={}x{} fps={} elapsed_ms={} output_size={}",
            job_id, total_frames, settings.width, settings.height, fps, elapsed, output_size))
    .await;

    // Stage 17: Final Verification Report
    diag.push_stage("Snapshot Summary", export_diag::StageStatus::Pass, None);
    diag.push_stage(
        "Asset Validation",
        export_diag::StageStatus::Pass,
        Some(format!(
            "{}/{} decoded",
            provider_ok,
            provider_ok + provider_fail
        )),
    );
    diag.push_stage("Capability Analysis", export_diag::StageStatus::Pass, None);
    diag.push_stage(
        "ProjectState Conversion",
        export_diag::StageStatus::Pass,
        None,
    );
    diag.push_stage("Evaluation", export_diag::StageStatus::Pass, None);
    diag.push_stage("RenderGraph Build", export_diag::StageStatus::Pass, None);
    diag.push_stage("GPU Executor", export_diag::StageStatus::Pass, None);
    diag.push_stage(
        "Frame Rendering",
        export_diag::StageStatus::Pass,
        Some(format!("{} frames", total_frames)),
    );
    diag.push_stage("Encoding", export_diag::StageStatus::Pass, None);
    diag.push_stage("Mux", export_diag::StageStatus::Pass, None);
    export_diag::log_export_report(
        &job_id,
        &settings,
        total_frames,
        elapsed,
        &output_path,
        output_exists,
        output_size,
        selected_backend,
        &diag,
    );

    // Send ExportCompleted directly to browser via WebSocket
    let completed = ExportCompleted {
        job_id: job_id.clone(),
        output_path,
        download_url,
        duration_ms: elapsed,
    };
    if let Ok(json) = serde_json::to_string(&ServerMessage::ExportCompleted(completed)) {
        let _ = cmd_tx.send(json).await;
    }

    // â”€â”€â”€ PROPERTY TRACE: emit the always-on compact artifact (plan Â§10) â”€â”€â”€
    // {output_dir}/{job_id}.properties.json + a single structured export_log
    // summary. No-op when no job trace is active.
    if ner_forensic::property_trace::is_active() {
        let json = ner_forensic::property_trace::drain_json();
        let dir = std::env::temp_dir().join("native-export");
        if std::fs::create_dir_all(&dir).is_ok() {
            let path = dir.join(format!("{}.properties.json", job_id));
            match std::fs::write(
                &path,
                serde_json::to_string_pretty(&json).unwrap_or_default(),
            ) {
                Ok(_) => info!("Property trace written: {}", path.display()),
                Err(e) => tracing::warn!("Property trace write failed: {}", e),
            }
        }
        if let Ok(payload) = serde_json::to_string(&ServerMessage::ExportLog(ExportLog {
            job_id: job_id.clone(),
            timestamp: chrono_now(),
            frame: None,
            stage: "property-trace".to_string(),
            level: LogLevel::Info,
            message: serde_json::to_string(&json).unwrap_or_default(),
        })) {
            let _ = cmd_tx.send(payload).await;
        }
    }

    // Signal session to clear active_job
    let _ = completion_tx.send(job_id);

    // Forensic: emit the first-divergence report (no-op unless enabled)
    if let Some(f) = ner_forensic::forensic() {
        match f.write_report() {
            Ok(path) => info!("Forensic report written: {}", path.display()),
            Err(e) => tracing::warn!("Forensic report write failed: {}", e),
        }
    }

    Ok(())
}

async fn send_progress(
    tx: &broadcast::Sender<ExportProgress>,
    job_id: &str,
    state: JobState,
    percent: f64,
    frame_index: u64,
    total_frames: u64,
    message: &str,
) {
    let progress = ExportProgress {
        job_id: job_id.to_string(),
        state,
        percent,
        frame_index,
        total_frames,
        message: message.to_string(),
    };
    debug!("Progress: {} - {:.1}%", message, percent);
    let _ = tx.send(progress);
}

async fn send_log(
    tx: &broadcast::Sender<ExportLog>,
    job_id: &str,
    frame: Option<u64>,
    stage: &str,
    level: LogLevel,
    message: &str,
) {
    let log = ExportLog {
        job_id: job_id.to_string(),
        timestamp: chrono_now(),
        frame,
        stage: stage.to_string(),
        level,
        message: message.to_string(),
    };
    debug!("[{:?}] {}: {}", log.level, stage, message);
    let _ = tx.send(log);
}

fn chrono_now() -> String {
    use std::time::SystemTime;
    let d = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}Z", d.as_secs(), d.subsec_millis())
}
