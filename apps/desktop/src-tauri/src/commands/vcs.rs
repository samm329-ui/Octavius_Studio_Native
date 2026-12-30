//! Domain module: vcs.rs
//!
//! Native version-control and crash-recovery commands bridging React UI to
//! `octavius-vcs` and `octavius-format`.

use crate::*;
use crate::commands::recovery_paths::validate_recovery_candidate;
use octavius_format::{
    atomic_write, decode, encode_project_file, scan_recovery_candidates, RecoveryCandidate,
    RecoverySession,
};
use octavius_vcs::{
    BranchRef, CommitSummary, ConflictResolutionMap, GraphView, MergeConflict, MilestoneRef,
    SemanticDiffReport,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const RECOVERY_DEBOUNCE_DURATION: Duration = Duration::from_secs(5);
const RECOVERY_MAX_WAIT_DURATION: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcsStateReport {
    pub current_branch: BranchRef,
    pub head_commit: Option<CommitSummary>,
    pub is_dirty: bool,
    pub current_revision: u64,
    pub saved_revision: u64,
    pub project_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveVersionResponse {
    pub commit_id: String,
    pub is_new: bool,
    pub summary: CommitSummary,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum CombineResponse {
    Success {
        commit_id: String,
        project: serde_json::Value,
    },
    Conflict {
        conflicts: Vec<MergeConflict>,
        partial_project: serde_json::Value,
    },
}

// Check and write while holding the same Store lock used by content edits.
fn replace_if_current(
    store: &mut Store,
    expected: octavius_app::dispatch_fenced::RevisionFence,
    project: octavius_core::model::Project,
    persist: impl FnOnce(&octavius_core::model::Project) -> Result<(), String>,
) -> Result<(), String> {
    if store.fence() != expected {
        return Err("Project changed while preparing the replacement. Live edits were preserved; history may already have advanced. Reopen or retry after reviewing history.".into());
    }
    persist(&project)?;
    store.replace_project(project);
    Ok(())
}

/// Helper to execute the full native hydration pathway on project replacement.
fn hydrate_and_broadcast(
    app: &tauri::AppHandle,
    state: &AppState,
    project: octavius_core::model::Project,
    expected: octavius_app::dispatch_fenced::RevisionFence,
    mark_saved: bool,
) -> Result<serde_json::Value, String> {
    let json = serde_json::to_value(&project).map_err(|e| format!("{e:#}"))?;
    let (revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        // Ordinary edits do not acquire the lifecycle gate.
        replace_if_current(&mut store, expected, project, |project| {
            if mark_saved {
                persist_project_file(state, project)?;
            }
            Ok(())
        })?;
        if mark_saved {
            state.saved_revision.store(store.revision(), Ordering::SeqCst);
        } else {
            // Recovery is an unsaved project. Never overwrite the active
            // project's file or discard the only recovered copy.
            *state.current_project_path.lock() = None;
            *state.vcs_engine.lock() = None;
            state.saved_revision.store(u64::MAX, Ordering::SeqCst);
        }
        state.project_io_caps.lock().invalidate_all();
        crate::commands::project::log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };
    crate::commands::audio::invalidate_program_audio(state);
    crate::commands::source_audio::invalidate_source_monitor(state);
    // A replacement must not write recovery data into the previous epoch.
    // Keep its files available for recovery.
    drop(state.recovery_session.lock().take());
    *state.recovery_first_dirty.lock() = None;
    state.invalidate_render_caches();
    state.sync_project_assets()?;
    crate::commands::mattes::sync_preview_matte(state, true)?;
    emit_project_changed(app, revision, changed, audio_revision);
    state.kick_gpu_warm();

    Ok(json)
}

/// Write the authoritative project file when a current path exists.
/// Replacement callers hold the lifecycle gate and check the Store fence
/// before calling this function.
pub(crate) fn persist_project_file(
    state: &AppState,
    project: &octavius_core::model::Project,
) -> Result<(), String> {
    let proj_path = state.current_project_path.lock().clone();
    if let Some(ref path) = proj_path {
        let bytes = encode_project_file(project).map_err(|e| format!("{e:#}"))?;
        atomic_write(path, &bytes).map_err(|e| format!("{e:#}"))?;
    }
    Ok(())
}

/// Returns the current branch, HEAD version, and revision dirty state.
#[tauri::command]
pub(crate) fn octavius_vcs_current_state(
    state: State<'_, AppState>,
) -> Result<VcsStateReport, String> {
    let engine = state.ensure_vcs_engine()?;
    let current_branch = engine
        .repo
        .get_head_branch()
        .map_err(|e| format!("{e:#}"))?;

    let head_commit = if let Some(ref cid) = current_branch.head_commit_id {
        engine.repo.read_summary(cid).ok()
    } else {
        None
    };

    let current_revision = state.store.lock().revision();
    let saved_revision = state.saved_revision.load(Ordering::SeqCst);
    let is_dirty = current_revision != saved_revision;

    let project_path = state
        .current_project_path
        .lock()
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());

    Ok(VcsStateReport {
        current_branch,
        head_commit,
        is_dirty,
        current_revision,
        saved_revision,
        project_path,
    })
}

/// Saves the project to disk and captures an immutable VCS version.
#[tauri::command]
pub(crate) fn octavius_vcs_save_version(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    message: Option<String>,
    description: Option<String>,
    thumbnail_base64: Option<String>,
) -> Result<SaveVersionResponse, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let engine = state.ensure_vcs_engine()?;
    let (project, revision) = {
        let store = state.store.lock();
        (store.project.clone(), store.revision())
    };

    // RS-4: the user project file is written ONLY after the engine has
    // accepted the version (publication gate included, inside
    // `save_version`). Previously the file was overwritten first, so a
    // gate rejection left the invalid project on disk as the user's file.

    // 1. Format commit message
    let combined_message = match (message, description) {
        (Some(m), Some(d)) if !d.trim().is_empty() => Some(format!("{m}\n\n{d}")),
        (Some(m), _) => Some(m),
        (None, Some(d)) if !d.trim().is_empty() => Some(d),
        _ => None,
    };

    // 2. Decode thumbnail if provided
    let thumb_bytes = thumbnail_base64
        .as_deref()
        .and_then(|b64| base64::engine::general_purpose::STANDARD.decode(b64).ok());

    // 3. Save Version via VCS Engine (publication gate runs inside,
    // before the transaction opens — a rejection here has written
    // nothing anywhere).
    let res = engine
        .save_version(
            &project,
            combined_message,
            None,
            thumb_bytes.as_deref(),
        )
        .map_err(|e| format!("{e:#}"))?;

    // 4. Persist the user project file (RS-4). If this fails, the version
    // IS committed but the file is stale — report that distinction
    // explicitly and leave `saved_revision` unadvanced (below) so the
    // dirty state stays truthful instead of pretending either full
    // success or full failure.
    if let Err(e) = persist_project_file(&state, &project) {
        return Err(format!(
            "Version {} was saved to history, but writing your project file failed: {e}. \
             The version exists in history (reopen it to recover); your project file still \
             contains the previous state. Fix the file problem and save again.",
            res.commit_id
        ));
    }

    // 5. Synchronize saved revision
    state.saved_revision.store(revision, Ordering::SeqCst);
    *state.recovery_first_dirty.lock() = None;

    // 6. Broadcast VCS change to UI
    let _ = app.emit("octavius://vcs-changed", ());

    Ok(SaveVersionResponse {
        commit_id: res.commit_id,
        is_new: res.is_new,
        summary: res.summary,
    })
}

/// Retrieves complete DAG graph view for UI rendering.
#[tauri::command]
pub(crate) fn octavius_vcs_get_graph(
    state: State<'_, AppState>,
) -> Result<GraphView, String> {
    let engine = state.ensure_vcs_engine()?;
    engine.get_graph_view().map_err(|e| format!("{e:#}"))
}

/// Lists all commits on the active branch line.
#[tauri::command]
pub(crate) fn octavius_vcs_list_versions(
    state: State<'_, AppState>,
) -> Result<Vec<CommitSummary>, String> {
    let engine = state.ensure_vcs_engine()?;
    engine.list_versions().map_err(|e| format!("{e:#}"))
}

/// Compares two versions or current project against a version.
#[tauri::command]
pub(crate) fn octavius_vcs_compare_versions(
    state: State<'_, AppState>,
    base_commit_id: Option<String>,
    target_commit_id: String,
) -> Result<SemanticDiffReport, String> {
    let engine = state.ensure_vcs_engine()?;

    match base_commit_id {
        Some(base_id) => engine
            .compare_versions(&base_id, &target_commit_id)
            .map_err(|e| format!("{e:#}")),
        None => {
            // Compare active in-memory project against target commit
            let target_proj = engine
                .preview_version(&target_commit_id)
                .map_err(|e| format!("{e:#}"))?;
            let current_proj = state.store.lock().project.clone();
            Ok(octavius_vcs::diff_projects(&target_proj, &current_proj))
        }
    }
}

/// Switches the active branch line, restoring its project state and hydrating the store.
#[tauri::command]
pub(crate) fn octavius_vcs_switch_branch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    target_branch_id: String,
) -> Result<Option<serde_json::Value>, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    // Fail closed on a dirty working tree: switching replaces the live
    // project, so edits that exist only in the store / plain-saved file
    // would be lost without a trace. The user must save a version (or
    // explicitly discard) first. `is_dirty` derives exactly this way in
    // the state report above (current_revision != saved_revision).
    let current_revision = state.store.lock().revision();
    let saved_revision = state.saved_revision.load(Ordering::SeqCst);
    if current_revision != saved_revision {
        return Err(
            "Unsaved changes: save a version before switching branches \
             (a plain file save does not version your work)"
                .into(),
        );
    }
    let engine = state.ensure_vcs_engine()?;
    let restored = engine
        .switch_branch(&target_branch_id)
        .map_err(|e| format!("{e:#}"))?;

    match restored {
        Some(project) => {
            // RS-3: persist the user file BEFORE hydrating the store, so
            // the file matches the branch being switched to. Previously
            // only the VCS working file was materialized: a reopen loaded
            // the previous branch's content from the user file, and a
            // later save could commit it onto the new HEAD. The engine
            // has already moved HEAD — if this write fails, report that
            // partial state explicitly and leave the live store untouched.
            let json = hydrate_and_broadcast(&app, &state, project, replacement_fence, true)?;
            let _ = app.emit("octavius://vcs-changed", ());
            Ok(Some(json))
        }
        None => {
            let _ = app.emit("octavius://vcs-changed", ());
            Ok(None)
        }
    }
}

