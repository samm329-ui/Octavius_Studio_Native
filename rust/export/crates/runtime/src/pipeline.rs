//! Canonical in-process export pipeline.
//!
//! Transport-independent port of the production `job.rs::run_export_pipeline`
//! stages. All WS/HTTP concerns are gone: no channels, no `download_url`, no
//! service registration, no idle lifecycle. Progress and logs flow through
//! [`EventSink`](crate::events::EventSink); cancellation through
//! [`CancellationToken`]. Diagnostic (`export_diag`) and forensic
//! (`property_trace`) hooks are retained — they proved necessary for export
//! correctness work.
//!
//! Policy note (unified, deliberate): unsupported transitions DEGRADE with a
//! loud warning and continue, matching the production runtime. The
//! `octavius-playback::export_chain` hard-`bail!` behavior differs and must be
//! retired, not copied — one policy, one pipeline.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

/// The provider map is built by `crate::provider_map`; the flat `HashMap`
/// import is only needed by the tests below.
#[cfg(test)]
use std::collections::HashMap;

use ner_audio::AudioMixer;
use ner_decoder::AssetStore;
use ner_evaluation::{CancellationToken as EvalCancellationToken, EvaluationEngine, FrameContext};
use ner_muxer::Mp4Muxer;
use ner_preflight::{analyze_project_requirements, CapabilityRegistry, PreflightChecker};
use ner_protocol::messages::ExportSettings;
use ner_protocol::snapshot::ExportSnapshot;
use ner_renderer::FontStore;
use ner_renderer::{rendered_frame_into_canonical_at, Backend, RenderPipeline};
use ner_snapshot::ProjectState;
use tokio_util::sync::CancellationToken;

use crate::error::{ExportError, MuxError};
use crate::events::{EventSink, Level, LogRecord, Progress, Stage};

#[cfg(test)]
mod sequence_publication_tests {
    use super::*;

    #[test]
    fn sequence_publication_preserves_existing_and_unrelated_files() {
        let directory = tempfile::tempdir().unwrap();
        let stage = tempfile::tempdir_in(directory.path()).unwrap();
        let first = stage.path().join("shot-000000.png");
        let second = stage.path().join("shot-000001.png");
        std::fs::write(&first, b"new first").unwrap();
        std::fs::write(&second, b"new second").unwrap();
        let existing = directory.path().join("shot-000001.png");
        let notes = directory.path().join("shot-notes.png");
        std::fs::write(&existing, b"previous").unwrap();
        std::fs::write(&notes, b"notes").unwrap();
        let pattern = directory.path().join("shot-%06d.png");
        assert!(ner_muxer::publish_sequence_files(&[first.clone(), second.clone()], &pattern).is_err());
        assert!(!directory.path().join("shot-000000.png").exists());
        assert_eq!(std::fs::read(&existing).unwrap(), b"previous");
        assert_eq!(std::fs::read(&notes).unwrap(), b"notes");
        std::fs::remove_file(existing).unwrap(); // disposable fixture only
        ner_muxer::publish_sequence_files(&[first, second], &pattern).unwrap();
        assert_eq!(std::fs::read(directory.path().join("shot-000000.png")).unwrap(), b"new first");
    }
}

/// Everything the pipeline needs. The snapshot is the audio/preflight-audit
/// source; `state` is the render source of truth (Tauri builds it via
/// `scene::project_to_state`, which preserves transitions the audio-snapshot
/// writer drops — see `audio_export.rs:247`).
pub struct PipelineInput {
    pub job_id: String,
    pub snapshot: ExportSnapshot,
    pub state: ProjectState,
    pub settings: ExportSettings,
    /// The canonical config, when the caller is the new export workspace.
    /// `None` keeps every legacy caller byte-compatible.
    pub config: Option<ner_protocol::export_config::ExportConfiguration>,
    pub assets_dir: PathBuf,
    pub output_path: PathBuf,
    pub diagnostic: bool,
    /// Resolves matte masks for this job. `None` means the project has no
    /// matte-backed masks (geometry masks are unaffected). The provider's
    /// `validate` is called before rendering so incomplete staging fails the
    /// job instead of exporting an unmasked video.
    pub matte_provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
}

/// Successful run summary. Paths only — no URLs.
#[derive(Debug)]
pub struct PipelineSummary {
    pub output_path: PathBuf,
    pub frame_count: u64,
    pub duration_ms: u64,
    /// AU-3: named video-embedded audio degradations (missing/undecodable
    /// audio inside video clips) that were warned about, never silent.
    /// Audio-only failures never reach the summary — they fail the export.
    pub audio_warnings: Vec<String>,
}

fn log(
    sink: &dyn EventSink,
    job_id: &str,
    frame: Option<u64>,
    stage: &'static str,
    level: Level,
    message: String,
) {
    sink.on_log(LogRecord {
        job_id: job_id.to_string(),
        frame,
        stage,
        level,
        message,
    });
}

fn progress(
    sink: &dyn EventSink,
    job_id: &str,
    stage: Stage,
    percent: f64,
    frame_index: u64,
    total_frames: u64,
    message: &str,
) {
    sink.on_progress(Progress {
        job_id: job_id.to_string(),
        stage,
        percent,
        frame_index,
        total_frames,
        message: message.to_string(),
    });
}

