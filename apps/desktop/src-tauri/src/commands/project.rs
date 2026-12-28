//! Domain module: project.rs

use crate::*;
use octavius_core::model::Project;

/// Fence the outgoing transport and audio before installing another project.
fn retire_project_preview(state: &AppState) {
    state.transport_stop();
    if let Some(cancel) = state.export_preview_request.lock().1.as_ref() {
        cancel.store(true, std::sync::atomic::Ordering::Release);
    }
    crate::commands::audio::invalidate_program_audio(state);
    crate::commands::source_audio::invalidate_source_monitor(state);
}

/// Reset the managed store to a fresh empty project (the same constructor the
/// Slint shell used) and return the serialized project so the UI can hydrate.
/// History belongs to the previous file, so [`Store::replace_project`] drops
/// it (undo into another file's snapshots would corrupt both); the revision
/// bumps so every mirror re-reads unconditionally.
#[tauri::command]
pub(crate) fn octavius_new_project(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<serde_json::Value, String> {
    let _lifecycle = state.project_lifecycle.lock();
    retire_project_preview(&state);
    let (revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        let fresh = Store::new(
            name.unwrap_or_else(|| "Untitled video".to_string())
                .as_str(),
        );
        store.replace_project(fresh.project);
        state.project_io_caps.lock().invalidate_all();
        log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };
    *state.current_project_path.lock() = None;
    // Detach the old recovery session without deleting its recovery files.
    drop(state.recovery_session.lock().take());
    *state.vcs_engine.lock() = None;
    *state.recovery_first_dirty.lock() = None;
    state.saved_revision.store(revision, Ordering::SeqCst);
    // Phase 11: a different project invalidates every cached frame.
    state.invalidate_render_caches();
    {
        let _presentation = state.native_presentation_gate.lock();
        state.preview_tap.clear();
        crate::preview_surface::invalidate_presented(&state);
    }
    octavius_playback::audio_session::clear_audio_clip_reuse_cache();
    // Phase 0: the fresh project owns a fresh asset directory.
    state.sync_project_assets()?;
    // Its mattes live in that directory: re-seat the preview matte provider so
    // a matte mask in this project can never resolve against the last one.
    crate::commands::mattes::sync_preview_matte(&state, true)?;
    emit_project_changed(&app, revision, changed, audio_revision);
    // The project is stable and previewable from here: warm the GPU off the
    // Play-critical path (no-op when already warm or CPU-forced).
    state.kick_gpu_warm();
    let store = state.store.lock();
    serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))
}

/// P0-7: open the native project dialog and retain the selected path in Rust.
/// The renderer receives only an opaque, single-use token plus a display name —
/// never the path. `Ok(None)` means the dialog was cancelled: no capability is
/// issued and no file is touched. An unknown operation fails closed.
#[tauri::command]
pub(crate) fn octavius_project_io_begin(
    state: State<'_, AppState>,
    operation: String,
) -> Result<Option<ProjectIoBeginResponse>, String> {
    let operation = ProjectIoOperation::from_command(&operation)?;
    let epoch = state.store.lock().epoch();
    let dialog = rfd::FileDialog::new().add_filter("Octavius project", &["octavius", "json"]);
    let selected = match operation {
        ProjectIoOperation::Save | ProjectIoOperation::SaveCopy => dialog.save_file(),
        ProjectIoOperation::Load => dialog.pick_file(),
    };
    let Some(selected) = selected else {
        return Ok(None);
    };

    let validated = match operation {
        ProjectIoOperation::Save | ProjectIoOperation::SaveCopy => {
            validate_save_target(&selected)?
        }
        ProjectIoOperation::Load => validate_load_target(&selected)?,
    };
    let _lifecycle = state.project_lifecycle.lock();
    if state.store.lock().epoch() != epoch {
        return Err("project changed while the dialog was open; open it again".into());
    }
    Ok(Some(state.project_io_caps.lock().issue(validated, operation)))
}

