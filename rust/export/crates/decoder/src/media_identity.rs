//! Path-independent identity for a media file's bytes (R0-B2, source scope).
//!
//! Identity is the SHA-256 of the **whole file**, so a same-size edit anywhere
//! - including unsampled middle bytes - changes it. Source-canonical reuse
//! must not depend on the sequence revision, and a relinked path with
//! identical content must resolve to the same identity: the hash is over
//! bytes, never over the path.
//!
//! # Lifecycle and cost
//!
//! Hashing a multi-gigabyte source on every frame request would be absurd, so
//! the result is cached per path for the exact `(size, mtime)` it was computed
//! under. A provider computes it once at open and re-checks only `stat` on
//! memo access; a stat change refreshes the hash and clears the memo. The
//! process-wide cache means many cursors on one file hash it once.
//!
//! # Race safety
//!
//! The file can change while it is being hashed. The metadata is captured
//! before and after the read; if it moved, the hash is discarded and retried
//! (bounded). A file that keeps changing yields an explicitly *unverified*
//! identity derived from its stat block - it never claims to be content
//! verified, and a later stat change replaces it.

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Read size for streaming the file through SHA-256.
pub const FINGERPRINT_READ_BYTES: usize = 1024 * 1024;
/// Attempts before an actively-changing file is reported unverified.
const MAX_HASH_ATTEMPTS: u32 = 3;
/// Bound on the process-wide identity cache.
const IDENTITY_CACHE_CAPACITY: usize = 64;

/// A 256-bit content identity. `UNKNOWN` is never a valid content claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MediaContentId(pub [u8; 32]);

impl MediaContentId {
    pub const UNKNOWN: Self = Self([0u8; 32]);

    /// Short hex for diagnostics.
    pub fn short_hex(&self) -> String {
        self.0[..8].iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// One identity observation: the content id and the stat block it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceIdentity {
    pub id: MediaContentId,
    pub stat: (u64, u64),
}

impl SourceIdentity {
    /// Observe `path` now, hashing only if this `(size, mtime)` is not cached.
    pub fn open(path: &Path) -> Self {
        let stat = file_stat(path);
        Self { id: content_id_for(path, stat), stat }
    }

    /// Return an identity only when the cached result came from a stable
    /// whole-file hash. As with refresh, cache freshness is based on stat.
    pub fn open_verified(path: &Path) -> Option<Self> {
        Self::open_verified_cancellable(path, &|| false)
    }

    /// Like open_verified, with cancellation checks between streaming reads.
    pub fn open_verified_cancellable(path: &Path, cancel: &dyn Fn() -> bool) -> Option<Self> {
        if cancel() { return None; }
        let stat = file_stat(path);
        let (id, verified) = content_id_with_verification(path, stat, cancel);
        verified.then_some(Self { id, stat })
    }

