//! Model Manager: explicit install, SHA-256 verification before publish,
//! local-file import for air-gapped installs, no silent downgrade (D-03/D-07).
//! Large GGUF files are streamed; no profile-sized buffer is ever held in RAM.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::config::PipelineConfig;
use crate::error::{CaptionError, ErrorCode};
use crate::models::manifest::{entry, roles, try_entry, ModelEntry, ModelRole, ProfileEntry};
use crate::types::Profile;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelState {
    NotInstalled,
    Downloading,
    ImportingLocal,
    Verifying,
    Installed,
    Loaded,
    Failed,
}

impl ModelState {
    pub fn as_str(self) -> &'static str {
        match self {
            ModelState::NotInstalled => "NotInstalled",
            ModelState::Downloading => "Downloading",
            ModelState::ImportingLocal => "ImportingLocal",
            ModelState::Verifying => "Verifying",
            ModelState::Installed => "Installed",
            ModelState::Loaded => "Loaded",
            ModelState::Failed => "Failed",
        }
    }

    pub fn can_transition(self, next: ModelState) -> bool {
        use ModelState::*;
        matches!(
            (self, next),
            (NotInstalled, Downloading) | (NotInstalled, ImportingLocal)
                | (Downloading, Verifying) | (ImportingLocal, Verifying)
                | (Verifying, Installed) | (Installed, Loaded) | (Loaded, Installed)
                | (Failed, NotInstalled) | (Failed, Downloading) | (Failed, ImportingLocal)
                | (Verifying, Failed) | (Downloading, Failed) | (ImportingLocal, Failed)
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct InstalledModels {
    pub profile: Profile,
    pub paths: BTreeMap<String, PathBuf>,
}

impl InstalledModels {
    pub fn path(&self, role: ModelRole) -> Option<&Path> {
        self.paths.get(role.as_str()).map(PathBuf::as_path)
    }
}

pub fn models_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("models")
}

pub fn destination(data_dir: &Path, model: &ModelEntry) -> PathBuf {
    models_dir(data_dir).join(&model.filename)
}

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// In-process digest cache for status probes only: `(len, mtime) -> sha256`.
///
/// `list_installed` is called on UI paths (probe/status) where re-hashing a
/// multi-gigabyte GGUF on every call is pure waste. The cache is keyed by
/// path + length + modification time, so an in-place change of different
/// size or time misses and re-hashes. This cache is deliberately NOT used by
/// `ensure_installed` or `publish_verified`: generation and publication
/// always verify the full file bytes fail-closed (F11 boundary).
fn sha256_file_cached(path: &Path) -> Result<String, CaptionError> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use std::time::SystemTime;

    static CACHE: OnceLock<Mutex<HashMap<PathBuf, (u64, SystemTime, String)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));

    let stamp = std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok().map(|mtime| (m.len(), mtime)));
    if let Some((len, mtime)) = stamp {
        if let Ok(map) = cache.lock() {
            if let Some((cached_len, cached_mtime, digest)) = map.get(path) {
                if *cached_len == len && *cached_mtime == mtime {
                    return Ok(digest.clone());
                }
            }
        }
    }
    let digest = sha256_file(path)?;
    if let Some((len, mtime)) = stamp {
        if let Ok(mut map) = cache.lock() {
            map.insert(path.to_path_buf(), (len, mtime, digest.clone()));
        }
    }
    Ok(digest)
}

pub fn sha256_file(path: &Path) -> Result<String, CaptionError> {
    let mut file = std::fs::File::open(path).map_err(|e| {
        CaptionError::new(ErrorCode::IoError, "verify", e.to_string())
    })?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| {
            CaptionError::new(ErrorCode::IoError, "verify", e.to_string())
        })?;
        if n == 0 { break; }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Verify bytes then publish atomically. A failed hash never touches `dest`.
pub fn verify_and_publish(
    bytes: &[u8],
    expected_sha256: &str,
    dest: &Path,
) -> Result<(), CaptionError> {
    let temp = write_part(bytes, dest)?;
    publish_verified(&temp, expected_sha256, dest)
}

/// Stream a file into `<dest>.part`, verify its hash, then publish atomically.
/// Used for multi-gigabyte GGUF files: memory stays bounded at 256 KiB.
pub fn verify_and_publish_file(
    source: &Path,
    expected_sha256: &str,
    dest: &Path,
) -> Result<(), CaptionError> {
    let mut input = std::fs::File::open(source).map_err(|e| {
        CaptionError::new(ErrorCode::IoError, "import", e.to_string())
    })?;
    let temp = staging_path(dest);
    if let Some(parent) = temp.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut output = std::fs::File::create(&temp)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 256 * 1024];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 { break; }
        h.update(&buf[..n]);
        output.write_all(&buf[..n])?;
    }
    output.flush()?;
    drop(output);
    publish_verified(&temp, expected_sha256, dest)
}