/// A dialog-chosen save target: parent must exist and be a directory, the file
/// name must be usable, and the canonical parent is retained so a junction or
/// reparse point cannot make the stored path resolve somewhere else later.
fn validate_save_target(path: &std::path::Path) -> Result<PathBuf, String> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "save target has no file name".to_string())?;
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(format!("unsafe save file name: {name}"));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "save target has no parent directory".to_string())?;
    if !parent.is_dir() {
        return Err(format!("save parent is not a directory: {}", parent.display()));
    }
    let canonical_parent = parent
        .canonicalize()
        .map_err(|e| format!("cannot resolve save parent {}: {e:#}", parent.display()))?;
    Ok(canonical_parent.join(name))
}

/// A dialog-chosen load target: an existing regular file with an acceptable
/// project extension. The canonical path is retained so later reads resolve
/// exactly what the user selected.
fn validate_load_target(path: &std::path::Path) -> Result<PathBuf, String> {
    if !path.is_file() {
        return Err(format!("selected project file does not exist: {}", path.display()));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "octavius" && ext != "json" {
        return Err(format!("unsupported project file extension: {ext}"));
    }
    path.canonicalize()
        .map_err(|e| format!("cannot resolve project file {}: {e:#}", path.display()))
}

/// Save the AUTHORITATIVE native project (from [`AppState`]) to disk via the
/// existing `persistence_ops` writer (bare TS-shaped `Project` JSON). The raw
/// client-supplied string is no longer trusted ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the store is the source of
/// truth (plan ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§N12: native FS is the project store).
/// P0-7: the destination is never renderer-supplied. It comes from a
/// single-use capability issued by the native dialog in
/// [`octavius_project_io_begin`]; the token is consumed BEFORE any I/O.
#[tauri::command]
pub(crate) async fn octavius_project_save(
    state: State<'_, AppState>,
    token: String,
) -> Result<ProjectIo, String> {
    let (path, epoch) = consume_project_save_target(&state, &token, ProjectIoOperation::Save)?;
    save_project_to_path_async(&state, Some(path), epoch, true).await?.ok_or_else(|| "missing save destination".to_string())
}

/// NAV-01: Save a Copy. Writes the same authoritative project snapshot to
/// the dialog-selected path WITHOUT retaining it as the current project:
/// the active project's working path, recovery-dirty marker and cached
/// VCS engine all stay bound to the original file, so a later ordinary
/// Save still targets the original. The copy keeps the project identity
/// (id/assets key off it) — independence is the file/save-target, not a
/// minted identity.
#[tauri::command]
pub(crate) async fn octavius_project_save_copy(
    state: State<'_, AppState>,
    token: String,
) -> Result<ProjectIo, String> {
    let (path, epoch) = consume_project_save_target(&state, &token, ProjectIoOperation::SaveCopy)?;
    save_project_to_path_async(&state, Some(path), epoch, false).await?.ok_or_else(|| "missing save destination".to_string())
}

/// Repeat-save without a second dialog. The destination is the path Rust
/// retained from the previous dialog-backed save/open, never a renderer value.
/// `Ok(None)` means no project file is open yet (the UI falls back to Save As).
#[tauri::command]
pub(crate) async fn octavius_project_save_current(
    state: State<'_, AppState>,
) -> Result<Option<ProjectIo>, String> {
    let epoch = state.store.lock().epoch();
    save_project_to_path_async(&state, None, epoch, true).await
}

fn consume_project_save_target(
    state: &AppState,
    token: &str,
    operation: ProjectIoOperation,
) -> Result<(PathBuf, uuid::Uuid), String> {
    let _lifecycle = state.project_lifecycle.lock();
    let epoch = state.store.lock().epoch();
    let path = state.project_io_caps.lock().consume(token, operation)?;
    Ok((path, epoch))
}

/// Publish a completed save only to the lifecycle that produced the snapshot.
/// The lifecycle gate keeps path and recovery updates together across replacement.
pub(crate) fn publish_project_save(
    state: &AppState,
    epoch: uuid::Uuid,
    persisted_revision: u64,
    path: &std::path::Path,
) -> bool {
    let _lifecycle = state.project_lifecycle.lock();
    let store = state.store.lock();
    if store.epoch() != epoch {
        return false;
    }
    *state.current_project_path.lock() = Some(path.to_path_buf());
    if store.revision() == persisted_revision {
        *state.recovery_first_dirty.lock() = None;
        if let Some(rec) = state.recovery_session.lock().as_mut() {
            if let Err(error) = rec.mark_clean(persisted_revision) {
                tracing::warn!(%error, "could not mark project recovery clean");
            }
        }
    }
    *state.vcs_engine.lock() = None;
    true
}

async fn save_project_to_path_async(
    state: &AppState,
    chosen_path: Option<PathBuf>,
    expected_epoch: uuid::Uuid,
    retain_as_current: bool,
) -> Result<Option<ProjectIo>, String> {
    // Order writes through publication, including Save a Copy.
    let _save_order = state.project_save_serial.lock().await;
    let (project, fence, path) = {
        let _lifecycle = state.project_lifecycle.lock();
        let path = chosen_path.or_else(|| state.current_project_path.lock().clone());
        let Some(path) = path else { return Ok(None) };
        let store = state.store.lock();
        if store.epoch() != expected_epoch {
            return Err("project changed before the save started".into());
        }
        (store.project.clone(), store.fence(), path)
    };
    let path_for_io = path.clone();
    let lifecycle = state.project_lifecycle.clone();
    let store = state.store.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || -> Result<usize, String> {
        // Replacement and VCS publication share the gate. Refuse queued stale saves.
        let _lifecycle = lifecycle.lock();
        if store.lock().fence() != fence {
            return Err("project changed before the save could be written; save again".to_string());
        }
        persistence_ops::save_project_to_file(&project, &path_for_io)
            .map_err(|e| format!("{e:#}"))?;
        Ok(serde_json::to_string(&project).map(|s| s.len()).unwrap_or(0))
    })
    .await
    .map_err(|e| format!("project save task failed: {e}"))??;

    // Plain file saves do not advance the VCS saved_revision.
    if retain_as_current {
        publish_project_save(state, fence.epoch, fence.revision, &path);
    }
    Ok(Some(ProjectIo {
        path: path.to_string_lossy().into_owned(),
        bytes,
    }))
}

