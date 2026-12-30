//! Domain module: media.rs

use crate::*;
use std::io::Read;
use std::process::Stdio;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

/// Maximum time a media command will wait for the global `import_slot`.
///
/// The old unbounded `lock()` meant a single stalled job parked EVERY later
/// import until the frontend's 60 s hang guard fired with the misleading
/// "the shell may have reloaded mid-call" message (see the stuck-slot incident
/// in docs/70_ULTIMATE_STRESS_TEST/10_REPORTS/INTEGRATED_UI_VERIFICATION.md).
/// 45 s stays below that guard: a contended slot now produces an actionable
/// native error well before the bridge gives up. Waiting fails closed — no
/// project mutation has happened at this point.
const MEDIA_SLOT_WAIT: Duration = Duration::from_secs(45);

/// Hard wall-clock budget for the audio-extraction ffmpeg child.
///
/// ffprobe (`media_probe.rs::FFPROBE_TIMEOUT`) and thumbnails
/// (`media_thumb.rs::THUMBNAIL_TIMEOUT`) were already bounded at 10 s; audio
/// extraction was the one child waited on with a bare `.status()`, so a
/// stalled ffmpeg held the global media slot forever.
const AUDIO_EXTRACT_TIMEOUT: Duration = Duration::from_secs(30);

/// Acquire `slot` with a deadline instead of waiting forever.
///
/// `parking_lot::Mutex::try_lock` gives a non-blocking probe; the guard is
/// returned to the caller so the existing lock-scope behaviour is unchanged.
/// One helper serves both the heavy `import_slot` and (Item 2) the dedicated
/// `audio_extract_lane`; the bound and the fail-closed error are identical.
fn lock_bounded<'a>(
    slot: &'a parking_lot::Mutex<()>,
    budget: Duration,
    what: &str,
) -> Result<parking_lot::MutexGuard<'a, ()>, String> {
    let started = Instant::now();
    loop {
        if let Some(guard) = slot.try_lock() {
            return Ok(guard);
        }
        if started.elapsed() >= budget {
            return Err(format!(
                "media busy: {what} has held the slot for over {}s",
                budget.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Acquire the heavy copy/probe lane (all imports, blob finish, thumbnails).
fn lock_media_slot(
    state: &AppState,
    budget: Duration,
) -> Result<parking_lot::MutexGuard<'_, ()>, String> {
    lock_bounded(
        &state.import_slot,
        budget,
        "a media import or heavy operation",
    )
}

/// Acquire the dedicated bounded audio-extraction lane.
///
/// Item 2: this is a separate mutex from [`lock_media_slot`], so an audio
/// extraction no longer blocks an import (and vice versa). It is still a
/// mutex, so concurrent extractions remain bounded to one at a time.
pub(crate) fn lock_audio_lane(
    state: &AppState,
    budget: Duration,
) -> Result<parking_lot::MutexGuard<'_, ()>, String> {
    lock_bounded(&state.audio_extract_lane, budget, "an audio extraction")
}

/// Wait for a spawned ffmpeg child with a wall-clock deadline, draining stderr
/// on a helper thread so a chatty child cannot block on a full pipe. On
/// deadline or cancellation the child is killed and reaped before returning
/// the error, which releases the global media slot instead of leaking it.
/// Wedge bound for whole-file audio conversions (clipping/captions
/// wav extraction): decode-only ffmpeg runs far faster than realtime,
/// so 600s bounds a wedged child without constraining legitimate
/// long sources. Distinct from AUDIO_EXTRACT_TIMEOUT (30s), which
/// covers bounded-range extractions.
pub(crate) const AUDIO_CONVERSION_TIMEOUT: Duration = Duration::from_secs(600);

pub(crate) fn wait_child_bounded(
    child: &mut std::process::Child,
    stderr: Option<std::process::ChildStderr>,
    budget: Duration,
    cancel: Option<&dyn Fn() -> bool>,
    what: &str,
) -> Result<(std::process::ExitStatus, Vec<u8>), String> {
    // Item 4B hardening: tie the child to this process's lifetime. If the shell
    // is force-killed, Windows closes the job handle and terminates the child,
    // so an orphaned ffmpeg cannot keep writing an abandoned staging file.
    let _ = crate::process_lifecycle::assign_kill_on_close(child.id());
    let drain = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut handle) = stderr {
            let _ = handle.read_to_end(&mut buf);
        }
        buf
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let cancelled = cancel.map(|f| f()).unwrap_or(false);
                if cancelled || started.elapsed() >= budget {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = drain.join();
                    return Err(if cancelled {
                        format!("{what} cancelled")
                    } else {
                        format!("{what} timed out after {budget:?}")
                    });
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = drain.join();
                return Err(format!("{what} wait failed: {error:#}"));
            }
        }
    };
    Ok((status, drain.join().unwrap_or_default()))
}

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
    // Item 4B hardening: reclaim `.ingest-*` staging files abandoned by a
    // previous process that died mid-extraction. Handled cancel/failure already
    // clean up; this covers the hard-crash case. Swept across every project
    // under the root (a fresh launch may not reopen the crashed project), with
    // a pid-liveness guard so concurrent live extractions are never disturbed.
    crate::process_lifecycle::sweep_all_project_staging(&base);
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
    let cancel = || state.import_cancel.load(Ordering::Acquire);
    project_ingest_source_with_cancel(state, source, &cancel).map(|(asset, _timing)| asset)
}

/// [`project_ingest_source`] with an observational ingest timing record for
/// Stage A. The copy/hash/dedupe algorithm is unchanged.
pub(crate) fn project_ingest_source_timed(
    state: &AppState,
    source: &Path,
) -> Result<(octavius_app::asset_store::StoredAsset, octavius_app::asset_store::IngestTiming), String> {
    let cancel = || state.import_cancel.load(Ordering::Acquire);
    project_ingest_source_with_cancel(state, source, &cancel)
}

