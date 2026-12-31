//! Bounded, asynchronous content verification for preparation tickets.
//!
//! File stamps identify observed filesystem versions, not content. The digest
//! is SHA-256 of an opened file. Unsupported filesystems fail closed. A stamp
//! cannot protect against a filesystem that reuses or forges all its version
//! fields, or an undetected change between observations.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

const QUEUE_LIMIT: usize = 16;
const CACHE_LIMIT: usize = 128;
const RETRY_DELAY: Duration = Duration::from_secs(5);
const LEASE_DURATION: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct FileVersion {
    volume: u64,
    file_id: [u8; 16],
    len: u64,
    modified: i64,
    changed: i64,
}

#[cfg(windows)]
fn file_version(file: &File) -> Option<FileVersion> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct Basic {
        created: i64,
        accessed: i64,
        written: i64,
        changed: i64,
        attributes: u32,
    }
    #[repr(C)]
    struct Id {
        volume: u64,
        id: [u8; 16],
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandleEx(
            handle: *mut c_void,
            class: i32,
            info: *mut c_void,
            size: u32,
        ) -> i32;
    }
    // FileBasicInfo = 0, FileIdInfo = 18.
    let mut basic: Basic = unsafe { std::mem::zeroed() };
    let mut id: Id = unsafe { std::mem::zeroed() };
    let handle = file.as_raw_handle();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            0,
            (&mut basic as *mut Basic).cast(),
            std::mem::size_of::<Basic>() as u32,
        ) != 0
            && GetFileInformationByHandleEx(
                handle,
                18,
                (&mut id as *mut Id).cast(),
                std::mem::size_of::<Id>() as u32,
            ) != 0
    };
    if !ok || basic.changed == 0 || id.id == [0; 16] {
        return None;
    }
    Some(FileVersion {
        volume: id.volume,
        file_id: id.id,
        len: file.metadata().ok()?.len(),
        modified: basic.written,
        changed: basic.changed,
    })
}

#[cfg(unix)]
fn file_version(file: &File) -> Option<FileVersion> {
    use std::os::unix::fs::MetadataExt;
    let m = file.metadata().ok()?;
    if !m.is_file() || m.ino() == 0 {
        return None;
    }
    let mut id = [0; 16];
    id[..8].copy_from_slice(&m.ino().to_le_bytes());
    Some(FileVersion {
        volume: m.dev(),
        file_id: id,
        len: m.len(),
        modified: m
            .mtime()
            .checked_mul(1_000_000_000)?
            .checked_add(m.mtime_nsec())?,
        changed: m
            .ctime()
            .checked_mul(1_000_000_000)?
            .checked_add(m.ctime_nsec())?,
    })
}

#[cfg(not(any(windows, unix)))]
fn file_version(_: &File) -> Option<FileVersion> {
    None
}

fn path_version(path: &Path) -> Option<FileVersion> {
    let file = File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    file_version(&file)
}

fn open_for_hash(path: &Path) -> Option<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Deny concurrent writes and deletion while hashing on Windows.
        opts.share_mode(1);
    }
    opts.open(path).ok()
}

/// Only local NTFS currently provides the sharing semantics used by the lease.
#[cfg(windows)]
fn supports_lease(file: &File) -> bool {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFinalPathNameByHandleW(
            handle: *mut c_void,
            path: *mut u16,
            size: u32,
            flags: u32,
        ) -> u32;
        fn GetVolumeInformationByHandleW(
            handle: *mut c_void,
            name: *mut u16,
            name_size: u32,
            serial: *mut u32,
            max_component: *mut u32,
            flags: *mut u32,
            fs_name: *mut u16,
            fs_size: u32,
        ) -> i32;
    }
    let mut path = [0u16; 1024];
    let mut fs = [0u16; 32];
    let handle = file.as_raw_handle();
    let n = unsafe { GetFinalPathNameByHandleW(handle, path.as_mut_ptr(), path.len() as u32, 1) };
    if n == 0 || n as usize >= path.len() {
        return false;
    }
    let resolved = String::from_utf16_lossy(&path[..n as usize]);
    if !resolved.starts_with(r"\\?\Volume{") {
        return false;
    }
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            handle,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            fs.as_mut_ptr(),
            fs.len() as u32,
        )
    };
    let end = fs.iter().position(|&c| c == 0).unwrap_or(fs.len());
    ok != 0 && String::from_utf16_lossy(&fs[..end]).eq_ignore_ascii_case("NTFS")
}

#[cfg(not(windows))]
fn supports_lease(_: &File) -> bool {
    false
}

#[cfg(windows)]
fn stable_path(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    use std::path::Component;
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        let Ok(cwd) = std::env::current_dir() else {
            return false;
        };
        cwd.join(path)
    };
    if absolute
        .components()
        .any(|part| matches!(part, Component::ParentDir))
    {
        return false;
    }
    // Reject reparse points so the pathname cannot redirect to another
    // target while the verified target is leased.
    absolute
        .ancestors()
        .all(|part| std::fs::symlink_metadata(part).is_ok_and(|m| m.file_attributes() & 0x400 == 0))
}

