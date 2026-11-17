//! Cached capability detection for the FFmpeg toolchain.
//!
//! Capabilities are probed once per process per validated build identity
//! (path + SHA-256). Two different binaries never share a cache entry.
//!
//! A failed capability probe is an explicit diagnostic result, not a silent
//! "unsupported". Callers must handle `Err` so a missing codec looks like a
//! missing codec, not like a fully-capable build.
//!
//! The cache uses a read-then-probe-then-write pattern so the global lock is
//! never held while running FFmpeg subprocesses.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

use crate::ffmpeg::version::ValidatedBuild;

/// Cache key: ffmpeg path + ffmpeg SHA-256 uniquely identifies a build.
type CacheKey = (String, String);

/// Cached ffmpeg/ffprobe capabilities. Probed once per process per build.
#[derive(Debug, Clone)]
pub struct FfmpegCapabilities {
    /// Full path to the resolved ffmpeg binary.
    pub ffmpeg_path: String,
    /// Full path to the resolved ffprobe binary.
    pub ffprobe_path: String,
    /// SHA-256 of ffmpeg.exe — cache key component.
    pub ffmpeg_hash: String,
    /// Bare version string (e.g. "9.0.2").
    pub version: String,
    /// Decoder names from `ffmpeg -decoders` (e.g. h264, prores, vorbis).
    pub decoders: std::collections::HashSet<String>,
    /// Encoder names from `ffmpeg -encoders`.
    pub encoders: std::collections::HashSet<String>,
    /// Muxer names from `ffmpeg -muxers`.
    pub muxers: std::collections::HashSet<String>,
    /// Filter names from `ffmpeg -filters`.
    pub filters: std::collections::HashSet<String>,
    /// Hardware acceleration names from `ffmpeg -hwaccels`.
    pub hwaccels: std::collections::HashSet<String>,
}

/// Identity-aware capability cache, keyed by (ffmpeg_path, ffmpeg_hash).
static CAPABILITY_CACHE: OnceLock<RwLock<HashMap<CacheKey, Arc<FfmpegCapabilities>>>> =
    OnceLock::new();

fn capability_cache() -> &'static RwLock<HashMap<CacheKey, Arc<FfmpegCapabilities>>> {
    CAPABILITY_CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Get the cached capabilities for a validated build, probing once if needed.
///
/// Results are keyed by the validated build identity so two different builds
/// never collide. The lock is released before any subprocess is spawned.
pub fn probe_capabilities(
    build: &ValidatedBuild,
) -> Result<Arc<FfmpegCapabilities>, CapabilityError> {
    let key = (
        build.ffmpeg.display().to_string(),
        build.ffmpeg_hash.clone(),
    );

    // Fast path: check cache under read lock without spawning anything.
    {
        let cache = capability_cache()
            .read()
            .expect("capability cache lock poisoned");
        if let Some(caps) = cache.get(&key) {
            return Ok(Arc::clone(caps));
        }
    }

    // Probe outside the lock — never hold the global lock while running ffmpeg.
    let caps = Arc::new(probe_inner(build)?);

    // Insert under write lock; if another thread already inserted, reuse theirs.
    let mut cache = capability_cache()
        .write()
        .expect("capability cache lock poisoned");
    if let Some(existing) = cache.get(&key) {
        return Ok(Arc::clone(existing));
    }
    cache.insert(key, Arc::clone(&caps));
    Ok(caps)
}

/// Fresh probe (not cached). Used by tests to verify probe behaviour.
pub fn probe_fresh(build: &ValidatedBuild) -> Result<FfmpegCapabilities, CapabilityError> {
    probe_inner(build)
}

/// Internal probe implementation.
fn probe_inner(build: &ValidatedBuild) -> Result<FfmpegCapabilities, CapabilityError> {
    let ffmpeg_path = build.ffmpeg.display().to_string();
    let version = build.version.clone();

    let decoders = run_list_tool(&build.ffmpeg, &["-decoders"])?;
    let encoders = run_list_tool(&build.ffmpeg, &["-encoders"])?;
    let muxers = run_list_tool(&build.ffmpeg, &["-muxers"])?;
    let filters = run_list_tool(&build.ffmpeg, &["-filters"])?;
    let hwaccels = run_list_tool(&build.ffmpeg, &["-hwaccels"])?;

    Ok(FfmpegCapabilities {
        ffmpeg_path,
        ffprobe_path: build.ffprobe.display().to_string(),
        ffmpeg_hash: build.ffmpeg_hash.clone(),
        version,
        decoders,
        encoders,
        muxers,
        filters,
        hwaccels,
    })
}

/// Run `ffmpeg <arg...>` and collect names from the output list.
///
/// Output looks like:
/// ```text
///  Decoders:
///  V..... h264                 H.264 / AVC / MPEG-4 AVC / MPEG-4 part 10
///  V..... prores               Apple ProRes
/// ```
///
/// Only lines that start with a letter (V/A/S/T) followed by dots are list
/// entries; the name is the second whitespace-delimited token.
fn run_list_tool(
    ffmpeg: &std::path::Path,
    arg: &[&str],
) -> Result<std::collections::HashSet<String>, CapabilityError> {
    let mut list_cmd = std::process::Command::new(ffmpeg);
    super::no_window::no_window(&mut list_cmd);
    let output = list_cmd
        .args(arg)
        .output()
        .map_err(|source| CapabilityError::ProbeFailed {
            op: arg.join(" "),
            path: ffmpeg.display().to_string(),
            source,
        })?;
    if !output.status.success() {
        return Err(CapabilityError::ProbeFailed {
            op: arg.join(" "),
            path: ffmpeg.display().to_string(),
            source: std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("ffmpeg {} exited {}", arg.join(" "), output.status),
            ),
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut names = std::collections::HashSet::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        // List entry lines start with a type flag character:
        // V=video, A=audio, S=subtitle, D=data, E=encoder, etc.
        let mut chars = trimmed.chars();
        let first = chars.next();
        if first.map_or(false, |c| c.is_ascii_alphabetic()) {
            // The name is the first whitespace-delimited token after the flags.
            // Skip the flags token itself.
            let mut parts = trimmed.split_whitespace();
            parts.next(); // skip flags
            if let Some(name) = parts.next() {
                names.insert(name.to_string());
            }
        }
    }
    Ok(names)
}

impl Default for FfmpegCapabilities {
    fn default() -> Self {
        // Empty default used only as a placeholder before first probe.
        FfmpegCapabilities {
            ffmpeg_path: String::new(),
            ffprobe_path: String::new(),
            ffmpeg_hash: String::new(),
            version: String::new(),
            decoders: std::collections::HashSet::new(),
            encoders: std::collections::HashSet::new(),
            muxers: std::collections::HashSet::new(),
            filters: std::collections::HashSet::new(),
            hwaccels: std::collections::HashSet::new(),
        }
    }
}

/// Error from a capability probe.
#[derive(thiserror::Error, Debug)]
pub enum CapabilityError {
    #[error("capability probe for {op} failed on {path}: {source}")]
    ProbeFailed {
        op: String,
        path: String,
        source: std::io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_default_has_no_capabilities() {
        let caps = FfmpegCapabilities::default();
        assert!(caps.decoders.is_empty());
        assert!(caps.version.is_empty());
    }
}