/// G-A: evaluation time of output frame `frame_idx`. Output frame 0 IS
/// timeline frame `start_frame`, so the window OFFSETS evaluation time
/// (`(start_frame + frame_idx) / fps`) rather than counting from 0.
///
/// EA-02: the rate is the exact rational `fps_num/fps_den`. The timestamp is
/// computed per frame from integer frame indices (i128 numerator), never
/// accumulated and never from a rounded integer fps — frame 24000 at
/// 24000/1001 lands at exactly 1,001,000 ms.
/// Stable per-job identity for the evaluation index cache (Phase 3B.1).
///
/// FNV-1a of the job id: stable for every frame of one job, distinct between
/// jobs. Global collision-freedom is NOT needed and not claimed: one
/// `EvaluationEngine` is created inside and confined to one export job over
/// an immutable `ProjectState`, so the value only has to be stable within it.
/// `scene_revision` is a constant 1 at every construction site and is
/// deliberately not used as a global identity.
pub fn index_revision_for_job(job_id: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in job_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn frame_time_ms(start_frame: u64, frame_idx: u64, fps_num: u32, fps_den: u32) -> f64 {
    let frames = i128::from(start_frame) + i128::from(frame_idx);
    let numer = frames * i128::from(fps_den.max(1)) * 1000;
    numer as f64 / f64::from(fps_num.max(1))
}

/// Slice an interleaved mix to the export window `[start_frame, end_frame)`
/// at `fps`. BOTH ends are trimmed, including when the window starts at 0:
/// the mixer renders the whole timeline plus effect tails, so a work area
/// whose mark-out is before the end otherwise produces an audio stream
/// longer than the video and a container duration far beyond the requested
/// range. Validation now rejects that mismatch, so a full-length audio bed
/// could silently fail every bounded export.
pub fn slice_audio_to_window(
    mixed: ner_audio::MixedAudio,
    start_frame: u64,
    end_frame: u64,
    fps_num: u32,
    fps_den: u32,
) -> ner_audio::MixedAudio {
    // EA-02: exact integer sample math — frames * den * rate / num (floor
    // semantics identical to the previous float truncation at integer fps).
    let channels = usize::from(mixed.channels.max(1));
    let num = u128::from(fps_num.max(1));
    let den = u128::from(fps_den.max(1));
    let rate = u128::from(mixed.sample_rate.max(1));
    let start_idx = if start_frame > 0 {
        ((start_frame as u128 * den * rate / num) as usize) * channels
    } else {
        0
    };
    let end = end_frame.max(start_frame.max(1));
    let end_idx = ((end as u128 * den * rate / num) as usize) * channels;
    let len = mixed.samples.len();
    let start_idx = start_idx.min(len);
    let end_idx = end_idx.clamp(start_idx, len);
    let samples = mixed.samples[start_idx..end_idx].to_vec();
    let duration_secs = if mixed.sample_rate > 0 {
        samples.len() as f64 / channels as f64 / f64::from(mixed.sample_rate)
    } else {
        0.0
    };
    ner_audio::MixedAudio {
        sample_rate: mixed.sample_rate,
        channels: mixed.channels,
        samples,
        duration_secs,
        failures: mixed.failures,
        warnings: mixed.warnings,
    }
}

/// Run the full export. Returns the summary; the caller (`service.rs`)
/// delivers the exactly-once terminal [`Outcome`](crate::events::Outcome).
pub async fn run_export_job(
    input: PipelineInput,
    sink: &dyn EventSink,
    cancel: &CancellationToken,
) -> Result<PipelineSummary, ExportError> {
    let PipelineInput {
        job_id,
        snapshot,
        state: project,
        settings,
        config,
        assets_dir,
        output_path,
        diagnostic,
        matte_provider,
    } = input;

    // Unconditional set (not set-true-if-diag): a previous diagnostic job must
    // not leak process-global diag mode into this job.
    crate::export_diag::set_diagnostic_per_job(diagnostic);
    let _pipeline_timer = crate::profile::StageGuard::new("pipeline_total");

    // Matte staging is verified before any output is created: a job whose
    // matte data is missing or incomplete fails loudly here instead of writing
    // an unmasked video.
    if let Some(provider) = matte_provider.as_ref() {
        provider
            .validate()
            .map_err(|e| ExportError::MissingMatteStaging(e.to_string()))?;
        log(
            sink,
            &job_id,
            None,
            "matte",
            Level::Info,
            "[MATTE] staged matte sets verified".to_string(),
        );
    }

    let sequence_destination = if config.as_ref().map(|c| c.container).unwrap_or(settings.container).is_sequence() {
        // A sequence is published as one new directory. Its parent must never
        // be created here, since its existence is the publication boundary.
        let destination = output_path.parent().filter(|p| !p.as_os_str().is_empty())
            .ok_or_else(|| ExportError::Mux(MuxError::Validation(
                "sequence output requires a dedicated new directory".into(),
            )))?.to_path_buf();
        let parent = destination.parent().filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent).map_err(ExportError::Io)?;
        Some(destination)
    } else {
        if let Some(parent) = output_path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(ExportError::Io)?;
        }
        None
    };

    let total_frames = snapshot.total_frames as u64;
    // EA-02: authoritative exact rational rate for every timing use below.
    let (fps_num, fps_den) = settings.frame_rate_rational();
    // G-A: `start_frame` is the first frame of the requested export window
    // (mark-in). Frame 0 of the output file IS this timeline frame, so every
    // evaluation below must run at absolute timeline time, offset by it.
    let start_frame = u64::from(snapshot.start_frame);
    let start = Instant::now();
    let output_str = output_path.to_string_lossy().into_owned();

    tracing::info!(
        "Starting export: {} frames at {}/{}fps ({}x{}) -> {}",
        total_frames,
        fps_num,
        fps_den,
        settings.width,
        settings.height,
        output_str
    );

    // ── Phase 0: preflight ──────────────────────────────────────────────
    progress(
        sink,
        &job_id,
        Stage::Preflighting,
        1.0,
        0,
        total_frames,
        "Preflight checks",
    );
    let _preflight_timer = crate::profile::StageGuard::new("preflight");
    let checker = PreflightChecker::new(CapabilityRegistry::with_currently_supported());
    let snapshot_report = checker.check_snapshot(&snapshot);
    let project_report = checker.check_project(&project);
    let blocking: Vec<String> = snapshot_report
        .blocking_summary()
        .into_iter()
        .chain(project_report.blocking_summary())
        .collect();
    let warnings: Vec<String> = snapshot_report
        .warning_summary()
        .into_iter()
        .chain(project_report.warning_summary())
        .collect();
    log(
        sink,
        &job_id,
        None,
        "preflight",
        Level::Info,
        format!(
            "[PREFLIGHT] blocking={} warnings={}",
            blocking.len(),
            warnings.len()
        ),
    );
    if !blocking.is_empty() {
        return Err(ExportError::PreflightBlocked(blocking.join("; ")));
    }
    for w in &warnings {
        log(sink, &job_id, None, "preflight", Level::Warning, w.clone());
    }

    // ── Phase 0b: transition policy — FAIL CLOSED (PRA-03) ─────────────
    // A transition that is not parity-verified for export rejects the job
    // here, before any frame renders or any output is promoted. Substituting
    // cross-dissolve (the old DEGRADE policy) silently delivered a different
    // edit than the user made. The shared gate lives in
    // `export_transition_blockers` so preflight and dispatch cannot disagree;
    // preview behavior is untouched.
    {
        let blockers = ner_evaluation::export_transition_blockers(
            project.transitions.iter().map(|t| {
                let location_ms = project
                    .clips
                    .iter()
                    .find(|c| c.id == t.outgoing_clip_id)
                    .map(|c| c.display.from);
                (t.id.as_str(), t.kind.as_str(), location_ms)
            }),
        );
        if !blockers.is_empty() {
            for b in &blockers {
                log(
                    sink,
                    &job_id,
                    None,
                    "capability",
                    Level::Error,
                    format!("[TRANSITION-REJECT] {b}"),
                );
            }
            return Err(ExportError::PreflightBlocked(format!(
                "unsupported transition(s) cannot be exported faithfully: {}",
                blockers.join("; ")
            )));
        }
    }
    drop(_preflight_timer);

    // ── Phase 1: asset preload ──────────────────────────────────────────
    progress(
        sink,
        &job_id,
        Stage::Preparing,
        3.0,
        0,
        total_frames,
        "Preparing assets",
    );
    let mut asset_store = AssetStore::new(assets_dir.clone());
    asset_store.preload_paths(&snapshot);
    audit_snapshot_sources(sink, &job_id, &snapshot);

    if cancel.is_cancelled() {
        return Err(ExportError::Cancelled);
    }

    // ── Phase 2: audio (snapshot is the audio source) ───────────────────
    progress(
        sink,
        &job_id,
        Stage::Decoding,
        5.0,
        0,
        total_frames,
        "Decoding audio",
    );
    // Sample rate and channel layout come from the canonical config when the
    // new workspace submitted the job; legacy callers keep 48 kHz stereo.
    let (audio_rate, audio_channels) = config
        .as_ref()
        .map(|c| {
            (
                c.audio.sample_rate,
                if c.audio.channels == ner_protocol::export_config::ChannelLayout::Mono {
                    1u16
                } else {
                    2u16
                },
            )
        })
        .unwrap_or((48_000, 2));
    // PRA-02: audio is rendered in bounded windows straight to a temp raw
    // file (disk-backed, constant RAM), then handed to the muxer as an
    // input file — exactly the bytes the whole-timeline mix + slice used to
    // produce, without ever materializing whole-timeline PCM. The renderer
    // applies the export-window slice internally (G-A semantics preserved:
    // absolute-timeline placement, both-ends trimmed to the marked range).
    struct TempAudioFile(std::path::PathBuf);
    impl Drop for TempAudioFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let audio_temp: Option<TempAudioFile>;
    let mut audio_stats = ner_audio::StreamingAudioStats {
        frames_written: 0,
        windows: 0,
        total_virtual_samples: 0,
        duration_secs: 0.0,
        failures: Vec::new(),
        warnings: Vec::new(),
    };
    if config.as_ref().is_some_and(|c| !c.audio.enabled) {
        audio_temp = None;
    } else {
        let _timer = crate::profile::StageGuard::new("audio_mix");
        use std::io::Write as _;
        let raw_path = std::env::temp_dir()
            .join("native-export")
            .join(format!("audio-stream-{job_id}.f32le"));
        if let Some(parent) = raw_path.parent() {
            std::fs::create_dir_all(parent).map_err(ExportError::Io)?;
        }
        let file = std::fs::File::create(&raw_path).map_err(ExportError::Io)?;
        let mut writer = std::io::BufWriter::new(file);
        let mixer = AudioMixer::new(audio_rate, audio_channels);
        let stats = mixer.render_audio_streaming(
            &snapshot,
            &assets_dir,
            Some((start_frame, u64::from(snapshot.end_frame), fps_num, fps_den)),
            ner_audio::adaptive_audio_window_frames(
                ner_protocol::resource_pressure::current_pressure_tier(),
            ),
            &|| cancel.is_cancelled(),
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
        // BufWriter's Drop discards flush errors. Never mux a truncated mix
        // after a successful streaming render.
        let flush_result = std::io::Write::flush(&mut writer);
        drop(writer);
        if let Err(error) = flush_result {
            let _ = std::fs::remove_file(&raw_path);
            return Err(ExportError::Io(error));
        }
        match stats {
            Ok(st) => {
                // AU-3: missing/undecodable AUDIO-ONLY clips fail the
                // export by name — never a silent gap in the delivered file.
                if !st.failures.is_empty() {
                    let _ = std::fs::remove_file(&raw_path);
                    let names = st
                        .failures
                        .iter()
                        .map(|f| f.describe())
                        .collect::<Vec<_>>()
                        .join("; ");
                    log(
                        sink,
                        &job_id,
                        None,
                        "audio",
                        Level::Error,
                        format!("audio clips failed to render: {names}"),
                    );
                    return Err(ExportError::AudioMix(format!(
                        "audio clips failed to render: {names}"
                    )));
                }
                // Video-embedded audio gaps are named warnings; export continues.
                for w in &st.warnings {
                    log(
                        sink,
                        &job_id,
                        None,
                        "audio",
                        Level::Warning,
                        format!("audio warning: {}", w.describe()),
                    );
                }
                let frames_written = st.frames_written;
                audio_stats = st;
                if frames_written > 0 {
                    audio_temp = Some(TempAudioFile(raw_path));
                } else if snapshot.clips.iter().any(|c| c.clip_type == "audio") {
                    // AU-3: zero rendered frames while the timeline HAS
                    // audio clips is a failure, never a silent success.
                    let _ = std::fs::remove_file(&raw_path);
                    let msg =
                        "audio mix produced zero frames although the timeline has audio clips";
                    log(sink, &job_id, None, "audio", Level::Error, msg.to_string());
                    return Err(ExportError::AudioMix(msg.to_string()));
                } else {
                    let _ = std::fs::remove_file(&raw_path);
                    audio_temp = None;
                }
            }
            Err(e) => {
                let _ = std::fs::remove_file(&raw_path);
                if cancel.is_cancelled() {
                    return Err(ExportError::Cancelled);
                }
                log(
                    sink,
                    &job_id,
                    None,
                    "audio",
                    Level::Error,
                    format!("mix failed: {e}"),
                );
                return Err(ExportError::AudioMix(e.to_string()));
            }
        }
    }
    if cancel.is_cancelled() {
        return Err(ExportError::Cancelled);
    }

    // ── Phase 3 setup: eval engine, forensic session, fonts ─────────────
    progress(
        sink,
        &job_id,
        Stage::Rendering,
        10.0,
        0,
        total_frames,
        "Rendering timeline",
    );
    let eval_engine = EvaluationEngine::new();
    // Per-job index identity: this engine never outlives this job's
    // immutable project state (see `index_revision_for_job`).
    let index_revision = index_revision_for_job(&job_id);
    let evaluation = eval_engine.bind_snapshot(&project, index_revision);

    ner_forensic::property_trace::begin_job(&job_id);
    for clip in &project.clips {
        if matches!(
            clip.clip_type,
            ner_snapshot::ClipType::Text | ner_snapshot::ClipType::Caption
        ) {
            ner_evaluation::diag::trace_snapshot(&clip.id, clip);
        }
    }
    log(
        sink, &job_id, None, "diagnostic", Level::Info,
        format!(
            "[SNAPSHOT] tracks={} clips={} transitions={} keyframe_tracks={} fonts={} total_frames={}",
            project.tracks.len(), project.clips.len(), project.transitions.len(),
            project.keyframe_tracks.len(), project.fonts.len(), snapshot.total_frames,
        ),
    );

    let used_families = ner_renderer::fonts::used_families_for(&project.clips);
    let fonts_clone = project.fonts.clone();
    let font_store = Arc::new(
        tokio::task::spawn_blocking(move || {
            let cache_dir = std::env::temp_dir()
                .join("native-export")
                .join("font-cache");
            ner_renderer::fonts::build_font_store(&fonts_clone, &used_families, &cache_dir)
        })
        .await
        .unwrap_or_else(|e| {
            tracing::warn!("[FONT] font task failed: {e}");
            FontStore::new()
        }),
    );
    log(
        sink,
        &job_id,
        None,
        "diagnostic",
        Level::Info,
        format!("[FONT_STORE] fonts_loaded={}", font_store.font_count()),
    );

    // ── Backend selection (authoritative analyzer) ──────────────────────
    let gpu_registry = CapabilityRegistry::gpu_supported();
    let cpu_registry = CapabilityRegistry::cpu_supported();
    let report = analyze_project_requirements(&snapshot, &gpu_registry, &cpu_registry);
    let prefer_backend = match report.preferred_backend() {
        Some("gpu") => None,
        Some("cpu") if report.gpu_gaps_are_per_frame_cpu_capabilities() => {
            log(
                sink,
                &job_id,
                None,
                "backend",
                Level::Info,
                format!(
                    "[BACKEND] CPU-only transitions/effects — hybrid: GPU session, CPU frames \
                     only where those kinds are visible. Gaps: {}",
                    report.gpu_reasons.join("; ")
                ),
            );
            None
        }
        Some("cpu") => Some(Backend::Cpu),
        Some(other) => {
            log(
                sink,
                &job_id,
                None,
                "backend",
                Level::Warning,
                format!("[BACKEND] unknown preferred '{other}', falling back to auto"),
            );
            None
        }
        None => {
            return Err(ExportError::UnsupportedBackend(format!(
                "GPU: {}; CPU: {}",
                report.gpu_reasons.join("; "),
                report.cpu_reasons.join("; ")
            )));
        }
    };
    let pipeline_init_t0 = Instant::now();
    let rendering_profile = settings.rendering_profile;
    let mut pipeline = RenderPipeline::with_backend_profile(
        settings.width,
        settings.height,
        prefer_backend,
        rendering_profile,
    )
    .await
    .map_err(|error| {
        ExportError::UnsupportedRenderingProfile(format!(
            "rendering profile '{rendering_profile}': {error:#}"
        ))
    })?
    .with_font_store(font_store.clone());
    crate::profile::record_us(
        "pipeline_init",
        pipeline_init_t0.elapsed().as_micros() as u64,
    );
    pipeline.set_matte_provider(matte_provider);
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
            return Err(ExportError::GpuRequired(cpu_needs_gpu.join(", ")));
        }
    }

    let backend_reason = if report.gpu_supported {
        "All features supported".to_string()
    } else {
        format!("GPU lacks: {}", report.gpu_reasons.join(", "))
    };
    crate::export_diag::log_export_session(
        &job_id,
        &snapshot,
        &settings,
        if pipeline.has_gpu() { "GPU" } else { "CPU" },
        &backend_reason,
        &output_str,
    )
    .await;
    crate::export_diag::log_capability_report(
        &job_id,
        &report,
        if pipeline.has_gpu() { "GPU" } else { "CPU" },
    )
    .await;
    crate::export_diag::log_text_feature_coverage(&job_id, &project).await;
    crate::export_diag::log_project_state(&job_id, &project).await;

    // ── Providers (populated — never the empty-map shortcut) ────────────
    //
    // Keyed by each CLIP's provider key, not by the file: the renderer
    // resolves the clip's own decoder cursor first, and two clips of one file
    // that CONFLICT (overlapping, or joined by a transition) get independent
    // cursors. See `provider_map` for why sharing one cursor there is the
    // wrong-picture failure mode.
    let provider_t0 = Instant::now();
    let provider_build = crate::provider_map::build_provider_map(&mut asset_store, &project).await;
    crate::profile::record_us(
        "build_provider_map",
        provider_t0.elapsed().as_micros() as u64,
    );
    let providers = provider_build.providers;
    let provider_ok = provider_build.cursors_opened as u32;
    let provider_fail = provider_build.failed.len() as u32;
    let failed_sources: Vec<String> = provider_build
        .failed
        .iter()
        .map(|(src, reason)| {
            log(
                sink,
                &job_id,
                None,
                "assets",
                Level::Warning,
                format!("provider failed for {src}: {reason}"),
            );
            src.clone()
        })
        .collect();
    log(
        sink,
        &job_id,
        None,
        "diagnostic",
        Level::Info,
        format!(
            "[VERIFY-2] Providers: {provider_ok} cursor(s) created, {provider_fail} source(s) failed"
        ),
    );
    crate::export_diag::log_asset_validation(&job_id, &snapshot, &providers).await;

    // ── Phase 1b: missing footage blocks, never exports silently ─────────
    // A failed provider renders its clips transparent. Failing LOUD here —
    // naming every unresolvable in-range source — is the only honest outcome:
    // the alternative is a "successful" file missing the user's footage.
    // Out-of-range clips cannot appear in this export, so their sources are
    // reported as warnings above but do not block.
    if !failed_sources.is_empty() {
        let frame_ms = f64::from(fps_den) * 1000.0 / f64::from(fps_num);
        let start_ms = snapshot.start_frame as f64 * frame_ms;
        let end_ms = snapshot.end_frame as f64 * frame_ms;
        let mut blocking: Vec<String> = failed_sources
            .into_iter()
            .filter(|src| {
                project.clips.iter().any(|c| {
                    c.details
                        .get("src")
                        .and_then(|s| s.as_str())
                        .is_some_and(|s| s == src)
                        && c.display.from < end_ms
                        && c.display.to > start_ms
                })
            })
            .collect();
        blocking.sort();
        blocking.dedup();
        if !blocking.is_empty() {
            return Err(ExportError::Asset(
                crate::error::AssetError::MissingSources(blocking),
            ));
        }
    }

    // ── Encoder setup ───────────────────────────────────────────────────
    // Resolved from the caller's `ExportSettings`, so the container and codec
    // the user actually asked for are the ones used. The illegal-pairing
    // sentence surfaces as a Mux error naming both sides BEFORE the first
    // frame renders.
    let mut muxer_base =
        Mp4Muxer::new_with_frame_rate(settings.width, settings.height, fps_num, fps_den);
    // D9: signal SAR only for storage-faithful exports (output dims equal
    // the snapshot's storage dims). Resampled exports already map storage
    // anisotropically onto the chosen display dims, so their pixels must
    // stay square-signalled.
    if settings.width == snapshot.width && settings.height == snapshot.height {
        if let Some(pa) = snapshot.pixel_aspect {
            muxer_base = muxer_base.with_pixel_aspect(pa.num, pa.den);
        }
    }
    let muxer = match &config {
        Some(c) => muxer_base
            .try_with_config(c)
            .map_err(|e| ExportError::Mux(MuxError::Backend(e.to_string())))?,
        None => muxer_base
            .try_with_settings(&settings)
            .map_err(|e| ExportError::Mux(MuxError::Backend(e.to_string())))?,
    };
    tracing::info!("[EXPORT] encoding to {}", muxer.profile().describe());

    // ── Write target: TEMP, validated, then promoted ────────────────────
    // The final path is never written directly: a crash, cancel or corrupt
    // mux must not leave a half-file where the user expects a movie, and
    // must never destroy a previous good output.
    let work_path = crate::validate::temp_output_path_with_ext(
        &output_path,
        &job_id,
        muxer.profile().extension(),
    );
    let work_str = work_path.to_string_lossy().into_owned();

    // Both delivery shapes stream frame-by-frame into ffmpeg (constant
    // memory, encode overlaps render, OS pipe backpressure bounds the
    // producer). Phase 6 removed the old picture-sequence path that
    // buffered every frame in RAM for the whole export.
    let stream_encode = !muxer.is_sequence();
    let mut stream: Option<ner_muxer::StreamHandle> = if stream_encode {
        let _stream_timer = crate::profile::StageGuard::new("begin_stream");
        Some(
            match &audio_temp {
                Some(f) => muxer.begin_stream_with_audio_file(
                    &f.0,
                    audio_rate,
                    audio_channels,
                    &work_str,
                    false,
                ),
                None => muxer.begin_stream(None, &work_str, false),
            }
            .map_err(|e| ExportError::Mux(MuxError::Backend(e.to_string())))?,
        )
    } else {
        None
    };
    // Sequence frames belong to this attempt until the complete run has been
    // validated. Keep staging on the destination filesystem for no-clobber
    // publication. Dropping the directory cleans only this attempt's files.
    let is_sequence = muxer.is_sequence();
    let mut sequence_stage = if is_sequence {
        let destination = sequence_destination.as_ref().expect("sequence destination");
        let parent = destination.parent().filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Some(tempfile::Builder::new().prefix(".octavius-sequence-")
            .tempdir_in(parent).map_err(ExportError::Io)?)
    } else { None };
    let sequence_pattern = match sequence_stage.as_ref() {
        Some(stage) => Some(stage.path().join(output_path.file_name().ok_or_else(|| {
            ExportError::Mux(MuxError::Validation("sequence output requires a filename".into()))
        })?)),
        None => None,
    };
    let mut sequence_stream: Option<ner_muxer::SequenceStreamHandle> = if is_sequence {
        Some(
            muxer
                .begin_sequence_stream(sequence_pattern.as_ref().expect("sequence staging"))
                .map_err(|e| ExportError::Mux(MuxError::Backend(e.to_string())))?,
        )
    } else {
        None
    };
    // Streaming encoders consume RGBA8. Keep FP16 in the working graph and
    // perform the one required conversion on the GPU at this output boundary.
    // Image sequences still use the canonical FP16 path below.
    let gpu_fp16_stream_delivery = stream.is_some() && rendering_profile.is_quality();
    if gpu_fp16_stream_delivery {
        pipeline.set_readback_enabled(false);
    }

    // ── Frame loop: evaluate → render → encode ──────────────────────────
    for frame_idx in 0..total_frames {
        if cancel.is_cancelled() {
            return Err(ExportError::Cancelled);
        }
        if frame_idx % 10 == 0 || frame_idx == total_frames.saturating_sub(1) {
            let percent = 10.0 + (frame_idx as f64 / total_frames.max(1) as f64) * 70.0;
            progress(
                sink,
                &job_id,
                Stage::Rendering,
                percent,
                frame_idx,
                total_frames,
                "Rendering timeline",
            );
        }
        // G-A: evaluation is absolute-timeline-time based (clip_eval derives
        // the source seek from `ctx.time_ms - display.from`), so the window
        // must offset evaluation time — not just shorten the loop. Without
        // this, markIn=5s produced a file of the right LENGTH holding the
        // FIRST 5s of the timeline instead of the marked range.
        let time_ms = frame_time_ms(start_frame, frame_idx, fps_num, fps_den);
        let ctx = FrameContext {
            frame_index: frame_idx,
            time_ms,
            // Derived exact-ratio float for evaluator internals; frame
            // timestamps themselves come from `frame_time_ms` above (EA-02).
            fps: f64::from(fps_num) / f64::from(fps_den),
            width: settings.width,
            height: settings.height,
            cancellation: EvalCancellationToken::new(),
            measurer: Some(font_store.clone()),
        };
        let evaluated = {
            let _timer = crate::profile::StageGuard::new("graph_eval");
            evaluation.evaluate(&ctx)
        };
        if crate::export_diag::diag_enabled() && (frame_idx == 0 || frame_idx % 15 == 0) {
            if let Ok(diag_graph) = pipeline.graph_for(&evaluated) {
                crate::export_diag::log_typography_property_trace(
                    &job_id,
                    frame_idx,
                    &project,
                    &evaluated,
                    &diag_graph,
                )
                .await;
            }
        }
        // `render_frame_timed` is the SAME renderer call as `render_frame`; it
        // additionally returns the raster sub-stage microsecond counters the
        // renderer already measures. Export profiling used to discard them,
        // which is why `render_eval` looked like one opaque 72 s stage.
        let (mut rendered, raster, actual_backend) = {
            let _timer = crate::profile::StageGuard::new("render_eval");
            pipeline
                .render_frame_timed(&evaluated, &providers)
                .map_err(|source| ExportError::Render {
                    frame: frame_idx,
                    source,
                })?
        };
        crate::profile::record_us("raster.media_fetch", raster.media_fetch_us);
        crate::profile::record_us("raster.media_fetch_only", raster.fetch_only_us);
        crate::profile::record_us("raster.media_alloc", raster.alloc_us);
        crate::profile::record_us("raster.media_upload", raster.upload_us);
        crate::profile::record_us("raster.effects", raster.effects_us);
        crate::profile::record_us("raster.composite", raster.composite_us);
        crate::profile::record_us("raster.grading", raster.grading_us);
        crate::profile::record_us("raster.transition", raster.transition_us);
        crate::profile::record_us("raster.readback", raster.readback_us);
        crate::profile::record_us("raster.other_and_graph", raster.other_us);
        crate::profile::record_us("raster.graph_build", raster.graph_build_us);
        crate::profile::record_us(
            "raster.other_nodes",
            raster.other_us.saturating_sub(raster.graph_build_us),
        );
        crate::profile::record_count(
            if matches!(actual_backend, Backend::Gpu) {
                "backend.gpu_frames"
            } else {
                "backend.cpu_frames"
            },
            1,
        );
        let timeline_frame = start_frame.checked_add(frame_idx).ok_or_else(|| ExportError::Render {
            frame: frame_idx,
            source: anyhow::anyhow!("timeline frame overflow"),
        })?;
        if gpu_fp16_stream_delivery {
            let _timer = crate::profile::StageGuard::new("frame_conversion");
            rendered = pipeline.export_boundary_rgba8(&rendered).map_err(|source| {
                ExportError::Render { frame: frame_idx, source }
            })?;
        }
        let canonical = {
            let _timer = crate::profile::StageGuard::new("frame_contract");
            rendered_frame_into_canonical_at(rendered, timeline_frame, frame_idx, fps_num, fps_den).map_err(|source| {
                ExportError::Render {
                    frame: frame_idx,
                    source: source.into(),
                }
            })?
        };
        crate::profile::record_count("frame.readback_bytes", canonical.data.len() as u64);
        let written = {
            let _timer = crate::profile::StageGuard::new("frame_encode_write");
            // Explicit RGBA8 boundary for both stream encoders: a
            // renderer-RGBA8 frame is written byte-exact; a working FP16
            // frame is converted once through the canonical contract.
            // Handles reject any non-exact length, so a pitched buffer can
            // never be prefix-truncated into a skewed picture.
            let converted: Result<Option<Vec<u8>>, String> =
                if canonical.descriptor.is_renderer_rgba8() {
                    Ok(None)
                } else {
                    let _timer = crate::profile::StageGuard::new("frame_conversion");
                    canonical
                        .to_rgba8_srgb_straight()
                        .map(|c| Some(c.data))
                        .map_err(|e| format!("canonical frame rejected: {e}"))
                };
            match converted {
                Err(message) => Err(message),
                Ok(converted) => {
                    let rgba8: &[u8] = converted.as_deref().unwrap_or(&canonical.data);
                    match (stream.as_mut(), sequence_stream.as_mut()) {
                        (Some(handle), _) => {
                            let _timer =
                                crate::profile::StageGuard::new("frame_stream_write");
                            handle.write_frame(rgba8).map_err(|e| format!("{e:#}"))
                        }
                        (None, Some(seq)) => {
                            let _timer =
                                crate::profile::StageGuard::new("frame_stream_write");
                            seq.write_frame(rgba8).map_err(|e| format!("{e:#}"))
                        }
                        (None, None) => {
                            Err("no encoder stream configured for this export".to_string())
                        }
                    }
                }
            }
        };
        written.map_err(|message| ExportError::Render {
            frame: frame_idx,
            source: anyhow::anyhow!("{message}"),
        })?;
    }

    // ── Finish encode ───────────────────────────────────────────────────
    crate::profile::log_summary_if_enabled();
    progress(
        sink,
        &job_id,
        Stage::Readback,
        80.0,
        total_frames,
        total_frames,
        "Reading back frames",
    );
    progress(
        sink,
        &job_id,
        Stage::Encoding,
        82.0,
        total_frames,
        total_frames,
        "Encoding video",
    );
    if cancel.is_cancelled() {
        // StreamHandle's Drop kills the encoder child and removes its temp.
        return Err(ExportError::Cancelled);
    }
    progress(
        sink,
        &job_id,
        Stage::Muxing,
        85.0,
        total_frames,
        total_frames,
        "Creating MP4",
    );
    let mux_result = {
        let _timer = crate::profile::StageGuard::new("mux_and_encode");
        let map_finish_err = |e: anyhow::Error| {
            if cancel.is_cancelled() {
                ExportError::Cancelled
            } else {
                ExportError::Mux(MuxError::Backend(format!("{e:#}")))
            }
        };
        match (stream.take(), sequence_stream.take()) {
            (Some(handle), _) => handle
                .finish(cancel)
                .map(|_| ())
                .map_err(map_finish_err),
            (None, Some(seq)) => seq
                .finish(cancel)
                .map(|_| ())
                .map_err(map_finish_err),
            (None, None) => Err(ExportError::Mux(MuxError::Backend(
                "no encoder stream configured for this export".to_string(),
            ))),
        }
    };
    // Sequence cleanup is confined to the attempt-owned staging directory.
    if let Err(e) = mux_result {
        if !is_sequence {
            crate::validate::discard_temp(&work_path);
        }
        return Err(e);
    }
    if cancel.is_cancelled() {
        if !is_sequence {
            crate::validate::discard_temp(&work_path);
        }
        return Err(ExportError::Cancelled);
    }

    // Completion differs by shape: a container is probed and promoted as
    // one file; a picture sequence is complete iff exactly one file per
    // rendered frame exists (there is no single file to probe/promote).
    let output_size = if is_sequence {
        let files = ner_muxer::sequence_files(sequence_pattern.as_ref().expect("sequence staging"), muxer.profile().extension());
        if files.len() as u64 != total_frames {
            return Err(ExportError::Mux(MuxError::Validation(format!(
                "sequence file count {} does not match rendered frames {total_frames} \
                 (partial run removed, previous output preserved)",
                files.len()
            ))));
        }
        let size = files
            .iter()
            .map(|f| std::fs::metadata(f).map(|m| m.len()).unwrap_or(0))
            .sum();
        if cancel.is_cancelled() { return Err(ExportError::Cancelled); }
        if files.iter().any(|file| std::fs::metadata(file).map_or(true, |m| !m.is_file() || m.len() == 0)) {
            return Err(ExportError::Mux(MuxError::Validation("sequence contains an empty or unreadable frame".into())));
        }
        ner_muxer::publish_sequence_directory(
            sequence_stage.take().expect("sequence staging"),
            sequence_destination.as_ref().expect("sequence destination"),
        ).map_err(ExportError::Io)?;
        size
    } else {
        let output_size = std::fs::metadata(&work_path).map(|m| m.len()).unwrap_or(0);
        if output_size <= 1000 {
            crate::validate::discard_temp(&work_path);
            return Err(ExportError::Mux(MuxError::MissingOutput(format!(
                "{work_str} (size {output_size})"
            ))));
        }
        // Reopen with the native decoding stack and prove picture + sound
        // before the file is allowed to become the job's output.
        let total_ms = total_frames as f64 * f64::from(fps_den) * 1000.0 / f64::from(fps_num);
        {
            let _timer = crate::profile::StageGuard::new("ffprobe_validate");
            crate::validate::validate_export_output(
                &work_path,
                &crate::validate::ExportExpectation {
                    width: settings.width,
                    height: settings.height,
                    fps_num,
                    fps_den,
                    total_ms,
                    expected_frames: total_frames as u64,
                    expect_audio: audio_stats.frames_written > 0,
                    ..Default::default()
                },
            )
            .await?;
        }
        {
            let _timer = crate::profile::StageGuard::new("atomic_promotion");
            if cancel.is_cancelled() {
                crate::validate::discard_temp(&work_path);
                return Err(ExportError::Cancelled);
            }
            crate::validate::promote_output(&work_path, &output_path)?;
        }
        output_size
    };

    log(
        sink,
        &job_id,
        None,
        "diagnostic",
        Level::Info,
        format!(
            "[VERIFY-4-PASS] frames={total_frames} size={output_size} path={output_str}"
        ),
    );
    progress(
        sink,
        &job_id,
        Stage::Finalizing,
        100.0,
        total_frames,
        total_frames,
        "Export complete",
    );

    if let Some(rec) = ner_forensic::forensic() {
        let _ = rec.write_report();
    }

    Ok(PipelineSummary {
        output_path,
        frame_count: total_frames,
        duration_ms: start.elapsed().as_millis() as u64,
        audio_warnings: audio_stats
            .warnings
            .iter()
            .map(|w| w.describe())
            .collect(),
    })
}

