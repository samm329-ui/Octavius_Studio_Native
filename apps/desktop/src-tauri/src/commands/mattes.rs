//! Domain module: mattes.rs — browser → native matte delivery.
//!
//! The browser owns rotoscope mattes in IndexedDB. Export renders from native
//! project state, so the frames must exist as files before the worker starts.
//! These commands are the write half of that bridge:
//!
//! ```text
//! begin  → staging id + expected frame byte size
//! append → one frame (base64, exact byte length enforced)
//! finish → atomic, immutable publish under <project assets>/mattes
//! abort  → discard the transfer's temp directory
//! ```
//!
//! Source data in IndexedDB is never read, moved or deleted here.
//!
//! Safety rules (all enforced by `ner_mask_intel::MatteSetStager`):
//! - the transfer declares every timestamp the exporter will request;
//! - frames must arrive exactly once with the contractual size;
//! - the manifest is written last, so a crash is never visible as complete;
//! - an existing published version is verified and reused, never rewritten.

use crate::*;
use std::collections::HashMap;
use std::time::Duration;

use ner_mask_intel::{MatteFormat, MatteSetSpec, MatteSetStager};

/// Upper bound for one base64 frame payload (R16 2048² ≈ 8 MiB); analysis
/// resolution mattes are far smaller. The stager still enforces the exact size.
const MAX_MATTE_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Transfers older than this are debris from a crashed session. Swept on the
/// next `begin`; never touches published versions.
const STAGING_SWEEP_AGE: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) struct MatteStagingSession {
    stager: MatteSetStager,
    /// Captured at begin: finish publishes into the project that started the
    /// transfer, even if the editor switches projects mid-transfer.
    asset_root: PathBuf,
}

#[derive(Serialize)]
pub struct MatteStageBegin {
    pub staging_id: String,
    pub set_id: String,
    pub version: u32,
    pub frame_bytes: usize,
}

#[derive(Debug, Serialize)]
pub struct MatteStageFinished {
    pub set_id: String,
    pub version: u32,
    pub frame_count: u32,
    pub dir: String,
}

fn staging_temp_root() -> PathBuf { std::env::temp_dir().join("octavius-matte-staging") }
fn matte_root(assets_dir: &Path) -> PathBuf { assets_dir.join("mattes") }

fn parse_format(raw: Option<&str>) -> Result<MatteFormat, String> {
    match raw {
        None | Some("") => Ok(MatteFormat::R8Unorm),
        Some(value) => MatteFormat::from_wire(value).ok_or_else(|| format!("unknown matte format '{value}'")),
    }
}

pub(crate) fn matte_asset_root(base: &Path, project_id: &str, project_name: &str) -> Result<PathBuf, String> {
    let assets = octavius_app::asset_store::project_assets_dir(base, project_id, project_name)
        .map_err(|e| e.to_string())?;
    Ok(matte_root(&assets))
}

pub(crate) fn matte_stage_begin(
    state: &AppState,
    set_id: String,
    version: u32,
    width: u32,
    height: u32,
    format: Option<String>,
    fps: f64,
    total_frames: u32,
    expected_pts_us: Vec<i64>,
) -> Result<MatteStageBegin, String> {
    let format = parse_format(format.as_deref())?;
    let asset_root = {
        let assets_dir = state.sync_project_assets()?;
        matte_root(&assets_dir)
    };
    let temp_root = staging_temp_root();
    std::fs::create_dir_all(&temp_root)
        .map_err(|error| format!("create matte staging {}: {error}", temp_root.display()))?;
    // Best-effort debris cleanup: crash leftovers must not accumulate, but a
    // sweep failure must not block a legitimate transfer.
    let _ = ner_mask_intel::sweep_stale_staging(&temp_root, STAGING_SWEEP_AGE);

    let staging_id = uuid::Uuid::new_v4().to_string();
    let spec = MatteSetSpec {
        set_id: set_id.clone(),
        version,
        width,
        height,
        format,
        fps,
        total_frames,
        expected_pts_us,
    };
    let frame_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(format.bytes_per_px()))
        .ok_or_else(|| "matte frame size overflow".to_string())?;
    let stager = MatteSetStager::begin(&temp_root, &staging_id, spec).map_err(|e| e.to_string())?;
    state.matte_staging.lock().insert(
        staging_id.clone(),
        MatteStagingSession {
            stager,
            asset_root,
        },
    );
    Ok(MatteStageBegin {
        staging_id,
        set_id,
        version,
        frame_bytes,
    })
}

