//! In-process export service: the single owner of export execution.
//!
//! Responsibility split (reviewer §8 — one owner, no dual queues):
//! - The host (Tauri) owns the *queue* (its existing FIFO `ExportQueue` +
//!   worker thread stay as-is).
//! - `ExportService` owns *execution*: one running job at a time
//!   (single-flight, reviewer §11), immutable snapshot per job, cooperative
//!   cancellation, exactly-once terminal outcome.
//!
//! Tauri's worker thread drives one job at a time through [`run_job`]; the
//! spawned [`submit`] variant exists for hosts without their own worker.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ner_protocol::messages::ExportSettings;
use ner_protocol::snapshot::ExportSnapshot;
use ner_snapshot::ProjectState;
use tokio_util::sync::CancellationToken;

use crate::error::ExportError;
use crate::events::{Completed, EventSink, Failed, Outcome};
use crate::pipeline::{discard_partial_output, run_export_job, PipelineInput, PipelineSummary};

/// Observable job lifecycle. Terminal states are final: once set, no other
/// terminal transition is accepted (cancel-vs-complete race, §19).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStatus {
    Running,
    Completed { output_path: String },
    Failed { message: String },
    Cancelled,
}

impl JobStatus {
    fn is_terminal(&self) -> bool {
        !matches!(self, JobStatus::Running)
    }
}

struct JobRecord {
    cancel: CancellationToken,
    status: JobStatus,
    finished: Arc<AtomicBool>,
}

struct Inner {
    jobs: parking_lot::Mutex<HashMap<String, JobRecord>>,
}

/// Canonical in-process export boundary. Cheap to clone (`Arc` inside).
#[derive(Clone)]
pub struct ExportService {
    inner: Arc<Inner>,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            jobs: parking_lot::Mutex::new(HashMap::new()),
        }
    }
}

/// Caller-supplied job definition. Snapshots are moved in and never mutated
/// again — the export renders what was submitted, even if the editor keeps
/// editing (snapshot immutability invariant).
pub struct SubmitRequest {
    pub snapshot: ExportSnapshot,
    pub state: ProjectState,
    pub settings: ExportSettings,
    pub assets_dir: PathBuf,
    pub output_path: PathBuf,
    pub diagnostic: bool,
}

