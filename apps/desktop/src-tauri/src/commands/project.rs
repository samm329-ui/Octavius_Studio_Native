//! Domain module: project.rs

use crate::*;
use octavius_core::model::Project;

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
    let (revision, changed) = {
        let mut store = state.store.lock();
        let fresh = Store::new(
            name.unwrap_or_else(|| "Untitled video".to_string())
                .as_str(),
        );
        store.replace_project(fresh.project);
        log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };
    *state.current_project_path.lock() = None;
    *state.vcs_engine.lock() = None;
    *state.recovery_first_dirty.lock() = None;
    state.saved_revision.store(revision, Ordering::SeqCst);
    // Phase 11: a different project invalidates every cached frame.
    state.invalidate_render_caches();
    // Phase 0: the fresh project owns a fresh asset directory.
    state.sync_project_assets()?;
    // Its mattes live in that directory: re-seat the preview matte provider so
    // a matte mask in this project can never resolve against the last one.
    crate::commands::mattes::sync_preview_matte(&state, true)?;
    emit_project_changed(&app, revision, changed);
    // The project is stable and previewable from here: warm the GPU off the
    // Play-critical path (no-op when already warm or CPU-forced).
    state.kick_gpu_warm();
    let store = state.store.lock();
    serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))
}

/// Native project-file picker (rfd). `kind` is `"save"` (save dialog) or
/// `"open"` (open dialog), filtered to project files. Returns `None` on
/// cancel; an unknown kind is an `Err` (loud, never a silent default dialog).
#[tauri::command]
pub(crate) fn octavius_pick_project_file(kind: String) -> Result<Option<String>, String> {
    let dialog = rfd::FileDialog::new().add_filter("Octavius project", &["octavius", "json"]);
    let path = match kind.as_str() {
        "save" => dialog.save_file(),
        "open" => dialog.pick_file(),
        _ => return Err(format!("unknown picker kind: {kind}")),
    };
    Ok(path.map(|p| p.to_string_lossy().into_owned()))
}

/// Save the AUTHORITATIVE native project (from [`AppState`]) to disk via the
/// existing `persistence_ops` writer (bare TS-shaped `Project` JSON). The raw
/// client-supplied string is no longer trusted ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the store is the source of
/// truth (plan ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§N12: native FS is the project store).
#[tauri::command]
pub(crate) fn octavius_project_save(state: State<'_, AppState>, path: String) -> Result<ProjectIo, String> {
    let store = state.store.lock();
    persistence_ops::save_project_to_file(&store.project, Path::new(&path))
        .map_err(|e| format!("{e:#}"))?;
    let bytes = serde_json::to_string(&store.project)
        .map(|s| s.len())
        .unwrap_or(0);
    let rev = store.revision();
    drop(store);

    *state.current_project_path.lock() = Some(PathBuf::from(&path));
    state.saved_revision.store(rev, Ordering::SeqCst);
    *state.recovery_first_dirty.lock() = None;
    *state.vcs_engine.lock() = None; // Invalidate cached engine so it resolves to the new project dir

    Ok(ProjectIo { path, bytes })
}

/// Load a project from disk (bare project OR legacy envelope) into the
/// managed store and return the deserialized project so the UI can hydrate.
/// Validation lives in `persistence_ops`; this is transport + state swap.
/// History is dropped with the previous file (see `octavius_new_project`).
#[tauri::command]
pub(crate) fn octavius_project_load(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> Result<serde_json::Value, String> {
    let (project, _meta) =
        persistence_ops::load_project_from_file(Path::new(&path)).map_err(|e| format!("{e:#}"))?;
    let (revision, changed) = {
        let mut store = state.store.lock();
        store.replace_project(project);
        log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };

    *state.current_project_path.lock() = Some(PathBuf::from(&path));
    state.saved_revision.store(revision, Ordering::SeqCst);
    *state.recovery_first_dirty.lock() = None;
    *state.vcs_engine.lock() = None;
    // Phase 11: a different project invalidates every cached frame.
    state.invalidate_render_caches();
    // Phase 0: the loaded project owns its own asset directory — repoint
    // before the UI paints, or the first frames resolve against the old one.
    state.sync_project_assets()?;
    // Same for its staged mattes: the preview provider is rebuilt from this
    // project's references before the first frame renders.
    crate::commands::mattes::sync_preview_matte(&state, true)?;
    emit_project_changed(&app, revision, changed);
    // Project identity is stable from here: warm the GPU off the
    // Play-critical path (no-op when already warm or CPU-forced).
    state.kick_gpu_warm();
    let store = state.store.lock();
    serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))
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
    let (project, _meta) =
        persistence_ops::load_project_from_value(&project).map_err(|e| format!("{e:#}"))?;
    let (revision, changed) = {
        let mut store = state.store.lock();
        store.replace_project(project);
        log_project_asset_drift(&store.project);
        revision_and_changed(&store)
    };
    *state.vcs_engine.lock() = None;
    // Same as File Open: a different project invalidates every cached frame.
    state.invalidate_render_caches();
    // A different project owns a different asset directory — repoint before
    // the UI paints, or the first frames resolve against the old project.
    state.sync_project_assets()?;
    // And a different set of staged mattes: rebuild the preview provider from
    // the hydrated project's references.
    crate::commands::mattes::sync_preview_matte(&state, true)?;
    emit_project_changed(&app, revision, changed);
    // Same as File Open: the store holds a stable project from here, so warm
    // the GPU off the Play-critical path (no-op when already warm).
    state.kick_gpu_warm();
    let store = state.store.lock();
    serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))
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