/// Load a project from disk (bare project OR legacy envelope) into the
/// managed store and return the deserialized project so the UI can hydrate.
/// Validation lives in `persistence_ops`; this is transport + state swap.
/// History is dropped with the previous file (see `octavius_new_project`).
/// P0-7: the source is a consumed dialog capability, never a renderer path.
#[tauri::command]
pub(crate) fn octavius_project_load(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    token: String,
) -> Result<serde_json::Value, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let path = state
        .project_io_caps
        .lock()
        .consume(&token, ProjectIoOperation::Load)?;
    let (mut project, meta) =
        persistence_ops::load_project_from_file(&path).map_err(|e| format!("{e:#}"))?;
    // RS-2: File Open is a load path into live state — run the full
    // publication gate so an invalid project file fails closed instead
    // of becoming the live (and VCS-clean, below) project. Files that
    // satisfy current rules load exactly as before.
    octavius_vcs::VcsOperations::validate_publication_gate(&project)
        .map_err(|e| format!("{e:#}"))?;
    materialize_loaded_project(&state, &mut project);
    super::media::allow_linked_video_sources(&app, &project);
    let path_str = path.to_string_lossy().into_owned();
    let project_id = project.id.clone();
    let project_name = project.name.clone();
    project.ui.is_playing = false;
    let (playhead, rate) = (project.ui.playhead_time, project.ui.playback_rate);
    retire_project_preview(&state);
    let (revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        store.replace_project(project);
        state.project_io_caps.lock().invalidate_all();
        log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };

    state.transport_mirror_engine(playhead, false, rate);

    // Preserve the previous project's recovery files for a later recovery.
    drop(state.recovery_session.lock().take());
    if let Some(base_dir) = path.parent() {
        if let Ok(rec) = octavius_format::RecoverySession::start(
            base_dir,
            &project_id,
            &project_name,
            Some(&path_str),
            revision,
        ) {
            *state.recovery_session.lock() = Some(rec);
        }
    }

    *state.current_project_path.lock() = Some(path);
    state.saved_revision.store(revision, Ordering::SeqCst);
    *state.recovery_first_dirty.lock() = None;
    *state.vcs_engine.lock() = None;
    // Phase 11: a different project invalidates every cached frame.
    state.invalidate_render_caches();
    {
        let _presentation = state.native_presentation_gate.lock();
        state.preview_tap.clear();
        crate::preview_surface::invalidate_presented(&state);
    }
    octavius_playback::audio_session::clear_audio_clip_reuse_cache();
    // Phase 0: the loaded project owns its own asset directory — repoint
    // before the UI paints, or the first frames resolve against the old one.
    state.sync_project_assets()?;
    // Same for its staged mattes: the preview provider is rebuilt from this
    // project's references before the first frame renders.
    crate::commands::mattes::sync_preview_matte(&state, true)?;
    emit_project_changed(&app, revision, changed, audio_revision);
    // Project identity is stable from here: warm the GPU off the
    // Play-critical path (no-op when already warm or CPU-forced).
    state.kick_gpu_warm();
    let store = state.store.lock();
    let project_value = serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))?;
    drop(store);
    // Batch 4 (D6/D10): the repair ledger rides the return envelope so the
    // UI surfaces it as a load notice instead of hiding applied repairs.
    Ok(serde_json::json!({
        "project": project_value,
        "repairs": meta.load_repairs,
    }))
}