/// [`project_ingest_source_timed`] against an explicit cancellation token.
///
/// Item 2 runs audio extraction on its own lane, concurrently with a heavy
/// import, so the two must not share one global cancel flag. The import path
/// keeps `import_cancel`; audio extraction passes `audio_cancel`. Copy/hash/
/// dedupe behaviour is identical.
fn project_ingest_source_with_cancel(
    state: &AppState,
    source: &Path,
    cancel: &dyn Fn() -> bool,
) -> Result<(octavius_app::asset_store::StoredAsset, octavius_app::asset_store::IngestTiming), String> {
    if cancel() {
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
    if cancel() {
        return Err("import cancelled during ingest".to_string());
    }
    Ok((stored, timing))
}

/// Probe + register an already-stored file through the normal import path
/// and project the IPC result. Shared by file import and blob finish: both
/// end with the identical transactional `ADD_MEDIA_ASSET`.
#[allow(dead_code)]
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
    let cancel = || state.import_cancel.load(Ordering::Acquire);
    import_stored_media_as_with_cancel(state, stored, original_name, &cancel)
}

/// [`import_stored_media_as`] against an explicit cancellation token.
///
/// Item 2: audio extraction registers on its own lane and observes
/// `audio_cancel`, not `import_cancel`. Sharing one token let a newly started
/// import reset the flag mid-registration, which could both swallow a cancel
/// and cross-cancel the wrong operation.
pub(crate) fn import_stored_media_as_with_cancel(
    state: &AppState,
    stored: &octavius_app::asset_store::StoredAsset,
    original_name: Option<&str>,
    cancel: &dyn Fn() -> bool,
) -> Result<ImportResult, String> {
    import_stored_media_as_with_cancel_timed(state, stored, original_name, None, cancel, None)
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
    epoch: uuid::Uuid,
) -> Result<ImportResult, String> {
    let cancel = || state.import_cancel.load(Ordering::Acquire);
    import_stored_media_as_with_cancel_timed(state, stored, original_name, perf_ctx, &cancel, Some(epoch))
}

fn import_stored_media_as_with_cancel_timed(
    state: &AppState,
    stored: &octavius_app::asset_store::StoredAsset,
    original_name: Option<&str>,
    perf_ctx: Option<ImportPerfCtx>,
    cancel: &dyn Fn() -> bool,
    epoch: Option<uuid::Uuid>,
) -> Result<ImportResult, String> {
    let (prepared, timing) = octavius_app::media_ops::prepare_import_with_provenance_timed(
        &stored.path,
        None,
        Some(stored.hash.clone()),
        Some(cancel),
    )
    .map_err(|e| format!("{e:#}"))?;
    register_prepared_media(state, prepared, original_name, perf_ctx, timing.probe_us, None, epoch)
}

fn register_prepared_media(
    state: &AppState,
    prepared: octavius_app::media_ops::PreparedMediaImport,
    original_name: Option<&str>,
    perf_ctx: Option<ImportPerfCtx>,
    probe_us: u64,
    expected_project: Option<&str>,
    expected_epoch: Option<uuid::Uuid>,
) -> Result<ImportResult, String> {
    let ext = prepared.path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    // Cheap: reducer dispatch (+ display-name rename) under the lock.
    let (imported, commit_us) = {
        let commit_t0 = std::time::Instant::now();
        let mut store = state.store.lock();
        if expected_epoch.is_some_and(|epoch| epoch != store.epoch()) {
            return Err("The active project changed during media import".into());
        }
        if expected_project.is_some_and(|id| id != store.project.id.as_str()) {
            return Err("The active project changed during video import".into());
        }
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
        let total_us = ctx.total_t0.elapsed().as_micros() as u64;
        crate::preview_perf::record_import(ImportSample {
            dedupe_result: dedupe,
            under_contention: ctx.under_contention,
            bytes: ctx.ingest.bytes,
            slot_wait_us: ctx.slot_wait_us,
            hash_us: ctx.ingest.hash_us,
            copy_us: ctx.ingest.copy_us,
            probe_us,
            commit_us,
            total_us,
            ..Default::default()
        });
        tracing::info!(
            target: "media_import",
            bytes = ctx.ingest.bytes,
            slot_wait_us = ctx.slot_wait_us,
            under_contention = ctx.under_contention,
            copy_and_hash_us = ctx.ingest.copy_us,
            standalone_hash_us = ctx.ingest.hash_us,
            probe_us,
            commit_us,
            total_us,
            "import stage timings"
        );
    }
    state.invalidate_render_caches();
    // The asset IS registered at this point; a sync failure must not fail
    // the import (the native store and the UI would diverge — the UI would
    // drop the row that natively exists). Sync is retried on the next
    // project mutation; log and succeed.
    let sync_t0 = std::time::Instant::now();
    if let Err(error) = state.sync_project_assets() {
        tracing::warn!(target: "native_preview",
            error = %error,
            "project asset sync failed AFTER import registration — asset is registered, sync will retry on the next mutation");
    }
    tracing::info!(
        target: "media_import",
        sync_us = sync_t0.elapsed().as_micros() as u64,
        "project asset sync after registration"
    );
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
        storage_mode: imported.storage_mode.as_str().to_string(),
        content_hash: imported.hash.clone(),
    })
}

/// True when a picked file is a video that must be LINKED rather than copied.
///
/// The threshold is storage policy ([`LINKED_VIDEO_MIN_BYTES`]), NOT the blob
/// upload transport cap. Both are 2 GiB today; keeping the symbols separate is
/// the whole point of F3 step 1. F3 step 2 addition: this predicate now ONLY
/// decides copy-vs-link at import time. Authorization for already-registered
/// assets keys on the persisted `storage_mode` (`linked_authorized_paths`),
/// never on current size.
fn is_linked_video_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| octavius_media::class_for_extension(ext) == octavius_media::MediaClass::Video)
}

/// Pure size predicate for the storage-policy threshold. Split out so the
/// boundary can be tested without allocating 2 GiB sparse files on a nearly
/// full disk; `is_large_video` is exactly this AND the extension test.
fn is_linked_video_size(len: u64) -> bool {
    len >= LINKED_VIDEO_MIN_BYTES
}

fn is_large_video(path: &Path) -> bool {
    is_linked_video_extension(path)
        && path.metadata().is_ok_and(|meta| meta.is_file() && is_linked_video_size(meta.len()))
}