pub(crate) fn matte_stage_append(
    state: &AppState,
    staging_id: &str,
    pts_us: i64,
    bytes: &[u8],
) -> Result<usize, String> {
    if bytes.len() > MAX_MATTE_FRAME_BYTES {
        return Err(format!(
            "matte frame at {pts_us}us is {} bytes, above the {MAX_MATTE_FRAME_BYTES} byte cap",
            bytes.len()
        ));
    }
    let mut sessions = state.matte_staging.lock();
    let session = sessions
        .get_mut(staging_id)
        .ok_or_else(|| format!("unknown matte staging session: {staging_id}"))?;
    session
        .stager
        .append(pts_us, bytes)
        .map_err(|e| e.to_string())?;
    Ok(session.stager.frames_written())
}

pub(crate) fn matte_stage_finish(
    state: &AppState,
    staging_id: &str,
) -> Result<MatteStageFinished, String> {
    let session = state
        .matte_staging
        .lock()
        .remove(staging_id)
        .ok_or_else(|| format!("unknown matte staging session: {staging_id}"))?;
    let staged = session
        .stager
        .finish(&session.asset_root)
        .map_err(|e| e.to_string())?;
    Ok(MatteStageFinished {
        set_id: staged.set_id,
        version: staged.version,
        frame_count: staged.frame_count,
        dir: staged.dir.to_string_lossy().into_owned(),
    })
}

pub(crate) fn matte_stage_abort(state: &AppState, staging_id: &str) -> bool {
    match state.matte_staging.lock().remove(staging_id) {
        Some(session) => {
            session.stager.abort();
            true
        }
        None => false,
    }
}

/// Every `set_id → version` a project's clips reference. A matte reference
/// without a version is a contract violation and fails the job: silently
/// guessing a version could render last week's matte.
pub(crate) fn collect_matte_versions(
    project: &octavius_core::model::Project,
) -> Result<HashMap<String, u32>, String> {
    let mut out = HashMap::new();
    for clip in project.clips.values() {
        if let Some(set_id) = clip
            .rotoscope_matte_set_id
            .as_deref()
            .filter(|id| !id.is_empty())
        {
            let version = clip
                .rotoscope_matte_version
                .and_then(|value| u32::try_from(value).ok())
                .ok_or_else(|| {
                    format!(
                        "clip '{}' references matte set '{set_id}' without a usable matte version",
                        clip.id
                    )
                })?;
            record_version(&mut out, set_id, version, &format!("clip '{}'", clip.id))?;
        }
        record_mask_bag(&mut out, clip.details.get("masks"), &format!("clip '{}'", clip.id))?;
        for effect in &clip.applied_effects {
            record_mask_bag(
                &mut out,
                effect.params.get("effectMasks"),
                &format!("clip '{}' effect '{}'", clip.id, effect.id),
            )?;
        }
    }
    Ok(out)
}

fn record_mask_bag(
    out: &mut HashMap<String, u32>,
    bag: Option<&serde_json::Value>,
    owner: &str,
) -> Result<(), String> {
    let Some(masks) = bag
        .and_then(|value| value.get("masks"))
        .and_then(|value| value.as_array())
    else {
        return Ok(());
    };
    for mask in masks {
        let Some(set_id) = mask
            .get("matteSetId")
            .and_then(|value| value.as_str())
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        let version = mask
            .get("matteVersion")
            .and_then(|value| value.as_u64())
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| {
                format!("{owner} mask references matte set '{set_id}' without a matte version")
            })?;
        record_version(out, set_id, version, owner)?;
    }
    Ok(())
}

fn record_version(
    out: &mut HashMap<String, u32>,
    set_id: &str,
    version: u32,
    owner: &str,
) -> Result<(), String> {
    match out.get(set_id) {
        Some(&existing) if existing != version => Err(format!(
            "{owner} references matte set '{set_id}' v{version}, but the project already \
             references v{existing} — one set cannot have two versions in one export"
        )),
        _ => {
            out.insert(set_id.to_string(), version);
            Ok(())
        }
    }
}

/// Filesystem provider for one claimed project snapshot. `None` when the
/// project has no matte references, so geometry-only projects pay nothing.
pub(crate) fn provider_for_project(
    base: &Path,
    project: &octavius_core::model::Project,
) -> Result<Option<std::sync::Arc<dyn ner_mask_intel::MatteFrameProvider>>, String> {
    provider_for_project_with_cache(base, project, None)
}

