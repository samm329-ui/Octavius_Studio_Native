//! Tauri adapter for the offline clipping subsystem.
//!
//! All heavy work runs on a dedicated thread (never on the UI thread). No
//! Python, no HTTP server, no webhook, no API key, and no network at
//! inference. The caption engine's installed Whisper model is required and a
//! missing model fails closed with a typed error.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use octavius_clipping::timebase::SourceMapping;
use octavius_clipping::{ClipSetStore, ClippingError, ClippingStatus, Phase, ProgressEvent};
use tauri::{AppHandle, Emitter, Manager, State};

use super::clipping_dto::{
    clip_set_dto, error_text, ClippingDone, ClippingStartResult, ClippingStatusDto,
};
use crate::AppState;

const DONE_EVENT: &str = "octavius://clipping-done";

#[derive(Clone, Debug)]
pub struct JobState {
    clip_id: String,
    status: ClippingStatus,
    phase: Phase,
    stage: String,
    percent: u32,
    preview_count: usize,
    error: Option<String>,
}

impl JobState {
    fn new(clip_id: String) -> Self {
        Self {
            clip_id,
            status: ClippingStatus::Queued,
            phase: Phase::Preflight,
            stage: String::new(),
            percent: 0,
            preview_count: 0,
            error: None,
        }
    }
}

/// Queue state owned by `AppState`, beside the export queue.
#[derive(Default)]
pub struct ClippingQueue {
    pub(crate) jobs: HashMap<String, JobState>,
    pub(crate) cancels: HashMap<String, Arc<AtomicBool>>,
}

/// The one canonical application-data root. Models and clipping results live
/// under this root; model resolution is owned by
/// `octavius_captions::models::resolver`.
pub(crate) fn app_data_dir(app: &AppHandle) -> PathBuf {
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("octavius-clipping"))
}

/// Model root passed to the worker — derived from the caption crate's single
/// canonical resolver, so the two subsystems cannot drift apart again.
pub(crate) fn model_data_dir(app_data: &Path) -> PathBuf {
    octavius_captions::models::resolver::canonical_models_dir(app_data)
        .parent()
        .unwrap_or(app_data)
        .to_path_buf()
}

pub(crate) fn results_root(app_data: &Path) -> PathBuf {
    app_data.join("clipping")
}

pub(crate) fn data_root(app: &AppHandle) -> PathBuf {
    results_root(&app_data_dir(app))
}

pub(crate) fn set_store(app: &AppHandle) -> ClipSetStore {
    ClipSetStore::new(data_root(app).join("sets"))
}

pub(crate) fn update_job(queue: &mut ClippingQueue, job_id: &str, event: &ProgressEvent) {
    if let Some(job) = queue.jobs.get_mut(job_id) {
        job.status = ClippingStatus::Running;
        job.phase = event.phase;
        job.stage = event.stage.clone();
        // Monotonic contract: a phase may restart, but reported progress never
        // moves backwards.
        job.percent = job.percent.max(event.percent);
    }
}

pub(crate) fn finish_job(queue: &mut ClippingQueue, job_id: &str, status: ClippingStatus, error: Option<String>, count: usize) {
    if let Some(job) = queue.jobs.get_mut(job_id) {
        job.status = status;
        job.error = error;
        job.preview_count = count;
        if status == ClippingStatus::Complete {
            job.percent = 100;
        }
    }
}