/// Pure allow-list for linked sources (F3 step 2): the exact external files
/// this project registered as `Linked` video. Authorization keys on the
/// PERSISTED storage mode — never on current file size — so a linked file
/// that shrinks below the import threshold keeps its access (the defect
/// this closes). Legacy assets reach here only after load/hydrate
/// materialization assigned them an explicit mode; unresolved (`None`) and
/// future (`Unknown(_)`) modes never qualify. Split out pure so T5b can
/// assert the allow-list without a Tauri `AppHandle`.
pub(crate) fn linked_authorized_paths(
    project: &octavius_core::model::Project,
) -> Vec<std::path::PathBuf> {
    project
        .media_assets
        .iter()
        .filter(|asset| {
            asset.kind == "video"
                && asset
                    .storage_mode
                    .as_ref()
                    .is_some_and(|mode| mode.is_linked())
        })
        .filter_map(|asset| asset.native_path.as_deref().map(str::trim))
        .filter(|path| !path.is_empty() && Path::new(path).is_absolute())
        .map(PathBuf::from)
        .collect()
}

/// Grant the Source Monitor access to the exact files previously registered
/// as linked in the project. The editor can decode linked media natively
/// without this scope.
pub(crate) fn allow_linked_video_sources(app: &tauri::AppHandle, project: &octavius_core::model::Project) {
    let scope = app.asset_protocol_scope();
    for path in linked_authorized_paths(project) {
        if let Err(error) = scope.allow_file(&path) {
            tracing::warn!(%error, "could not allow a linked video for source preview");
        }
    }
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
        let source = Path::new(&path);
        let (project_id, project_name, project_epoch, assets_base) = {
            let store = state.store.lock();
            (store.project.id.clone(), store.project.name.clone(), store.epoch(), state.assets_base.lock().clone())
        };
        let total_t0 = std::time::Instant::now();
        // Contention probe: a failed try_lock means a thumbnail/blob/audio job
        // (or another import) already holds the global media slot.
        let under_contention = state.import_slot.try_lock().is_none();
        let slot_t0 = std::time::Instant::now();
        // Instrumentation only: times WAIT vs HOLD on the shared slot. The
        // mutex, its budget and the lock scope are unchanged.
        let mut slot_timer =
            crate::media_slot_metrics::SlotTimer::begin(crate::media_slot_metrics::SlotOp::Import);
        let _slot = lock_media_slot(&state, MEDIA_SLOT_WAIT)?;
        slot_timer.acquired();
        let slot_wait_us = slot_t0.elapsed().as_micros() as u64;
        state.import_cancel.store(false, Ordering::Release);
        if is_large_video(source) {
            let source = std::path::absolute(source).map_err(|e| e.to_string())?;
            let cancel = || state.import_cancel.load(Ordering::Acquire);
            let (prepared, timing) = octavius_app::media_ops::prepare_linked_video_import(&source, Some(&cancel))
                .map_err(|e| format!("{e:#}"))?;
            app.asset_protocol_scope().allow_file(&source).map_err(|e| e.to_string())?;
            let ctx = ImportPerfCtx {
                ingest: octavius_app::asset_store::IngestTiming {
                    bytes: prepared.size_bytes,
                    ..Default::default()
                },
                slot_wait_us,
                under_contention,
                total_t0,
            };
            let result = register_prepared_media(&state, prepared, original_name.as_deref(), Some(ctx), timing.probe_us, Some(&project_id), Some(project_epoch))?;
            slot_timer.complete_ok();
            return Ok(result);
        }
        if state.import_cancel.load(Ordering::Acquire) {
            return Err("import cancelled before ingest".into());
        }
        // Keep filesystem ownership bound to the project captured before
        // waiting for the media slot, even if the active project changes.
        let (stored, ingest) = octavius_app::asset_store::ingest_media_file_as_timed(
            &assets_base, &project_id, &project_name, source, "",
        ).map_err(|error| error.to_string())?;
        if state.import_cancel.load(Ordering::Acquire) {
            return Err("import cancelled during ingest".into());
        }
        let ctx = ImportPerfCtx {
            ingest,
            slot_wait_us,
            under_contention,
            total_t0,
        };
        let result = import_stored_media_as_timed(&state, &stored, original_name.as_deref(), Some(ctx), project_epoch)?;
        slot_timer.complete_ok();
        Ok(result)
    })
    .await
    .map_err(|e| format!("import worker failed: {e}"))?
}

#[derive(serde::Serialize)]
pub(crate) struct PreparedRelinkResult {
    #[serde(flatten)]
    result: ImportResult,
    probe: Option<octavius_core::model::StoredMediaProbeV1>,
}

/// Prepare a relink without registering another asset or changing project state.
/// The caller commits the row, asset and clips together under its original fence.
#[tauri::command]
pub(crate) async fn octavius_prepare_relink_media(
    app: tauri::AppHandle,
    path: String,
    expected_epoch: uuid::Uuid,
) -> Result<PreparedRelinkResult, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<PreparedRelinkResult, String> {
        let state = app.state::<AppState>();
        let (id, name, base) = {
            let store = state.store.lock();
            if store.epoch() != expected_epoch {
                return Err("The active project changed before relinking".into());
            }
            (store.project.id.clone(), store.project.name.clone(), state.assets_base.lock().clone())
        };
        let source = Path::new(&path);
        let source_name = source.file_name().and_then(|s| s.to_str()).unwrap_or("Media").to_string();
        let _slot = lock_media_slot(&state, MEDIA_SLOT_WAIT)?;
        let prepared = if is_large_video(source) {
            let source = std::path::absolute(source).map_err(|e| e.to_string())?;
            let (prepared, _) = octavius_app::media_ops::prepare_linked_video_import(&source, None)
                .map_err(|e| format!("{e:#}"))?;
            app.asset_protocol_scope().allow_file(&source).map_err(|e| e.to_string())?;
            prepared
        } else {
            let (stored, _) = octavius_app::asset_store::ingest_media_file_as_timed(
                &base, &id, &name, source, "",
            ).map_err(|e| e.to_string())?;
            octavius_app::media_ops::prepare_import_with_provenance(
                &stored.path, None, Some(stored.hash.clone()), None,
            ).map_err(|e| format!("{e:#}"))?
        };
        if state.store.lock().epoch() != expected_epoch {
            return Err("The active project changed during relinking".into());
        }
        let ext = prepared.path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        let probe = prepared.probe.clone();
        Ok(PreparedRelinkResult { probe, result: ImportResult {
            id: prepared.id,
            name: source_name.clone(),
            source_name,
            kind: prepared.kind,
            duration_ms: prepared.duration_ms,
            width: prepared.width,
            height: prepared.height,
            fps: prepared.fps,
            rotation_deg: prepared.rotation_deg,
            vfr: prepared.vfr,
            path: prepared.path.to_string_lossy().into_owned(),
            size_bytes: prepared.size_bytes,
            mime: mime_for_extension(&ext).to_string(),
            storage_mode: prepared.storage_mode.as_str().to_string(),
            content_hash: prepared.hash,
        } })
    }).await.map_err(|e| format!("relink preparation failed: {e}"))?
}