/// Creates a new branch line.
#[tauri::command]
pub(crate) fn octavius_vcs_create_branch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: String,
    from_commit_id: Option<String>,
    color: Option<String>,
) -> Result<BranchRef, String> {
    let engine = state.ensure_vcs_engine()?;
    let branch = engine
        .create_branch(&name, from_commit_id, color)
        .map_err(|e| format!("{e:#}"))?;
    let _ = app.emit("octavius://vcs-changed", ());
    Ok(branch)
}

/// Restores project state from a previous version.
#[tauri::command]
pub(crate) fn octavius_vcs_restore_version(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    create_new_version: bool,
) -> Result<serde_json::Value, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    let engine = state.ensure_vcs_engine()?;
    let restored = engine
        .restore_version(&commit_id, create_new_version)
        .map_err(|e| format!("{e:#}"))?;

    let json = hydrate_and_broadcast(&app, &state, restored, replacement_fence, true)?;

    let _ = app.emit("octavius://vcs-changed", ());

    Ok(json)
}

/// Previews project state from a previous version without modifying active branch HEAD.
#[tauri::command]
pub(crate) fn octavius_vcs_preview_version(
    state: State<'_, AppState>,
    commit_id: String,
) -> Result<serde_json::Value, String> {
    let engine = state.ensure_vcs_engine()?;
    let proj = engine
        .preview_version(&commit_id)
        .map_err(|e| format!("{e:#}"))?;
    serde_json::to_value(&proj).map_err(|e| format!("{e:#}"))
}

