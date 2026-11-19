//! Domain module: media.rs

use crate::*;
use std::sync::atomic::Ordering;

/// Native file probe via the EXISTING `octavius-media` pipeline (ffprobe
/// resolver + SHA-256 hashing). Stateless by design ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â probing never mutates
/// the project, so it does not need [`AppState`]. Browser `probeMetaData`
/// equivalent. Now reports fps/sample_rate/channels and a unified kind.
#[tauri::command]
pub(crate) async fn octavius_probe_media(path: String) -> ProbeResult {
    // Hashing a large file plus ffprobe both block — keep them off the
    // WebView2 UI thread that invokes this.
    tauri::async_runtime::spawn_blocking(move || probe_media_blocking(path))
        .await
        .unwrap_or_else(|e| ProbeResult {
            path: String::new(),
            kind: "other".to_string(),
            duration_ms: None,
            width: None,
            height: None,
            fps: None,
            sample_rate: None,
            channels: None,
            rotation_deg: None,
            vfr: false,
            hash: None,
            size_bytes: 0,
            mime: "application/octet-stream".to_string(),
            error: Some(format!("probe worker failed: {e}")),
        })
}

pub(crate) fn probe_media_blocking(path: String) -> ProbeResult {
    let p = PathBuf::from(&path);
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let kind = kind_for_extension(&ext).to_string();
    let mime = mime_for_extension(&ext).to_string();
    let size_bytes = file_size_bytes(&p);
    let hash = octavius_media::media_hash::sha256_of_file(&p).ok();
    match octavius_media::media_probe::probe_file(&p) {
        Ok(m) => ProbeResult {
            path,
            kind,
            duration_ms: m.duration_ms,
            width: m.width,
            height: m.height,
            fps: m.fps,
            sample_rate: m.sample_rate,
            channels: m.channels,
            rotation_deg: m.rotation_deg,
            vfr: m.vfr,
            hash,
            size_bytes,
            mime,
            error: None,
        },
        Err(e) => ProbeResult {
            path,
            kind,
            duration_ms: None,
            width: None,
            height: None,
            fps: None,
            sample_rate: None,
            channels: None,
            rotation_deg: None,
            vfr: false,
            hash,
            size_bytes,
            mime,
            error: Some(format!("{e:#}")),
        },
    }
}

