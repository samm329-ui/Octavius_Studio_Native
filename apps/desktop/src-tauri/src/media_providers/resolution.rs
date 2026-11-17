use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use octavius_core::model::{Clip, MediaAsset, Project};
use parking_lot::Mutex;
use super::*;

// ---------------------------------------------------------------------------
// Project-scoped asset resolution
// ---------------------------------------------------------------------------

/// Why a clip's media could not be resolved INSIDE the project being edited.
///
/// A file on disk is only meaningful RELATIVE TO A PROJECT: two projects can
/// hold the same physical media under different asset records, and a clip
/// whose stored path points into ANOTHER project's assets directory must
/// never be opened as if it were this project's media. That mistake is what
/// made a waveform show another project's audio — or go silent while the
/// mixer played a different file.
///
/// These errors are the EXPLICIT refusal that replaces the old silent
/// behaviour. Every variant carries the clip id, the asset id and the project
/// id, so a refusal is attributable instead of merely "black".
///
/// The `path` / `assets_dir` fields carry a NAME, never a full absolute path:
/// an error message is a log line, and a log line must not carry a user's
/// directory tree.
#[derive(Debug, thiserror::Error)]
pub enum AssetResolutionError {
    /// The clip names an asset this project does not know.
    #[error(
        "clip {clip_id} references asset {asset_id}, which is not registered in project {project_id}"
    )]
    AssetNotFoundInProject {
        clip_id: String,
        asset_id: String,
        project_id: String,
    },
    /// The asset's file is not inside this project's assets directory.
    #[error(
        "clip {clip_id} references asset {asset_id}, whose file {path} is outside project {project_id}'s assets dir"
    )]
    AssetPathMismatch {
        clip_id: String,
        asset_id: String,
        project_id: String,
        /// The file NAME only — never the full user path.
        path: String,
        /// The assets dir's NAME only — never the full user path.
        assets_dir: String,
    },
    /// The clip's asset reference names no file: the clip carries no
    /// reference at all, or the record it names stores no path.
    #[error("clip {clip_id} has no asset reference (project {project_id})")]
    MissingAssetReference { clip_id: String, project_id: String },
    /// The reference names no readable file.
    #[error("clip {clip_id} references {reference}, which does not name a readable file")]
    SourceNotReadable {
        clip_id: String,
        /// The reference, redacted: an absolute path becomes its file NAME.
        reference: String,
    },
    /// The file IS in scope, but it could not be opened as media.
    #[error("clip {clip_id} references {path}, which could not be opened as media: {reason}")]
    MediaOpenFailed {
        clip_id: String,
        /// The file NAME only — never the full user path.
        path: String,
        reason: String,
    },
}

/// The asset id reported for a clip that names no asset at all.
pub(crate) const NO_ASSET_ID: &str = "unregistered";

/// The clip id reported when no clip in the project owns the reference.
pub(crate) const NO_CLIP_ID: &str = "unknown";

/// The file NAME of a path — the redacted form used in error text.
///
/// A full absolute path is a user's directory tree; an error message is a log
/// line, so only the name travels.
pub(crate) fn redacted_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "<unnamed>".to_string())
}

/// The redacted form of a media reference.
///
/// An absolute path becomes its file NAME (a user path must not travel in an
/// error message), while a URL or a bare file name keeps its shape: a
/// `blob:` reference is exactly the diagnostic that matters, and it names no
/// directory.
fn redacted_reference(reference: &str) -> String {
    let trimmed = reference.trim();
    let path = Path::new(trimmed);
    if path.is_absolute() {
        redacted_name(path)
    } else {
        trimmed.to_string()
    }
}

/// The asset identity a clip carries: its `assetId`, or the content-addressed
/// `assetRef` in its details.
fn clip_asset_reference(clip: &Clip) -> Option<String> {
    clip.asset_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| {
            clip.details
                .get("assetRef")
                .and_then(|value| value.as_str())
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
        })
}

/// The absolute path a clip stored for its media, if it carries one.
fn clip_native_path(clip: &Clip) -> Option<&str> {
    clip.details
        .get("nativePath")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

/// The project's OWN record for an asset id (or content-addressed ref).
///
/// "Registered for THIS project" is the whole scope check: the record lives
/// in the project being edited, so its file belongs to that project.
pub(crate) fn registered_asset<'a>(project: &'a Project, reference: &str) -> Option<&'a MediaAsset> {
    project.media_assets.iter().find(|asset| {
        asset.id == reference
            || asset
                .asset_ref
                .as_deref()
                .map(str::trim)
                .is_some_and(|value| value == reference)
    })
}