#[cfg(not(windows))]
fn stable_path(_: &Path) -> bool {
    false
}

struct Lease {
    file: Mutex<Option<File>>,
    live: AtomicBool,
    created: Instant,
    expires: Instant,
}

#[derive(Clone)]
pub(crate) struct SourceProof {
    pub digest: [u8; 32],
    lease: Arc<Lease>,
}

impl SourceProof {
    pub(crate) fn is_live(&self) -> bool {
        self.lease.live.load(Ordering::Acquire) && Instant::now() < self.lease.expires
    }
    pub(crate) fn same_lease(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.lease, &other.lease)
    }
    /// Nonblocking. Keep this guard through the actual publication/adoption.
    pub(crate) fn try_hold(&self) -> Option<MutexGuard<'_, Option<File>>> {
        let guard = self.lease.file.try_lock().ok()?;
        (self.is_live() && guard.is_some()).then_some(guard)
    }

    fn close_if_expired(&self) {
        let now = Instant::now();
        let unused = Arc::strong_count(&self.lease) == 1
            && now.duration_since(self.lease.created) > Duration::from_secs(1);
        if now >= self.lease.expires || unused {
            if let Ok(mut file) = self.lease.file.try_lock() {
                self.lease.live.store(false, Ordering::Release);
                file.take();
            }
        }
    }

    fn can_evict(&self) -> bool {
        let Ok(mut file) = self.lease.file.try_lock() else {
            return false;
        };
        if Arc::strong_count(&self.lease) == 1 || Instant::now() >= self.lease.expires {
            self.lease.live.store(false, Ordering::Release);
            file.take();
            true
        } else {
            false
        }
    }

    #[cfg(test)]
    pub(crate) fn expire_for_test(&self) {
        self.lease.live.store(false, Ordering::Release);
        self.lease.file.lock().unwrap().take();
    }
}

enum Entry {
    Pending,
    Ready(SourceProof),
    Failed(Instant),
}

struct Request {
    path: PathBuf,
    version: FileVersion,
}

struct SourceVersions {
    entries: Arc<Mutex<HashMap<FileVersion, Entry>>>,
    sender: mpsc::SyncSender<Request>,
    #[cfg(test)]
    completed: Arc<std::sync::atomic::AtomicUsize>,
}

impl SourceVersions {
    fn start() -> Option<Self> {
        let entries = Arc::new(Mutex::new(HashMap::new()));
        let worker_entries = Arc::clone(&entries);
        let reaper_entries = Arc::downgrade(&entries);
        // This lightweight reaper releases idle/expired handles even while
        // the hash worker is reading another large file.
        std::thread::Builder::new()
            .name("octavius-source-lease-reaper".into())
            .spawn(move || loop {
                std::thread::sleep(Duration::from_millis(100));
                let Some(entries) = reaper_entries.upgrade() else {
                    break;
                };
                let entries = entries.lock().unwrap_or_else(|p| p.into_inner());
                for entry in entries.values() {
                    if let Entry::Ready(proof) = entry {
                        proof.close_if_expired();
                    }
                }
            })
            .ok()?;
        #[cfg(test)]
        let completed = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        #[cfg(test)]
        let worker_completed = Arc::clone(&completed);
        let (sender, receiver) = mpsc::sync_channel::<Request>(QUEUE_LIMIT);
        std::thread::Builder::new()
            .name("octavius-source-identity".into())
            .spawn(move || {
                while let Ok(request) = receiver.recv() {
                    let proof = verify(&request.path, request.version);
                    #[cfg(test)]
                    worker_completed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let mut entries = worker_entries.lock().unwrap_or_else(|p| p.into_inner());
                    entries.insert(
                        request.version,
                        match proof {
                            Some(proof) => Entry::Ready(proof),
                            None => Entry::Failed(Instant::now()),
                        },
                    );
                }
            })
            .ok()?;
        Some(Self {
            entries,
            sender,
            #[cfg(test)]
            completed,
        })
    }

    /// Never waits for hashing. None means no verified version is ready.
    fn request(&self, path: &Path) -> Option<SourceProof> {
        if !stable_path(path) {
            return None;
        }
        let version = path_version(path)?;
        let mut entries = self.entries.lock().unwrap_or_else(|p| p.into_inner());
        match entries.get(&version) {
            Some(Entry::Ready(proof)) => {
                if proof.is_live() {
                    return Some(proof.clone());
                }
                // A concurrent adoption may be holding it, so never wait.
                let mut file = proof.lease.file.try_lock().ok()?;
                // Close the expired lease before replacing its cache entry.
                proof.lease.live.store(false, Ordering::Release);
                file.take();
            }
            Some(Entry::Pending) => return None,
            Some(Entry::Failed(at)) if at.elapsed() < RETRY_DELAY => return None,
            _ => {}
        }
        if entries.len() >= CACHE_LIMIT && !entries.contains_key(&version) {
            let evict = entries.iter().find_map(|(key, entry)| {
                let eligible = match entry {
                    Entry::Pending => false,
                    Entry::Ready(proof) => proof.can_evict(),
                    Entry::Failed(_) => true,
                };
                eligible.then_some(*key)
            });
            if let Some(key) = evict {
                entries.remove(&key);
            } else {
                return None;
            }
        }
        entries.insert(version, Entry::Pending);
        if self
            .sender
            .try_send(Request {
                path: path.to_owned(),
                version,
            })
            .is_err()
        {
            entries.remove(&version);
        }
        None
    }
}