/// Native open-file dialog, filtered to the whole media registry.
///
/// The filter is built from the canonical registry (`ner_decoder::formats`) so
/// it can never fall behind the decoders: the old hand-written list of thirteen
/// extensions hid every other format the editor can actually open, which made
/// `.ts`, `.mxf`, `.wmv`, `.flac`, `.opus`, `.aiff` and the rest look
/// nonexistent to a user looking at the dialog. "All files" is always offered
/// too, so a format added to ffmpeg after this build is still reachable.
#[tauri::command]
pub(crate) fn octavius_pick_media() -> Option<String> {
    let mut extensions: Vec<&str> = ner_decoder::formats::all_extensions();
    extensions.sort_unstable();
    rfd::FileDialog::new()
        .add_filter("All media", &extensions)
        .add_filter("Video", ner_decoder::formats::VIDEO_EXTENSIONS)
        .add_filter("Audio", ner_decoder::formats::AUDIO_EXTENSIONS)
        .add_filter("Images", ner_decoder::formats::IMAGE_EXTENSIONS)
        .add_filter("Subtitles and text", ner_decoder::formats::TEXT_EXTENSIONS)
        .add_filter("All files", &["*"])
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Set the project-asset storage base from the platform app-data directory
/// and repoint the provider cache at the active project. The UI calls this
/// once at boot; every later import, migration chunk and project swap then
/// resolves against project-owned storage instead of the process working
/// directory. Fails loudly when the platform reports no app-data directory ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
/// falling back to the CWD silently is how media becomes unresolvable.
#[tauri::command]
pub(crate) fn octavius_assets_init(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    use tauri::Manager;
    let base = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("resolve app-data directory: {error}"))?
        .join("projects");
    std::fs::create_dir_all(&base)
        .map_err(|error| format!("create asset base {}: {error}", base.display()))?;
    *state.assets_base.lock() = base.clone();
    // [media-debug] import diagnosis (terminal): the storage root every
    // asset-protocol URL must resolve under — compare against
    // `assetProtocol.scope` in tauri.conf.json when media 403s.
    eprintln!("[media-debug] assets base: {}", base.display());
    let dir = state.sync_project_assets()?;
    eprintln!("[media-debug] project assets dir: {}", dir.display());
    // If hydration never landed this directory names the placeholder seed,
    // which means media is about to be stored under a project identity that
    // the editor will never again see — stale assets, broken waveforms, and
    // a "missing media" report hours later. Fail loudly, not eventually.
    if dir
        .components()
        .any(|c| c.as_os_str().to_string_lossy() == "project-unhydrated-native-placeholder")
    {
        tracing::error!(
            target: "native_preview",
            dir = %dir.display(),
            "[PROJECT] assets storage points at the unhydrated placeholder seed; the editor project was never pushed into the native store"
        );
    }
    // [media-debug] effective-scope verdict (terminal): expand the RUNNING
    // build's own loaded scope through Tauri's resolver and report whether
    // THIS project dir is servable — no guessing from the config file.
    // `$APPDATA` already includes the bundle identifier (`app_data_dir()`),
    // so scope entries sit relative to `.../Roaming/studio.octavius.editor`,
    // NOT to the Roaming root: `$APPDATA/projects/**` is the narrow entry
    // that covers project storage (`$APPDATA/<identifier>/**` would double
    // the identifier and match nothing).
    {
        let scope = &app.config().app.security.asset_protocol.scope;
        let dir_norm = dir.to_string_lossy().replace('\\', "/");
        let mut covered_by: Option<String> = None;
        for raw in scope.allowed_paths() {
            match app.path().parse(raw) {
                Ok(expanded) => {
                    let pattern = expanded.to_string_lossy().replace('\\', "/");
                    // Mirror Tauri's `/**` semantics: the pattern covers the
                    // directory itself and everything beneath it. (The
                    // runtime additionally matches canonicalized variants,
                    // which only widens — a prefix hit here is definitive.)
                    let hit = match pattern.strip_suffix("/**") {
                        Some(prefix) => {
                            dir_norm == prefix || dir_norm.starts_with(&format!("{prefix}/"))
                        }
                        None => dir.starts_with(&expanded),
                    };
                    eprintln!(
                        "[media-debug] asset scope entry {:?} -> {:?} covers_project_dir={hit}",
                        raw.to_string_lossy(),
                        expanded
                    );
                    if hit && covered_by.is_none() {
                        covered_by = Some(raw.to_string_lossy().into_owned());
                    }
                }
                Err(error) => {
                    eprintln!(
                        "[media-debug] asset scope entry {:?} failed to expand: {error}",
                        raw.to_string_lossy()
                    );
                }
            }
        }
        eprintln!(
            "[media-debug] asset scope verdict project_dir={} servable={} {}",
            dir.display(),
            covered_by.is_some(),
            covered_by
                .map(|p| format!("via {p}"))
                .unwrap_or_else(|| "(every file under it gets 403)".to_string()),
        );
    }
    Ok(dir.to_string_lossy().into_owned())
}

/// Copy an on-disk source into the active project's asset storage. Pure
/// state logic (no Tauri wrapper) so the import and migration commands
/// share it and so unit tests can drive it without a Tauri `State`
/// (section 10.1 convention). Returns the full stored record: the hash the
/// ingest computed IS the stored copy's hash (byte-identical), so callers
/// thread it through instead of hashing the stored copy a second time.
pub(crate) fn project_ingest_source(
    state: &AppState,
    source: &Path,
) -> Result<octavius_app::asset_store::StoredAsset, String> {
    project_ingest_source_timed(state, source).map(|(asset, _timing)| asset)
}

/// [`project_ingest_source`] with an observational ingest timing record for
/// Stage A. The copy/hash/dedupe algorithm is unchanged.
pub(crate) fn project_ingest_source_timed(
    state: &AppState,
    source: &Path,
) -> Result<(octavius_app::asset_store::StoredAsset, octavius_app::asset_store::IngestTiming), String> {
    if state.import_cancel.load(Ordering::Acquire) {
        return Err("import cancelled before ingest".to_string());
    }
    let (id, name, base) = {
        let store = state.store.lock();
        (
            store.project.id.clone(),
            store.project.name.clone(),
            state.assets_base.lock().clone(),
        )
    };
    let (stored, timing) =
        octavius_app::asset_store::ingest_media_file_as_timed(&base, &id, &name, source, "")
            .map_err(|error| error.to_string())?;
    if state.import_cancel.load(Ordering::Acquire) {
        return Err("import cancelled during ingest".to_string());
    }
    Ok((stored, timing))
}