/// Cancel the in-flight heavy media import (or thumbnail/audio-extract).
/// The cancellation is cooperative: stages that are already running (a
/// single `fs::copy`, one ffprobe wait iteration) finish their step, and
/// the pipeline fails fast at the next checkpoint with
/// "import cancelled". Nothing is registered into the project.
#[tauri::command]
pub(crate) fn octavius_cancel_import(state: State<'_, AppState>) {
    // Item 2: imports and audio extraction run on separate lanes and can now
    // overlap, so the user-facing "cancel the in-flight media work" gesture
    // must signal both tokens. Each operation observes only its own token, so
    // cancelling one never clears the other's request.
    state.import_cancel.store(true, Ordering::Release);
    state.audio_cancel.store(true, Ordering::Release);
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
    let (project_id, project_name, project_epoch, assets_base) = {
        let store = state.store.lock();
        (store.project.id.clone(), store.project.name.clone(), store.epoch(), state.assets_base.lock().clone())
    };
    state.blob_uploads.lock().insert(
        upload_id.clone(),
        BlobUpload {
            file_name,
            tmp_path,
            bytes_written: 0,
            project_id,
            project_name,
            project_epoch,
            assets_base,
        },
    );
    Ok(upload_id)
}

#[tauri::command]
pub(crate) fn octavius_ingest_blob_start(state: State<'_, AppState>, file_name: String) -> Result<String, String> {
    blob_upload_start(&state, file_name)
}

/// Pure boundary check for the blob UPLOAD transport cap.
///
/// Kept separate from `is_large_video` so the two 2 GiB values can be tested
/// independently. The message is byte-for-byte the one the chunk command has
/// always returned; only its placement changed.
fn checked_blob_total(upload_id: &str, bytes_written: u64, incoming: u64) -> Result<u64, String> {
    let total = bytes_written + incoming;
    if total > MAX_BLOB_UPLOAD_BYTES {
        return Err(format!(
            "blob upload {upload_id} would exceed the {MAX_BLOB_UPLOAD_BYTES} byte cap"
        ));
    }
    Ok(total)
}

/// Append decoded bytes to a migration upload (testable half of the chunk
/// command ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the base64 decode stays at the IPC boundary). Returns the total
/// bytes staged so far. Rejects past `MAX_BLOB_UPLOAD_BYTES` and unknown ids
/// loudly ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a half-written upload must never be finishable into a truncated
/// asset.
pub(crate) fn blob_upload_chunk(state: &AppState, upload_id: &str, bytes: &[u8]) -> Result<u64, String> {
    use std::io::Write;
    let statuses = state.blob_finish_status.lock();
    if statuses.contains_key(upload_id) {
        return Err(format!("blob upload already finishing or finished: {upload_id}"));
    }
    let mut uploads = state.blob_uploads.lock();
    let upload = uploads
        .get_mut(upload_id)
        .ok_or_else(|| format!("unknown blob upload: {upload_id}"))?;
    let total = checked_blob_total(upload_id, upload.bytes_written, bytes.len() as u64)?;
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
    let status = state.blob_finish_status.lock();
    if status.contains_key(upload_id) {
        return false;
    }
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
    if state.store.lock().epoch() != upload.project_epoch {
        let _ = std::fs::remove_file(&upload.tmp_path);
        return Err("The active project changed during media import".into());
    }
    // The staged file is already on disk, so hand it to the file-based ingest:
    // it hashes and copies through the filesystem in constant memory. Reading it
    // back into a `Vec<u8>` would undo the very chunking that got it here — a
    // 2 GiB clip would be pulled wholly into RAM just to be hashed.
    // The staging file is `<upload_id>.part`: pass the ORIGINAL filename so
    // the stored copy keeps a real extension (`<hash>.mp4`, not `<hash>.part`
    // with `mime=application/octet-stream`).
    let stored = octavius_app::asset_store::ingest_media_file_as(
        &upload.assets_base,
        &upload.project_id,
        &upload.project_name,
        &upload.tmp_path,
        &upload.file_name,
    )
    .map_err(|error| {
        let _ = std::fs::remove_file(&upload.tmp_path);
        error.to_string()
    })?;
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
    {
        let state = app.state::<AppState>();
        let mut statuses = state.blob_finish_status.lock();
        if statuses.contains_key(&upload_id) {
            return Err(format!("blob upload already finishing or finished: {upload_id}"));
        }
        if !state.blob_uploads.lock().contains_key(&upload_id) {
            return Err(format!("unknown blob upload: {upload_id}"));
        }
        if statuses.len() >= 64 {
            if let Some(id) = statuses.iter().find(|(_, status)| !matches!(status, crate::models::BlobFinishStatus::Running)).map(|(id, _)| id.clone()) {
                statuses.remove(&id);
            }
        }
        statuses.insert(upload_id.clone(), crate::models::BlobFinishStatus::Running);
    }
    let worker_id = upload_id.clone();
    let worker_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<ImportResult, String> {
        let app = worker_app;
        let upload_id = worker_id;
        let state = app.state::<AppState>();
        let mut slot_timer =
            crate::media_slot_metrics::SlotTimer::begin(crate::media_slot_metrics::SlotOp::BlobFinish);
        let _slot = lock_media_slot(&state, MEDIA_SLOT_WAIT)?;
        slot_timer.acquired();
        state.import_cancel.store(false, Ordering::Release);
        // `import_stored_media` registers the stored copy, so `result.path`
        // already names the project-owned file the caller must write into
        // `details.src`.
        let epoch = state.blob_uploads.lock().get(&upload_id)
            .map(|upload| upload.project_epoch)
            .ok_or_else(|| format!("unknown blob upload: {upload_id}"))?;
        let (stored, original_name) = blob_upload_finish(&state, &upload_id)?;
        // [media-debug] import diagnosis (terminal): staged bytes -> stored file.
        eprintln!(
            "[media-debug] ingest finish upload={upload_id} original={original_name:?} stored={}",
            stored.path.display()
        );
        let result = import_stored_media_as_timed(&state, &stored, Some(&original_name), None, epoch)?;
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
        slot_timer.complete_ok();
        Ok(result)
    })
    .await
    .map_err(|e| format!("import worker failed: {e}"))
    .and_then(|result| result);
    let state = app.state::<AppState>();
    if result.is_err() {
        if let Some(upload) = state.blob_uploads.lock().remove(&upload_id) {
            let _ = std::fs::remove_file(upload.tmp_path);
        }
    }
    let status = match &result {
        Ok(row) => crate::models::BlobFinishStatus::Completed { result: row.clone() },
        Err(error) => crate::models::BlobFinishStatus::Failed { error: error.clone() },
    };
    let mut statuses = state.blob_finish_status.lock();
    statuses.insert(upload_id.clone(), status);
    while statuses.values().filter(|entry| !matches!(entry, crate::models::BlobFinishStatus::Running)).count() > 64 {
        let expired = statuses.iter()
            .find(|(id, entry)| **id != upload_id && !matches!(entry, crate::models::BlobFinishStatus::Running))
            .map(|(id, _)| id.clone());
        if let Some(id) = expired { statuses.remove(&id); } else { break; }
    }
    result
}