/// Start a clipping job for an existing timeline video clip. Returns the job id
/// immediately; progress and completion arrive as Tauri events.
#[tauri::command]
pub(crate) fn octavius_clipping_start(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    language: Option<String>,
) -> Result<ClippingStartResult, String> {
    let ffmpeg = PathBuf::from(
        ner_decoder::find_ffmpeg().map_err(|e| format!("ffmpeg unavailable: {e:#}"))?,
    );
    let (source, source_name, mapping, project_epoch) = {
        let store = state.store.lock();
        let clip = store
            .project
            .clips
            .get(&clip_id)
            .ok_or_else(|| format!("clip not found: {clip_id}"))?;
        if clip.clip_type != octavius_core::model::ClipType::Video {
            return Err("clipping requires a video clip".to_string());
        }
        let src = clip
            .details
            .get("nativePath")
            .and_then(serde_json::Value::as_str)
            .or_else(|| clip.details.get("src").and_then(serde_json::Value::as_str))
            .ok_or_else(|| "clip has no resolvable media source".to_string())?
            .to_string();
        if !Path::new(&src).is_file() {
            return Err(format!("clip source file is missing: {src}"));
        }
        // ASR sees the WHOLE media file. Candidate timebase is source media
        // time; the timeline only exposes clip.trim of it. Both are typed and
        // validated before any job starts.
        let media_duration_ms = octavius_media::media_probe::probe_file(Path::new(&src))
            .map_err(|e| format!("source media probe failed: {e:#}"))?
            .duration_ms
            .ok_or_else(|| "source media duration is unavailable".to_string())?;
        let mapping = SourceMapping::new(media_duration_ms, clip.display, clip.trim)
            .map_err(|e| error_text(&e))?;
        (PathBuf::from(src), clip.name.clone(), mapping, store.epoch())
    };

    let job_id = format!("clipping-{}", uuid::Uuid::new_v4());
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut queue = state.clipping.lock();
        if queue.jobs.values().any(|job| {
            job.clip_id == clip_id
                && matches!(job.status, ClippingStatus::Queued | ClippingStatus::Running)
        }) {
            return Err("CLIPPING_ALREADY_RUNNING".to_string());
        }
        queue.jobs.insert(job_id.clone(), JobState::new(clip_id.clone()));
        queue.cancels.insert(job_id.clone(), Arc::clone(&cancel));
    }

    let worker_app = app.clone();
    let worker_state_clip = clip_id.clone();
    let worker_job = job_id.clone();
    let worker_app_data = model_data_dir(&app_data_dir(&app));
    let launch = std::thread::Builder::new()
        .name("octavius-clipping".to_string())
        .spawn(move || {
            let state = worker_app.state::<AppState>();
            if let Some(job) = state.clipping.lock().jobs.get_mut(&worker_job) {
                job.status = ClippingStatus::Running;
            }
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| super::clipping_worker::run(
                &worker_app,
                &state,
                &worker_job,
                &worker_state_clip,
                &source,
                &source_name,
                mapping,
                &ffmpeg,
                &worker_app_data,
                language.as_deref().unwrap_or("en"),
                project_epoch,
                &cancel,
            ))).unwrap_or_else(|_| Err(ClippingError::MediaIo("clipping worker panicked".to_string())));
            let mut queue = state.clipping.lock();
            match result {
                Ok(count) => {
                    finish_job(&mut queue, &worker_job, ClippingStatus::Complete, None, count);
                    let _ = worker_app.emit(DONE_EVENT, ClippingDone {
                        job_id: worker_job.clone(),
                        clip_id: worker_state_clip.clone(),
                        ok: true,
                        cancelled: false,
                        error: None,
                        preview_count: count,
                    });
                }
                Err(error) => {
                    let cancelled = matches!(error, ClippingError::Cancelled);
                    let status = if cancelled { ClippingStatus::Cancelled } else { ClippingStatus::Failed };
                    let text = error_text(&error);
                    finish_job(&mut queue, &worker_job, status, Some(text.clone()), 0);
                    let _ = worker_app.emit(DONE_EVENT, ClippingDone {
                        job_id: worker_job.clone(),
                        clip_id: worker_state_clip.clone(),
                        ok: false,
                        cancelled,
                        error: Some(text),
                        preview_count: 0,
                    });
                }
            }
            // Keep a bounded terminal record so `octavius_clipping_status`
            // remains useful after the dialog is closed or reloaded.
            queue.cancels.remove(&worker_job);
            if queue.jobs.len() > 64 {
                let mut terminal: Vec<String> = queue
                    .jobs
                    .iter()
                    .filter(|(_, job)| !matches!(job.status, ClippingStatus::Queued | ClippingStatus::Running))
                    .map(|(id, _)| id.clone())
                    .collect();
                terminal.sort();
                for id in terminal.into_iter().take(queue.jobs.len().saturating_sub(64)) {
                    queue.jobs.remove(&id);
                }
            }
        });
    if let Err(error) = launch {
        let mut queue = state.clipping.lock();
        queue.jobs.remove(&job_id);
        queue.cancels.remove(&job_id);
        return Err(format!("failed to spawn clipping worker: {error}"));
    }

    Ok(ClippingStartResult {
        job_id,
        clip_id,
        status: "queued",
    })
}