impl ExportService {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Inner::default()),
        }
    }

    /// Currently-running job, if any (single-flight policy).
    pub fn active_job(&self) -> Option<String> {
        self.inner
            .jobs
            .lock()
            .iter()
            .find(|(_, r)| r.status == JobStatus::Running)
            .map(|(id, _)| id.clone())
    }

    /// Submit and run in the background. Returns the job id immediately —
    /// never blocks the caller (Tauri command returns at once).
    pub fn submit(
        &self,
        request: SubmitRequest,
        sink: Arc<dyn EventSink>,
    ) -> Result<String, ExportError> {
        if let Some(active) = self.active_job() {
            return Err(ExportError::Busy(active));
        }
        let job_id = uuid::Uuid::new_v4().to_string();
        let cancel = CancellationToken::new();
        self.inner.jobs.lock().insert(
            job_id.clone(),
            JobRecord {
                cancel: cancel.clone(),
                status: JobStatus::Running,
                finished: Arc::new(AtomicBool::new(false)),
            },
        );
        let this = self.clone();
        let job_id_out = job_id.clone();
        tokio::spawn(async move {
            let input = PipelineInput {
                job_id: job_id.clone(),
                snapshot: request.snapshot,
                state: request.state,
                settings: request.settings,
                assets_dir: request.assets_dir,
                output_path: request.output_path,
                diagnostic: request.diagnostic,
                matte_provider: None,
            };
            let result = run_export_job(input, sink.as_ref(), &cancel).await;
            this.settle(job_id, result, sink.as_ref());
        });
        Ok(job_id_out)
    }

    /// Run inline on the caller's task/thread (Tauri's existing FIFO worker
    /// uses this via `block_on`: queue stays in Tauri, execution here).
    /// Returns the pipeline summary; outcome delivery is the caller's job.
    pub async fn run_job(
        &self,
        job_id: String,
        request: SubmitRequest,
        sink: &dyn EventSink,
        cancel: &CancellationToken,
    ) -> Result<PipelineSummary, ExportError> {
        self.inner.jobs.lock().insert(
            job_id.clone(),
            JobRecord {
                cancel: cancel.clone(),
                status: JobStatus::Running,
                finished: Arc::new(AtomicBool::new(false)),
            },
        );
        let input = PipelineInput {
            job_id,
            snapshot: request.snapshot,
            state: request.state,
            settings: request.settings,
            assets_dir: request.assets_dir,
            output_path: request.output_path,
            diagnostic: request.diagnostic,
            matte_provider: None,
        };
        run_export_job(input, sink, cancel).await
    }

    /// Signal cancellation. The pipeline stops at the next frame boundary;
    /// the terminal state is set by the completing task (exactly-once).
    pub fn cancel(&self, job_id: &str) -> bool {
        match self.inner.jobs.lock().get(job_id) {
            Some(record) if record.status == JobStatus::Running => {
                record.cancel.cancel();
                true
            }
            _ => false,
        }
    }

    /// Latest status snapshot. `None` for unknown ids.
    pub fn status(&self, job_id: &str) -> Option<JobStatus> {
        self.inner.jobs.lock().get(job_id).map(|r| r.status.clone())
    }

    /// Drop terminal records (render-queue "clear finished" semantics).
    pub fn clear_finished(&self) {
        self.inner
            .jobs
            .lock()
            .retain(|_, r| !r.status.is_terminal());
    }

    /// Atomically settle a job: first terminal writer wins; losers no-op.
    /// Delivers exactly one [`Outcome`] to the sink.
    fn settle(
        &self,
        job_id: String,
        result: Result<PipelineSummary, ExportError>,
        sink: &dyn EventSink,
    ) {
        let outcome = match &result {
            Ok(summary) => Outcome::Completed(Completed {
                job_id: job_id.clone(),
                output_path: summary.output_path.to_string_lossy().into_owned(),
                duration_ms: summary.duration_ms,
                frame_count: summary.frame_count,
            }),
            Err(ExportError::Cancelled) => Outcome::Cancelled {
                job_id: job_id.clone(),
            },
            Err(e) => Outcome::Failed(Failed {
                job_id: job_id.clone(),
                error_code: error_code(e),
                message: e.to_string(),
                recoverable: false,
            }),
        };
        let mut jobs = self.inner.jobs.lock();
        let Some(record) = jobs.get_mut(&job_id) else {
            return;
        };
        if !record
            .finished
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            return;
        }
        if record.status.is_terminal() {
            return;
        }
        record.status = match &outcome {
            Outcome::Completed(c) => JobStatus::Completed {
                output_path: c.output_path.clone(),
            },
            Outcome::Failed(f) => {
                // Best-effort partial cleanup handled by pipeline caller via output path.
                JobStatus::Failed {
                    message: f.message.clone(),
                }
            }
            Outcome::Cancelled { .. } => JobStatus::Cancelled,
        };
        drop(jobs);
        sink.on_outcome(outcome);
    }
}

/// Remove a partial file after a failed/cancelled run. Call from the host
/// once it has observed the terminal outcome.
pub fn cleanup_output(path: &PathBuf) {
    discard_partial_output(path);
}