#[tauri::command]
pub(crate) fn octavius_ingest_blob_status(
    state: State<'_, AppState>, upload_id: String,
) -> crate::models::BlobFinishStatus {
    state.blob_finish_status.lock().get(&upload_id).cloned()
        .unwrap_or(crate::models::BlobFinishStatus::Unknown)
}

/// Normalize the requested extraction window (Item 4A).
///
/// `None` end means "to the end of the source" (legacy, still supported for
/// open-ended callers). An explicitly empty or reversed window is a typed
/// error: ffmpeg would otherwise emit a zero-length WAV that still enters the
/// asset store. Non-finite values are rejected rather than formattable into
/// ffmpeg arguments. `Some(0)` start normalizes to `None` so identical byte
/// ranges share one dedupe fingerprint.
fn resolve_audio_extract_window(
    in_ms: Option<f64>,
    out_ms: Option<f64>,
) -> Result<(Option<f64>, Option<f64>), String> {
    let start = match in_ms {
        Some(v) if !v.is_finite() => {
            return Err(format!("audio extraction in_ms is not finite: {v}"))
        }
        Some(v) if v > 0.0 => Some(v),
        _ => None,
    };
    let end = match out_ms {
        Some(v) if !v.is_finite() => {
            return Err(format!("audio extraction out_ms is not finite: {v}"))
        }
        Some(v) => {
            let start_ms = start.unwrap_or(0.0);
            if v <= start_ms {
                return Err(format!(
                    "audio extraction range is empty: in_ms={start_ms:.3} out_ms={v:.3}"
                ));
            }
            Some(v)
        }
        None => None,
    };
    Ok((start, end))
}

/// Canonical milliseconds for the extraction window and its dedupe
/// fingerprint. The ffmpeg arguments are formatted with three decimals, so the
/// produced bytes are already quantised to milliseconds; canonicalising to the
/// same grid stops `60000` and `60000.0001` from cataloguing two byte-identical
/// extractions under different fingerprints.
fn canonical_audio_ms(value: Option<f64>) -> Option<f64> {
    value.map(|v| {
        let secs = v / 1000.0;
        format!("{secs:.3}")
            .parse::<f64>()
            .map(|s| s * 1000.0)
            .unwrap_or(v)
    })
}