/// Probe + register an already-stored file through the normal import path
/// and project the IPC result. Shared by file import and blob finish: both
/// end with the identical transactional `ADD_MEDIA_ASSET`.
pub(crate) fn import_stored_media(
    state: &AppState,
    stored: &octavius_app::asset_store::StoredAsset,
) -> Result<ImportResult, String> {
    import_stored_media_as(state, stored, None)
}

/// [`import_stored_media`] with the user's original filename preserved as the
/// media library's display name.
///
/// Project storage is content-addressed, so the stored file is named
/// `<hash16>.<ext>`. Without this the Project panel would list every import as
/// `a1b2c3d4e5f67890.mp4` instead of the file the user actually picked. The
/// stored *path* still hashes; only the name the UI renders changes.
///
/// The heavy half (probe; the hash came free with the ingest and the file is
/// byte-identical, so it is never recomputed) runs BEFORE the store lock is
/// taken: the `parking_lot` store mutex is held for the reducer dispatch
/// only, never across a subprocess or a file read. The hash/probe/copy are
/// likewise never on the WebView2 UI thread — the import commands run under
/// `tauri::async_runtime::spawn_blocking`.
pub(crate) fn import_stored_media_as(
    state: &AppState,
    stored: &octavius_app::asset_store::StoredAsset,
    original_name: Option<&str>,
) -> Result<ImportResult, String> {
    import_stored_media_as_timed(state, stored, original_name, None)
}

/// Observational context threaded only by the full file-import command.
pub(crate) struct ImportPerfCtx {
    pub ingest: octavius_app::asset_store::IngestTiming,
    pub slot_wait_us: u64,
    pub under_contention: bool,
    pub total_t0: std::time::Instant,
}

fn import_stored_media_as_timed(
    state: &AppState,
    stored: &octavius_app::asset_store::StoredAsset,
    original_name: Option<&str>,
    perf_ctx: Option<ImportPerfCtx>,
) -> Result<ImportResult, String> {
    let ext = stored
        .path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    // Heavy, store-free: probe with the ingest hash (a failed probe
    // registers NOTHING — transactional).
    let (prepared, probe_us) = {
        let cancel = || state.import_cancel.load(Ordering::Acquire);
        if perf_ctx.is_some() {
            let (p, t) = octavius_app::media_ops::prepare_import_with_provenance_timed(
                &stored.path,
                None,
                Some(stored.hash.clone()),
                Some(&cancel),
            )
            .map_err(|e| format!("{e:#}"))?;
            (p, t.probe_us)
        } else {
            let p = octavius_app::media_ops::prepare_import_with_provenance(
                &stored.path,
                None,
                Some(stored.hash.clone()),
                Some(&cancel),
            )
            .map_err(|e| format!("{e:#}"))?;
            (p, 0)
        }
    };
    // Cheap: reducer dispatch (+ display-name rename) under the lock.
    let (imported, commit_us) = {
        let commit_t0 = std::time::Instant::now();
        let mut store = state.store.lock();
        let imported = octavius_app::media_ops::commit_import_as(&mut store, prepared, original_name)
            .map_err(|e| format!("{e:#}"))?;
        (imported, commit_t0.elapsed().as_micros() as u64)
    };
    if let Some(ctx) = perf_ctx {
        use ner_protocol::perf::{DedupeResult, ImportSample};
        let dedupe = match ctx.ingest.dedupe_code {
            1 => DedupeResult::Hit,
            2 => DedupeResult::Restaged,
            _ => DedupeResult::Miss,
        };
        crate::preview_perf::record_import(ImportSample {
            dedupe_result: dedupe,
            under_contention: ctx.under_contention,
            bytes: ctx.ingest.bytes,
            slot_wait_us: ctx.slot_wait_us,
            hash_us: ctx.ingest.hash_us,
            copy_us: ctx.ingest.copy_us,
            probe_us,
            commit_us,
            total_us: ctx.total_t0.elapsed().as_micros() as u64,
            ..Default::default()
        });
    }
    state.invalidate_render_caches();
    // The asset IS registered at this point; a sync failure must not fail
    // the import (the native store and the UI would diverge — the UI would
    // drop the row that natively exists). Sync is retried on the next
    // project mutation; log and succeed.
    if let Err(error) = state.sync_project_assets() {
        tracing::warn!(target: "native_preview",
            error = %error,
            "project asset sync failed AFTER import registration — asset is registered, sync will retry on the next mutation");
    }
    Ok(ImportResult {
        id: imported.id,
        name: imported.name,
        source_name: imported.source_name,
        kind: imported.kind,
        duration_ms: imported.duration_ms,
        width: imported.width,
        height: imported.height,
        fps: imported.fps,
        rotation_deg: imported.rotation_deg,
        vfr: imported.vfr,
        path: imported.path,
        size_bytes: imported.size_bytes,
        mime: mime_for_extension(&ext).to_string(),
    })
}