fn error_code(e: &ExportError) -> &'static str {
    match e {
        ExportError::InvalidSnapshot(_) => "INVALID_SNAPSHOT",
        ExportError::PreflightBlocked(_) => "PREFLIGHT_BLOCKED",
        ExportError::UnsupportedBackend(_) => "UNSUPPORTED_BACKEND",
        ExportError::GpuRequired(_) => "GPU_REQUIRED",
        ExportError::MissingMatteStaging(_) => "MATTE_STAGING_INCOMPLETE",
        ExportError::Asset(_) => "ASSET_ERROR",
        ExportError::Render { .. } => "RENDER_ERROR",
        ExportError::Mux(_) => "MUX_ERROR",
        ExportError::Cancelled => "CANCELLED",
        ExportError::Busy(_) => "BUSY",
        ExportError::UnknownJob(_) => "UNKNOWN_JOB",
        ExportError::Io(_) => "IO_ERROR",
        ExportError::AudioMix(_) => "AUDIO_MIX_ERROR",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::RecordingSink;
    use ner_protocol::messages::{ColorRange, Container, ExportSettings, Quality, VideoCodec};

    fn empty_snapshot(frames: u32, duration_ms: f64) -> ExportSnapshot {
        use ner_protocol::snapshot::{ExportClip, ExportTrack, TimeRange};
        let mut details = std::collections::HashMap::new();
        details.insert(
            "color".to_string(),
            serde_json::Value::String("#ff8000".to_string()),
        );
        ExportSnapshot {
            version: 2,
            evaluator_version: 2,
            scene_revision: 1,
            id: "test".into(),
            name: "test".into(),
            fps: 30.0,
            width: 64,
            height: 36,
            duration_ms,
            start_frame: 0,
            end_frame: frames,
            total_frames: frames,
            background: Default::default(),
            tracks: vec![ExportTrack {
                id: "v1".into(),
                track_type: "video".into(),
                group: String::new(),
                name: String::new(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["c1".into()],
                format: None,
                solo: false,
                effects: vec![],
            }],
            clips: vec![ExportClip {
                id: "c1".into(),
                clip_type: "colormatte".into(),
                track_id: "v1".into(),
                name: String::new(),
                display: TimeRange {
                    from: 0.0,
                    to: duration_ms,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: duration_ms,
                },
                transform: Default::default(),
                details,
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: None,
                merged_clip_data: None,
            }],
            transitions: vec![],
            keyframes_by_clip: Default::default(),
            fonts: vec![],
            global_grading: Default::default(),
            master_volume: 1.0,
        }
    }

    fn tiny_settings() -> ExportSettings {
        ExportSettings {
            width: 64,
            height: 36,
            fps: 30,
            codec: VideoCodec::H264,
            container: Container::Mp4,
            quality: Quality::Low,
            color_range: ColorRange::Full,
            // `..Default` rather than naming every field, so adding a format
            // option to the wire struct does not break this call site.
            ..Default::default()
        }
    }

    /// A background-only 2-frame job must reach exactly one terminal outcome
    /// (Completed or Failed depending on ffmpeg presence — both are terminal),
    /// and post-terminal cancel must be a no-op (§18/§19).
    #[tokio::test]
    async fn background_job_reaches_exactly_one_terminal_outcome() {
        let service = ExportService::new();
        let sink = Arc::new(RecordingSink::default());
        let snapshot = empty_snapshot(2, 66.7);
        let state = ProjectState::from_snapshot(snapshot.clone()).expect("convert");
        let dir = std::env::temp_dir().join("ner-service-test");
        let request = SubmitRequest {
            snapshot,
            state,
            settings: tiny_settings(),
            assets_dir: dir.clone(),
            output_path: dir.join("service-test-out.mp4"),
            diagnostic: false,
        };
        let job_id = service.submit(request, sink.clone()).expect("submit");

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
        loop {
            match service.status(&job_id) {
                Some(JobStatus::Running) | None => {
                    assert!(std::time::Instant::now() < deadline, "job did not settle");
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                Some(_) => break,
            }
        }
        assert_eq!(sink.outcome_count(), 1, "exactly one terminal outcome");
        assert!(
            !service.cancel(&job_id),
            "cancel after terminal state is a no-op"
        );
        service.clear_finished();
        assert!(
            service.status(&job_id).is_none(),
            "clear_finished drops terminal records"
        );
        let _ = std::fs::remove_file(dir.join("service-test-out.mp4"));
    }

    #[test]
    fn unknown_job_status_is_none_and_cancel_is_false() {
        let service = ExportService::new();
        assert!(service.status("no-such-job").is_none());
        assert!(!service.cancel("no-such-job"));
    }
}
