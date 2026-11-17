//! Version and build-identity validation.
//!
//! The pinned build is identified by three independent facts, each verified
//! separately:
//!
//! 1. **Bytes** — SHA-256 of the executable, compared to the recorded value.
//! 2. **Identity** — the version string reported by `<tool> -version`.
//! 3. **Pairing** — ffmpeg and ffprobe report the *same* version, so they are
//!    from the same build.
//!
//! None of these three is sufficient alone. A missing binary is not an
//! integrity failure; a wrong-hash binary is not a version mismatch; two
//! different-but-valid builds are not an integrity failure. Keeping the three
//! distinct keeps the diagnostics actionable.

use std::path::Path;
use std::process::Command;

use crate::ffmpeg::diagnostics::{FfmpegIntegrityError, FfmpegMissing, FfmpegVersionMismatch};
use sha2::Digest;

/// Parse the version token from `ffmpeg -version` / `ffprobe -version` output.
///
/// The first line looks like:
/// `ffmpeg version 9.0.2-essentials_build-www.gyan.dev Copyright ...`
///
/// Returns the bare version token (e.g. `"9.0.2"`) with any build suffix
/// stripped, or `None` if the output does not contain a recognisable header.
pub fn parse_version(output: &str) -> Option<String> {
    for line in output.lines() {
        let line = line.trim();
        if line.starts_with("ffmpeg version ") || line.starts_with("ffprobe version ") {
            let after = line
                .trim_start_matches("ffmpeg version ")
                .trim_start_matches("ffprobe version ");
            let version_token = after.split_whitespace().next()?;
            let bare = version_token.split('-').next().unwrap_or(version_token);
            return Some(bare.to_string());
        }
    }
    None
}

/// Run `<path> -version` and return the parsed bare version.
pub fn run_version(path: &Path) -> Result<String, FfmpegMissing> {
    let mut cmd = Command::new(path);
    super::no_window::no_window(&mut cmd);
    let output = cmd
        .arg("-version")
        .output()
        .map_err(|_source| FfmpegMissing::ToolNotFound {
            tool: path.display().to_string(),
        })?;
    if !output.status.success() {
        return Err(FfmpegMissing::ToolNotFound {
            tool: format!("{} exited non-zero on -version", path.display()),
        });
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_version(&stdout).ok_or_else(|| FfmpegMissing::ToolNotFound {
        tool: format!("could not parse version from {}", path.display()),
    })
}

/// Validate that ffmpeg and ffprobe are from the same build.
///
/// Returns `Ok(())` if both report the same bare version, or a typed
/// [`FfmpegVersionMismatch`] otherwise. Never silently pairs executables from
/// different builds.
pub fn validate_build_pair(
    ffmpeg_path: &Path,
    ffprobe_path: &Path,
) -> Result<(), FfmpegVersionMismatch> {
    let ffmpeg = run_version(ffmpeg_path).map_err(|_| FfmpegVersionMismatch::PairMismatch {
        ffmpeg: "<unparseable>".to_string(),
        ffprobe: "<unparseable>".to_string(),
    })?;
    let ffprobe = run_version(ffprobe_path).map_err(|_| FfmpegVersionMismatch::PairMismatch {
        ffmpeg: ffmpeg.clone(),
        ffprobe: "<unparseable>".to_string(),
    })?;
    if ffmpeg != ffprobe {
        return Err(FfmpegVersionMismatch::PairMismatch { ffmpeg, ffprobe });
    }
    Ok(())
}

/// Verify that the bytes at `path` match the pinned build's recorded SHA-256.
///
/// Returns the actual hash on success so callers can cache the binary
/// identity without re-hashing.
pub fn validate_integrity(path: &Path, expected: &str) -> Result<String, FfmpegIntegrityError> {
    let actual = sha256_file(path).map_err(|source| FfmpegIntegrityError::ReadError {
        path: path.display().to_string(),
        source,
    })?;
    if actual.to_lowercase() != expected.to_lowercase() {
        return Err(FfmpegIntegrityError::ChecksumMismatch {
            path: path.display().to_string(),
            actual: actual.clone(),
            expected: expected.to_string(),
        });
    }
    Ok(actual)
}

/// Compute the SHA-256 of a file, streaming so a 100 MiB binary never loads
/// whole into memory.
fn sha256_file(path: &Path) -> Result<String, std::io::Error> {
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha2::Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// The fully-validated identity of a resolved FFmpeg build.
#[derive(Debug, Clone)]
pub struct ValidatedBuild {
    pub ffmpeg: std::path::PathBuf,
    pub ffprobe: std::path::PathBuf,
    pub version: String,
    pub ffmpeg_hash: String,
    pub ffprobe_hash: String,
}