/// Boot hydrate: swap the managed store to a project object pushed by the UI
/// (the SAME bare TS-shaped JSON the editor restores from localStorage) and
/// return the deserialized project so the UI can confirm what landed.
///
/// WHY THIS EXISTS: the Rust reducer rejects `LoadProject` by design
/// (`reducer.rs`: full replace handled by loader), and the editor boots by
/// dispatching `LOAD_PROJECT` to the TS store only ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â so after every reload
/// the shell held an EMPTY project while the UI showed clips, and the native
/// preview rendered black with zero skips (nothing to skip). Session drops
/// mirror incrementally, but a reload wipes that. This is the loader the
/// reducer comment points at: one boot-time replace, history dropped like
/// File Open (the previous "file" is the seeded empty project).
///
/// Shape mismatches fail LOUDLY (Lock 7): silently keeping the empty store
/// while the UI shows a project is the defect, so a `Err` string names the
/// cause and the store is untouched.
#[tauri::command]
pub(crate) fn octavius_project_hydrate(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    project: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let _lifecycle = state.project_lifecycle.lock();
    let (mut project, meta) =
        persistence_ops::load_project_from_value(&project).map_err(|e| format!("{e:#}"))?;
    materialize_loaded_project(&state, &mut project);
    super::media::allow_linked_video_sources(&app, &project);
    project.ui.is_playing = false;
    let (playhead, rate) = (project.ui.playhead_time, project.ui.playback_rate);
    retire_project_preview(&state);
    let (revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        store.replace_project(project);
        state.project_io_caps.lock().invalidate_all();
        log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };
    state.transport_mirror_engine(playhead, false, rate);
    // Hydration carries no validated file path. It must not inherit the
    // previous project's save target or recovery session.
    *state.current_project_path.lock() = None;
    drop(state.recovery_session.lock().take());
    *state.recovery_first_dirty.lock() = None;
    *state.vcs_engine.lock() = None;
    // Same as File Open: a different project invalidates every cached frame.
    state.invalidate_render_caches();
    {
        let _presentation = state.native_presentation_gate.lock();
        state.preview_tap.clear();
        crate::preview_surface::invalidate_presented(&state);
    }
    // A different project owns a different asset directory — repoint before
    // the UI paints, or the first frames resolve against the old project.
    state.sync_project_assets()?;
    // And a different set of staged mattes: rebuild the preview provider from
    // the hydrated project's references.
    crate::commands::mattes::sync_preview_matte(&state, true)?;
    emit_project_changed(&app, revision, changed, audio_revision);
    // Same as File Open: the store holds a stable project from here, so warm
    // the GPU off the Play-critical path (no-op when already warm).
    state.kick_gpu_warm();
    let store = state.store.lock();
    let project_value = serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))?;
    drop(store);
    Ok(serde_json::json!({
        "project": project_value,
        "repairs": meta.load_repairs,
    }))
}