/// Resolve one clip's media to a real file INSIDE the project being edited.
///
/// The order IS the scope rule:
///
/// 1. **The clip's asset identity wins.** A clip that names an asset is
///    resolved through THIS project's record for that asset, and that record
///    must exist: a clip whose asset id belongs to another project is refused
///    ([`AssetResolutionError::AssetNotFoundInProject`]), never resolved
///    through whatever path the clip happens to carry.
/// 2. **The stored path is the fallback**, and only for a clip that names no
///    asset. That path must live inside the project's assets directory
///    ([`AssetResolutionError::AssetPathMismatch`]) — a path pointing into
///    another project is refused, never opened and never silently replaced by
///    a same-named file.
/// 3. **A clip with no project asset at all** keeps the historical
///    interpretation: its `src` is resolved by the shared resolver
///    ([`octavius_media::resolve_media_source`]), which knows the asset-protocol
///    round trip. Such a clip carries no project identity, so there is no
///    project scope to check.
pub fn resolve_clip_asset_in_project(
    project: &Project,
    clip: &Clip,
    assets_dir: &Path,
) -> Result<PathBuf, AssetResolutionError> {
    let project_id = project.id.as_str();
    let reference = clip_asset_reference(clip);

    if let Some(reference) = reference.as_deref() {
        let asset = match registered_asset(project, reference) {
            Some(asset) => asset,
            None => {
                // The registry lost this row — a restore that dropped it, a
                // re-import under a new id, a project swap — but the clip's
                // OWN stored path may still name a file this project owns.
                //
                // The project scope is a CONTAINMENT check, not a
                // referential-integrity check: a path that canonicalises
                // inside the assets dir IS this project's file, whoever
                // registered it. So a clip whose asset record went missing
                // can still be served from its own path instead of being
                // bricked forever with a "clip not shown" frame.
                //
                // The cross-project guarantee is untouched: a path that
                // escapes the assets dir is still refused, exactly as above.
                if let Some(path) = project_owned_fallback_path(clip, assets_dir) {
                    // A REPAIR IS A PERSISTENT CONDITION, not an event. The
                    // clip keeps naming an id the project does not have
                    // until the project is edited, so reporting it on every
                    // render request floods the terminal (two clips × thirty
                    // requests a second) and buries the lines that matter.
                    // One line a minute per clip is the honest report; the
                    // repair itself still runs every time.
                    if !repair_reported_recently(project_id, clip.id.as_str(), reference) {
                        tracing::warn!(
                            target: "native_preview",
                            clip_id = clip.id.as_str(),
                            asset_id = reference,
                            reason = "the media asset record is missing; resolved through the clip's project-owned path",
                            "clip media asset record missing",
                        );
                    }
                    return Ok(path);
                }
                return Err(AssetResolutionError::AssetNotFoundInProject {
                    clip_id: clip.id.clone(),
                    asset_id: reference.to_string(),
                    project_id: project_id.to_string(),
                });
            }
        };
        if let Some(native_path) = asset
            .native_path
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            // The record is this project's own registration, so its file IS
            // this project's file. No path substitution happens here: the
            // record is the authority, not the clip's stale absolute path.
            //
            // A stored path is absolute. A relative one could only be
            // resolved against the process working directory — exactly the
            // "resolve against the wrong base" failure the project scope
            // exists to prevent — so it is refused rather than guessed at.
            if !Path::new(native_path).is_absolute() {
                return Err(AssetResolutionError::AssetPathMismatch {
                    clip_id: clip.id.clone(),
                    asset_id: reference.to_string(),
                    project_id: project_id.to_string(),
                    path: redacted_name(Path::new(native_path)),
                    assets_dir: redacted_name(assets_dir),
                });
            }
            return Ok(PathBuf::from(native_path));
        }
        // The record names no file (a web-authored asset carries no native
        // path). The clip's own stored path is then the only reference, and
        // it is containment-checked like any other.
    }

    if let Some(native_path) = clip_native_path(clip) {
        // A path that names NO file is a different problem from a path that
        // names a file in ANOTHER project, and the two must not be reported
        // as one.
        if !Path::new(native_path).is_file() {
            return Err(AssetResolutionError::SourceNotReadable {
                clip_id: clip.id.clone(),
                reference: redacted_name(Path::new(native_path)),
            });
        }
        // `contain_native_asset` canonicalizes and requires the file to live
        // inside the project's assets dir. A path that escapes is refused.
        return octavius_media::contain_native_asset(native_path, assets_dir).map_err(|_| {
            AssetResolutionError::AssetPathMismatch {
                clip_id: clip.id.clone(),
                asset_id: reference.unwrap_or_else(|| NO_ASSET_ID.to_string()),
                project_id: project_id.to_string(),
                path: redacted_name(Path::new(native_path)),
                assets_dir: redacted_name(assets_dir),
            }
        });
    }

    // No project asset identity and no stored path: the `src` is the only
    // reference, and it is resolved exactly as it always was.
    let src = clip
        .details
        .get("src")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or_default();
    if src.is_empty() {
        return Err(AssetResolutionError::MissingAssetReference {
            clip_id: clip.id.clone(),
            project_id: project_id.to_string(),
        });
    }
    octavius_media::resolve_media_source(src, assets_dir).ok_or_else(|| {
        AssetResolutionError::SourceNotReadable {
            clip_id: clip.id.clone(),
            reference: redacted_reference(src),
        }
    })
}