/// Queues an isolated background export directly from a historical snapshot
/// without modifying or mutating the active project in memory.
#[tauri::command]
pub(crate) fn octavius_vcs_historical_export(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    output_path: String,
    asset_dir: String,
    fps: u32,
    width: u32,
    height: u32,
    container: Option<String>,
    codec: Option<String>,
    audio_codec: Option<String>,
    quality: Option<String>,
) -> Result<String, String> {
    let engine = state.ensure_vcs_engine()?;
    let snapshot_proj = engine
        .preview_version(&commit_id)
        .map_err(|e| format!("Failed to read historical version '{commit_id}': {e:#}"))?;

    // Ensure output path resolves to a valid, accessible user directory
    let resolved_output = {
        let p = Path::new(&output_path);
        if p.is_relative() {
            let base_dir = state
                .current_project_path
                .lock()
                .clone()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
            base_dir.join(p).to_string_lossy().into_owned()
        } else {
            output_path
        }
    };

    crate::commands::export::queue_native_export(
        app,
        state,
        resolved_output,
        asset_dir,
        fps,
        // EA-02: no explicit pair — the frozen historical snapshot's own
        // sequence timebase supplies the exact rate in queue_native_export.
        None,
        None,
        width,
        height,
        container,
        codec,
        audio_codec,
        quality,
        Some(snapshot_proj),
        None,
        None,
        None,
    )
}

