//! Project-owned native media storage (Phase 0).
//!
//! WHY THIS EXISTS
//! ---------------
//! The default ingest path writes browser `blob:`/OPFS references into
//! `details.src`, which the native resolver deliberately cannot open
//! (`octavius_media::resolve_media_source` returns `None` for `blob:` by
//! design). Removing the browser preview while media still lives in the
//! webview would therefore blacken the monitor. The fix is to make media
//! native *first*: every imported asset is copied into a project-owned
//! directory on disk, addressed by content hash, and `native_path` always
//! names a real file the Rust decoder can open.
//!
//! LAYOUT
//! ------
//! ```text
//! <base>/projects/project-<id>/assets/<hash16>.<ext>
//! ```
//! `base` is chosen by the host (the Tauri shell passes its app-data
//! directory); this crate only derives the project-scoped suffix. Filenames
//! are content-addressed, so re-importing identical bytes dedupes instead of
//! duplicating, and the original filename never reaches the filesystem
//! (it stays on the `MediaAsset.name` field, where the UI reads it).
//!
//! This module owns *storage*. Probing, hashing and reducer dispatch stay in
//! `media_ops` / `octavius-media`, which already own those decisions.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Typed failure for project-asset storage. Every variant names the path it
/// failed on (Lock 7: never a silent black monitor, never a bare `0B` row).
#[derive(thiserror::Error, Debug)]
pub enum AssetStoreError {
    #[error("project has no usable id or name for an asset directory")]
    EmptyProjectIdentity,
    #[error("import source is not a file: {path}")]
    NotAFile { path: String },
    #[error("create directory {dir}: {error}")]
    CreateDir { dir: String, error: String },
    #[error("hash file {path}: {error}")]
    Hash { path: String, error: String },
    #[error("copy {from} to {to}: {error}")]
    Copy {
        from: String,
        to: String,
        error: String,
    },
}

/// An asset now owned by the project's native storage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAsset {
    /// Absolute path of the stored copy — the canonical native identity.
    pub path: PathBuf,
    /// SHA-256 of the stored bytes (hex).
    pub hash: String,
    /// Exact byte size of the stored copy.
    pub size_bytes: u64,
    /// The user's original filename, captured before content addressing
    /// rewrote it to `<hash16>.<ext>`. The panel shows this; the file on disk
    /// keeps the hash name.
    pub source_name: String,
}

/// Keep only filesystem-safe characters, capped so overlong project names
/// cannot produce absurd directory names.
fn sanitize_component(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect()
}

/// Lowercase alphanumeric extension, capped; anything unusable becomes `bin`
/// (honest "we do not know", matching `mime_for_extension`'s fallback).
fn clean_extension(file_name: &str) -> String {
    Path::new(file_name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| {
            s.to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(8)
                .collect::<String>()
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "bin".to_string())
}

/// The project's asset directory: `<base>/project-<id>/assets`.
///
/// Prefers the stable project id; falls back to the project name so an
/// unnamed-but-titled project still gets a deterministic directory. Fails
/// loudly when neither yields anything usable.
pub fn project_assets_dir(
    base_dir: &Path,
    project_id: &str,
    project_name: &str,
) -> Result<PathBuf, AssetStoreError> {
    let id = sanitize_component(project_id);
    let dir_name = if id.is_empty() {
        let name = sanitize_component(project_name);
        if name.is_empty() {
            return Err(AssetStoreError::EmptyProjectIdentity);
        }
        format!("project-{name}")
    } else {
        format!("project-{id}")
    };
    Ok(base_dir.join(dir_name).join("assets"))
}

/// Content-addressed destination for one asset, creating the directory.
/// Same bytes always land on the same path, so re-imports dedupe.
fn stored_destination(
    base_dir: &Path,
    project_id: &str,
    project_name: &str,
    file_name: &str,
    hash: &str,
) -> Result<PathBuf, AssetStoreError> {
    let dir = project_assets_dir(base_dir, project_id, project_name)?;
    fs::create_dir_all(&dir).map_err(|e| AssetStoreError::CreateDir {
        dir: dir.to_string_lossy().into_owned(),
        error: e.to_string(),
    })?;
    let stem: &str = hash.get(..16).unwrap_or(hash);
    Ok(dir.join(format!("{stem}.{}", clean_extension(file_name))))
}

fn stored_asset_of(
    path: &Path,
    hash: String,
    source_name: &str,
) -> Result<StoredAsset, AssetStoreError> {
    let size_bytes = fs::metadata(path)
        .map(|m| m.len())
        .map_err(|e| AssetStoreError::Hash {
            path: path.to_string_lossy().into_owned(),
            error: e.to_string(),
        })?;
    Ok(StoredAsset {
        path: path.to_path_buf(),
        hash,
        size_bytes,
        source_name: source_name.to_string(),
    })
}

/// Copy an on-disk source into project-owned storage.
///
/// The source is hashed first; when identical bytes are already stored the
/// copy is skipped and the existing path is returned (dedupe, not a second
/// file). The returned path is what `MediaAsset.native_path` must carry.
pub fn ingest_media_file(
    base_dir: &Path,
    project_id: &str,
    project_name: &str,
    source: &Path,
) -> Result<StoredAsset, AssetStoreError> {
    let file_name = source
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("asset");
    ingest_media_file_as(base_dir, project_id, project_name, source, file_name)
}

/// [`ingest_media_file`] with an explicit display name for the stored copy.
///
/// The blob-ingest path stages bytes in `<upload_id>.part`, which has no
/// usable extension: deriving the stored name from the staging path produced
/// `<hash>.part` with `mime=application/octet-stream`, so the webview and
/// every extension-keyed consumer saw a mystery file. The staged bytes are
/// identical to the user's file, so the ORIGINAL filename supplies the
/// extension hint (and `source_name`); only the directory + stem stay
/// content-addressed.
/// Observational timing for one media ingest. Returned alongside the stored
/// asset by [`ingest_media_file_as_timed`] so the shell can record Stage A
/// measurements through the shared `perf()` registry. No behavior changes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IngestTiming {
    /// Single SHA-256 source-hash pass, microseconds.
    pub hash_us: u64,
    /// `fs::copy` into content-addressed storage, microseconds (0 on a hit).
    pub copy_us: u64,
    /// Deduplication outcome code (0 miss, 1 hit, 2 re-staged).
    pub dedupe_code: u8,
    /// Source file size in bytes.
    pub bytes: u64,
}