/// True when this clip's missing media-asset record was already reported
/// within the last minute.
///
/// The repair path is taken on every render request, so an unconditional
/// `warn!` turns one stale registry entry into a log flood. The report is
/// rate-limited PER (project, clip, asset) rather than suppressed forever,
/// so a clip that is fixed and then broken again still says so.
pub(crate) fn repair_reported_recently(project_id: &str, clip_id: &str, asset_id: &str) -> bool {
    /// How long one report stands in for the same condition.
    const REPORT_INTERVAL: Duration = Duration::from_secs(60);
    static REPORTED: std::sync::OnceLock<Mutex<HashMap<String, Instant>>> =
        std::sync::OnceLock::new();
    let reported = REPORTED.get_or_init(|| Mutex::new(HashMap::new()));
    let key = format!("{project_id}|{clip_id}|{asset_id}");
    let now = Instant::now();
    let mut reported = reported.lock();
    if let Some(last) = reported.get(&key) {
        if now.duration_since(*last) < REPORT_INTERVAL {
            return true;
        }
    }
    reported.insert(key, now);
    if reported.len() > 256 {
        reported.retain(|_, at| now.duration_since(*at) < REPORT_INTERVAL);
    }
    false
}

/// The clip's OWN stored reference, when it names a file THIS project owns.
///
/// This is the repair path for a clip whose asset *record* is gone but whose
/// *file* is still here:
///
/// 1. `details.nativePath` — containment-checked against the assets dir, so
///    only a file this project owns is accepted.
/// 2. `details.src` — resolved through the shared resolver and THEN
///    containment-checked, because the resolver happily answers for an
///    absolute path outside the project.
///
/// Both answers must canonicalise INSIDE this project's assets dir. A file
/// outside it is not this project's file — no matter what its basename is,
/// and no matter which project id is embedded in the path it is stored at.
/// Cross-project substitution is never performed: two different projects may
/// lawfully hold different files with the same basename, so "look up the same
/// name over there" is not a repair, it is a swap. A mismatch is reported,
/// not silently absorbed.
fn project_owned_fallback_path(clip: &Clip, assets_dir: &Path) -> Option<PathBuf> {
    if let Some(native_path) = clip_native_path(clip) {
        if let Ok(path) = octavius_media::contain_native_asset(native_path, assets_dir) {
            return Some(path);
        }
        tracing::warn!(
            target: "native_preview",
            clip_id = clip.id.as_str(),
            path = native_path,
            "native path names a file outside the active project's assets dir; cross-project substitution is not performed"
        );
    }
    let src = clip
        .details
        .get("src")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .unwrap_or_default();
    if src.is_empty() {
        return None;
    }
    let candidate = octavius_media::resolve_media_source(src, assets_dir)?;
    let base = assets_dir.canonicalize().ok()?;
    let resolved = candidate.canonicalize().ok()?;
    if resolved.starts_with(&base) {
        Some(resolved)
    } else {
        None
    }
}