/// F3 step 2 legacy materialization, shared by File Open and boot hydrate:
/// assign persisted storage modes to pre-field assets (rules B1-B6 in
/// `persistence_ops::materialize_legacy_storage_modes`) BEFORE the
/// asset-protocol allow-list is computed, so authorization keys on the
/// persisted mode even when the materialized project has not been saved yet.
/// No-op until `octavius_assets_init` has named the storage base — unresolved
/// assets stay unresolved (fail closed).
fn materialize_loaded_project(state: &AppState, project: &mut Project) {
    let base = state.assets_base.lock().clone();
    if base.as_os_str().is_empty() {
        return;
    }
    let Ok(own_dir) =
        octavius_app::asset_store::project_assets_dir(&base, &project.id, &project.name)
    else {
        return;
    };
    let count =
        persistence_ops::materialize_legacy_storage_modes(project, &own_dir, &base);
    if count > 0 {
        tracing::info!(
            target: "native_preview",
            project_id = project.id.as_str(),
            count,
            "materialized legacy media storage modes"
        );
    }
}

/// Project identity is stable from here (or, on File Open, restored from
/// disk). Surface any asset identity drift LOUDLY: clips or registered
/// assets whose stored path names a `project-<other>` assets directory
/// cannot be resolved under this project's scope, and every consumer
/// (waveform, mixer, preview) would refuse them with a misleading
/// error. Names both ids; does not repair anything.
pub(crate) fn log_project_asset_drift(project: &Project) {
    let foreign = collect_project_asset_drift(project);
    if foreign.is_empty() {
        return;
    }
    tracing::error!(
        target: "native_preview",
        project_id = project.id.as_str(),
        foreign = ?foreign,
        "[PROJECT] asset identity drift: this project references media registered under a DIFFERENT project identity; cross-project resolution is refused by policy"
    );
}

/// Collect the foreign project identities referenced by a project's media,
/// deduplicated, in first-seen order. Pure so the drift check is testable.
pub(crate) fn collect_project_asset_drift(project: &Project) -> Vec<String> {
    // Walk every string leaf in clip details + media asset rows. The
    // identity marker is the literal `project-<id>` path component the
    // asset store writes at ingest time. Asset-protocol URLs carry the
    // path percent-encoded (`project-<id>%5Cassets%5C…`), so the text is
    // percent-decoded before the marker is located.
    fn collect_strings<'a>(value: &'a serde_json::Value, out: &mut Vec<&'a str>) {
        match value {
            serde_json::Value::String(s) => out.push(s.as_str()),
            serde_json::Value::Array(items) => {
                for item in items {
                    collect_strings(item, out);
                }
            }
            serde_json::Value::Object(map) => {
                for (_, v) in map {
                    collect_strings(v, out);
                }
            }
            _ => {}
        }
    }
    fn percent_decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 <= bytes.len().saturating_sub(1) {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                if let Ok(byte) = u8::from_str_radix(hex, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }
    fn marker_of(text: &str) -> Option<String> {
        let decoded = percent_decode(text);
        let start = decoded.find("project-")?;
        let decoded_id = &decoded[start + "project-".len()..];
        let end = decoded_id.find(['/', '\\']).unwrap_or(decoded_id.len());
        Some(decoded_id[..end].to_string())
    }
    let mut foreign: Vec<String> = Vec::new();
    for clip in project.clips.values() {
        let mut strings = Vec::new();
        collect_strings(&clip.details, &mut strings);
        for text in strings {
            if let Some(id) = marker_of(text) {
                if id != project.id && !foreign.iter().any(|f| *f == id) {
                    foreign.push(id);
                }
            }
        }
    }
    for asset in &project.media_assets {
        for text in [&asset.native_path, &asset.source_url].into_iter().flatten() {
            if let Some(id) = marker_of(text) {
                if id != project.id && !foreign.iter().any(|f| *f == id) {
                    foreign.push(id);
                }
            }
        }
    }
    foreign
}