    /// Re-check the file. Returns true when it changed (the caller must drop
    /// every memoized frame); the identity is refreshed in that case.
    pub fn refresh(&mut self, path: &Path) -> bool {
        let stat = file_stat(path);
        if stat == self.stat {
            return false;
        }
        self.stat = stat;
        self.id = content_id_for(path, stat);
        true
    }
}

/// `(size, mtime in ms)` used to detect an in-place change cheaply. `(0, 0)`
/// when the file cannot be inspected.
pub fn file_stat(path: &Path) -> (u64, u64) {
    match std::fs::metadata(path) {
        Ok(meta) => (
            meta.len(),
            meta.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        ),
        Err(_) => (0, 0),
    }
}

struct CachedIdentity {
    stat: (u64, u64),
    id: MediaContentId,
    verified: bool,
}

fn identity_cache() -> &'static Mutex<HashMap<PathBuf, CachedIdentity>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CachedIdentity>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Content id for `path` at `stat`, from the process-wide cache or by hashing.
fn content_id_for(path: &Path, stat: (u64, u64)) -> MediaContentId {
    content_id_with_verification(path, stat, &|| false).0
}

fn content_id_with_verification(path: &Path, stat: (u64, u64), cancel: &dyn Fn() -> bool) -> (MediaContentId, bool) {
    let key = path.to_path_buf();
    {
        let cache = identity_cache().lock().unwrap_or_else(|p| p.into_inner());
        if let Some(entry) = cache.get(&key) {
            if entry.stat == stat {
                return (entry.id, entry.verified);
            }
        }
    }
    let hashed = hash_file(path, cancel);
    if cancel() { return (unverified_id(stat), false); }
    let verified = hashed.is_some() && file_stat(path) == stat;
    let id = hashed.unwrap_or_else(|| unverified_id(stat));
    let mut cache = identity_cache().lock().unwrap_or_else(|p| p.into_inner());
    if cache.len() >= IDENTITY_CACHE_CAPACITY {
        cache.clear();
    }
    cache.insert(key, CachedIdentity { stat, id, verified });
    (id, verified)
}

/// SHA-256 of the whole file, race-checked against its own stat block.
/// `None` when the file cannot be opened or kept changing while read.
fn hash_file(path: &Path, cancel: &dyn Fn() -> bool) -> Option<MediaContentId> {
    for _ in 0..MAX_HASH_ATTEMPTS {
        let mut file = File::open(path).ok()?;
        let before = file.metadata().ok().map(|m| (m.len(), m.modified().ok()));
        let mut hasher = Sha256::new();
        let mut buf = vec![0u8; FINGERPRINT_READ_BYTES];
        loop {
            if cancel() { return None; }
            let n = file.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let after = file.metadata().ok().map(|m| (m.len(), m.modified().ok()));
        if before == after {
            return Some(MediaContentId(hasher.finalize().into()));
        }
        // The file moved under the reader: discard this hash and retry.
    }
    None
}

/// Hash the bytes of an already opened file. The caller owns the file
/// lifetime and must validate its source-version stamp around this read.
pub fn hash_open_file(file: &mut File, cancel: &dyn Fn() -> bool) -> Option<MediaContentId> {
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; FINGERPRINT_READ_BYTES];
    loop {
        if cancel() { return None; }
        let n = file.read(&mut buf).ok()?;
        if n == 0 { break; }
        hasher.update(&buf[..n]);
    }
    Some(MediaContentId(hasher.finalize().into()))
}

/// Explicitly non-content identity for a file that could not be hashed
/// stably. It is stat-derived, so any later change replaces it, and it never
/// equals a verified content hash of real bytes.
fn unverified_id(stat: (u64, u64)) -> MediaContentId {
    let mut hasher = Sha256::new();
    hasher.update(b"octavius-unverified-source-v1");
    hasher.update(stat.0.to_le_bytes());
    hasher.update(stat.1.to_le_bytes());
    MediaContentId(hasher.finalize().into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn cancelled_verified_hash_does_not_poison_the_cache() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let path = temp_file("cancelled", &bytes(2_000_000, 7));
        let calls = AtomicUsize::new(0);
        let cancelled = || calls.fetch_add(1, Ordering::Relaxed) >= 1;
        assert!(SourceIdentity::open_verified_cancellable(&path, &cancelled).is_none());
        assert!(SourceIdentity::open_verified(&path).is_some());
        let _ = std::fs::remove_file(path);
    }

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "octavius-media-identity-{}-{}-{}",
            std::process::id(),
            name,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let mut f = File::create(&path).unwrap();
        f.write_all(bytes).unwrap();
        path
    }

    fn bytes(len: usize, seed: u8) -> Vec<u8> {
        (0..len)
            .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
            .collect()
    }

    fn id_of(path: &Path) -> MediaContentId {
        SourceIdentity::open(path).id
    }

    #[test]
    fn identical_content_at_different_paths_has_one_identity() {
        let data = bytes(300_000, 7);
        let a = temp_file("a.mp4", &data);
        let b = temp_file("b.mp4", &data);
        assert_eq!(id_of(&a), id_of(&b));
        let _ = std::fs::remove_file(a);
        let _ = std::fs::remove_file(b);
    }

    #[test]
    fn same_size_modification_anywhere_changes_the_identity() {
        let data = bytes(300_000, 3);
        let path = temp_file("changed.mp4", &data);
        let before = id_of(&path);
        for (label, offset) in [
            ("head", 10usize),
            ("middle", data.len() / 2),
            ("tail", data.len() - 5),
        ] {
            let mut modified = data.clone();
            modified[offset] ^= 0xff;
            assert_eq!(modified.len(), data.len(), "{label}: size must be unchanged");
            std::fs::write(&path, &modified).unwrap();
            let after = id_of(&path);
            assert_ne!(before, after, "{label}: a same-size edit must change identity");
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn unchanged_content_keeps_a_stable_identity() {
        let data = bytes(200_000, 9);
        let path = temp_file("stable.mp4", &data);
        let first = id_of(&path);
        for _ in 0..3 {
            assert_eq!(first, id_of(&path));
        }
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_stat_change_refreshes_the_identity() {
        let path = temp_file("refresh.mp4", &bytes(100_000, 1));
        let mut observed = SourceIdentity::open(&path);
        let first = observed.id;
        let mut changed = bytes(150_000, 2);
        changed.push(0);
        std::fs::write(&path, &changed).unwrap();
        assert!(observed.refresh(&path), "a changed file must report a refresh");
        assert_ne!(first, observed.id);
        assert!(!observed.refresh(&path), "an unchanged file must not refresh");
        let _ = std::fs::remove_file(path);
    }
}
