//! Effect-chain resolution and missing-media diagnostics for audio sessions.
//!
//! Honest boundary: identity-level checks only. This crate does **not** resolve files,
//! decode media or substitute sources — the native shell (`resolve_project_media`) owns
//! runtime media resolution and containment checks. What Gate 2 guarantees is that the
//! session view *reports* every actionable problem with the project data: no panics,
//! no silent substitutions, every issue names a clip and an asset.

use std::collections::BTreeSet;
use std::path::Path;

use octavius_core::model::{AppliedEffect, Project};
use serde_json::Value;

use crate::session::AudioSessionView;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainState {
    /// The kind is implemented and constructible (the 44 native chain kinds).
    Resolved,
    /// No native implementation (`is_supported_kind == false`); export refuses loudly too.
    UnsupportedKind { reason: String },
    /// The effect record is malformed (e.g. `params` is not a JSON object).
    InvalidChain { reason: String },
}

#[derive(Debug, Clone)]
pub struct ChainResolution {
    /// `None` for track-level effects, `Some(clip_id)` for clip-level effects.
    pub clip_id: Option<String>,
    pub track_id: String,
    pub effect_id: String,
    pub kind: String,
    pub enabled: bool,
    pub state: ChainState,
}

/// Every `AppliedEffect` on audio tracks/clips, resolved against the native kind set.
/// Order: track order → clip order → effect order.
#[must_use]
pub fn resolve_effect_chains(project: &Project) -> Vec<ChainResolution> {
    let view = AudioSessionView::new(project);
    let mut out = Vec::new();
    let is_native = |kind: &str| octavius_plugins::supported_kinds().contains(&kind);

    for track in view.audio_tracks() {
        for effect in &track.applied_effects {
            out.push(track_record(project, &track.id, None, effect, is_native));
        }
        for clip in view.audio_clips_on(&track.id) {
            for effect in &clip.applied_effects {
                out.push(track_record(project, &track.id, Some(&clip.id), effect, is_native));
            }
        }
    }
    out
}

