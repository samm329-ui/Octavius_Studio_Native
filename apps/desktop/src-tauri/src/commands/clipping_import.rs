//! Timeline import half of the clipping subsystem.
//! Inserts selected generated MP4s as ordinary project clips in one undo batch.

use std::path::PathBuf;

use tauri::{AppHandle, State};

use super::clipping::{data_root, set_store};
use super::clipping_dto::{error_text, ClippingImportResult};
use crate::models::{emit_project_changed, revision_and_changed};
use crate::AppState;

use octavius_clipping::source_range::SourceRangeGate;
use octavius_clipping::{EliminationEvidence, EliminationStage};
use octavius_app::media_ops::import_media_file_with_provenance;
use octavius_app::timeline_ops::drop::{commit_external_drop, DropIntent};

/// Import the selected generated clips into the timeline in one undo batch.
#[tauri::command]
pub(crate) async fn octavius_clipping_import(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    candidate_ids: Vec<String>,
    expected_revision: Option<u64>,
) -> Result<ClippingImportResult, String> {
    if state.historical_preview.lock().is_some() {
        return Err("historical preview is active; timeline is read-only".to_string());
    }
    let set = set_store(&app).load(&clip_id).map_err(|e| error_text(&e))?;
    let (source_path, project_epoch) = {
        let store = state.store.lock();
        let clip = store.project.clips.get(&clip_id)
            .ok_or_else(|| format!("source clip not found: {clip_id}"))?;
        let path = clip.details.get("nativePath").and_then(serde_json::Value::as_str)
            .or_else(|| clip.details.get("src").and_then(serde_json::Value::as_str))
            .ok_or_else(|| "source clip has no media path".to_string())?;
        (PathBuf::from(path), store.epoch())
    };
    let hash_path = source_path.clone();
    let fingerprint = tauri::async_runtime::spawn_blocking(move || {
        octavius_media::media_hash::sha256_of_file(&hash_path).map_err(|e| format!("{e:#}"))
    }).await.map_err(|e| format!("source verification failed: {e}"))??;
    if fingerprint != set.asset_fingerprint {
        return Err("CLIPPING_SOURCE_CHANGED: regenerate results for this source".into());
    }
    let selected: Vec<(usize, &octavius_clipping::ClipCandidate)> = set
        .candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate_ids.contains(&candidate.id))
        .collect();
    if selected.is_empty() {
        return Err("no candidates selected".to_string());
    }
    if selected.len() != candidate_ids.len() {
        return Err("some selected candidates were not found in the persisted set".to_string());
    }
    let outputs: Vec<PathBuf> = selected
        .iter()
        .map(|(index, _)| data_root(&app).join("sets").join(&clip_id).join(&set.render_outputs[*index]))
        .collect();
    for path in &outputs {
        if !path.is_file() {
            return Err(format!("generated clip is missing: {}", path.display()));
        }
    }

    let (before, after, changed, audio_revision, clip_ids, error, rejections) = {
        let mut store = state.store.lock();
        if store.epoch() != project_epoch {
            return Err("PROJECT_CHANGED".into());
        }
        if let Some(expected) = expected_revision {
            if store.revision() != expected {
                return Err("PROJECT_REVISION_STALE".to_string());
            }
        }
        let source_clip = store
            .project
            .clips
            .get(&clip_id)
            .ok_or_else(|| format!("source clip not found: {clip_id}"))?;
        let current_path = source_clip.details.get("nativePath").and_then(serde_json::Value::as_str)
            .or_else(|| source_clip.details.get("src").and_then(serde_json::Value::as_str));
        if current_path.map(PathBuf::from).as_ref() != Some(&source_path) {
            return Err("CLIPPING_SOURCE_CHANGED".into());
        }
        let insert_at = source_clip.display.to;
        // Verify every accepted candidate against the original source window
        // before any project mutation. Never import a clip whose source ranges
        // fall outside the visible part of the media.
        let trim_from = source_clip.trim.from.round() as i64;
        let trim_to = source_clip.trim.to.round() as i64;
        let gate = SourceRangeGate::for_window(trim_from, trim_to)
            .map_err(|e| format!("CLIPPING_RANGE_OUTSIDE_SOURCE: {e}"))?;
        let mut rejections = Vec::new();
        // Revalidate against the CURRENT project trim, never an earlier run's
        // verdict. Every rejected candidate gets a typed evidence record.
        for (_, candidate) in &selected {
            for (start, end) in candidate.ranges() {
                let start_ms = (start * 1000.0).round() as i64;
                let end_ms = (end * 1000.0).round() as i64;
                if let Some(fault) = gate.interval_fault(start, end) {
                    rejections.push(EliminationEvidence::new(
                        candidate.id.clone(),
                        EliminationStage::SourceRangeValidation,
                        gate.reason_for(fault, start, end),
                    ));
                    return Ok(ClippingImportResult {
                        success: false,
                        error: Some(format!(
                            "CLIPPING_RANGE_OUTSIDE_SOURCE: candidate {} uses {start_ms}..{end_ms} ms, source window is {trim_from}..{trim_to} ms",
                            candidate.id
                        )),
                        clip_ids: Vec::new(),
                        project: serde_json::Value::Null,
                        rejections,
                    });
                }
            }
        }
        let before = store.revision();
        store.begin_batch();
        let mut clip_ids = Vec::new();
        let mut failure: Option<String> = None;
        let mut cursor = insert_at;
        for ((index, candidate), path) in selected.iter().zip(outputs.iter()) {
            let imported = match import_media_file_with_provenance(&mut store, path, None) {
                Ok(value) => value,
                Err(err) => {
                    failure = Some(format!("{err:#}"));
                    break;
                }
            };
            let intent = DropIntent {
                asset_id: imported.id,
                name: candidate.title.clone(),
                file_type: "video".to_string(),
                src: imported.path,
                duration_ms: imported.duration_ms.unwrap_or_else(|| candidate.rendered_duration_s() * 1000.0),
                source_in_ms: None,
                source_out_ms: None,
                width: imported.width.unwrap_or_default() as f64,
                height: imported.height.unwrap_or_default() as f64,
                fps: 0.0,
                drop_time_ms: Some(cursor),
                target_track_id: None,
                color: None,
            };
            let outcome = commit_external_drop(&mut store, &intent);
            if !outcome.success {
                failure = Some(outcome.error.unwrap_or_else(|| "drop failed".to_string()));
                break;
            }
            cursor += candidate.rendered_duration_s() * 1000.0;
            if let Some(id) = outcome.clip_id {
                clip_ids.push(id);
            }
            let _ = index;
        }
        // Candidate-project rule: validate the whole candidate before
        // publishing it. Any relationship error rolls the batch back.
        if failure.is_none() {
            if let Err(err) = octavius_vcs::validate_project_relationships(&store.project) {
                failure = Some(format!("import failed validation: {err:?}"));
            }
        }
        if failure.is_some() {
            store.cancel_batch(true);
        } else {
            store.end_batch();
        }
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (before, after, changed, audio_revision, clip_ids, failure, rejections)
    };

    if let Some(message) = error {
        // A rolled-back batch still bumps the store revision. Publish that
        // revision so the UI never drifts ahead of native authority.
        if after != before {
            emit_project_changed(&app, after, changed, audio_revision);
        }
        return Ok(ClippingImportResult {
            success: false,
            error: Some(message),
            clip_ids,
            project: serde_json::Value::Null,
            rejections,
        });
    }
    state.invalidate_render_caches();
    if after != before {
        emit_project_changed(&app, after, changed, audio_revision);
    }
    let project = {
        let store = state.store.lock();
        serde_json::to_value(&store.project).map_err(|e| e.to_string())?
    };
    Ok(ClippingImportResult {
        success: true,
        error: None,
        clip_ids,
        project,
        rejections,
    })
}