/// Import a media file into the project's media library.
///
/// Phase 0: the picked file is FIRST copied into project-owned storage
/// (`project_ingest_source` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â content-addressed, deduped) and only then
/// probed + registered through the existing `media_ops` path. The returned
/// `path` names the stored copy, which is what the timeline clip's
/// `details.src` must carry so the native resolver can decode it.
/// Runs on the async runtime (`spawn_blocking`), never on the WebView2 UI
/// thread: a 200 MB source used to freeze the window for the whole copy +
/// double-hash + probe (multi-second `Not Responding`). The store mutex is
/// now held only for the reducer dispatch.
#[tauri::command]
pub(crate) async fn octavius_import_media(
    app: tauri::AppHandle,
    path: String,
) -> Result<ImportResult, String> {
    let original_name = Path::new(&path)
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_string);
    tauri::async_runtime::spawn_blocking(move || -> Result<ImportResult, String> {
        let state = app.state::<AppState>();
        let total_t0 = std::time::Instant::now();
        // Contention probe: a failed try_lock means a thumbnail/blob/audio job
        // (or another import) already holds the global media slot.
        let under_contention = state.import_slot.try_lock().is_none();
        let slot_t0 = std::time::Instant::now();
        let _slot = state.import_slot.lock();
        let slot_wait_us = slot_t0.elapsed().as_micros() as u64;
        state.import_cancel.store(false, Ordering::Release);
        let (stored, ingest) = project_ingest_source_timed(&state, Path::new(&path))?;
        let ctx = ImportPerfCtx {
            ingest,
            slot_wait_us,
            under_contention,
            total_t0,
        };
        import_stored_media_as_timed(&state, &stored, original_name.as_deref(), Some(ctx))
    })
    .await
    .map_err(|e| format!("import worker failed: {e}"))?
}

/// Cancel the in-flight heavy media import (or thumbnail/audio-extract).
/// The cancellation is cooperative: stages that are already running (a
/// single `fs::copy`, one ffprobe wait iteration) finish their step, and
/// the pipeline fails fast at the next checkpoint with
/// "import cancelled". Nothing is registered into the project.
#[tauri::command]
pub(crate) fn octavius_cancel_import(state: State<'_, AppState>) {
    state.import_cancel.store(true, Ordering::Release);
}

/// Begin a blob/OPFS migration upload: stage `file_name`'s bytes in a temp
/// file and return the upload id the chunk/finish calls address. The temp
/// file is deleted by finish or abort ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a crashed upload leaves at most one
/// orphaned `.part` file in the OS temp dir, never project state.
/// Start a migration upload (testable half of `octavius_ingest_blob_start`).
pub(crate) fn blob_upload_start(state: &AppState, file_name: String) -> Result<String, String> {
    if file_name.trim().is_empty() {
        return Err("blob upload needs a file name (the extension is the type hint)".into());
    }
    let upload_id = uuid::Uuid::new_v4().to_string();
    let tmp_dir = std::env::temp_dir().join("octavius-uploads");
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|error| format!("create upload staging {}: {error}", tmp_dir.display()))?;
    let tmp_path = tmp_dir.join(format!("{upload_id}.part"));
    std::fs::write(&tmp_path, [])
        .map_err(|error| format!("stage upload {}: {error}", tmp_path.display()))?;
    state.blob_uploads.lock().insert(
        upload_id.clone(),
        BlobUpload {
            file_name,
            tmp_path,
            bytes_written: 0,
        },
    );
    Ok(upload_id)
}