/// Does a stored `extracted_from` fingerprint describe the same canonical
/// window as the requested one? Old assets stored fractional milliseconds
/// (`10033.333`); canonicalising both sides keeps those matching a request of
/// `10033` without rewriting every existing asset.
fn audio_fingerprint_matches(
    extracted_from: &serde_json::Value,
    in_ms: Option<f64>,
    out_ms: Option<f64>,
) -> bool {
    let eq = |stored: Option<f64>, requested: Option<f64>| {
        match (canonical_audio_ms(stored), canonical_audio_ms(requested)) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 0.5,
            _ => false,
        }
    };
    // A start of 0 and an open start mean the same thing: extract from the
    // beginning. Legacy assets stored `in_ms: 0.0`; the normalised request is
    // `None`, so both sides collapse to "no in-point".
    let start = |v: Option<f64>| canonical_audio_ms(v).filter(|x| *x > 0.0);
    start(extracted_from.get("in_ms").and_then(|v| v.as_f64())) == start(in_ms)
        && eq(
            extracted_from.get("out_ms").and_then(|v| v.as_f64()),
            out_ms,
        )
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
    // Item 4A: validate + normalize the window before taking any lock, so a
    // bad range fails fast and never queues behind an extraction.
    let (in_ms, out_ms) = resolve_audio_extract_window(in_ms, out_ms)?;
    // Item 4B (subtask): canonicalise to the ms grid ffmpeg actually encodes,
    // so the fingerprint and the produced bytes agree exactly.
    let in_ms = canonical_audio_ms(in_ms);
    let out_ms = canonical_audio_ms(out_ms);
    // Diagnostic A/B control: `OCTAVIUS_AUDIO_LANE=heavy` reproduces the
    // pre-Item-2 behaviour (audio extraction on the heavy copy/probe slot) in
    // the same binary. Production/default is the dedicated audio lane.
    let legacy_coupled = std::env::var("OCTAVIUS_AUDIO_LANE")
        .map(|v| v.eq_ignore_ascii_case("heavy"))
        .unwrap_or(false);
    let mut slot_timer = if legacy_coupled {
        crate::media_slot_metrics::SlotTimer::begin_on(
            crate::media_slot_metrics::SlotOp::AudioExtract,
            "heavy",
        )
    } else {
        crate::media_slot_metrics::SlotTimer::begin(crate::media_slot_metrics::SlotOp::AudioExtract)
    };
    // Item 2: the dedicated bounded audio lane, NOT the heavy copy/probe slot.
    // An import running on `import_slot` no longer waits for this encode, and
    // this encode no longer waits for an import.
    let _slot = if legacy_coupled {
        lock_media_slot(&state, MEDIA_SLOT_WAIT)?
    } else {
        lock_audio_lane(&state, MEDIA_SLOT_WAIT)?
    };
    slot_timer.acquired();
    // Own cancellation token: an overlapping import must not clear (or be
    // cleared by) this extraction's cancel request.
    state.audio_cancel.store(false, Ordering::Release);
    let assets_base = state.assets_base.lock().clone();
    let (project_id, project_name, project_epoch) = {
        let store = state.store.lock();
        (store.project.id.clone(), store.project.name.clone(), store.epoch())
    };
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
        if store.epoch() != project_epoch {
            return Err("The active project changed during audio extraction".into());
        }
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
                    let range_match = audio_fingerprint_matches(ef, in_ms, out_ms);
                    return path_match && size_match && mtime_match && range_match;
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
            slot_timer.complete_ok();
            return Ok(ImportResult {
                id: existing.id.clone(),
                name: existing.name.clone(),
                source_name: existing.name.clone(),
                kind: "audio".to_string(),
                duration_ms: existing.duration.map(|s| s * 1000.0),
                width: None,
                height: None,
                fps: None,
                rotation_deg: None,
                vfr: false,
                path: path_str,
                size_bytes,
                mime: "audio/wav".to_string(),
                storage_mode: existing
                    .storage_mode
                    .as_ref()
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_else(|| "managed".to_string()),
                content_hash: existing.content_hash.clone(),
            });
        }
    }

    let ffmpeg = ner_decoder::find_ffmpeg().map_err(|e| format!("{e:#}"))?;
    // Item 4B: ffmpeg writes straight into a project-asset staging file, so the
    // bytes are hashed and renamed in place instead of being written a second
    // time (temp file -> content-addressed copy). The staging name is unique
    // per operation and never a content-addressed name.
    let staging = octavius_app::asset_store::allocate_ingest_staging(
        &assets_base,
        &project_id,
        &project_name,
        "wav",
    )
    .map_err(|e| format!("cannot allocate audio staging: {e}"))?;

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

    let has_in = in_ms.is_some();
    let has_out = out_ms.is_some();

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
        .arg("-af")
        .arg(ner_decoder::AUDIO_TIMESTAMP_FILTER)
        .arg("-c:a")
        .arg("pcm_s16le")
        .arg("-ar")
        .arg("48000")
        .arg("-ac")
        .arg("2")
        .arg(&staging);

    // Spawn with a wall-clock deadline instead of a bare `.status()`. A stalled
    // child used to hold the global media slot forever, which made every later
    // import queue up until the frontend's 60 s guard fired. The bounded wait
    // kills and reaps the child, then cleans up the partial WAV before failing.
    let mut child = cmd
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("failed to spawn ffmpeg ({ffmpeg}): {e:#}"))?;
    let stderr = child.stderr.take();
    let cancel = || state.audio_cancel.load(Ordering::Acquire);
    let (status, stderr_bytes) = match wait_child_bounded(
        &mut child,
        stderr,
        AUDIO_EXTRACT_TIMEOUT,
        Some(&cancel),
        "ffmpeg audio extraction",
    ) {
        Ok(result) => result,
        Err(error) => {
            let _ = std::fs::remove_file(&staging);
            return Err(error);
        }
    };

    if !status.success() {
        let _ = std::fs::remove_file(&staging);
        return Err(format!(
            "ffmpeg audio extraction failed with exit code {:?}: {}",
            status.code(),
            String::from_utf8_lossy(&stderr_bytes)
        ));
    }

    if state.audio_cancel.load(Ordering::Acquire) {
        let _ = std::fs::remove_file(&staging);
        return Err("import cancelled before audio registration".to_string());
    }

    // Item 4B: hash the staged bytes and publish them in place. The publish
    // path is cancelled against this extraction's own token, not the import
    // token, so an overlapping import cannot abort it; every error path,
    // cancellation included, removes the staging file.
    let audio_cancel = || state.audio_cancel.load(Ordering::Acquire);
    let stored = octavius_app::asset_store::publish_staged_file_timed(
        &assets_base,
        &project_id,
        &project_name,
        &staging,
        &display_name,
        &audio_cancel,
    );
    let stored_asset = stored
        .map(|(asset, _timing)| asset)
        .map_err(|error| match error {
            octavius_app::asset_store::AssetStoreError::Cancelled => {
                "audio extraction cancelled during publication".to_string()
            }
            other => other.to_string(),
        })?;

    // Attach provenance before registration so the asset and fingerprint
    // enter the Store together, under the originating project epoch.
    let mut prepared = octavius_app::media_ops::prepare_import_with_provenance(
        &stored_asset.path, None, Some(stored_asset.hash.clone()), Some(&audio_cancel),
    ).map_err(|e| format!("{e:#}"))?;
    let probe = prepared.probe.as_mut().ok_or("audio extraction probe missing")?;
    probe.extra.insert("extracted_from".into(), serde_json::json!({
        "source_path": canonical_source,
        "source_size": source_size,
        "source_mtime_ns": mtime_ns,
        "in_ms": in_ms,
        "out_ms": out_ms,
        "format": "pcm_s16le",
        "sample_rate": 48000,
        "channels": 2
    }));
    let result = register_prepared_media(
        &state, prepared, Some(&display_name), None, 0, Some(&project_id), Some(project_epoch),
    )?;

    slot_timer.complete_ok();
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
    let (outcome, before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        let outcome = octavius_app::timeline_ops::commit_external_drop(&mut store, &intent);
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (outcome, before, after, changed, audio_revision)
    };
    // A content edit can change any frame, so drop all coverage ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â same rule as
    // `octavius_dispatch`. A rejected drop changed nothing, so it must NOT
    // flush the cache.
    if outcome.success {
        state.invalidate_render_caches();
    }
    if after != before {
        emit_project_changed(&app, after, changed, audio_revision);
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

/// Observational: shared-media-slot WAIT vs HOLD samples (p50/p95/max per op).
/// Instrumentation only — the slot's locking behavior is unchanged.
#[tauri::command]
pub(crate) fn octavius_media_slot_metrics() -> serde_json::Value {
    crate::media_slot_metrics::slot_report()
}

/// Observational: timeline-readiness milestones (local mutation, native mirror,
/// preview reveal, audio ready), promoted out of suppressed `console.debug`.
#[tauri::command]
pub(crate) fn octavius_timeline_metrics() -> serde_json::Value {
    crate::media_slot_metrics::timeline_report()
}

/// Record one timeline-readiness milestone from the webview. `stage` is a
/// stable label; `elapsed_ms` is the measured duration.
#[tauri::command]
pub(crate) fn octavius_record_timeline_metric(
    stage: String,
    elapsed_ms: f64,
    clip_id: Option<String>,
) {
    let elapsed_us = (elapsed_ms.max(0.0) * 1000.0).round() as u64;
    crate::media_slot_metrics::record_timeline(&stage, elapsed_us, clip_id.as_deref());
}

/// Clear both instrumentation rings (start of a measurement run).
#[tauri::command]
pub(crate) fn octavius_media_slot_metrics_reset() {
    crate::media_slot_metrics::reset();
}

/// F3 step 1: the two 2 GiB symbols must be referenced by the right paths.
///
/// `is_large_video` owns the copy/link decision (and, unchanged, linked-media
/// authorization); `checked_blob_total` owns the upload transport cap. These
/// tests pin both boundaries independently, including the `>=` vs `>`
/// asymmetry that existed before the split.
#[cfg(test)]
mod f3_step1_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn storage_policy_boundary_is_at_least_2_gib() {
        assert!(
            !is_linked_video_size(LINKED_VIDEO_MIN_BYTES - 1),
            "just below the policy must be copied"
        );
        assert!(
            is_linked_video_size(LINKED_VIDEO_MIN_BYTES),
            "exactly at the policy must be linked"
        );
        assert!(
            is_linked_video_size(LINKED_VIDEO_MIN_BYTES + 1),
            "above the policy must be linked"
        );
    }

    #[test]
    fn non_video_above_the_policy_is_not_linked_by_size() {
        // Size alone never links anything: the extension gate dominates at
        // any size, so no 2 GiB fixture is needed to prove that half.
        assert!(is_linked_video_extension(Path::new("raw.mp4")));
        assert!(!is_linked_video_extension(Path::new("raw.txt")));

        let video_above = is_linked_video_extension(Path::new("raw.mp4"))
            && is_linked_video_size(LINKED_VIDEO_MIN_BYTES + 1);
        let non_video_above = is_linked_video_extension(Path::new("raw.txt"))
            && is_linked_video_size(LINKED_VIDEO_MIN_BYTES + 1);
        assert!(video_above, "a video above the threshold is linked");
        assert!(!non_video_above, "a non-video is never linked by size");
    }

    #[test]
    fn both_constants_are_2_gib_in_step_one() {
        // Behaviour preservation: the split must not change today's numbers.
        assert_eq!(MAX_BLOB_UPLOAD_BYTES, 2 * 1024 * 1024 * 1024);
        assert_eq!(LINKED_VIDEO_MIN_BYTES, 2 * 1024 * 1024 * 1024);
        assert_eq!(MAX_BLOB_UPLOAD_BYTES, LINKED_VIDEO_MIN_BYTES);
    }

    #[test]
    fn blob_transport_cap_accepts_at_cap_and_rejects_above() {
        assert_eq!(
            checked_blob_total("upload-1", MAX_BLOB_UPLOAD_BYTES - 1, 1).unwrap(),
            MAX_BLOB_UPLOAD_BYTES,
            "exactly at the cap is accepted"
        );
        let error = checked_blob_total("upload-1", MAX_BLOB_UPLOAD_BYTES, 1).unwrap_err();
        assert!(
            error.contains("would exceed") && error.contains("upload-1"),
            "{error}"
        );
    }

    #[test]
    fn blob_chunk_rejects_an_unknown_upload_id() {
        let state = AppState::new();
        let error = blob_upload_chunk(&state, "no-such-upload", b"x").unwrap_err();
        assert!(error.contains("unknown blob upload"), "{error}");
    }
}