fn verify(path: &Path, version: FileVersion) -> Option<SourceProof> {
    if !stable_path(path) {
        return None;
    }
    let mut file = open_for_hash(path)?;
    if !supports_lease(&file) || file_version(&file)? != version {
        return None;
    }
    // Once the lease is released, timestamps alone cannot prove that the
    // content stayed unchanged. Rehash before issuing another lease.
    let digest = ner_decoder::media_identity::hash_open_file(&mut file, &|| false)?.0;
    if file_version(&file)? != version || path_version(path)? != version || !stable_path(path) {
        return None;
    }
    let created = Instant::now();
    Some(SourceProof {
        digest,
        lease: Arc::new(Lease {
            file: Mutex::new(Some(file)),
            live: AtomicBool::new(true),
            created,
            expires: created + LEASE_DURATION,
        }),
    })
}

pub(crate) fn verified_source(path: &Path) -> Option<SourceProof> {
    static SERVICE: OnceLock<Option<SourceVersions>> = OnceLock::new();
    SERVICE
        .get_or_init(SourceVersions::start)
        .as_ref()?
        .request(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::FileTimes;
    use std::sync::atomic::Ordering;

    fn fixture() -> PathBuf {
        let id = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "octavius-source-version-{}-{id}.bin",
            std::process::id()
        ))
    }

    fn wait(service: &SourceVersions, path: &Path) -> [u8; 32] {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(proof) = service.request(path) {
                return proof.digest;
            }
            assert!(
                Instant::now() < deadline,
                "background verification timed out"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn source_versions_deduplicate_and_detect_timestamp_preserving_write() {
        let path = fixture();
        std::fs::write(&path, b"first source bytes").unwrap();
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        let service = SourceVersions::start().unwrap();
        let first = wait(&service, &path);
        let stamp = path_version(&path).unwrap();
        for _ in 0..100 {
            assert_eq!(service.request(&path).unwrap().digest, first);
        }
        assert_eq!(service.completed.load(Ordering::Relaxed), 1);
        service.request(&path).unwrap().expire_for_test();
        std::thread::sleep(Duration::from_millis(30));
        std::fs::write(&path, b"other source bytes").unwrap();
        OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(modified))
            .unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), stamp.len);
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified
        );
        // Change time can be delayed. Either stamp outcome must still lead
        // to a fresh content hash after the old lease has been released.
        if path_version(&path).unwrap() != stamp {
            assert!(verify(&path, stamp).is_none());
        }
        let second = wait(&service, &path);
        assert_ne!(first, second);
        assert_eq!(service.completed.load(Ordering::Relaxed), 2);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn source_versions_reject_replacement_at_same_path_and_timestamp() {
        let path = fixture();
        let replacement = fixture();
        std::fs::write(&path, b"old content").unwrap();
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        let service = SourceVersions::start().unwrap();
        let old_digest = wait(&service, &path);
        let old_version = path_version(&path).unwrap();
        service.request(&path).unwrap().expire_for_test();
        std::fs::write(&replacement, b"new content").unwrap();
        OpenOptions::new()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_times(FileTimes::new().set_modified(modified))
            .unwrap();
        std::fs::remove_file(&path).unwrap();
        std::fs::rename(&replacement, &path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), old_version.len);
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            modified
        );
        assert_ne!(path_version(&path).unwrap(), old_version);
        // A queued hash for the previous file cannot publish for this path.
        assert!(verify(&path, old_version).is_none());
        assert_ne!(wait(&service, &path), old_digest);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn source_versions_lease_fences_writes_and_expired_adoption() {
        let path = fixture();
        std::fs::write(&path, b"original").unwrap();
        let service = SourceVersions::start().unwrap();
        wait(&service, &path);
        let proof = service.request(&path).unwrap();
        let held = proof.try_hold().unwrap();
        assert!(
            proof.try_hold().is_none(),
            "adoption never waits for a competing holder"
        );
        assert!(OpenOptions::new().write(true).open(&path).is_err());
        drop(held);
        proof.expire_for_test();
        assert!(proof.try_hold().is_none());
        std::fs::write(&path, b"replaced").unwrap();
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn source_versions_rehash_after_lease_even_when_stamp_is_unchanged() {
        let path = fixture();
        std::fs::write(&path, b"unchanged").unwrap();
        let service = SourceVersions::start().unwrap();
        let digest = wait(&service, &path);
        let stamp = path_version(&path).unwrap();
        service.request(&path).unwrap().expire_for_test();
        assert_eq!(path_version(&path), Some(stamp));
        assert_eq!(wait(&service, &path), digest);
        assert_eq!(service.completed.load(Ordering::Relaxed), 2);
        let _ = std::fs::remove_file(path);
    }
}