#[tauri::command]
pub(crate) fn octavius_ingest_blob_start(state: State<'_, AppState>, file_name: String) -> Result<String, String> {
    blob_upload_start(&state, file_name)
}

/// Append decoded bytes to a migration upload (testable half of the chunk
/// command ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the base64 decode stays at the IPC boundary). Returns the total
/// bytes staged so far. Rejects past `MAX_BLOB_UPLOAD_BYTES` and unknown ids
/// loudly ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a half-written upload must never be finishable into a truncated
/// asset.
pub(crate) fn blob_upload_chunk(state: &AppState, upload_id: &str, bytes: &[u8]) -> Result<u64, String> {
    use std::io::Write;
    let mut uploads = state.blob_uploads.lock();
    let upload = uploads
        .get_mut(upload_id)
        .ok_or_else(|| format!("unknown blob upload: {upload_id}"))?;
    let total = upload.bytes_written + bytes.len() as u64;
    if total > MAX_BLOB_UPLOAD_BYTES {
        return Err(format!(
            "blob upload {upload_id} would exceed the {MAX_BLOB_UPLOAD_BYTES} byte cap"
        ));
    }
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&upload.tmp_path)
        .map_err(|error| {
            format!(
                "append to staged upload {}: {error}",
                upload.tmp_path.display()
            )
        })?;
    file.write_all(&bytes).map_err(|error| {
        format!(
            "append to staged upload {}: {error}",
            upload.tmp_path.display()
        )
    })?;
    upload.bytes_written = total;
    Ok(total)
}

/// Append one base64-encoded chunk to an in-flight migration upload.
#[tauri::command]
pub(crate) fn octavius_ingest_blob_chunk(
    state: State<'_, AppState>,
    upload_id: String,
    chunk_base64: String,
) -> Result<u64, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(chunk_base64.as_bytes())
        .map_err(|error| format!("decode blob chunk for {upload_id}: {error}"))?;
    blob_upload_chunk(&state, &upload_id, &bytes)
}

/// Abort an in-flight migration upload, deleting its staged bytes.
pub(crate) fn blob_upload_abort(state: &AppState, upload_id: &str) -> bool {
    match state.blob_uploads.lock().remove(upload_id) {
        Some(upload) => {
            let _ = std::fs::remove_file(&upload.tmp_path);
            true
        }
        None => false,
    }
}

#[tauri::command]
pub(crate) fn octavius_ingest_blob_abort(state: State<'_, AppState>, upload_id: String) -> Result<bool, String> {
    Ok(blob_upload_abort(&state, &upload_id))
}

/// Finish a migration upload: move the staged bytes into project-owned
/// storage and register them through the normal import path (testable half
/// of `octavius_ingest_blob_finish`).
pub(crate) fn blob_upload_finish(
    state: &AppState,
    upload_id: &str,
) -> Result<(octavius_app::asset_store::StoredAsset, String), String> {
    let upload = state
        .blob_uploads
        .lock()
        .remove(upload_id)
        .ok_or_else(|| format!("unknown blob upload: {upload_id}"))?;
    if upload.bytes_written == 0 {
        let _ = std::fs::remove_file(&upload.tmp_path);
        return Err(format!("blob upload {upload_id} staged no bytes"));
    }
    let (id, name, base) = {
        let store = state.store.lock();
        (
            store.project.id.clone(),
            store.project.name.clone(),
            state.assets_base.lock().clone(),
        )
    };
    // The staged file is already on disk, so hand it to the file-based ingest:
    // it hashes and copies through the filesystem in constant memory. Reading it
    // back into a `Vec<u8>` would undo the very chunking that got it here — a
    // 2 GiB clip would be pulled wholly into RAM just to be hashed.
    // The staging file is `<upload_id>.part`: pass the ORIGINAL filename so
    // the stored copy keeps a real extension (`<hash>.mp4`, not `<hash>.part`
    // with `mime=application/octet-stream`).
    let stored = octavius_app::asset_store::ingest_media_file_as(
        &base,
        &id,
        &name,
        &upload.tmp_path,
        &upload.file_name,
    )
    .map_err(|error| error.to_string())?;
    // [media-debug] import diagnosis (terminal): bytes in vs file out.
    eprintln!(
        "[media-debug] blob staged upload={upload_id} bytes={} tmp={} stored={}",
        upload.bytes_written,
        upload.tmp_path.display(),
        stored.path.display()
    );
    let _ = std::fs::remove_file(&upload.tmp_path);
    Ok((stored, upload.file_name))
}