/// Classify every clip source so a `blob:` leak (webview-only, unresolvable
/// natively) is visible immediately instead of rendering black frames.
fn audit_snapshot_sources(sink: &dyn EventSink, job_id: &str, snapshot: &ExportSnapshot) {
    let (mut blob, mut runtime, mut remote, mut file, mut other, mut no_src) =
        (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for clip in &snapshot.clips {
        match clip.details.get("src").and_then(|s| s.as_str()) {
            Some(src) if src.starts_with("blob:") => blob += 1,
            Some(src) if src.starts_with("runtime://sha256:") => runtime += 1,
            Some(src) if src.starts_with("https://") || src.starts_with("http://") => remote += 1,
            Some(src) if src.starts_with('/') || src.contains(":\\") => file += 1,
            Some(_) => other += 1,
            None => no_src += 1,
        }
    }
    let level = if blob > 0 {
        Level::Warning
    } else {
        Level::Info
    };
    log(
        sink, job_id, None, "assets", level,
        format!("[SNAPSHOT_AUDIT] clips={} blob={blob} runtime={runtime} remote={remote} file={file} other={other} no_src={no_src}",
            snapshot.clips.len()),
    );
}

/// Resolve an assets dir for hosts that do not manage their own.
pub fn default_assets_dir() -> PathBuf {
    std::env::temp_dir().join("native-export").join("assets")
}

/// Best-effort cleanup of a cancelled/failed job's partial output.
pub fn discard_partial_output(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_decoder::FrameProvider;
    use ner_mask_intel::{
        DirectoryMatteProvider, MaskResult, MatteFormat, MatteFrame, MatteFrameProvider,
        MediaTime as MatteMediaTime,
    };
    use ner_protocol::messages::{
        AudioCodec, ColorRange, Container, ExportSettings, Quality, VideoCodec,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;
    use ner_protocol::snapshot::{
        ExportClip, ExportSnapshot, ExportTrack, TimeRange, Transform, SNAPSHOT_VERSION,
    };
    use ner_snapshot::ProjectState;

    /// Identity transform, spelled out. `Transform::default()` is scale-0 /
    /// opacity-0 (Rust `Default` for f64, NOT the serde `default_scale` /
    /// `default_opacity` used on deserialization) — a clip built with it is
    /// invisible and exports black for reasons that look exactly like a
    /// provider defect.
    fn identity_transform() -> Transform {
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

    fn tiny_settings(w: u32, h: u32, fps: u32) -> ExportSettings {
        ExportSettings {
            width: w,
            height: h,
            fps,
            fps_num: fps,
            fps_den: 1,
            codec: VideoCodec::H264,
            container: Container::Mp4,
            quality: Quality::Low,
            color_range: ColorRange::Full,
            audio: AudioCodec::Unknown,
            rendering_profile: Default::default(),
        }
    }

    fn video_track() -> ExportTrack {
        ExportTrack {
            id: "v1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "V1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }
    }

    fn audio_track() -> ExportTrack {
        ExportTrack {
            id: "a1t".into(),
            track_type: "audio".into(),
            group: String::new(),
            name: "A1".into(),
            order: 1,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["a1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }
    }

    fn clip_with_src(
        id: &str,
        kind: &str,
        track: &str,
        src: &str,
        extra: &[(&str, &str)],
        from: f64,
        to: f64,
    ) -> ExportClip {
        let mut details = HashMap::new();
        details.insert(
            "src".to_string(),
            serde_json::Value::String(src.to_string()),
        );
        for (k, v) in extra {
            details.insert(
                (*k).to_string(),
                serde_json::Value::String((*v).to_string()),
            );
        }
        ExportClip {
            id: id.into(),
            clip_type: kind.into(),
            track_id: track.into(),
            name: id.into(),
            display: TimeRange { from, to },
            trim: TimeRange {
                from: 0.0,
                to: to - from,
            },
            transform: identity_transform(),
            details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        }
    }

    fn snapshot_with_clips(
        clips: Vec<ExportClip>,
        tracks: Vec<ExportTrack>,
        total_frames: u32,
        duration_ms: f64,
        w: u32,
        h: u32,
    ) -> ExportSnapshot {
        ExportSnapshot {
            version: SNAPSHOT_VERSION,
            evaluator_version: 2,
            scene_revision: 1,
            id: "stage4".into(),
            name: "stage4".into(),
            fps: 30.0,
            width: w,
            height: h,
            duration_ms,
            start_frame: 0,
            end_frame: total_frames,
            total_frames,
            background: Default::default(),
            tracks,
            clips,
            transitions: vec![],
            keyframes_by_clip: Default::default(),
            fonts: vec![],
            global_grading: Default::default(),
            master_volume: 1.0,
            pixel_aspect: None,
        }
    }

    fn require_ffmpeg() -> String {
        ner_decoder::find_ffmpeg().unwrap_or_else(|_| {
            panic!(
                "ffmpeg is required to verify the export path end to end. \
                 A machine without ffmpeg cannot mux or validate, so a pass \
                 here would be a false green for an untested path."
            )
        })
    }

    /// STAGE 4A: an in-range source no provider can open must FAIL the job
    /// naming the source — never export transparent frames as success.
    /// Fails at the provider stage, before any frame renders (no ffmpeg needed).
    #[tokio::test]
    async fn missing_media_source_blocks_export_with_its_name() {
        let dir = std::env::temp_dir().join("ner-stage4-missing");
        std::fs::create_dir_all(&dir).unwrap();
        let snapshot = snapshot_with_clips(
            vec![clip_with_src(
                "c1",
                "video",
                "v1",
                "gone.mp4",
                &[],
                0.0,
                1000.0,
            )],
            vec![video_track()],
            2,
            66.7,
            64,
            36,
        );
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let out = dir.join("missing-out.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "stage4-missing".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 36, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        let err = run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect_err("unresolvable in-range source must block export");
        let msg = format!("{err:#}");
        assert!(
            msg.contains("gone.mp4"),
            "error must name the missing source: {msg}"
        );
        assert!(
            !out.exists(),
            "a blocked export must not leave any output behind"
        );
    }

    /// PRA-03: an unverified/unknown transition kind must REJECT the export
    /// in preflight — before any output exists — never degrade to
    /// cross-dissolve and report success. The error must name the transition.
    #[tokio::test]
    async fn unverified_transition_rejected_in_preflight_without_output() {
        let dir = std::env::temp_dir().join("ner-pra03-reject");
        std::fs::create_dir_all(&dir).unwrap();
        let mut snapshot = snapshot_with_clips(
            vec![
                clip_with_src("c1", "video", "v1", "a.mp4", &[], 0.0, 1000.0),
                clip_with_src("c2", "video", "v1", "b.mp4", &[], 500.0, 1500.0),
            ],
            vec![video_track()],
            45,
            1500.0,
            64,
            36,
        );
        snapshot.transitions.push(ner_protocol::snapshot::ExportTransition {
            id: "t-bad".into(),
            kind: "future-kind-xyz".into(),
            family: String::new(),
            shader: String::new(),
            outgoing_clip_id: "c1".into(),
            incoming_clip_id: Some("c2".into()),
            duration_ms: 500.0,
            alignment: "center".into(),
            easing: "linear".into(),
            params: Default::default(),
            resolved_controls: Default::default(),
            reverse: false,
            placement: Some("BETWEEN".into()),
        });
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let out = dir.join("pra03-reject-out.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "pra03-reject".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 36, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        let err = run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect_err("unverified transition must reject the export");
        let msg = format!("{err:#}");
        // Either preflight layer may be the one to reject (capability checker
        // for kinds with no backend implementation; Phase 0b gate for
        // implemented-but-unverified kinds) — both fail closed and name it.
        assert!(
            msg.contains("UNSUPPORTED_TRANSITION") || msg.contains("[UNSUPPORTED]"),
            "must carry the gate reason: {msg}"
        );
        assert!(msg.contains("t-bad"), "must name the transition id: {msg}");
        assert!(msg.contains("future-kind-xyz"), "must name the kind: {msg}");
        assert!(
            !out.exists(),
            "a rejected export must not publish a misleading final output"
        );
    }

    /// PRA-03: a parity-verified transition (cross-dissolve) still exports.
    #[tokio::test]
    async fn verified_cross_dissolve_transition_exports() {
        require_ffmpeg();
        let dir = std::env::temp_dir().join("ner-pra03-ok");
        std::fs::create_dir_all(&dir).unwrap();
        let (video_src, _audio_src) = generate_av_fixtures(&dir);
        let src = video_src.to_string_lossy().into_owned();
        let mut snapshot = snapshot_with_clips(
            vec![
                clip_with_src("c1", "video", "v1", &src, &[], 0.0, 1000.0),
                clip_with_src("c2", "video", "v1", &src, &[], 500.0, 1500.0),
            ],
            vec![video_track()],
            45,
            1500.0,
            64,
            36,
        );
        snapshot.transitions.push(ner_protocol::snapshot::ExportTransition {
            id: "t-ok".into(),
            kind: "ocx-cross-dissolve".into(),
            family: "blend".into(),
            shader: "ocx-cross-dissolve".into(),
            outgoing_clip_id: "c1".into(),
            incoming_clip_id: Some("c2".into()),
            duration_ms: 500.0,
            alignment: "center".into(),
            easing: "linear".into(),
            params: Default::default(),
            resolved_controls: Default::default(),
            reverse: false,
            placement: Some("BETWEEN".into()),
        });
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let out = dir.join("pra03-ok-out.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "pra03-ok".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 36, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect("verified cross-dissolve must export");
        assert!(out.is_file(), "verified-transition export must publish output");
    }

    /// STAGE 4A (negative control): an UNRESOLVABLE source entirely outside
    /// the exported range warns but does not block — it cannot appear in the
    /// output, so failing on it would hold usable exports hostage.
    #[tokio::test]
    async fn out_of_range_missing_source_does_not_block() {
        require_ffmpeg();
        let dir = std::env::temp_dir().join("ner-stage4-oor");
        std::fs::create_dir_all(&dir).unwrap();
        // Colormatte covers the whole export; the broken clip sits far outside it.
        let mut snapshot = snapshot_with_clips(
            vec![clip_with_src(
                "c1",
                "video",
                "v1",
                "gone.mp4",
                &[],
                5000.0,
                6000.0,
            )],
            vec![video_track()],
            2,
            66.7,
            64,
            36,
        );
        // Colormatte clip carrying the visible range.
        let mut details = HashMap::new();
        details.insert(
            "color".to_string(),
            serde_json::Value::String("#ff8000".to_string()),
        );
        snapshot.clips.push(ExportClip {
            id: "bg".into(),
            clip_type: "colormatte".into(),
            track_id: "v1".into(),
            name: "bg".into(),
            display: TimeRange {
                from: 0.0,
                to: 66.7,
            },
            trim: TimeRange {
                from: 0.0,
                to: 66.7,
            },
            transform: identity_transform(),
            details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        });
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let out = dir.join("oor-out.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "stage4-oor".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 36, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect("out-of-range missing source must not block");
        assert!(out.is_file(), "export must complete");
        let _ = std::fs::remove_file(&out);
    }

    fn generate_av_fixtures(dir: &Path) -> (PathBuf, PathBuf) {
        let ffmpeg = require_ffmpeg();
        let video = dir.join("stage4-video.mp4");
        let audio = dir.join("stage4-audio.wav");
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
                "fixture generation failed for {}",
                out.display()
            );
        }
        (video, audio)
    }

    fn mean_abs_diff(a: &[u8], b: &[u8]) -> f64 {
        assert_eq!(a.len(), b.len());
        a.iter()
            .zip(b.iter())
            .map(|(x, y)| x.abs_diff(*y) as u64)
            .sum::<u64>() as f64
            / a.len() as f64
    }

    fn mean_luma(rgba: &[u8]) -> f64 {
        assert!(!rgba.is_empty());
        rgba.chunks_exact(4)
            .map(|p| (p[0] as u64 + p[1] as u64 + p[2] as u64) / 3)
            .sum::<u64>() as f64
            / (rgba.len() / 4) as f64
    }

    /// STAGE 4 end to end: real video + real audio through the production
    /// pipeline must yield a validated file whose pixels match the source at
    /// the same timestamp — the direct regression test for provider-less
    /// (black/silent) exports reported as success.
    #[tokio::test]
    async fn media_export_contains_the_source_picture_and_sound() {
        let dir = std::env::temp_dir().join("ner-stage4-media");
        std::fs::create_dir_all(&dir).unwrap();
        let (video_src, audio_src) = generate_av_fixtures(&dir);
        let snapshot = snapshot_with_clips(
            vec![
                clip_with_src(
                    "c1",
                    "video",
                    "v1",
                    &video_src.to_string_lossy(),
                    &[],
                    0.0,
                    1000.0,
                ),
                clip_with_src(
                    "a1",
                    "audio",
                    "a1t",
                    &audio_src.to_string_lossy(),
                    &[],
                    0.0,
                    1000.0,
                ),
            ],
            vec![video_track(), audio_track()],
            30,
            1000.0,
            64,
            64,
        );
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let out = dir.join("media-out.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "stage4-media".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 64, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        let summary = run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect("media export must succeed");
        assert_eq!(summary.output_path, out);
        assert!(out.is_file(), "validated output must be promoted");
        // No temp siblings left behind.
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".part-"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "temp files must not linger: {leftovers:?}"
        );

        // Exported pixels at t must match the SOURCE pixels at the same t:
        // re-encode is lossy, so bounded — not exact — but a provider-less
        // (black) export diverges by ~100 and fails loudly here.
        let t_ms = 500.0;
        let src_frame = ner_decoder::VideoProvider::open_blocking(&video_src)
            .expect("open fixture")
            .get_frame(t_ms)
            .expect("fixture frame")
            .data;
        let out_frame = ner_decoder::VideoProvider::open_blocking(&out)
            .expect("reopen export")
            .get_frame(t_ms)
            .expect("export frame")
            .data;
        let diff = mean_abs_diff(&src_frame, &out_frame);
        let luma = mean_luma(&out_frame);
        assert!(
            luma > 20.0,
            "exported frame must carry picture, not black (luma {luma:.1})"
        );
        assert!(
            diff < 40.0,
            "exported frame must match the source at the same timestamp (mean diff {diff:.1})"
        );

        // Sound: the mixed sine must have survived into the container.
        // Decoded through the general ffmpeg path: symphonia returns empty
        // data for this AAC-in-MP4 shape (pre-existing decoder gap, covered
        // by the container-level `has_audio` validation above — not papering
        // over it here with a decoder that cannot read it).
        let audio = ner_decoder::decode_audio_via_ffmpeg(&out).expect("decode export audio");
        let peak = audio.data.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(
            peak > 0.05,
            "exported file must contain audible audio (peak {peak})"
        );
        let _ = std::fs::remove_file(&out);
    }

    /// Matte provider that records exactly which `(set, pts_us)` the render
    /// asked for. Staging is only correct if those keys match what the
    /// browser planned, so the E2E test asserts the recorded set, not just
    /// the returned pixels.
    struct RecordingMatteProvider {
        frames: HashMap<i64, Arc<MatteFrame>>,
        calls: Mutex<Vec<(String, i64)>>,
        validates: AtomicUsize,
    }

    impl RecordingMatteProvider {
        fn new(frames: HashMap<i64, Arc<MatteFrame>>) -> Self {
            Self {
                frames,
                calls: Mutex::new(Vec::new()),
                validates: AtomicUsize::new(0),
            }
        }

        fn requested_pts(&self) -> Vec<i64> {
            let mut pts: Vec<i64> = self
                .calls
                .lock()
                .unwrap()
                .iter()
                .map(|(_, pts)| *pts)
                .collect();
            pts.sort_unstable();
            pts.dedup();
            pts
        }
    }

    impl MatteFrameProvider for RecordingMatteProvider {
        fn get_matte(
            &self,
            set_id: &str,
            pts: MatteMediaTime,
        ) -> MaskResult<Option<Arc<MatteFrame>>> {
            self.calls
                .lock()
                .unwrap()
                .push((set_id.to_string(), pts.micros()));
            Ok(self.frames.get(&pts.micros()).cloned())
        }

        fn validate(&self) -> MaskResult<()> {
            self.validates.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    /// Serves matte frames, then trips the export's cancellation token on the
    /// first lookup — the only way to cancel deterministically AFTER the frame
    /// loop (and the encoder stream) has started.
    struct CancellingMatteProvider {
        frames: HashMap<i64, Arc<MatteFrame>>,
        calls: AtomicUsize,
        cancel: CancellationToken,
    }

    impl MatteFrameProvider for CancellingMatteProvider {
        fn get_matte(
            &self,
            _set_id: &str,
            pts: MatteMediaTime,
        ) -> MaskResult<Option<Arc<MatteFrame>>> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                self.cancel.cancel();
            }
            Ok(self.frames.get(&pts.micros()).cloned())
        }
    }

    fn canonical_matte_mask() -> serde_json::Value {
        serde_json::json!({
            "id": "matte-set-a",
            "type": "matte",
            "combine": "lighten",
            "opacity": 1,
            "inverted": false,
            "feather": 0,
            "x": 0.5,
            "y": 0.5,
            "width": 0,
            "height": 0,
            "rotation": 0,
            "cornerRadius": 0,
            "points": [],
            "matteSetId": "set-a",
            "matteVersion": 3,
            "matteTimeDomain": "source",
            "matteWidth": 64,
            "matteHeight": 64,
            "matteFormat": "r8",
            "matteAlpha": "coverage",
            "missingMatte": "fail",
        })
    }

    /// Even source frames cover the LEFT half; odd frames cover the RIGHT
    /// half. Exported pixels therefore prove which stored matte frame the
    /// renderer actually selected for a requested timestamp.
    fn matte_frame_for(index: usize, pts_us: i64) -> Arc<MatteFrame> {
        let pts = MatteMediaTime::new(pts_us, 1, 1_000_000).expect("valid pts");
        let left = index % 2 == 0;
        let mut data = vec![0u8; 64 * 64];
        for y in 0..64 {
            for x in 0..64 {
                data[y * 64 + x] = if (x < 32) == left { 255 } else { 0 };
            }
        }
        Arc::new(MatteFrame::from_r8(64, 64, pts, data, 1.0).expect("valid matte"))
    }

    fn red_mean(rgba: &[u8], width: u32, x0: u32, x1: u32) -> f64 {
        let mut sum = 0u64;
        let mut count = 0u64;
        let rows = rgba.len() / (width as usize * 4);
        for y in 0..rows {
            for x in x0..x1 {
                sum += u64::from(rgba[(y * width as usize + x as usize) * 4]);
                count += 1;
            }
        }
        sum as f64 / count.max(1) as f64
    }

    fn red_video_fixture(dir: &Path) -> PathBuf {
        let ffmpeg = require_ffmpeg();
        let video = dir.join("matte-source.mp4");
        let status = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:size=64x64:rate=30:duration=1",
                "-c:v",
                "mpeg4",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video)
            .status()
            .unwrap_or_else(|e| panic!("generate matte source: {e}"));
        assert!(status.success(), "red fixture generation failed");
        video
    }

    fn matte_video_snapshot(video_src: &Path) -> ExportSnapshot {
        let mut clip = clip_with_src(
            "c1",
            "video",
            "v1",
            &video_src.to_string_lossy(),
            &[],
            0.0,
            1000.0,
        );
        clip.details.insert(
            "masks".to_string(),
            serde_json::json!({ "masks": [canonical_matte_mask()] }),
        );
        snapshot_with_clips(vec![clip], vec![video_track()], 30, 1000.0, 64, 64)
    }

    fn staged_frame_map() -> (Vec<i64>, HashMap<i64, Arc<MatteFrame>>) {
        let expected_pts: Vec<i64> = (0..30)
            .map(|i| ((i as f64 / 30.0) * 1_000_000.0).round() as i64)
            .collect();
        let frames = expected_pts
            .iter()
            .enumerate()
            .map(|(i, &pts)| (pts, matte_frame_for(i, pts)))
            .collect();
        (expected_pts, frames)
    }

    fn part_files(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".part-"))
            .collect()
    }

    /// Phase 2.2 end to end: a matte-backed video clip through the REAL
    /// export pipeline must (a) request exactly the staged source timestamps,
    /// and (b) apply the alpha of the frame stored under each timestamp.
    ///
    /// This is the in-process half of the desktop verification: it proves the
    /// pipeline + provider seam, not Tauri wiring.
    #[tokio::test]
    async fn matte_backed_export_requests_and_applies_staged_frames() {
        let dir = std::env::temp_dir().join("ner-matte-e2e");
        std::fs::create_dir_all(&dir).unwrap();
        let video_src = red_video_fixture(&dir);
        let snapshot = matte_video_snapshot(&video_src);
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");

        let (expected_pts, frames) = staged_frame_map();
        let recorder = Arc::new(RecordingMatteProvider::new(frames));

        let out = dir.join("matte-out.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "matte-e2e".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 64, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: Some(recorder.clone()),
        };
        run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect("matte-backed export must succeed");

        assert_eq!(
            recorder.validates.load(Ordering::SeqCst),
            1,
            "staging must be validated exactly once, before rendering"
        );
        assert_eq!(
            recorder.requested_pts(),
            expected_pts,
            "renderer must ask for the staged source timestamps, exactly"
        );

        // Frame at 400ms is even (left half), 500ms is odd (right half). The
        // red channel proves which stored matte frame controlled coverage.
        let at_400 = ner_decoder::VideoProvider::open_blocking(&out)
            .expect("reopen export")
            .get_frame(400.0)
            .expect("frame at 400ms")
            .data;
        let at_500 = ner_decoder::VideoProvider::open_blocking(&out)
            .expect("reopen export")
            .get_frame(500.0)
            .expect("frame at 500ms")
            .data;
        let (left_400, right_400) = (red_mean(&at_400, 64, 0, 32), red_mean(&at_400, 64, 32, 64));
        let (left_500, right_500) = (red_mean(&at_500, 64, 0, 32), red_mean(&at_500, 64, 32, 64));
        assert!(
            left_400 > 120.0 && right_400 < 60.0,
            "400ms must show the even frame's covered LEFT half (left {left_400:.1}, right {right_400:.1})"
        );
        assert!(
            left_500 < 60.0 && right_500 > 120.0,
            "500ms must show the odd frame's covered RIGHT half (left {left_500:.1}, right {right_500:.1})"
        );

        let _ = std::fs::remove_file(&out);
    }

    /// Incomplete staging must fail the job BEFORE the renderer asks for a
    /// matte, and must not create an output (or even an encoder temp). This
    /// is the "never export an unmasked video" contract at the pipeline seam.
    #[tokio::test]
    async fn incomplete_matte_staging_fails_before_any_frame_renders() {
        let dir = std::env::temp_dir().join("ner-matte-incomplete");
        std::fs::create_dir_all(&dir).unwrap();
        let video_src = red_video_fixture(&dir);
        let snapshot = matte_video_snapshot(&video_src);
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");

        let empty_mattes = dir.join("mattes");
        let provider = Arc::new(DirectoryMatteProvider::new(
            &empty_mattes,
            HashMap::from([("set-a".to_string(), 3)]),
        ));
        let out = dir.join("incomplete.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "matte-incomplete".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 64, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: Some(provider),
        };
        let err = run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect_err("unmanifested matte set must block the export");
        assert!(
            matches!(err, ExportError::MissingMatteStaging(_)),
            "expected MissingMatteStaging, got {err:#}"
        );
        assert!(
            format!("{err:#}").contains("not staged"),
            "error must name the missing staging: {err:#}"
        );
        assert!(!out.exists(), "a blocked export must not create an output");
        assert!(
            part_files(&dir).is_empty(),
            "no encoder temp may be created before staging is verified"
        );
    }

    /// A user cancel after rendering has started must leave neither a partial
    /// output nor the encoder's temp behind.
    #[tokio::test]
    async fn cancelled_matte_export_leaves_no_partial_output() {
        let dir = std::env::temp_dir().join("ner-matte-cancel");
        std::fs::create_dir_all(&dir).unwrap();
        let video_src = red_video_fixture(&dir);
        let snapshot = matte_video_snapshot(&video_src);
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");

        let (_, frames) = staged_frame_map();
        let cancel = CancellationToken::new();
        let provider = Arc::new(CancellingMatteProvider {
            frames,
            calls: AtomicUsize::new(0),
            cancel: cancel.clone(),
        });
        let out = dir.join("cancelled.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "matte-cancel".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 64, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: Some(provider),
        };
        let err = run_export_job(input, &crate::events::NullSink, &cancel)
            .await
            .expect_err("cancelled job must not report success");
        assert!(matches!(err, ExportError::Cancelled), "got {err:#}");
        assert!(!out.exists(), "cancel must not leave the final output");
        assert!(
            part_files(&dir).is_empty(),
            "cancel must remove the encoder temp: {:?}",
            part_files(&dir)
        );
    }

    /// Regression: projects that use only geometry masks have no matte
    /// provider. They must keep rendering exactly as before — the matte
    /// plumbing must not require staging to exist.
    #[tokio::test]
    async fn geometry_masks_still_render_without_a_matte_provider() {
        let dir = std::env::temp_dir().join("ner-geometry-mask");
        std::fs::create_dir_all(&dir).unwrap();
        let video_src = red_video_fixture(&dir);
        let mut clip = clip_with_src(
            "c1",
            "video",
            "v1",
            &video_src.to_string_lossy(),
            &[],
            0.0,
            1000.0,
        );
        clip.details.insert(
            "masks".to_string(),
            serde_json::json!({ "masks": [{
                "id": "geo-left",
                "type": "rectangle",
                "x": 0.25,
                "y": 0.5,
                "width": 0.5,
                "height": 1.0,
                "rotation": 0,
                "inverted": false,
                "combine": "lighten",
                "opacity": 1,
                "feather": 0,
            }] }),
        );
        let snapshot = snapshot_with_clips(vec![clip], vec![video_track()], 30, 1000.0, 64, 64);
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let out = dir.join("geometry.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "geometry-mask".into(),
            snapshot,
            state,
            settings: tiny_settings(64, 64, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect("geometry-masked export must succeed without staging");

        let frame = ner_decoder::VideoProvider::open_blocking(&out)
            .expect("reopen export")
            .get_frame(400.0)
            .expect("frame at 400ms")
            .data;
        let left = red_mean(&frame, 64, 0, 32);
        let right = red_mean(&frame, 64, 32, 64);
        assert!(
            left > 120.0 && right < 60.0,
            "geometry mask must keep its left-half picture (left {left:.1}, right {right:.1})"
        );
        let _ = std::fs::remove_file(&out);
    }

    /// Phase 6: a picture-sequence export streams frame-by-frame (no
    /// whole-timeline Vec) and completes only with exactly one file per
    /// rendered frame.
    #[tokio::test]
    async fn sequence_export_writes_exact_frame_count() {
        let fixture = tempfile::tempdir().unwrap();
        let dir = fixture.path().to_path_buf();
        let video_src = red_video_fixture(&dir);
        let clip = clip_with_src(
            "c1",
            "video",
            "v1",
            &video_src.to_string_lossy(),
            &[],
            0.0,
            1000.0,
        );
        let snapshot = snapshot_with_clips(vec![clip], vec![video_track()], 3, 100.0, 64, 64);
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let pattern = dir.join("sequence-output").join("seq-%06d.png");
        let mut settings = tiny_settings(64, 64, 30);
        settings.container = Container::PngSequence;
        settings.codec = VideoCodec::Png;
        settings.audio = AudioCodec::None;
        let input = PipelineInput {
            job_id: "sequence-export".into(),
            snapshot,
            state,
            settings,
            config: None,
            assets_dir: dir.clone(),
            output_path: pattern.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect("sequence export must succeed");
        let written = ner_muxer::sequence_files(&pattern, "png");
        assert_eq!(written.len(), 3, "exactly one file per rendered frame: {written:?}");
        let frame0 = ner_decoder::VideoProvider::open_blocking(&written[0])
            .expect("reopen sequence frame 0")
            .get_frame(0.0)
            .expect("decode sequence frame 0")
            .data;
        assert!(
            red_mean(&frame0, 64, 0, 64) > 120.0,
            "sequence frame 0 must be the red source picture"
        );
    }

    /// Phase 6: raw gradient fixture (R grows with x, G with y) for the
    /// 1440-wide geometry pin — a pitch/prefix defect skews columns
    /// diagonally, which solid-color fixtures cannot detect.
    fn gradient_video_fixture(dir: &Path, w: u32, h: u32, frames: u32) -> PathBuf {
        let ffmpeg = require_ffmpeg();
        let video = dir.join("gradient-source.mp4");
        let mut child = std::process::Command::new(&ffmpeg)
            .args([
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-s",
                &format!("{w}x{h}"),
                "-r",
                "30",
                "-i",
                "pipe:0",
                "-c:v",
                "mpeg4",
                "-pix_fmt",
                "yuv420p",
                "-frames:v",
                &frames.to_string(),
            ])
            .arg(&video)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn gradient fixture ffmpeg");
        let mut stdin = child.stdin.take().unwrap();
        use std::io::Write as _;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                buf[i] = ((x as u64 * 255) / (w as u64 - 1)) as u8;
                buf[i + 1] = ((y as u64 * 255) / (h as u64 - 1)) as u8;
                buf[i + 2] = 200;
                buf[i + 3] = 255;
            }
        }
        for _ in 0..frames {
            stdin.write_all(&buf).unwrap();
        }
        drop(stdin);
        assert!(child.wait().unwrap().success(), "gradient fixture generation failed");
        video
    }

    /// Phase 6 geometry pin: export at 1440 wide (row pitch 5760 pads to
    /// 5888) and prove the decoded picture is not skewed — R depends only
    /// on x, G only on y, within codec tolerance.
    #[tokio::test]
    async fn export_at_1440_wide_preserves_geometry() {
        let dir = std::env::temp_dir().join("ner-geometry-1440");
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (1440u32, 810u32);
        let video_src = gradient_video_fixture(&dir, w, h, 3);
        let clip = clip_with_src(
            "c1",
            "video",
            "v1",
            &video_src.to_string_lossy(),
            &[],
            0.0,
            1000.0,
        );
        let snapshot = snapshot_with_clips(vec![clip], vec![video_track()], 3, 100.0, w, h);
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let out = dir.join("geometry-1440.mp4");
        let _ = std::fs::remove_file(&out);
        let input = PipelineInput {
            job_id: "geometry-1440".into(),
            snapshot,
            state,
            settings: tiny_settings(w, h, 30),
            config: None,
            assets_dir: dir.clone(),
            output_path: out.clone(),
            diagnostic: false,
            matte_provider: None,
        };
        run_export_job(input, &crate::events::NullSink, &CancellationToken::new())
            .await
            .expect("1440-wide export must succeed");
        let frame = ner_decoder::VideoProvider::open_blocking(&out)
            .expect("reopen 1440 export")
            .get_frame(50.0)
            .expect("frame at 50ms")
            .data;
        assert_eq!(frame.len(), (w * h * 4) as usize, "tight RGBA geometry");
        let px = |x: u32, y: u32| -> (i32, i32) {
            let i = ((y * w + x) * 4) as usize;
            (frame[i] as i32, frame[i + 1] as i32)
        };
        let (r_left, _) = px(100, 405);
        let (r_mid, _) = px(720, 405);
        let (r_right, _) = px(1340, 405);
        assert!(
            r_left + 20 < r_mid && r_mid + 20 < r_right,
            "R must increase with x (left {r_left}, mid {r_mid}, right {r_right})"
        );
        let (_, g_top) = px(720, 60);
        let (_, g_bottom) = px(720, 750);
        assert!(
            g_top + 20 < g_bottom,
            "G must increase with y (top {g_top}, bottom {g_bottom})"
        );
        // Skew check: same column, far-apart rows — R must agree.
        let (r_same_col_a, _) = px(720, 60);
        let (r_same_col_b, _) = px(720, 750);
        assert!(
            (r_same_col_a - r_same_col_b).abs() <= 16,
            "R at same x must not drift with y ({} vs {}) — row-pitch skew",
            r_same_col_a,
            r_same_col_b
        );
        let _ = std::fs::remove_file(&out);
    }

    /// STAGE 4B: a file that fails validation never replaces a previous good
    /// output — the temp is removed, the destination bytes are untouched.
    #[test]
    fn failed_validation_preserves_the_previous_output() {
        let dir = std::env::temp_dir().join("ner-stage4-preserve");
        std::fs::create_dir_all(&dir).unwrap();
        let final_path = dir.join("keep.mp4");
        std::fs::write(&final_path, b"previous-good-output").unwrap();
        let temp = dir.join("keep.mp4.part-x.tmp.mp4");
        std::fs::write(&temp, b"garbage").unwrap();

        let exp = crate::validate::ExportExpectation {
            width: 64,
            height: 64,
            fps_num: 30,
            fps_den: 1,
            total_ms: 1000.0,
            expected_frames: 30,
            expect_audio: false,
            ..Default::default()
        };
        // validate_export_output is async: drive it without a runtime dep.
        let result = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(crate::validate::validate_export_output(&temp, &exp));
        assert!(result.is_err(), "garbage must not validate");
        assert!(!temp.exists(), "failed temp must be removed");
        assert_eq!(
            std::fs::read(&final_path).unwrap(),
            b"previous-good-output",
            "previous output must be byte-identical"
        );
        let _ = std::fs::remove_file(&final_path);
    }

    /// Phase 3B.1: the per-job index identity is stable within a job and
    /// distinct between jobs.
    #[test]
    fn index_revision_for_job_is_stable_and_distinct() {
        let a = index_revision_for_job("export-1");
        assert_eq!(a, index_revision_for_job("export-1"), "stable per job");
        assert_ne!(a, index_revision_for_job("export-2"), "distinct per job");
        assert_ne!(a, index_revision_for_job(""));
    }

    /// Temp paths are unique per job, siblings of the final path (same
    /// filesystem → atomic rename), and never equal to it.
    #[test]
    fn temp_paths_are_job_unique_siblings() {
        let final_path = PathBuf::from("/tmp/exports/film.mp4");
        let a = crate::validate::temp_output_path(&final_path, "job-a");
        let b = crate::validate::temp_output_path(&final_path, "job-b");
        assert_ne!(a, b);
        assert_ne!(a, final_path);
        assert_eq!(a.parent(), final_path.parent());
    }

    /// G-A: output frame 0 IS timeline frame `start_frame`. A mark-in of 5s
    /// at 30fps must evaluate its first output frame at 5000ms (not 0ms) and
    /// its last output frame at `start + total − 1` frames.
    #[test]
    fn frame_time_offsets_evaluation_into_the_marked_window() {
        let start_frame = 150; // markIn 5s @30fps
        let total_frames = 60; // 2s window
        assert_eq!(frame_time_ms(start_frame, 0, 30, 1), 5000.0);
        assert!(
            (frame_time_ms(start_frame, total_frames - 1, 30, 1) - 6966.666666666667).abs() < 1e-4
        );
        // No marks: window starts at frame 0 — unchanged legacy behavior.
        assert_eq!(frame_time_ms(0, 0, 30, 1), 0.0);
        assert!((frame_time_ms(0, 29, 30, 1) - 966.6666666666666).abs() < 1e-4);
    }

    /// EA-02: fractional rates keep exact frame timestamps — no integer
    /// rounding anywhere in the progression.
    #[test]
    fn frame_time_preserves_fractional_rates_ea02() {
        // 24000 frames at 24000/1001 = exactly 1001 seconds. Integer 24fps
        // would land at 1,000,000ms — a full second of drift per 1000s.
        assert_eq!(frame_time_ms(0, 24000, 24000, 1001), 1_001_000.0);
        assert!((frame_time_ms(0, 1001, 24000, 1001) - 41_750.041666666664).abs() < 1e-4);
        // 30000/1001: frame 30000 = 1001s.
        assert_eq!(frame_time_ms(0, 30000, 30000, 1001), 1_001_000.0);
        // 60000/1001: frame 60000 = 1001s.
        assert_eq!(frame_time_ms(0, 60000, 60000, 1001), 1_001_000.0);
        // Integer rate unchanged.
        assert_eq!(frame_time_ms(0, 24000, 24, 1), 1_000_000.0);
        // Offset windows stay exact at fractional rates: frame 24000 is the
        // 1001s mark regardless of where the window starts.
        assert_eq!(frame_time_ms(24000, 0, 24000, 1001), 1_001_000.0);
    }

    /// Final qualification: every contract timeline rate is exact, with no
    /// hidden 30 fps assumption.
    ///
    /// Exact identities used (integer math, no tolerance):
    /// - N/1: one second is N frames, so frame N is exactly 1000 ms and
    ///   4 h of frames (14_400·N) is exactly 14_400_000 ms.
    /// - N/1001: N frames span exactly 1001 s, so frame N is exactly
    ///   1_001_000 ms; at 4 h the nearest frame is within one frame duration.
    #[test]
    fn every_contract_frame_rate_maps_frames_exactly() {
        let rates: [(u32, u32); 9] = [
            (24000, 1001),
            (24, 1),
            (25, 1),
            (30000, 1001),
            (30, 1),
            (50, 1),
            (60000, 1001),
            (60, 1),
            (120, 1),
        ];
        for (n, d) in rates {
            if d == 1 {
                assert_eq!(frame_time_ms(0, u64::from(n), n, 1), 1000.0, "rate {n}/1");
                assert_eq!(
                    frame_time_ms(0, 14_400 * u64::from(n), n, 1),
                    14_400_000.0,
                    "rate {n}/1 must land exactly on 4 h"
                );
            } else {
                assert_eq!(
                    frame_time_ms(0, u64::from(n), n, d),
                    1_001_000.0,
                    "rate {n}/{d}: {n} frames are exactly 1001 s"
                );
                // 14 400 s × N/D frames per second.
                let frames_at_4h =
                    (14_400.0 * f64::from(n) / f64::from(d)).round() as u64;
                let t = frame_time_ms(0, frames_at_4h, n, d);
                let frame_ms = 1000.0 * f64::from(d) / f64::from(n);
                assert!(
                    (t - 14_400_000.0).abs() <= frame_ms + 1e-6,
                    "rate {n}/{d} drifted at 4 h: {t}"
                );
            }
            // No accumulated rounding anywhere inside 4 h: consecutive frame
            // timestamps always step by the exact frame duration.
            let step = frame_time_ms(0, 10, n, d) - frame_time_ms(0, 9, n, d);
            let expected = 1000.0 * f64::from(d) / f64::from(n);
            assert!(
                (step - expected).abs() < 1e-9,
                "rate {n}/{d}: frame step {step} != {expected}"
            );
        }
    }

    /// G-A: an offset window trims BOTH ends of the interleaved mix — no
    /// pre-mark content at the head, no post-mark-out content at the tail.
    fn window_mix(sample_rate: u32, channels: u16, count: usize) -> ner_audio::MixedAudio {
        ner_audio::MixedAudio {
            sample_rate,
            channels,
            samples: (0..count).map(|i| i as f32).collect(),
            duration_secs: count as f64 / f64::from(sample_rate.max(1)),
            failures: Vec::new(),
            warnings: Vec::new(),
        }
    }

    #[test]
    fn audio_window_slice_trims_both_ends() {
        // 100 Hz mono, fps 10 → 10 samples per frame, 100 samples of timeline.
        let mixed = window_mix(100, 1, 100);
        let sliced = slice_audio_to_window(mixed, 2, 8, 10, 1);
        assert_eq!(sliced.samples.len(), 60, "frames [2,8) = 6 frames of audio");
        assert_eq!(
            sliced.samples[0], 20.0,
            "head must start at timeline frame 2"
        );
        assert_eq!(sliced.samples[59], 79.0, "tail must end inside frame 8");
        assert_eq!(sliced.duration_secs, 0.6);
    }

    #[test]
    fn audio_window_slice_is_noop_without_mark_in() {
        let mixed = window_mix(100, 1, 100);
        let untouched = slice_audio_to_window(mixed, 0, 10, 10, 1);
        assert_eq!(
            untouched.samples.len(),
            100,
            "tail-padded mix preserved verbatim"
        );
        assert_eq!(untouched.samples[0], 0.0);
    }

    #[test]
    fn audio_window_slice_clamps_to_the_actual_mix() {
        // Window starts past the mixed content → empty audio, no panic.
        let sliced = slice_audio_to_window(window_mix(100, 1, 100), 50, 60, 10, 1);
        assert!(sliced.samples.is_empty());
        assert_eq!(sliced.duration_secs, 0.0);
    }
}