pub(crate) fn staging_path(dest: &Path) -> PathBuf {
    dest.with_extension("part")
}

fn write_part(bytes: &[u8], dest: &Path) -> Result<PathBuf, CaptionError> {
    let temp = staging_path(dest);
    if let Some(parent) = temp.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&temp, bytes)?;
    Ok(temp)
}

fn publish_verified(temp: &Path, expected_sha256: &str, dest: &Path) -> Result<(), CaptionError> {
    let actual = sha256_file(temp)?;
    if actual != expected_sha256 {
        let _ = std::fs::remove_file(temp);
        return Err(CaptionError::new(
            ErrorCode::ModelChecksumMismatch, "verify",
            format!("expected {expected_sha256}, got {actual}"),
        ));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Atomic on the same filesystem. Never overwrite a verified install with
    // bytes that have not passed verification.
    std::fs::rename(temp, dest)?;
    Ok(())
}

/// Check installed files against the manifest. Missing model => typed error;
/// never substitute a different profile (D-07).
pub fn ensure_installed(
    profile: Profile,
    data_dir: &Path,
    _cfg: &PipelineConfig,
) -> Result<InstalledModels, CaptionError> {
    let mut paths = BTreeMap::new();
    for role in roles(profile) {
        let model = entry(profile, role);
        if !model.has_real_hash() {
            return Err(CaptionError::new(
                ErrorCode::ModelNotInstalled, "models",
                "manifest hash is not pinned; refusing unverified model",
            ));
        }
        let path = destination(data_dir, &model);
        if !path.exists() {
            return Err(CaptionError::new(
                ErrorCode::ModelNotInstalled, "models",
                format!("{} is not installed for profile {}", model.filename, profile.as_str()),
            ));
        }
        let actual = sha256_file(&path)?;
        if actual != model.sha256 {
            return Err(CaptionError::new(
                ErrorCode::ModelChecksumMismatch, "verify", model.filename.clone(),
            ));
        }
        paths.insert(role.as_str().to_string(), path);
    }
    Ok(InstalledModels { profile, paths })
}

/// Air-gapped install. Streaming, hash-verified, published atomically.
pub fn import_local(
    source: &Path,
    role: ModelRole,
    profile: Profile,
    expected_sha256: Option<&str>,
    data_dir: &Path,
) -> Result<InstalledModels, CaptionError> {
    let model = try_entry(profile, role)?;
    let expected = expected_sha256.unwrap_or(&model.sha256);
    if !source.is_file() {
        return Err(CaptionError::new(ErrorCode::IoError, "import", "source file not found"));
    }
    let dest = destination(data_dir, &model);
    verify_and_publish_file(source, expected, &dest)?;
    let mut paths = BTreeMap::new();
    paths.insert(role.as_str().to_string(), dest);
    Ok(InstalledModels { profile, paths })
}

/// Reported state of every installed role for a profile.
pub fn list_installed(profile: Profile, data_dir: &Path) -> BTreeMap<String, ModelState> {
    let mut out = BTreeMap::new();
    for role in roles(profile) {
        let model = entry(profile, role);
        let path = destination(data_dir, &model);
        let state = if !path.exists() {
            ModelState::NotInstalled
        } else {
            // Status reporting may use the (len, mtime)-keyed probe cache;
            // the generation path still re-verifies in `ensure_installed`.
            match sha256_file_cached(&path) {
                Ok(h) if h == model.sha256 => ModelState::Installed,
                _ => ModelState::Failed,
            }
        };
        out.insert(role.as_str().to_string(), state);
    }
    out
}

/// Resume offset for a partially downloaded file (T-138).
pub fn resume_offset(partial: &Path, remote_bytes: u64) -> u64 {
    std::fs::metadata(partial).map(|m| m.len()).unwrap_or(0).min(remote_bytes)
}

/// Manifest summary used by the editor UI (never performs a download).
pub fn profile_summary(profile: Profile) -> ProfileEntry {
    let v = crate::models::manifest::manifest();
    serde_json::from_value(v["profiles"][profile.as_str()].clone()).expect("profile entry")
}

#[cfg(feature = "model-download")]
pub use crate::models::download::download_model;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_cache_tracks_content_changes() {
        let dir = std::env::temp_dir().join(format!("octavius-hash-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("model.gguf");
        std::fs::write(&path, b"first-bytes").unwrap();
        let first = sha256_file_cached(&path).unwrap();
        assert_eq!(first, sha256_file(&path).unwrap());
        // Second call hits the cache and returns the identical digest.
        assert_eq!(sha256_file_cached(&path).unwrap(), first);
        // Different length must miss the (len, mtime) key and re-hash.
        std::fs::write(&path, b"second-longer-bytes").unwrap();
        let second = sha256_file_cached(&path).unwrap();
        assert_ne!(second, first);
        assert_eq!(second, sha256_file(&path).unwrap());
        let _ = std::fs::remove_file(&path);
    }
}