/// Finish a blob/OPFS migration upload: move the staged bytes into
/// project-owned storage, probe + register them through the normal import
/// path, and delete the staging file. The returned `ImportResult.path` is
/// the stored copy ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the caller rewrites the clip's `details.src` to it, so
/// a `blob:` reference becomes a Rust-resolvable file in one transaction.
/// Runs on the async runtime (`spawn_blocking`): the staged 200 MB temp file
/// is hashed, copied and probed there — never on the WebView2 UI thread.
#[tauri::command]
pub(crate) async fn octavius_ingest_blob_finish(
    app: tauri::AppHandle,
    upload_id: String,
) -> Result<ImportResult, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<ImportResult, String> {
        let state = app.state::<AppState>();
        let _slot = state.import_slot.lock();
        state.import_cancel.store(false, Ordering::Release);
        // `import_stored_media` registers the stored copy, so `result.path`
        // already names the project-owned file the caller must write into
        // `details.src`.
        let (stored, original_name) = blob_upload_finish(&state, &upload_id)?;
        // [media-debug] import diagnosis (terminal): staged bytes -> stored file.
        eprintln!(
            "[media-debug] ingest finish upload={upload_id} original={original_name:?} stored={}",
            stored.path.display()
        );
        let result = import_stored_media_as(&state, &stored, Some(&original_name))?;
    // [media-debug] import diagnosis (terminal): the full probe + identity the
    // webview turns into library rows, drag payloads and clip sources.
    eprintln!(
        "[media-debug] import row id={} name={:?} source_name={:?} kind={} duration_ms={:?} {}x{} fps={:?} rotation_deg={:?} vfr={} path={} size_bytes={} mime={}",
        result.id,
        result.name,
        result.source_name,
        result.kind,
        result.duration_ms,
        result.width.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        result.height.map(|v| v.to_string()).unwrap_or_else(|| "?".into()),
        result.fps,
        result.rotation_deg,
        result.vfr,
        result.path,
        result.size_bytes,
        result.mime,
    );
        Ok(result)
    })
    .await
    .map_err(|e| format!("import worker failed: {e}"))?
}

/// Extract a single-frame thumbnail PNG for an already-imported asset.
/// Looks the asset up by id in the managed store (native_path), seeks, dumps
/// via `media_thumb` (ffmpeg resolver now canonical ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â divergence #5 closed).
/// The store lock is taken ONLY to resolve the asset's native path and is
/// released before ffmpeg spawns; the extraction runs under
/// `spawn_blocking`, and the child is bounded by a hard wall-clock budget.
/// The previous implementation held the global store mutex across ffmpeg
/// with no timeout.
#[tauri::command]
pub(crate) async fn octavius_extract_thumbnail(
    app: tauri::AppHandle,
    asset_id: String,
    time_ms: f64,
    out_dir: String,
) -> Result<String, String> {
    let src = {
        let state = app.state::<AppState>();
        let store = state.store.lock();
        let asset = store
            .project
            .media_assets
            .iter()
            .find(|a| a.id == asset_id)
            .ok_or_else(|| format!("asset '{asset_id}' not found"))?;
        asset
            .native_path
            .clone()
            .ok_or_else(|| format!("asset '{asset_id}' has no native path"))?
    };
    let out_png = Path::new(&out_dir).join(format!("{asset_id}_{time_ms:.0}.png"));
    tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let state = app.state::<AppState>();
        let _slot = state.import_slot.lock();
        octavius_media::media_thumb::extract_thumbnail(Path::new(&src), time_ms, &out_png)
            .map_err(|e| format!("{e:#}"))?;
        Ok(out_png.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("thumbnail worker failed: {e}"))?
}