pub fn ingest_media_file_as(
    base_dir: &Path,
    project_id: &str,
    project_name: &str,
    source: &Path,
    file_name: &str,
) -> Result<StoredAsset, AssetStoreError> {
    ingest_media_file_as_timed(base_dir, project_id, project_name, source, file_name)
        .map(|(asset, _timing)| asset)
}

/// [`ingest_media_file_as`] with an observational timing record returned.
/// The copy, hash and dedupe algorithms are byte-for-byte unchanged.
pub fn ingest_media_file_as_timed(
    base_dir: &Path,
    project_id: &str,
    project_name: &str,
    source: &Path,
    file_name: &str,
) -> Result<(StoredAsset, IngestTiming), AssetStoreError> {
    let mut timing = IngestTiming::default();
    if !source.is_file() {
        return Err(AssetStoreError::NotAFile {
            path: source.to_string_lossy().into_owned(),
        });
    }
    let hash_t0 = Instant::now();
    let hash =
        octavius_media::media_hash::sha256_of_file(source).map_err(|e| AssetStoreError::Hash {
            path: source.to_string_lossy().into_owned(),
            error: e.to_string(),
        })?;
    timing.hash_us = hash_t0.elapsed().as_micros() as u64;
    let file_name = if file_name.is_empty() {
        source
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("asset")
    } else {
        file_name
    };
    let dest = stored_destination(base_dir, project_id, project_name, file_name, &hash)?;
    let source_len = fs::metadata(source).map(|m| m.len()).unwrap_or(0);
    timing.bytes = source_len;
    let dest_state = fs::metadata(&dest).ok();
    let need_copy = match &dest_state {
        // Identical bytes already stored at the content-addressed name.
        // Trusting it blindly is what turned an interrupted `fs::copy` into a
        // permanently-truncated asset, so the fast path requires the size to
        // match the SOURCE — anything else is re-staged, never registered.
        Some(meta) if meta.len() == source_len => false,
        Some(_) => true,
        None => true,
    };
    timing.dedupe_code = if !need_copy {
        1 // hit
    } else if dest_state.is_some() {
        2 // restaged truncated/mismatched copy
    } else {
        0 // miss
    };
    if need_copy {
        if dest_state.is_some() {
            let _ = fs::remove_file(&dest);
        }
        let copy_t0 = Instant::now();
        fs::copy(source, &dest).map_err(|e| AssetStoreError::Copy {
            from: source.to_string_lossy().into_owned(),
            to: dest.to_string_lossy().into_owned(),
            error: e.to_string(),
        })?;
        timing.copy_us = copy_t0.elapsed().as_micros() as u64;
        let copied_len = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
        if copied_len != source_len {
            // The staged copy is short: delete it so the next import cannot
            // dedupe onto a corrupt asset, and say so.
            let _ = fs::remove_file(&dest);
            return Err(AssetStoreError::Copy {
                from: source.to_string_lossy().into_owned(),
                to: dest.to_string_lossy().into_owned(),
                error: format!(
                    "staged copy is {copied_len} bytes, source is {source_len} bytes — refusing to register a truncated asset"
                ),
            });
        }
    }
    Ok((stored_asset_of(&dest, hash, file_name)?, timing))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("octavius-asset-store-{name}"));
        if dir.exists() {
            std::fs::remove_dir_all(&dir).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn project_dir_prefers_the_stable_id() {
        let dir =
            project_assets_dir(Path::new("/base"), "abc-123_X", "My Movie!").expect("dir derives");
        assert_eq!(
            dir,
            Path::new("/base").join("project-abc-123_X").join("assets")
        );
    }

    #[test]
    fn project_dir_falls_back_to_name_then_fails_loudly() {
        let dir =
            project_assets_dir(Path::new("/base"), "!!!", "My Movie!").expect("name fallback");
        assert_eq!(
            dir,
            Path::new("/base").join("project-MyMovie").join("assets")
        );
        let err = project_assets_dir(Path::new("/base"), "!!!", "???").unwrap_err();
        assert!(matches!(err, AssetStoreError::EmptyProjectIdentity));
    }

    #[test]
    fn ingest_copies_source_and_dedupes_identical_bytes() {
        let base = scratch("dedupe");
        let a = base.join("a.mp4");
        let b = base.join("b.mp4");
        std::fs::write(&a, b"same-bytes").unwrap();
        std::fs::write(&b, b"same-bytes").unwrap();

        let first = ingest_media_file(&base, "proj-1", "P", &a).expect("ingest a");
        let second = ingest_media_file(&base, "proj-1", "P", &b).expect("ingest b");
        assert_eq!(first.path, second.path, "identical bytes share one file");
        assert_eq!(first.size_bytes, 10);
        assert_eq!(first.hash.len(), 64);
        assert!(first
            .path
            .starts_with(base.join("project-proj-1").join("assets")));
        assert_eq!(first.path.extension().and_then(|s| s.to_str()), Some("mp4"));
        assert_eq!(std::fs::read(&first.path).unwrap(), b"same-bytes");
    }

    #[test]
    fn ingest_restages_a_truncated_staged_copy() {
        // Regression: an interrupted `fs::copy` from an earlier ingest left a
        // short file at the content-addressed destination. The old
        // existence-only check then "deduped" onto the corrupt copy forever
        // and the truncated bytes would be registered as the asset. The
        // ingest must detect the size mismatch, delete the short file and
        // re-stage from the source instead of trusting it.
        let base = scratch("truncated");
        let src = base.join("source.bin");
        let data = vec![0x5eu8; 100_000];
        std::fs::write(&src, &data).unwrap();
        let hash = octavius_media::media_hash::sha256_of_file(&src).unwrap();
        let dir = base.join("project-proj-1").join("assets");
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join(format!("{}.bin", &hash[..16]));
        std::fs::write(&dest, &data[..50_000]).unwrap(); // truncated staged copy

        let stored = ingest_media_file(&base, "proj-1", "P", &src).expect("ingest must restage");
        assert_eq!(
            std::fs::read(&stored.path).unwrap().len(),
            data.len(),
            "the truncated staged copy must have been re-staged from the source"
        );
        assert_eq!(std::fs::read(&stored.path).unwrap(), data);
    }

    #[test]
    fn ingest_rejects_a_missing_source() {
        let base = scratch("missing");
        let err = ingest_media_file(&base, "p", "P", &base.join("nope.mp4")).unwrap_err();
        assert!(matches!(err, AssetStoreError::NotAFile { .. }));
    }

    #[test]
    fn unknown_extensions_fall_back_to_bin() {
        let base = scratch("ext");
        let source = base.join("weird");
        std::fs::write(&source, b"x").unwrap();
        let stored = ingest_media_file(&base, "p", "P", &source).expect("store");
        assert_eq!(
            stored.path.extension().and_then(|s| s.to_str()),
            Some("bin")
        );
    }

    #[test]
    fn staged_part_files_keep_the_original_extension() {
        // Blob ingest stages bytes as `<upload_id>.part`, which carries no
        // usable extension. The stored copy must take the extension from the
        // ORIGINAL filename, never the staging name — `<hash>.part` shipped
        // `mime=application/octet-stream` to the webview.
        let base = scratch("part-ext");
        let staging = base.join("fa63b397-434e-40b7-bb88-d70e06b416de.part");
        std::fs::write(&staging, b"payload").unwrap();
        let stored = ingest_media_file_as(&base, "p", "P", &staging, "Holiday Clip.mp4")
            .expect("store staged bytes under the original name");
        assert_eq!(
            stored.path.extension().and_then(|s| s.to_str()),
            Some("mp4"),
            "stored copy keeps the real extension, not .part"
        );
        assert_eq!(stored.source_name, "Holiday Clip.mp4");
    }

    #[test]
    fn the_original_filename_is_preserved_across_the_hash_rename() {
        // Project storage names files by content hash, so the only record of
        // what the user actually dropped in has to ride alongside the copy.
        let base = scratch("preserve-name");
        let source = base.join("Holiday Clip.MOV");
        std::fs::write(&source, b"payload").unwrap();
        let stored = ingest_media_file(&base, "p", "P", &source).expect("store");

        assert_eq!(
            stored.path.file_name().and_then(|s| s.to_str()),
            Some(
                stored
                    .hash
                    .get(..16)
                    .map(|h| format!("{h}.mov"))
                    .unwrap_or_default()
                    .as_str()
            ),
            "the on-disk name is content-addressed"
        );
        assert_eq!(
            stored.source_name, "Holiday Clip.MOV",
            "the user's filename must survive the content-addressed copy"
        );
    }
}