/// Combines (merges) another branch or commit into the active branch line.
///
/// KI-19: `expected_head_commit_id` is REQUIRED. The native layer rejects a
/// combine whose expected active-branch HEAD no longer matches (the version
/// line moved while the user was reviewing), returning the stable
/// `stale_head` category and mutating nothing (BQ-12).
#[tauri::command]
pub(crate) fn octavius_vcs_combine_branches(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    source_commit_id: String,
    resolutions: Option<ConflictResolutionMap>,
    expected_head_commit_id: String,
) -> Result<CombineResponse, VcsCommandError> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let outcome = engine
        .combine_branches(
            &source_commit_id,
            resolutions.as_ref(),
            Some(&expected_head_commit_id),
        )
        .map_err(map_vcs_err)?;

    match outcome {
        octavius_vcs::CombineResult::Success {
            commit_id,
            merged_project,
        } => {
            let json =
                hydrate_and_broadcast(&app, &state, merged_project, replacement_fence, true).map_err(|m| VcsCommandError {
                    category: "internal".into(),
                    message: m,
                })?;

            let _ = app.emit("octavius://vcs-changed", ());

            Ok(CombineResponse::Success {
                commit_id,
                project: json,
            })
        }
        octavius_vcs::CombineResult::Conflict {
            conflicts,
            partial_project,
        } => Ok(CombineResponse::Conflict {
            conflicts,
            partial_project: serde_json::to_value(&partial_project).unwrap_or_default(),
        }),
    }
}

/// Creates an independent milestone tag on a version.
#[tauri::command]
pub(crate) fn octavius_vcs_create_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    name: String,
    description: Option<String>,
    color: Option<String>,
    is_protected: bool,
) -> Result<MilestoneRef, String> {
    let engine = state.ensure_vcs_engine()?;
    let milestone = engine
        .create_milestone(&commit_id, &name, description, color, is_protected)
        .map_err(|e| format!("{e:#}"))?;
    let _ = app.emit("octavius://vcs-changed", ());
    Ok(milestone)
}

/// Deletes a milestone tag.
#[tauri::command]
pub(crate) fn octavius_vcs_delete_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    milestone_id: String,
) -> Result<(), String> {
    let engine = state.ensure_vcs_engine()?;
    engine
        .delete_milestone(&milestone_id)
        .map_err(|e| format!("{e:#}"))?;
    let _ = app.emit("octavius://vcs-changed", ());
    Ok(())
}

/// Moves a branch pointer backwards with safety reference and hydrates project state.
#[tauri::command]
pub(crate) fn octavius_vcs_rollback_branch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    branch_id: String,
    target_commit_id: String,
) -> Result<serde_json::Value, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    let engine = state.ensure_vcs_engine()?;
    let rolled = engine
        .rollback_branch(&branch_id, &target_commit_id)
        .map_err(|e| format!("{e:#}"))?;

    let json = hydrate_and_broadcast(&app, &state, rolled, replacement_fence, true)?;

    let _ = app.emit("octavius://vcs-changed", ());

    Ok(json)
}

/// Scans for crash recovery candidates for the active project.
#[tauri::command]
pub(crate) fn octavius_vcs_scan_recovery(
    state: State<'_, AppState>,
) -> Result<Vec<RecoveryCandidate>, String> {
    let base_dir = state.assets_base.lock().clone();
    let session_lock = state.recovery_session.lock();
    let active_id = session_lock.as_ref().map(|s| s.session_id.as_str());
    let candidates = scan_recovery_candidates(&base_dir, active_id);
    Ok(candidates)
}

/// Recovers a chosen recovery candidate file into the store and saves.
#[tauri::command]
pub(crate) fn octavius_vcs_recover_candidate(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    candidate_path: String,
) -> Result<serde_json::Value, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    // The caller-supplied path is untrusted: derive the only legal root from
    // server state and delete ONLY the validated session directory.
    let base_dir = state.assets_base.lock().clone();
    let (path, session_dir) = validate_recovery_candidate(&base_dir, &candidate_path)?;
    tracing::info!(target: "octavius_vcs", "[RECOVERY] Recover candidate requested for: {}", path.display());
    let bytes = std::fs::read(&path).map_err(|e| format!("Failed to read snapshot file {}: {e:#}", path.display()))?;
    let loaded = decode(&bytes).map_err(|e| format!("Failed to decode project snapshot: {e:#}"))?;
    let project = loaded.project;

    // RS-2: recovery loads untrusted snapshot bytes into live state —
    // run the full publication gate before persisting or hydrating. On
    // rejection the session directory is preserved (cleanup below is
    // never reached), so the candidate stays available for inspection.
    octavius_vcs::VcsOperations::validate_publication_gate(&project)
        .map_err(|e| format!("{e:#}"))?;

    let json = hydrate_and_broadcast(&app, &state, project, replacement_fence, false)?;

    // Deliberately do NOT advance `saved_revision`: recovery restores
    // uncommitted work. Claiming it versioned-clean here would let a
    // branch switch discard the recovered project silently. The user
    // saves a version to commit the recovered state.

    // Keep the candidate until the recovered project is explicitly saved.
    tracing::info!(target: "octavius_vcs", "[RECOVERY] Candidate recovered; retained at {}", session_dir.display());
    let _ = app.emit("octavius://vcs-changed", ());

    Ok(json)
}