/// Extract audio from a media file natively via FFmpeg demuxing/decoding into a WAV file,
/// ingest it into project-owned asset storage, probe it, and register it in the project.
#[tauri::command]
pub(crate) async fn octavius_extract_audio(
    app: tauri::AppHandle,
    path: String,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
) -> Result<ImportResult, String> {
  tauri::async_runtime::spawn_blocking(move || -> Result<ImportResult, String> {
    let state = app.state::<AppState>();
    let _slot = state.import_slot.lock();
    state.import_cancel.store(false, Ordering::Release);
    let assets_base = state.assets_base.lock().clone();
    let src_path = if Path::new(&path).is_file() {
        PathBuf::from(&path)
    } else {
        octavius_media::resolve_media_source(&path, &assets_base)
            .ok_or_else(|| format!("source media file not found or unresolvable: {path}"))?
    };

    let (source_size, mtime_ns) = match std::fs::metadata(&src_path) {
        Ok(m) => {
            let size = m.len();
            let mtime = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0);
            (size, mtime)
        }
        Err(e) => return Err(format!("cannot read source media at {}: {e:#}", src_path.display())),
    };

    let canonical_source = src_path
        .canonicalize()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| src_path.to_string_lossy().to_string());

    let stem = src_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("audio");

    let in_tag = in_ms
        .filter(|v| *v > 0.0)
        .map(|v| format!("_{:.0}", v))
        .unwrap_or_default();
    let out_tag = out_ms
        .filter(|v| *v > 0.0)
        .map(|v| format!("_{:.0}", v))
        .unwrap_or_default();
    let display_name = format!("{stem}{in_tag}{out_tag} (Audio).wav");

    // DEDUPLICATION: If an extracted audio asset with matching exact source fingerprint
    // (canonical path, file size, modification timestamp) and extraction parameters
    // (in_ms, out_ms, audio format) already exists, reuse it directly without running FFmpeg.
    {
        let store = state.store.lock();
        if let Some(existing) = store.project.media_assets.iter().find(|a| {
            if a.kind != "audio" {
                return false;
            }
            let is_on_disk = a.native_path
                .as_ref()
                .map(|p| Path::new(p).exists())
                .unwrap_or(false);
            if !is_on_disk {
                return false;
            }
            if let Some(probe) = &a.probe {
                if let Some(ef) = probe.get("extracted_from") {
                    let path_match = ef.get("source_path").and_then(|v| v.as_str()) == Some(&canonical_source);
                    let size_match = ef.get("source_size").and_then(|v| v.as_u64()) == Some(source_size);
                    let mtime_match = ef.get("source_mtime_ns").and_then(|v| v.as_u64()) == Some(mtime_ns);
                    let in_match = ef.get("in_ms").and_then(|v| v.as_f64()) == in_ms;
                    let out_match = ef.get("out_ms").and_then(|v| v.as_f64()) == out_ms;
                    return path_match && size_match && mtime_match && in_match && out_match;
                }
            }
            false
        }) {
            let path_str = existing.native_path.clone().unwrap_or_default();
            let size_bytes = std::fs::metadata(&path_str).map(|m| m.len()).unwrap_or(0);
            tracing::info!(
                target: "native_media",
                "audio extraction deduplicated: reusing asset {} ({})",
                existing.id,
                path_str
            );
            return Ok(ImportResult {
                id: existing.id.clone(),
                name: existing.name.clone(),
                source_name: existing.name.clone(),
                kind: "audio".to_string(),
                duration_ms: existing.duration,
                width: None,
                height: None,
                fps: None,
                rotation_deg: None,
                vfr: false,
                path: path_str,
                size_bytes,
                mime: "audio/wav".to_string(),
            });
        }
    }

    let ffmpeg = ner_decoder::find_ffmpeg().map_err(|e| format!("{e:#}"))?;
    let tmp_dir = std::env::temp_dir().join("octavius-audio-extract");
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("failed to create temp dir {}: {e:#}", tmp_dir.display()))?;

    let tmp_wav = tmp_dir.join(format!("{}.wav", uuid::Uuid::new_v4()));

    let mut cmd = std::process::Command::new(&ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-y");

    let has_in = in_ms.map(|v| v > 0.0).unwrap_or(false);
    let has_out = out_ms.map(|v| v > 0.0).unwrap_or(false);

    if has_in {
        let in_sec = in_ms.unwrap_or(0.0) / 1000.0;
        cmd.arg("-ss").arg(format!("{in_sec:.3}"));
    }
    if has_out {
        let out_sec = out_ms.unwrap_or(0.0) / 1000.0;
        cmd.arg("-to").arg(format!("{out_sec:.3}"));
    }

    cmd.arg("-i")
        .arg(&src_path)
        .arg("-vn")
        .arg("-c:a")
        .arg("pcm_s16le")
        .arg("-ar")
        .arg("48000")
        .arg("-ac")
        .arg("2")
        .arg(&tmp_wav);

    let status = cmd
        .status()
        .map_err(|e| format!("failed to spawn ffmpeg ({ffmpeg}): {e:#}"))?;

    if !status.success() {
        let _ = std::fs::remove_file(&tmp_wav);
        return Err(format!("ffmpeg audio extraction failed with exit code: {:?}", status.code()));
    }

    if state.import_cancel.load(Ordering::Acquire) {
        let _ = std::fs::remove_file(&tmp_wav);
        return Err("import cancelled before audio registration".to_string());
    }

    let stored = project_ingest_source(&state, &tmp_wav);
    let _ = std::fs::remove_file(&tmp_wav);
    let stored_asset = stored?;

    let result = import_stored_media_as(&state, &stored_asset, Some(&display_name))?;

    // Tag the created asset with its exact provenance fingerprint for collision-proof deduplication
    {
        let mut store = state.store.lock();
        if let Some(asset) = store.project.media_assets.iter_mut().find(|a| a.id == result.id) {
            asset.probe = Some(serde_json::json!({
                "extracted_from": {
                    "source_path": canonical_source,
                    "source_size": source_size,
                    "source_mtime_ns": mtime_ns,
                    "in_ms": in_ms,
                    "out_ms": out_ms,
                    "format": "pcm_s16le",
                    "sample_rate": 48000,
                    "channels": 2
                }
            }));
        }
    }

    Ok(result)
  })
    .await
    .map_err(|e| format!("audio-extract worker failed: {e}"))?
}

