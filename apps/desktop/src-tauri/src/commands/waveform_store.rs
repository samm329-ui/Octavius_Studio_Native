//! Owner-local persistent waveform chunks. All calls run on analysis workers.
use ner_audio::analysis::channel_waveform::ChannelWaveformLevel;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::SystemTime,
};

const VERSION: u32 = 1;
const MAX_CHUNK: u64 = 32 * 1024 * 1024;
const DISK_BUDGET: u64 = 512 * 1024 * 1024;
static STORE_LOCK: LazyLock<parking_lot::Mutex<()>> = LazyLock::new(Default::default);
static HASHES: LazyLock<parking_lot::Mutex<HashMap<(PathBuf, u64, SystemTime), String>>> =
    LazyLock::new(Default::default);

#[derive(Serialize, Deserialize)]
struct Chunk {
    version: u32,
    key: String,
    level: ChannelWaveformLevel,
}

fn root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Octavius")
        .join("Cache")
        .join("waveforms-v1")
}

fn identity(path: &Path) -> Result<(PathBuf, u64, SystemTime), String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    Ok((
        std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()),
        meta.len(),
        meta.modified().map_err(|e| e.to_string())?,
    ))
}

fn source_hash(
    path: &Path,
    id: &(PathBuf, u64, SystemTime),
    cancel: &dyn Fn() -> bool,
) -> Result<String, String> {
    if let Some(hash) = HASHES.lock().get(id).cloned() {
        return Ok(hash);
    }
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0_u8; 1024 * 1024];
    loop {
        if cancel() {
            return Err("waveform analysis cancelled".into());
        }
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    let hash = hex::encode(digest.finalize());
    if identity(path)? != *id {
        return Err("waveform source changed during hashing".into());
    }
    let mut hashes = HASHES.lock();
    if hashes.len() >= 128 {
        hashes.clear();
    }
    hashes.insert(id.clone(), hash.clone());
    Ok(hash)
}

fn valid(level: &ChannelWaveformLevel) -> bool {
    level.sample_rate > 0
        && level.frames_per_bucket > 0
        && (1..=64).contains(&level.channels)
        && !level.buckets.is_empty()
        && level.buckets.iter().all(|b| {
            b.len() == level.channels
                && b.iter().all(|p| {
                    p.sample_frames > 0
                        && p.sample_frames <= level.frames_per_bucket
                        && p.min.is_finite()
                        && p.max.is_finite()
                        && p.min <= p.max
                        && p.sum_squares.is_finite()
                        && p.sum_squares >= 0.0
                })
        })
}

/// Cache failures are optional. Source identity changes and decode failures are not.
pub fn load_or_analyze(
    path: &Path,
    start: f64,
    end: f64,
    buckets: usize,
    visible: bool,
    cancel: &dyn Fn() -> bool,
) -> Result<ChannelWaveformLevel, String> {
    let id = identity(path)?;
    // A first viewport must not wait for a full-file fingerprint on large
    // media. Background analysis can populate the persistent cache later.
    if visible && id.1 > 32 * 1024 * 1024 && !HASHES.lock().contains_key(&id) {
        let level = ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform(
            path, start, end, buckets, cancel,
        ).map_err(|e| format!("waveform decode failed: {e:#}"))?;
        if cancel() || identity(path)? != id {
            return Err("waveform source changed or cancelled".into());
        }
        return Ok(level);
    }
    let hash = source_hash(path, &id, cancel)?;
    let key = hex::encode(Sha256::digest(
        format!(
            "v{VERSION}|{hash}|auto-audio-stream|{}|{}|{buckets}|f32-per-channel",
            start.to_bits(), end.to_bits()
        )
        .as_bytes(),
    ));
    let dir = root();
    let file = dir.join(format!("{key}.json"));
    if cancel() {
        return Err("waveform analysis cancelled".into());
    }
    if std::fs::metadata(&file).is_ok_and(|m| m.len() <= MAX_CHUNK) {
        if let Ok(bytes) = std::fs::read(&file) {
            if let Ok(chunk) = serde_json::from_slice::<Chunk>(&bytes) {
                if chunk.version == VERSION && chunk.key == key && valid(&chunk.level) {
                    return Ok(chunk.level);
                }
            }
        }
    }
    let level = ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform(
        path, start, end, buckets, cancel,
    )
    .map_err(|e| format!("waveform decode failed: {e:#}"))?;
    if cancel() || identity(path)? != id {
        return Err("waveform source changed or cancelled".into());
    }
    if valid(&level) {
        let _ = persist(&dir, &file, &key, &level);
    }
    Ok(level)
}

fn persist(dir: &Path, file: &Path, key: &str, level: &ChannelWaveformLevel) -> Result<(), String> {
    let _lock = STORE_LOCK.lock();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if file.exists() {
        // Only replace this store's own invalid chunk, never arbitrary files.
        let existing = std::fs::metadata(file)
            .ok()
            .filter(|m| m.len() <= MAX_CHUNK)
            .and_then(|_| std::fs::read(file).ok())
            .and_then(|b| serde_json::from_slice::<Chunk>(&b).ok());
        if existing.is_some_and(|c| c.version == VERSION && c.key == key && valid(&c.level)) {
            return Ok(());
        }
        std::fs::remove_file(file).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec(&Chunk {
        version: VERSION,
        key: key.into(),
        level: level.clone(),
    })
    .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_CHUNK {
        return Ok(());
    }
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                return None;
            }
            let name = path.file_stem()?.to_str()?;
            if name.len() != 64 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let m = e.metadata().ok()?;
            Some((
                m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                path,
                m.len(),
            ))
        })
        .collect();
    entries.sort_by_key(|e| e.0);
    let mut total = entries.iter().map(|e| e.2).sum::<u64>();
    for (_, path, size) in entries {
        if total.saturating_add(bytes.len() as u64) <= DISK_BUDGET {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            total = total.saturating_sub(size);
        }
    }
    if total.saturating_add(bytes.len() as u64) > DISK_BUDGET {
        return Ok(());
    }
    let temp = dir.join(format!("{key}.{}.tmp", std::process::id()));
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&temp, file) {
        let _ = std::fs::remove_file(temp);
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_audio::analysis::channel_waveform::ChannelWaveformBuilder;

    #[test]
    fn persisted_chunks_validate_and_recover_corruption() {
        let dir = std::env::temp_dir().join(format!(
            "octavius-waveform-test-{}-{}", std::process::id(),
            SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let key = "a".repeat(64);
        let file = dir.join(format!("{key}.json"));
        let mut builder = ChannelWaveformBuilder::new(17, 48_000, 2, 2);
        builder.push_interleaved(&[1.0, 0.0, -1.0, 0.5]).unwrap();
        let level = builder.finish();
        persist(&dir, &file, &key, &level).unwrap();
        let chunk: Chunk = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert!(valid(&chunk.level));
        assert_eq!(chunk.level, level);
        std::fs::write(&file, b"invalid").unwrap();
        persist(&dir, &file, &key, &level).unwrap();
        let repaired: Chunk = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(repaired.level, level);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