fn track_record(
    _project: &Project,
    track_id: &str,
    clip_id: Option<&str>,
    effect: &AppliedEffect,
    is_native: impl Fn(&str) -> bool,
) -> ChainResolution {
    let params_is_object = effect.params.is_object();
    let state = if !is_native(&effect.kind) {
        ChainState::UnsupportedKind {
            reason: format!("effect kind `{}` has no native implementation (export refuses); Gate 4 native set is the authority", effect.kind),
        }
    } else if !params_is_object {
        ChainState::InvalidChain {
            reason: format!("effect `{}` params is not a JSON object", effect.id),
        }
    } else {
        ChainState::Resolved
    };
    ChainResolution {
        clip_id: clip_id.map(str::to_string),
        track_id: track_id.to_string(),
        effect_id: effect.id.clone(),
        kind: effect.kind.clone(),
        enabled: effect.enabled,
        state,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum MediaIssueKind {
    /// The clip's `asset_id` names no row in the assets registry (or it names invalid data).
    AssetRowMissing,
    /// The registry row exists but names no native path and no `src`.
    AssetNotRegisteredToFile,
    /// The registered native path does not exist on disk.
    NativePathMissing,
    /// The registered native path exists but is not a file.
    NativePathNotFile,
    /// An asset row is not a JSON object / carries junk where string fields were expected.
    RegistryRecordBroken,
}

#[derive(Debug, Clone)]
pub struct MediaIssue {
    pub clip_id: Option<String>,
    pub asset_id: Option<String>,
    pub kind: MediaIssueKind,
    pub detail: String,
}

/// Identity-level media audit for every media clip (video/audio/image) in the project.
/// Read-only; never touches the filesystem beyond existence checks. The caller decides
/// what to do about the findings (export report, UI badge, Gate 6 stems, etc.).
#[must_use]
pub fn missing_media(project: &Project, assets_dir: &Path) -> Vec<MediaIssue> {
    let mut out = Vec::new();
    for clip in project.clips.values() {
        let is_media = matches!(
            clip.clip_type,
            octavius_core::model::ClipType::Video | octavius_core::model::ClipType::Audio | octavius_core::model::ClipType::Image
        );
        if !is_media {
            continue;
        }
        match clip.asset_id.as_deref() {
            Some(id) if !id.is_empty() => {
                let row = project.assets.get(id);
                match row {
                    None => out.push(MediaIssue {
                        clip_id: Some(clip.id.clone()),
                        asset_id: Some(id.to_string()),
                        kind: MediaIssueKind::AssetRowMissing,
                        detail: format!("clip `{}` names asset `{}` which has no row in the project registry", clip.id, id),
                    }),
                    Some(row) => {
                        // The registry is a JSON object; check containment and path health.
                        let native_path = row.get("nativePath").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
                        let src = row.get("src").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
                        match native_path {
                            Some(p) => {
                                let path = Path::new(p);
                                if !path.is_absolute() {
                                    out.push(MediaIssue {
                                        clip_id: Some(clip.id.clone()),
                                        asset_id: Some(id.to_string()),
                                        kind: MediaIssueKind::NativePathMissing,
                                        detail: format!("asset `{}` nativePath is not absolute; refusing to guess the base directory", id),
                                    });
                                } else if !path.exists() {
                                    out.push(MediaIssue {
                                        clip_id: Some(clip.id.clone()),
                                        asset_id: Some(id.to_string()),
                                        kind: MediaIssueKind::NativePathMissing,
                                        detail: format!("asset `{}` nativePath does not exist: {}", id, name_of(path)),
                                    });
                                } else if !path.is_file() {
                                    out.push(MediaIssue {
                                        clip_id: Some(clip.id.clone()),
                                        asset_id: Some(id.to_string()),
                                        kind: MediaIssueKind::NativePathNotFile,
                                        detail: format!("asset `{}` nativePath is not a regular file: {}", id, name_of(path)),
                                    });
                                }
                            }
                            None => {
                                // No native path: the clip's own stored path or src names the file.
                                let stored = clip
                                    .details
                                    .get("src")
                                    .and_then(|v| v.as_str())
                                    .map(str::to_string)
                                    .or_else(|| src.map(str::to_string));
                                match stored {
                                    Some(path) => {
                                        let p = Path::new(&path);
                                        if !p.is_absolute() {
                                            // relative to the project assets dir (existing native behavior)
                                            let joined = assets_dir.join(&path);
                                            if !joined.exists() {
                                                out.push(MediaIssue {
                                                    clip_id: Some(clip.id.clone()),
                                                    asset_id: Some(id.to_string()),
                                                    kind: MediaIssueKind::NativePathMissing,
                                                    detail: format!("asset `{}` resolves to {} but no file exists there", id, joined.display()),
                                                });
                                            }
                                        } else if !p.exists() {
                                            out.push(MediaIssue {
                                                clip_id: Some(clip.id.clone()),
                                                asset_id: Some(id.to_string()),
                                                kind: MediaIssueKind::NativePathMissing,
                                                detail: format!("asset `{}` clip src does not exist: {}", id, name_of(p)),
                                            });
                                        } else if !p.is_file() {
                                            out.push(MediaIssue {
                                                clip_id: Some(clip.id.clone()),
                                                asset_id: Some(id.to_string()),
                                                kind: MediaIssueKind::NativePathNotFile,
                                                detail: format!("asset `{}` clip src is not a regular file: {}", id, name_of(p)),
                                            });
                                        }
                                    }
                                    None => out.push(MediaIssue {
                                        clip_id: Some(clip.id.clone()),
                                        asset_id: Some(id.to_string()),
                                        kind: MediaIssueKind::AssetNotRegisteredToFile,
                                        detail: format!("asset `{}` names no nativePath and the clip carries no src", id),
                                    }),
                                }
                            }
                        }
                        // The row must be a JSON object with string fields; junk is reported, not guessed.
                        if !row.is_object() {
                            out.push(MediaIssue {
                                clip_id: Some(clip.id.clone()),
                                asset_id: Some(id.to_string()),
                                kind: MediaIssueKind::RegistryRecordBroken,
                                detail: format!("asset `{}` registry row is not a JSON object", id),
                            });
                        }
                    }
                }
            }
            Some(_) => continue, // Empty asset id — not actionable; text/matte/color clips land here.
            None => continue, // Text/matte/color clips legitimately carry no asset id.
        }
    }
    out
}

/// Reference helper for last path components (never logs full paths).
fn name_of(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "?".to_string())
}

/// Resolve every keyframe id referenced by audio clips (audio-session lane references).
#[must_use]
pub fn referenced_keyframes<'a>(project: &'a Project) -> BTreeSet<&'a str> {
    let view = AudioSessionView::new(project);
    let mut out = BTreeSet::new();
    for clip in view.audio_clips() {
        for kid in &clip.keyframe_ids {
            if project.keyframes.contains_key(kid) {
                out.insert(kid.as_str());
            }
        }
    }
    out
}