#[tauri::command]
pub(crate) fn octavius_clipping_cancel(state: State<'_, AppState>, job_id: String) -> Result<(), String> {
    let queue = state.clipping.lock();
    if queue.jobs.get(&job_id).is_some_and(|job| !matches!(job.status, ClippingStatus::Queued | ClippingStatus::Running)) {
        return Err("CLIPPING_JOB_ALREADY_FINISHED".into());
    }
    let cancel = queue.cancels.get(&job_id).ok_or_else(|| format!("unknown clipping job: {job_id}"))?;
    cancel.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub(crate) fn octavius_clipping_status(state: State<'_, AppState>, job_id: String) -> Result<ClippingStatusDto, String> {
    let queue = state.clipping.lock();
    let job = queue.jobs.get(&job_id).ok_or_else(|| format!("unknown clipping job: {job_id}"))?;
    let mut dto = ClippingStatusDto::new(&job_id, &job.clip_id, job.status);
    dto.phase = job.phase.as_str();
    dto.stage = job.stage.clone();
    dto.percent = job.percent;
    dto.preview_count = job.preview_count;
    dto.error = job.error.clone();
    Ok(dto)
}

#[tauri::command]
pub(crate) fn octavius_clipping_results(app: AppHandle, clip_id: String) -> Result<Option<crate::commands::clipping_dto::ClipSetDto>, String> {
    let store = set_store(&app);
    if !store.exists(&clip_id).map_err(|e| error_text(&e))? {
        return Ok(None); // never generated: a normal "start" state, not an error
    }
    // A set that exists but cannot be read is CORRUPT. Surface it; never
    // pretend it is absent and then overwrite it on the next run.
    match store.load(&clip_id) {
        Ok(set) => Ok(Some(clip_set_dto(&set, store.root()))),
        Err(error) => Err(error_text(&error)),
    }
}

/// A persisted set's MP4s are referenced IN PLACE by imported timeline clips.
/// Deleting them would silently break committed project content, so refuse
/// while any clip or media asset still points inside this set's directory.
pub(crate) fn paths_reference_set<'a>(
    paths: impl IntoIterator<Item = Option<&'a str>>,
    set_dir: &Path,
) -> bool {
    let prefix = format!("{}{}", set_dir.to_string_lossy(), std::path::MAIN_SEPARATOR);
    paths.into_iter().flatten().any(|src| {
        Path::new(src).parent() == Some(set_dir) || src.starts_with(&prefix)
    })
}

pub(crate) fn set_is_referenced(project: &octavius_core::model::Project, set_dir: &Path) -> bool {
    let clip_paths = project.clips.values().flat_map(|clip| {
        [
            clip.details.get("src").and_then(serde_json::Value::as_str),
            clip.details.get("nativePath").and_then(serde_json::Value::as_str),
        ]
    });
    let asset_paths = project
        .media_assets
        .iter()
        .map(|asset| asset.native_path.as_deref());
    paths_reference_set(clip_paths.chain(asset_paths), set_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipping_and_captions_share_one_model_root() {
        let app_data = Path::new("C:/appdata/octavius");
        let canonical = octavius_captions::models::resolver::canonical_models_dir(app_data);
        assert_eq!(model_data_dir(app_data), canonical.parent().unwrap());
        assert_eq!(results_root(app_data), app_data.join("clipping"));
        assert_ne!(results_root(app_data), canonical);
    }

    #[test]
    fn referenced_result_media_blocks_deletion() {
        let dir = Path::new("C:/appdata/clipping/sets/clip_1");
        let inside = format!("{}/clip_job_001.mp4", dir.to_string_lossy());
        assert!(paths_reference_set([Some(inside.as_str())], dir));
        assert!(!paths_reference_set([Some("C:/projects/other.mp4")], dir));
        assert!(!paths_reference_set([None], dir));
    }
}

#[tauri::command]
pub(crate) fn octavius_clipping_delete(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
) -> Result<(), String> {
    let store = set_store(&app);
    let set_dir = store.root().join(&clip_id);
    {
        let project = &state.store.lock().project;
        if set_is_referenced(project, &set_dir) {
            return Err("CLIPPING_RESULTS_IN_USE: remove imported clips from the timeline before deleting results".to_string());
        }
    }
    store.delete(&clip_id).map_err(|e| error_text(&e))
}