/// Discards a crash recovery candidate without recovering it.
#[tauri::command]
pub(crate) fn octavius_vcs_discard_recovery_candidate(
    state: State<'_, AppState>,
    candidate_path: String,
) -> Result<bool, String> {
    // Tauri injects `State`, so the renderer's call shape is unchanged.
    let base_dir = state.assets_base.lock().clone();
    let (_path, session_dir) = validate_recovery_candidate(&base_dir, &candidate_path)?;
    std::fs::remove_dir_all(&session_dir).map_err(|e| {
        format!("Failed to clean discarded session directory {}: {e:#}", session_dir.display())
    })?;
    tracing::info!(target: "octavius_vcs", "[RECOVERY] Candidate discarded and directory cleaned up");
    Ok(true)
}

/// Trigger an idle recovery snapshot with debounce and maximum-wait guarantee.
#[tauri::command]
pub(crate) fn octavius_vcs_trigger_recovery_snapshot(
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let current_rev = state.store.lock().revision();
    let saved_rev = state.saved_revision.load(Ordering::SeqCst);
    if current_rev == saved_rev {
        return Ok(false); // Unmodified, no recovery snapshot needed
    }

    let now = Instant::now();
    let mut first_dirty_slot = state.recovery_first_dirty.lock();
    let first_dirty = *first_dirty_slot.get_or_insert(now);

    let mut last_save_slot = state.last_recovery_save.lock();
    let time_since_last_save = last_save_slot.map(|t| now.duration_since(t));
    let time_since_first_dirty = now.duration_since(first_dirty);

    // Write if debounce duration passed OR max-wait guarantee hit
    let should_write = match time_since_last_save {
        Some(elapsed) => elapsed >= RECOVERY_DEBOUNCE_DURATION || time_since_first_dirty >= RECOVERY_MAX_WAIT_DURATION,
        None => true,
    };

    if should_write {
        let (project, rev) = {
            let store = state.store.lock();
            (store.project.clone(), store.revision())
        };
        let payload = encode_project_file(&project).map_err(|e| format!("{e:#}"))?;

        let base_dir = state.assets_base.lock().clone();
        let proj_path = state.current_project_path.lock().clone();
        let proj_path_str = proj_path.as_ref().map(|p| p.to_string_lossy().into_owned());

        let mut session_slot = state.recovery_session.lock();
        if session_slot.is_none() {
            let session = RecoverySession::start(
                &base_dir,
                &project.id,
                &project.name,
                proj_path_str.as_deref(),
                rev,
            ).map_err(|e| format!("{e:#}"))?;
            *session_slot = Some(session);
        }

        if let Some(ref mut session) = *session_slot {
            session.mark_dirty(rev);
            session.save_snapshot(&payload).map_err(|e| format!("{e:#}"))?;
            *last_save_slot = Some(now);
            *first_dirty_slot = None;
            return Ok(true);
        }
    }

    Ok(false)
}

// ─────────────────────────────────────────────────────────────────────────────
// Phase 4 commands: revert / cherry-pick / milestones / render dependencies.
// Error taxonomy (stable, additive): stale_head | conflict_rejected |
// invalid_operation | not_found | internal. Unsupported conflict scopes come
// through as conflict_rejected with the native message preserved verbatim —
// unsupported != successful merge; refs and working state are preserved.
// ─────────────────────────────────────────────────────────────────────────────

use octavius_vcs::{
    build_render_manifest, verify_render_manifest, BlockingTransactionSummary, DagIndexEntry,
    DeltaResult, GcReport, IntegrityReport, ManifestVerificationReport, RenderManifest,
    VcsMaintenance,
};

#[derive(Debug, Clone, Serialize)]
pub struct VcsCommandError {
    pub category: String,
    pub message: String,
}