/// How a slot's source resolves inside the active project.
pub(crate) enum SlotSource {
    /// The file to open.
    Resolved {
        path: PathBuf,
        /// True when the answer came from the project's own asset records (or
        /// from a path contained in the project's assets dir), so it depends on
        /// the ACTIVE PROJECT and not only on the `src` string.
        project_scoped: bool,
    },
    /// The source does not belong to this project, or names no file.
    Failed(AssetResolutionError),
}

/// Resolve one slot's source inside the active project.
///
/// A slot groups the clips that share one `src`, but the project-scoped answer
/// is per CLIP: a clip that names a project asset is resolved through that
/// project's record, and a clip that only stores a path is resolved through a
/// path contained in the project's assets dir. The first clip that carries
/// such an identity decides the slot; a slot whose clips carry none keeps the
/// historical `src` interpretation.
pub(crate) fn resolve_slot_source(
    project: &Project,
    slot: &ProviderSlot,
    assets_dir: &Path,
) -> SlotSource {
    for clip_id in &slot.clip_ids {
        let Some(clip) = project.clips.get(clip_id) else {
            continue;
        };
        if clip_asset_reference(clip).is_none() && clip_native_path(clip).is_none() {
            continue;
        }
        return match resolve_clip_asset_in_project(project, clip, assets_dir) {
            Ok(path) => SlotSource::Resolved {
                path,
                project_scoped: true,
            },
            Err(error) => SlotSource::Failed(error),
        };
    }

    for clip_id in &slot.clip_ids {
        let Some(clip) = project.clips.get(clip_id) else {
            continue;
        };
        return match resolve_clip_asset_in_project(project, clip, assets_dir) {
            Ok(path) => SlotSource::Resolved {
                path,
                project_scoped: false,
            },
            Err(error) => SlotSource::Failed(error),
        };
    }

    SlotSource::Failed(AssetResolutionError::MissingAssetReference {
        clip_id: slot.clip_ids.first().cloned().unwrap_or_default(),
        project_id: project.id.clone(),
    })
}

/// Resolve a stored native path for a waveform read INSIDE the active project.
///
/// The webview asks for one clip's audio by the `nativePath` the clip stores.
/// That path must name a file in THIS project's assets directory.
///
/// The old behaviour silently substituted "the same file NAME inside the
/// current assets dir" when the stored path pointed into another project.
/// That substitution is the defect: it makes a waveform show (or omit) audio
/// for a file the mixer is not playing. It is gone — the refusal is explicit
/// and names the clip, the asset and the project.
pub fn resolve_waveform_asset_path(
    project: &Project,
    native_path: &str,
    assets_dir: &Path,
) -> Result<PathBuf, AssetResolutionError> {
    let (clip_id, asset_id) = waveform_owners(project, native_path);
    // A path that names NO file is a different problem from a path that names
    // a file in ANOTHER project, and the two must not be reported as one.
    if !Path::new(native_path.trim()).is_file() {
        return Err(AssetResolutionError::SourceNotReadable {
            clip_id,
            reference: redacted_name(Path::new(native_path.trim())),
        });
    }
    octavius_media::contain_native_asset(native_path, assets_dir).map_err(|_| {
        AssetResolutionError::AssetPathMismatch {
            clip_id,
            asset_id,
            project_id: project.id.clone(),
            path: redacted_name(Path::new(native_path.trim())),
            assets_dir: redacted_name(assets_dir),
        }
    })
}

/// The clip and the asset that own a stored native path, for diagnostics.
fn waveform_owners(project: &Project, native_path: &str) -> (String, String) {
    let wanted = native_path.trim();
    let asset_id = project
        .media_assets
        .iter()
        .find(|asset| {
            asset
                .native_path
                .as_deref()
                .map(str::trim)
                .is_some_and(|path| path == wanted)
        })
        .map(|asset| asset.id.clone())
        .unwrap_or_else(|| NO_ASSET_ID.to_string());
    let clip_id = project
        .clips
        .values()
        .find(|clip| clip_native_path(clip) == Some(wanted))
        .map(|clip| clip.id.clone())
        .unwrap_or_else(|| NO_CLIP_ID.to_string());
    (clip_id, asset_id)
}