/// Return the entire current project (for UI hydration / diff / persistence UI).
#[tauri::command]
pub(crate) fn octavius_get_project(state: State<'_, AppState>) -> Result<serde_json::Value, String> {
    let store = state.store.lock();
    serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))
}

/// Lock 3 revision probe: the store's content-mutation counter. Mirrors
/// compare this against the revision their hydrated project came with; a
/// larger value means `octavius_get_project` will return something new.
/// Cheap (one integer under one lock), so gesture boundaries can poll it
/// instead of re-serializing the whole project to detect drift.
#[tauri::command]
pub(crate) fn octavius_store_revision(state: State<'_, AppState>) -> u64 {
    state.store.lock().revision()
}

/// Read the content identity without serializing the project.
#[tauri::command]
pub(crate) fn octavius_store_fence(
    state: State<'_, AppState>,
) -> octavius_app::dispatch_fenced::RevisionFence {
    state.store.lock().fence()
}



#[cfg(test)]
mod save_ownership_tests {
    use super::*;

    #[test]
    fn late_save_does_not_publish_to_replacement_with_same_project_id() {
        let state = AppState::new();
        let (project, fence) = {
            let store = state.store.lock();
            (store.project.clone(), store.fence())
        };
        let active_path = PathBuf::from("active-project.octavius");
        *state.current_project_path.lock() = Some(active_path.clone());
        *state.recovery_first_dirty.lock() = Some(std::time::Instant::now());
        {
            let _lifecycle = state.project_lifecycle.lock();
            state.store.lock().replace_project(project);
        }
        assert!(!publish_project_save(
            &state, fence.epoch, fence.revision, std::path::Path::new("old-project.octavius")
        ));
        assert_eq!(*state.current_project_path.lock(), Some(active_path));
        assert!(state.recovery_first_dirty.lock().is_some());
    }

    #[test]
    fn edits_after_snapshot_remain_recovery_dirty() {
        let state = AppState::new();
        let fence = state.store.lock().fence();
        *state.recovery_first_dirty.lock() = Some(std::time::Instant::now());
        assert!(state.store.lock().dispatch(EditorCommand::SetProjectName {
            name: "Edited after save started".into(),
        }));
        assert!(state.store.lock().revision() > fence.revision);
        let path = std::path::Path::new("saved-as.octavius");
        assert!(publish_project_save(&state, fence.epoch, fence.revision, path));
        assert_eq!(*state.current_project_path.lock(), Some(path.to_path_buf()));
        assert!(state.recovery_first_dirty.lock().is_some());
    }

    #[test]
    fn current_snapshot_publishes_without_marking_vcs_saved() {
        let state = AppState::new();
        let fence = state.store.lock().fence();
        let saved = state.saved_revision.load(Ordering::SeqCst);
        *state.recovery_first_dirty.lock() = Some(std::time::Instant::now());
        let path = std::path::Path::new("saved-as.octavius");
        assert!(publish_project_save(&state, fence.epoch, fence.revision, path));
        assert_eq!(*state.current_project_path.lock(), Some(path.to_path_buf()));
        assert!(state.recovery_first_dirty.lock().is_none());
        assert_eq!(state.saved_revision.load(Ordering::SeqCst), saved);
    }
}