fn map_vcs_err(e: std::io::Error) -> VcsCommandError {
    let msg = e.to_string();
    let category = match e.kind() {
        std::io::ErrorKind::WouldBlock => "stale_head",
        std::io::ErrorKind::NotFound => "not_found",
        std::io::ErrorKind::InvalidInput | std::io::ErrorKind::InvalidData => {
            if msg.contains("Resolution failed") {
                "conflict_rejected"
            } else if msg.contains("RefsManifestCasMismatch") {
                "concurrent_cas"
            } else if msg.contains("WorkingTreeDirty") {
                "working_tree_dirty"
            } else if msg.contains("BranchIdentityMismatch") {
                "branch_mismatch"
            } else {
                "invalid_operation"
            }
        }
        std::io::ErrorKind::PermissionDenied => "permission_denied",
        _ => {
            if msg.contains("RecoveryRequired") || msg.contains("AbandonRefused") {
                "recovery_required"
            } else if msg.contains("Conflict:") {
                "conflict_blocking"
            } else if msg.contains("WorkingTreeDirty") {
                "working_tree_dirty"
            } else if msg.contains("BranchIdentityMismatch") {
                "branch_mismatch"
            } else if msg.contains("RefsManifestCasMismatch") {
                "concurrent_cas"
            } else {
                "internal"
            }
        }
    };
    VcsCommandError {
        category: category.to_string(),
        message: format!("{e:#}"),
    }
}

fn map_vcs_err_string(m: String) -> VcsCommandError {
    // The engine state layer signals engine-open failure as an already-rendered
    // string; categorize as internal (engine unavailable). io::Error-carrying
    // commands use map_vcs_err for stable taxonomy.
    VcsCommandError {
        category: "internal".to_string(),
        message: m,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum VcsDeltaResponse {
    /// The revert/cherry-pick delta was validated and published as a new
    /// single-parent commit. `project` is the post-publication state.
    Published {
        commit_id: String,
        message: String,
        project: serde_json::Value,
    },
    /// The delta produces typed conflicts. Nothing is published; refs and the
    /// working project are unchanged. `conflicts` carry the native detail for
    /// the resolution workflow; resolutions flow through this same command.
    Conflict {
        conflicts: Vec<octavius_vcs::MergeConflict>,
        partial_project: serde_json::Value,
    },
}

fn apply_delta_response(
    app: &tauri::AppHandle,
    state: &AppState,
    outcome: octavius_vcs::DeltaResult,
    replacement_fence: octavius_app::dispatch_fenced::RevisionFence,
) -> Result<VcsDeltaResponse, VcsCommandError> {
    match outcome {
        DeltaResult::Reverted { commit_id, revert_of, project } => {
            let json = hydrate_and_broadcast(app, state, project, replacement_fence, true).map_err(|m| VcsCommandError { category: "internal".into(), message: m })?;
            let _ = app.emit("octavius://vcs-changed", ());
            Ok(VcsDeltaResponse::Published {
                commit_id,
                message: format!("Revert of {revert_of}"),
                project: json,
            })
        }
        DeltaResult::CherryPicked { commit_id, source_commit_id, project } => {
            let json = hydrate_and_broadcast(app, state, project, replacement_fence, true).map_err(|m| VcsCommandError { category: "internal".into(), message: m })?;
            let _ = app.emit("octavius://vcs-changed", ());
            Ok(VcsDeltaResponse::Published {
                commit_id,
                message: format!("Pick of {source_commit_id}"),
                project: json,
            })
        }
        DeltaResult::Conflict { conflicts, partial_project } => {
            Ok(VcsDeltaResponse::Conflict {
                conflicts,
                partial_project: serde_json::to_value(&partial_project).unwrap_or_default(),
            })
        }
    }
}

/// Reverts commit `commit_id` on the active branch (append-only; new single-parent commit).
#[tauri::command]
pub(crate) async fn octavius_vcs_revert_commit(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    commit_id: String,
    resolutions: Option<ConflictResolutionMap>,
    expected_head_commit_id: Option<String>,
) -> Result<VcsDeltaResponse, VcsCommandError> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let outcome = engine
        .revert_commit(&commit_id, resolutions.as_ref(), expected_head_commit_id.as_deref())
        .map_err(map_vcs_err)?;
    apply_delta_response(&app, &state, outcome, replacement_fence)
}

/// Cherry-picks commit `commit_id` onto the active branch (append-only).
#[tauri::command]
pub(crate) async fn octavius_vcs_cherry_pick(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    source_commit_id: String,
    resolutions: Option<ConflictResolutionMap>,
    expected_head_commit_id: Option<String>,
) -> Result<VcsDeltaResponse, VcsCommandError> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let outcome = engine
        .cherry_pick(&source_commit_id, resolutions.as_ref(), expected_head_commit_id.as_deref())
        .map_err(map_vcs_err)?;
    apply_delta_response(&app, &state, outcome, replacement_fence)
}