#[cfg(test)]
mod media_budget_tests {
    use super::*;

    #[test]
    fn media_slot_wait_is_bounded_and_reusable() {
        let state = AppState::new();
        let guard = state.import_slot.lock();

        let started = Instant::now();
        let blocked = lock_media_slot(&state, Duration::from_millis(120));
        let waited = started.elapsed();
        assert!(blocked.is_err(), "a held slot must fail with a typed error");
        assert!(
            waited >= Duration::from_millis(100) && waited < Duration::from_secs(2),
            "wait must honour its budget instead of blocking forever: {waited:?}"
        );

        drop(guard);
        assert!(
            lock_media_slot(&state, Duration::from_millis(120)).is_ok(),
            "the slot must be acquirable again after the holder releases it"
        );
    }

    #[test]
    fn audio_lane_is_bounded_and_independent_of_the_heavy_slot() {
        let state = AppState::new();

        // A held HEAVY slot must not block the audio lane...
        let heavy = state.import_slot.lock();
        assert!(
            lock_audio_lane(&state, Duration::from_millis(120)).is_ok(),
            "audio lane must not wait on the heavy import slot"
        );
        drop(heavy);

        // ...and a held AUDIO lane must not block the heavy slot.
        let audio = state.audio_extract_lane.lock();
        assert!(
            lock_media_slot(&state, Duration::from_millis(120)).is_ok(),
            "heavy slot must not wait on the audio lane"
        );

        // The audio lane is still bounded to one extraction at a time.
        let started = Instant::now();
        let blocked = lock_audio_lane(&state, Duration::from_millis(120));
        assert!(
            blocked.is_err(),
            "a held audio lane must fail with a typed error"
        );
        assert!(
            started.elapsed() >= Duration::from_millis(100)
                && started.elapsed() < Duration::from_secs(2),
            "audio-lane wait must honour its budget: {:?}",
            started.elapsed()
        );

        drop(audio);
        assert!(
            lock_audio_lane(&state, Duration::from_millis(120)).is_ok(),
            "the audio lane must be acquirable again after release"
        );
    }