/// Same as [`provider_for_project`], optionally attaching a shared application
/// [`ner_mask_intel::MatteCache`] so preview rendering, invalidation commands,
/// and pressure reclamation operate on one authoritative cache instance.
pub(crate) fn provider_for_project_with_cache(
    base: &Path,
    project: &octavius_core::model::Project,
    shared_cache: Option<std::sync::Arc<std::sync::Mutex<ner_mask_intel::MatteCache>>>,
) -> Result<Option<std::sync::Arc<dyn ner_mask_intel::MatteFrameProvider>>, String> {
    let versions = collect_matte_versions(project)?;
    if versions.is_empty() {
        return Ok(None);
    }
    let root = matte_asset_root(base, &project.id, &project.name)?;
    let mut verified = HashMap::new();
    for (set_id, version) in versions {
        let manifest_path = root.join(&set_id).join(format!("v{version}")).join("manifest.json");
        if manifest_path.exists() {
            verified.insert(set_id, version);
        } else {
            eprintln!("[mattes] skipping unverified matte set '{set_id}' v{version} (manifest not staged on disk)");
        }
    }
    if verified.is_empty() {
        return Ok(None);
    }
    let mut provider = ner_mask_intel::DirectoryMatteProvider::new(root, verified);
    if let Some(cache) = shared_cache {
        provider = provider.with_shared_cache(cache);
    }
    Ok(Some(std::sync::Arc::new(provider)))
}

/// Preview's half of the same delivery bridge: rebuild the matte provider
/// from the CURRENT project's references and install it so the native preview
/// resolves matte masks exactly like export does.
///
/// Called after a set publishes (`matte_stage_finish`), around project
/// replacement, and by the UI's explicit sync. `force` rebuilds even when the
/// reference signature is unchanged — right after staging, the FILES are new
/// while the references are not.
pub(crate) fn sync_preview_matte(state: &AppState, force: bool) -> Result<bool, String> {
    let signature = preview_matte_signature(state)?;
    if !force && state.preview_matte_is_current(&signature) {
        return Ok(false);
    }
    let (project, base) = {
        let store = state.store.lock();
        (store.project.clone(), state.assets_base.lock().clone())
    };
    let provider =
        provider_for_project_with_cache(&base, &project, Some(std::sync::Arc::clone(&state.matte_cache)))?;
    let installed = if force {
        // Forced refresh means staged bytes or timestamp layout may have changed
        // under the same `set_id@version` signature. Invalidate only the matte
        // sets referenced by this project (preserving unrelated cached sets),
        // unconditionally replace the provider (so cached SetLayout refreshes),
        // and invalidate dependent render caches.
        let versions = collect_matte_versions(&project)?;
        {
            let mut cache = state
                .matte_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            for set_id in versions.keys() {
                cache.invalidate_mask(set_id);
            }
        }
        state.replace_preview_matte(signature, provider);
        true
    } else {
        state.set_preview_matte(signature, provider)
    };
    if installed {
        // Cached pixels were rendered without (or against a stale) matte set.
        state.invalidate_render_caches();
    }
    Ok(installed)
}

/// `project id` + sorted `set@version` pairs — the identity of what preview
/// must resolve. A project with no matte references signs as the project id
/// alone, so switching projects always re-seats.
fn preview_matte_signature(state: &AppState) -> Result<String, String> {
    let store = state.store.lock();
    let versions = collect_matte_versions(&store.project)?;
    let mut pairs: Vec<(&String, &u32)> = versions.iter().collect();
    pairs.sort();
    let mut signature = store.project.id.clone();
    for (set_id, version) in pairs {
        signature.push_str(&format!("#{set_id}@{version}"));
    }
    Ok(signature)
}

#[tauri::command]
pub(crate) fn octavius_matte_stage_begin(
    state: State<'_, AppState>,
    set_id: String,
    version: u32,
    width: u32,
    height: u32,
    format: Option<String>,
    fps: f64,
    total_frames: u32,
    expected_pts_us: Vec<i64>,
) -> Result<MatteStageBegin, String> {
    matte_stage_begin(&state, set_id, version, width, height, format, fps, total_frames, expected_pts_us)
}

#[tauri::command]
pub(crate) fn octavius_matte_stage_append(
    state: State<'_, AppState>,
    staging_id: String,
    pts_us: i64,
    data_base64: String,
) -> Result<usize, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data_base64.as_bytes())
        .map_err(|e| format!("decode matte frame for {staging_id}: {e}"))?;
    matte_stage_append(&state, &staging_id, pts_us, &bytes)
}

#[tauri::command]
pub(crate) fn octavius_matte_stage_finish(
    state: State<'_, AppState>,
    staging_id: String,
) -> Result<MatteStageFinished, String> {
    let finished = matte_stage_finish(&state, &staging_id)?;
    sync_preview_matte(&state, true)?;
    Ok(finished)
}

#[tauri::command]
pub(crate) fn octavius_matte_preview_sync(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<bool, String> {
    sync_preview_matte(&state, force.unwrap_or(false))
}

#[tauri::command]
pub(crate) fn octavius_matte_stage_abort(
    state: State<'_, AppState>,
    staging_id: String,
) -> Result<bool, String> {
    Ok(matte_stage_abort(&state, &staging_id))
}