/// Lists all milestones on the repository (ordered by creation time).
#[tauri::command]
pub(crate) async fn octavius_vcs_list_milestones(
    state: State<'_, AppState>,
) -> Result<Vec<MilestoneRef>, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    engine.repo.list_milestones().map_err(map_vcs_err)
}

/// Builds the deterministic render dependency manifest for the active project
/// (rebuilt on demand; byte-identical for identical content and app version).
#[tauri::command]
pub(crate) async fn octavius_vcs_render_dependency_manifest(
    state: State<'_, AppState>,
) -> Result<RenderManifest, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let project = engine.load_active_project().map_err(map_vcs_err)?;
    Ok(build_render_manifest(&project, &engine.repo.meta.application_version))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyDependenciesRequest {
    /// Root directory containing resolvable media files (defaults to current project dir).
    #[serde(default)]
    pub asset_dir: Option<String>,
}

/// Verifies the render dependency manifest against the filesystem.
/// URLs are reported, not fetched (offline verification cannot establish URL
/// availability). `ok` is true only when every required file resource exists
/// and every recorded hash matches.
#[tauri::command]
pub(crate) async fn octavius_vcs_verify_render_dependencies(
    state: State<'_, AppState>,
    request: VerifyDependenciesRequest,
) -> Result<ManifestVerificationReport, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let project = engine.load_active_project().map_err(map_vcs_err)?;
    let manifest = build_render_manifest(&project, &engine.repo.meta.application_version);

    let asset_dir: Option<std::path::PathBuf> = request
        .asset_dir
        .map(std::path::PathBuf::from)
        .or_else(|| state.current_project_path.lock().as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())));

    let resolver = |path: &str| -> Option<Vec<u8>> {
        let p = std::path::Path::new(path);
        if p.exists() {
            return std::fs::read(p).ok();
        }
        if let Some(ref dir) = asset_dir {
            let candidate = dir.join(p.file_name()?);
            if candidate.exists() {
                return std::fs::read(&candidate).ok();
            }
        }
        None
    };
    Ok(verify_render_manifest(&manifest, &resolver))
}

/// Returns paginated commit history entries sorted newest-first from `anchor`
/// (or the active branch HEAD when omitted).
#[tauri::command]
pub(crate) async fn octavius_vcs_history_page(
    state: State<'_, AppState>,
    anchor: Option<String>,
    offset: usize,
    limit: usize,
) -> Result<Vec<DagIndexEntry>, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    engine
        .history_page(anchor.as_deref(), offset, limit)
        .map_err(map_vcs_err)
}

/// Updates milestone metadata and protection status.
#[tauri::command]
pub(crate) async fn octavius_vcs_update_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    milestone_id: String,
    name: Option<String>,
    description: Option<String>,
    protected: Option<bool>,
) -> Result<MilestoneRef, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let updated = engine
        .update_milestone(&milestone_id, name.as_deref(), description.as_deref(), protected)
        .map_err(map_vcs_err)?;
    let _ = app.emit("octavius://vcs-changed", ());
    Ok(updated)
}

/// Clears the protection flag on a milestone so it can subsequently be deleted if desired.
#[tauri::command]
pub(crate) async fn octavius_vcs_unprotect_milestone(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    milestone_id: String,
) -> Result<MilestoneRef, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let updated = engine.unprotect_milestone(&milestone_id).map_err(map_vcs_err)?;
    let _ = app.emit("octavius://vcs-changed", ());
    Ok(updated)
}

/// Verifies repository object, reference, and transaction journal integrity.
#[tauri::command]
pub(crate) async fn octavius_vcs_verify_integrity(
    state: State<'_, AppState>,
) -> Result<IntegrityReport, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    engine.verify_integrity().map_err(map_vcs_err)
}

/// Runs repository garbage collection (dry-run or sweep), respecting all branches,
/// milestones, safety pins, detached HEAD, and active transaction roots.
#[tauri::command]
pub(crate) async fn octavius_vcs_garbage_collect(
    state: State<'_, AppState>,
    grace_period_secs: Option<u64>,
    dry_run: bool,
) -> Result<GcReport, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    let grace = Duration::from_secs(grace_period_secs.unwrap_or(7 * 24 * 3600));
    VcsMaintenance::garbage_collect(&engine.repo, grace, dry_run).map_err(map_vcs_err)
}