/// Commit one external media drop onto the timeline.
///
/// The native half of the web UI's `addFileToTimeline` gesture
/// (`store/upload-store.ts:211`): lane resolution (explicit target ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ lowest-end
/// lane ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ auto-created `V{n}`/`A{n}`), gap-fitted placement at the drop time,
/// clip insertion, first-video project settings, sequence-duration extension,
/// selection, and the playhead reveal ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â all collapsed into ONE undo entry by
/// `octavius_app::timeline_ops::commit_external_drop`.
///
/// Returns the committed clip/track plus the project snapshot the UI needs to
/// hydrate, so the caller never has to issue a second round trip.
#[tauri::command]
pub(crate) fn octavius_drop_media(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    intent: serde_json::Value,
) -> Result<DropMediaResult, String> {
    let intent: DropIntent =
        serde_json::from_value(intent).map_err(|e| format!("invalid drop intent: {e:#}"))?;
    let (outcome, before, after, changed) = {
        let mut store = state.store.lock();
        let before = store.revision();
        let outcome = octavius_app::timeline_ops::commit_external_drop(&mut store, &intent);
        let (after, changed) = revision_and_changed(&store);
        (outcome, before, after, changed)
    };
    // A content edit can change any frame, so drop all coverage ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â same rule as
    // `octavius_dispatch`. A rejected drop changed nothing, so it must NOT
    // flush the cache.
    if outcome.success {
        state.invalidate_render_caches();
    }
    if after != before {
        emit_project_changed(&app, after, changed);
    }
    let project = {
        let store = state.store.lock();
        serde_json::to_value(&store.project).map_err(|e| format!("{e:#}"))?
    };
    Ok(DropMediaResult {
        success: outcome.success,
        error: outcome.error,
        clip_id: outcome.clip_id,
        track_id: outcome.track_id,
        created_track: outcome.created_track,
        project,
    })
}

/// Return the project's media library as panel rows, newest first.
#[tauri::command]
pub(crate) fn octavius_get_media(state: State<'_, AppState>) -> Vec<MediaRowView> {
    let store = state.store.lock();
    media_rows(&store)
        .into_iter()
        .map(|r| MediaRowView {
            id: r.id,
            name: r.name,
            kind: r.kind,
            duration: r.duration,
            dimensions: r.dimensions,
            path: r.path,
            size: r.size,
            size_bytes: r.size_bytes,
        })
        .collect()
}