    #[test]
    fn explicit_cancel_token_is_honoured_before_ingest() {
        // Item 2 routes audio extraction through its own cancellation token.
        // The helper must consult the closure it is given, not a global flag.
        let state = AppState::new();
        let dir = std::env::temp_dir().join(format!(
            "octavius-cancel-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let src = dir.join("src.bin");
        std::fs::write(&src, b"x").expect("write source");

        let cancel = || true;
        let err = project_ingest_source_with_cancel(&state, &src, &cancel)
            .expect_err("a cancelled token must abort before ingest");
        assert!(err.contains("cancelled before ingest"), "{err}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bounded_child_wait_kills_a_stalled_process() {
        let mut command = if cfg!(windows) {
            let mut command = std::process::Command::new("powershell.exe");
            command.args(["-NoProfile", "-NonInteractive", "-Command", "Start-Sleep -Seconds 20"]);
            command
        } else {
            let mut command = std::process::Command::new("sh");
            command.args(["-c", "sleep 20"]);
            command
        };
        let mut child = command
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn a long-running child for the deadline test");
        let stderr = child.stderr.take();

        let started = Instant::now();
        let result = wait_child_bounded(
            &mut child,
            stderr,
            Duration::from_millis(150),
            None,
            "test child",
        );
        let elapsed = started.elapsed();
        assert!(result.is_err(), "a stalled child must fail, not block");
        assert!(
            elapsed < Duration::from_secs(2),
            "the stalled child must be killed and reaped promptly: {elapsed:?}"
        );
    }

    #[test]
    fn audio_extract_window_normalizes_and_rejects_empty_ranges() {
        // Explicit open range stays open.
        assert_eq!(resolve_audio_extract_window(None, None).unwrap(), (None, None));
        // A bounded range is preserved.
        assert_eq!(
            resolve_audio_extract_window(Some(5000.0), Some(10_000.0)).unwrap(),
            (Some(5000.0), Some(10_000.0))
        );
        // A zero start is normalized to "from the beginning" so byte-identical
        // extractions share one dedupe fingerprint.
        assert_eq!(
            resolve_audio_extract_window(Some(0.0), Some(10_000.0)).unwrap(),
            (None, Some(10_000.0))
        );
        // Open end with an in-point is the supported open-ended form.
        assert_eq!(
            resolve_audio_extract_window(Some(2000.0), None).unwrap(),
            (Some(2000.0), None)
        );

        // Empty / reversed windows are refused, not silently turned into a
        // zero-length WAV that still enters the asset store.
        assert!(resolve_audio_extract_window(Some(10_000.0), Some(10_000.0)).is_err());
        assert!(resolve_audio_extract_window(Some(10_000.0), Some(5000.0)).is_err());
        assert!(resolve_audio_extract_window(None, Some(0.0)).is_err());
        // Non-finite values never reach an ffmpeg argument.
        assert!(resolve_audio_extract_window(Some(f64::NAN), None).is_err());
        assert!(resolve_audio_extract_window(None, Some(f64::INFINITY)).is_err());
    }

    #[test]
    fn canonical_audio_ms_collapses_float_noise_but_not_real_differences() {
        assert_eq!(canonical_audio_ms(Some(60000.0)), Some(60000.0));
        assert_eq!(canonical_audio_ms(Some(60000.0001)), Some(60000.0));
        assert_eq!(canonical_audio_ms(Some(0.0)), Some(0.0));
        assert_eq!(canonical_audio_ms(None), None);
        assert_eq!(canonical_audio_ms(Some(10033.3333)), Some(10033.0));
        // A difference ffmpeg's 3-decimal formatting actually preserves must
        // stay distinct, or dedupe would return the wrong bytes.
        assert_ne!(
            canonical_audio_ms(Some(10033.4)),
            canonical_audio_ms(Some(10033.6))
        );
    }

    #[test]
    fn fingerprint_matching_is_canonical_and_none_aware() {
        // Old assets stored fractional milliseconds; they must keep matching a
        // canonical request of the same interval.
        let ef = serde_json::json!({ "in_ms": 10000.0, "out_ms": 20033.333 });
        assert!(audio_fingerprint_matches(&ef, Some(10000.0), Some(20033.0)));
        assert!(audio_fingerprint_matches(&ef, Some(10000.0), Some(20033.3333)));
        assert!(!audio_fingerprint_matches(&ef, None, Some(20033.0)));
        assert!(!audio_fingerprint_matches(&ef, Some(9999.0), Some(20033.0)));
        // Open-ended requests match only other open-ended requests.
        let open = serde_json::json!({ "in_ms": null, "out_ms": null });
        assert!(audio_fingerprint_matches(&open, None, None));
        let bounded_open_start = serde_json::json!({ "in_ms": 0.0, "out_ms": 1000.0 });
        assert!(!audio_fingerprint_matches(&bounded_open_start, None, None));
        // A legacy full-source fingerprint stored `in_ms: 0.0`; it must keep
        // matching an open-start request instead of forcing a re-extraction.
        let legacy_full = serde_json::json!({ "in_ms": 0.0, "out_ms": 662883.265 });
        assert!(audio_fingerprint_matches(&legacy_full, None, Some(662883.0)));
        assert!(!audio_fingerprint_matches(&legacy_full, Some(60000.0), Some(662883.0)));
    }
}