/// Lists non-terminal transactions currently blocking mutations (`Conflict` / `RecoveryRequired`).
#[tauri::command]
pub(crate) async fn octavius_vcs_list_blocking_transactions(
    state: State<'_, AppState>,
) -> Result<Vec<BlockingTransactionSummary>, VcsCommandError> {
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    engine.list_blocking_transactions().map_err(map_vcs_err)
}

/// Abandons a blocking `Conflict` transaction without overwriting newer refs,
/// then re-hydrates the active project state if available.
#[tauri::command]
pub(crate) async fn octavius_vcs_abandon_conflict(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    txn_id: String,
) -> Result<bool, VcsCommandError> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    engine.abandon_conflict(&txn_id).map_err(map_vcs_err)?;
    if let Ok(project) = engine.load_active_project() {
        let _json = hydrate_and_broadcast(&app, &state, project, replacement_fence, true).map_err(|m| VcsCommandError {
            category: "internal".into(),
            message: m,
        })?;
    }
    let _ = app.emit("octavius://vcs-changed", ());
    Ok(true)
}

/// Resolves a blocking `Conflict` transaction by persisting and broadcasting an
/// explicit user-selected project state.
#[tauri::command]
pub(crate) async fn octavius_vcs_resolve_conflict(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    txn_id: String,
    resolved_project: serde_json::Value,
) -> Result<serde_json::Value, VcsCommandError> {
    let _lifecycle = state.project_lifecycle.lock();
    let replacement_fence = state.store.lock().fence();
    let project: octavius_core::model::Project = serde_json::from_value(resolved_project)
        .map_err(|e| VcsCommandError {
            category: "invalid_operation".to_string(),
            message: format!("Invalid resolved project payload: {e:#}"),
        })?;
    let engine = state.ensure_vcs_engine().map_err(map_vcs_err_string)?;
    engine.resolve_conflict(&txn_id, &project).map_err(map_vcs_err)?;
    let json = hydrate_and_broadcast(&app, &state, project, replacement_fence, true).map_err(|m| VcsCommandError {
        category: "internal".into(),
        message: m,
    })?;
    let _ = app.emit("octavius://vcs-changed", ());
    Ok(json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_rejects_stale_edits_and_failed_writes() {
        let mut store = Store::new("original");
        let fence = store.fence();
        let replacement = Store::new("replacement").project;
        assert!(store.dispatch(EditorCommand::SetProjectName { name: "edited".into() }));
        let edited = store.fence();
        assert!(replace_if_current(&mut store, fence, replacement.clone(), |_| {
            panic!("stale replacement must not write")
        }).is_err());
        assert_eq!(store.fence(), edited);
        assert!(replace_if_current(&mut store, edited, replacement.clone(), |_| {
            Err("simulated write failure".into())
        }).is_err());
        assert_eq!(store.fence(), edited);
        replace_if_current(&mut store, edited, replacement, |_| Ok(())).unwrap();
        assert_ne!(store.epoch(), edited.epoch);
    }

    #[test]
    fn map_vcs_err_classifies_expected_kinds() {
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::WouldBlock, "stale"));
        assert_eq!(e.category, "stale_head");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::NotFound, "gone"));
        assert_eq!(e.category, "not_found");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::InvalidData, "Resolution failed (nothing published): unsupported"));
        assert_eq!(e.category, "conflict_rejected");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad"));
        assert_eq!(e.category, "invalid_operation");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::Other, "RecoveryRequired: orphaned"));
        assert_eq!(e.category, "recovery_required");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::Other, "AbandonRefused: sync lost"));
        assert_eq!(e.category, "recovery_required");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::Other, "Conflict: generation moved"));
        assert_eq!(e.category, "conflict_blocking");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::Other, "WorkingTreeDirty: save first"));
        assert_eq!(e.category, "working_tree_dirty");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::Other, "BranchIdentityMismatch: wrong branch"));
        assert_eq!(e.category, "branch_mismatch");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::InvalidData, "RefsManifestCasMismatch: race"));
        assert_eq!(e.category, "concurrent_cas");
        let e = map_vcs_err(std::io::Error::new(std::io::ErrorKind::Other, "boom"));
        assert_eq!(e.category, "internal");
        assert!(e.message.contains("boom"));
    }

    #[test]
    fn map_vcs_err_string_classifies_engine_open_failure() {
        let e = map_vcs_err_string("engine not ready".to_string());
        assert_eq!(e.category, "internal");
        assert_eq!(e.message, "engine not ready");
    }
}
