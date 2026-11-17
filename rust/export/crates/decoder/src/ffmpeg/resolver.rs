//! Binary discovery and path resolution.
//!
//! Resolution order (deterministic — every step is a fixed, inspectable rule):
//!
//! 1. `env_var` override (installer / user setting) — explicit override wins.
//! 2. **Packaged Tauri resource** — `exe_dir/ffmpeg-9.0.2-essentials_build/bin/<name>`
//!    (default for production distribution).
//! 3. Bundled next to the executable (`exe_dir/<name>` and `exe_dir/ffmpeg/<name>`).
//! 4. Filesystem PATH scan — using [`split_path_entries`] so quoted/glued PATH
//!    is still usable.
//! 5. Well-known install locations (WinGet Links, Chocolatey, Scoop,
//!    `C:\ffmpeg\<version>\bin`, `%ProgramFiles%\ffmpeg\<version>\bin`).
//! 6. Well-known unix locations.
//! 7. `where`/`which` fallback.
//!
//! Step 2 is NEW in this phase: the packaged pinned build is the default for
//! production distribution. The resolver never silently falls back to an
//! arbitrary older PATH installation once the packaged build exists.

use std::path::{Path, PathBuf};

use crate::ffmpeg::version::{validate_build_pair, validate_integrity, ValidatedBuild};

/// Recorded pinned build values (never read from disk).
pub const PINNED_BUILD_DIR: &str = "ffmpeg-9.0.2-essentials_build";
pub const PINNED_FFMPEG_HASH: &str =
    "3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec";
pub const PINNED_FFPROBE_HASH: &str =
    "f0d36ecbbdd3bcfac3efa078c96c7271c2e68b3810595552ac3b7f17e9a65c52";
pub const PINNED_VERSION: &str = "9.0.2";

/// The pinned build identity (recorded values, never read from disk).
#[derive(Debug, Clone)]
pub struct PinnedBuild {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub expected_ffmpeg_hash: &'static str,
    pub expected_ffprobe_hash: &'static str,
    pub expected_version: &'static str,
}

/// Construct the default [`PinnedBuild`] by resolving the pinned build
/// directory candidates and checking for the actual executables.
///
/// Returns a `PinnedBuild` with the first located `ffmpeg.exe` and
/// `ffprobe.exe`. If neither is found, the paths are empty and
/// [`validate_pinned_build`] will report `Missing`.
pub fn default_pinned_build() -> PinnedBuild {
    let dirs = pinned_build_dirs(PINNED_BUILD_DIR);

    let ffmpeg = dirs
        .iter()
        .find_map(|dir| {
            let p = dir.join("ffmpeg.exe");
            p.is_file().then_some(p)
        })
        .unwrap_or_default();

    let ffprobe = dirs
        .iter()
        .find_map(|dir| {
            let p = dir.join("ffprobe.exe");
            p.is_file().then_some(p)
        })
        .unwrap_or_default();

    PinnedBuild {
        ffmpeg,
        ffprobe,
        expected_ffmpeg_hash: PINNED_FFMPEG_HASH,
        expected_ffprobe_hash: PINNED_FFPROBE_HASH,
        expected_version: PINNED_VERSION,
    }
}

/// Returns the staged pinned build directory candidates, in priority order.
///
/// 1. Next to the executable (`exe_dir/<build-dir>/bin`) — production packages.
/// 2. Inside the crate source tree (`CARGO_MANIFEST_DIR/<build-dir>/bin`) — dev.
/// 3. Current working directory (tests and CI).
pub fn pinned_build_dirs(build_dir: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join(build_dir).join("bin"));
        }
    }

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    out.push(manifest_dir.join(build_dir).join("bin"));

    if let Ok(cwd) = std::env::current_dir() {
        out.push(cwd.join(build_dir).join("bin"));
    }

    out
}

/// Validate a pinned build end-to-end: integrity, version, and pairing.
///
/// Returns the resolved binary identity on success. On failure the specific
/// error type names the exact problem — integrity, missing, or version mismatch.
pub fn validate_pinned_build(build: &PinnedBuild) -> Result<ValidatedBuild, FfmpegBuildError> {
    if !build.ffmpeg.is_file() || !build.ffprobe.is_file() {
        return Err(FfmpegBuildError::Missing(
            crate::ffmpeg::diagnostics::FfmpegMissing::ToolNotFound {
                tool: build.ffmpeg.display().to_string(),
            },
        ));
    }

    let ffmpeg_hash = validate_integrity(&build.ffmpeg, build.expected_ffmpeg_hash)
        .map_err(FfmpegBuildError::Integrity)?;
    let ffprobe_hash = validate_integrity(&build.ffprobe, build.expected_ffprobe_hash)
        .map_err(FfmpegBuildError::Integrity)?;

    let version = crate::ffmpeg::version::run_version(&build.ffmpeg).map_err(|_| {
        FfmpegBuildError::Missing(crate::ffmpeg::diagnostics::FfmpegMissing::ToolNotFound {
            tool: build.ffmpeg.display().to_string(),
        })
    })?;
    validate_build_pair(&build.ffmpeg, &build.ffprobe).map_err(FfmpegBuildError::Version)?;

    Ok(ValidatedBuild {
        ffmpeg: build.ffmpeg.clone(),
        ffprobe: build.ffprobe.clone(),
        version,
        ffmpeg_hash,
        ffprobe_hash,
    })
}

/// Aggregate error for build validation, covering all three failure families.
#[derive(thiserror::Error, Debug)]
pub enum FfmpegBuildError {
    #[error("{0}")]
    Missing(crate::ffmpeg::diagnostics::FfmpegMissing),
    #[error("{0}")]
    Integrity(crate::ffmpeg::diagnostics::FfmpegIntegrityError),
    #[error("{0}")]
    Version(crate::ffmpeg::diagnostics::FfmpegVersionMismatch),
}

/// Split a raw `PATH` value into directory entries, tolerating the malformed
/// shapes real Windows installers leave behind (quoted elements).
pub fn split_path_entries(raw: &std::ffi::OsStr) -> Vec<PathBuf> {
    let lossy = raw.to_string_lossy();
    let mut out = Vec::new();
    for chunk in lossy.split(';') {
        let trimmed = chunk.trim().trim_matches('"').trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push(PathBuf::from(trimmed));
    }
    out
}

/// Deterministic well-known install locations, tried after PATH.
#[cfg(windows)]
pub(crate) fn well_known_dirs() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let env = |k: &str| std::env::var(k).ok();
    if let Some(la) = env("LOCALAPPDATA") {
        out.push(PathBuf::from(&la).join("Microsoft/WinGet/Links"));
    }
    if let Some(pd) = env("ProgramData") {
        out.push(PathBuf::from(&pd).join("chocolatey/bin"));
    }
    if let Some(up) = env("USERPROFILE") {
        out.push(PathBuf::from(&up).join("scoop/shims"));
    }
    let mut roots: Vec<PathBuf> = vec![PathBuf::from("C:/ffmpeg")];
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(pf) = env(var) {
            roots.push(PathBuf::from(pf).join("ffmpeg"));
        }
    }
    for root in roots {
        out.push(root.clone());
        out.push(root.join("bin"));
        if let Ok(entries) = std::fs::read_dir(&root) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    out.push(p.join("bin"));
                }
            }
        }
    }
    out
}

/// Canonical native tool resolver.
///
/// Resolution order:
/// 1. env override
/// 2. packaged Tauri resource (`exe_dir/<build-dir>/bin/<name>`)
/// 3. bundled next to exe
/// 4. PATH scan
/// 5. well-known dirs
/// 6. unix paths
/// 7. where/which fallback
pub fn resolve_tool(
    env_var: &str,
    names: &[&str],
    unix_paths: &[&str],
    build_dir: Option<&str>,
) -> Option<String> {
    // 1. env override
    if let Ok(p) = std::env::var(env_var) {
        if Path::new(&p).exists() {
            return Some(p);
        }
    }

    // 2. packaged Tauri resource (NEW: default for production distribution)
    if let Some(dir) = build_dir {
        for cand in pinned_build_dirs(dir) {
            for name in names {
                let p = cand.join(name);
                if p.is_file() {
                    return Some(p.to_string_lossy().into_owned());
                }
            }
        }
    }

    // 3. bundled next to executable
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sub = dir.join("ffmpeg");
            for base in [dir, sub.as_path()] {
                for name in names {
                    let p = base.join(name);
                    if p.is_file() {
                        return Some(p.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }

    // 4. Filesystem PATH scan.
    let mut scan_dirs: Vec<PathBuf> = Vec::new();
    if let Some(path_var) = std::env::var_os("PATH") {
        scan_dirs.extend(split_path_entries(&path_var));
    }
    #[cfg(windows)]
    scan_dirs.extend(well_known_dirs());
    for dir in scan_dirs {
        if dir.as_os_str().is_empty() {
            continue;
        }
        for name in names {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p.to_string_lossy().into_owned());
            }
        }
    }

    // 5. Well-known unix locations
    for candidate in unix_paths {
        if Path::new(candidate).is_file() {
            return Some(candidate.to_string());
        }
    }

    // 6. where / which fallback
    #[cfg(windows)]
    for name in names {
        let mut where_cmd = std::process::Command::new("where");
        crate::ffmpeg::no_window::no_window(&mut where_cmd);
        if let Ok(output) = where_cmd.arg(name).output() {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                if let Some(first_line) = stdout.lines().next() {
                    let p = first_line.trim();
                    if !p.is_empty() && Path::new(p).exists() {
                        return Some(p.to_string());
                    }
                }
            }
        }
    }
    #[cfg(unix)]
    for name in names {
        if let Ok(output) = std::process::Command::new("which").arg(name).output() {
            if output.status.success() {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let p = stdout.lines().next().unwrap_or("").trim();
                if !p.is_empty() {
                    return Some(p.to_string());
                }
            }
        }
    }

    None
}

/// Resolve ffmpeg, preferring the packaged pinned build.
pub fn find_ffmpeg(build_dir: Option<&str>) -> Result<String, std::io::Error> {
    resolve_tool(
        "OCTAVIUS_FFMPEG",
        &["ffmpeg.exe", "ffmpeg"],
        &["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"],
        build_dir,
    )
    .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "ffmpeg not found"))
}

/// Resolve ffprobe, preferring the packaged pinned build.
pub fn find_ffprobe(build_dir: Option<&str>) -> Result<String, std::io::Error> {
    resolve_tool(
        "OCTAVIUS_FFPROBE",
        &["ffprobe.exe", "ffprobe"],
        &["/usr/bin/ffprobe", "/usr/local/bin/ffprobe"],
        build_dir,
    )
    .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "ffprobe not found"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [Test] default_pinned_build resolves actual paths from staged build dir.
    #[test]
    fn default_pinned_build_resolves_real_paths() {
        let build = default_pinned_build();
        assert!(
            !build.ffmpeg.as_os_str().is_empty(),
            "ffmpeg path should not be empty"
        );
        assert!(
            !build.ffprobe.as_os_str().is_empty(),
            "ffprobe path should not be empty"
        );
        assert!(build.ffmpeg.is_file(), "ffmpeg should exist on disk");
        assert!(build.ffprobe.is_file(), "ffprobe should exist on disk");
        assert_eq!(build.expected_ffmpeg_hash, PINNED_FFMPEG_HASH);
        assert_eq!(build.expected_ffprobe_hash, PINNED_FFPROBE_HASH);
        assert_eq!(build.expected_version, PINNED_VERSION);
    }

    /// [Test] default_pinned_build on a wrong build dir yields empty paths.
    #[test]
    fn default_pinned_build_wrong_dir_is_empty() {
        let dirs = pinned_build_dirs("nonexistent-build-dir-12345");
        let ffmpeg = dirs.iter().find_map(|dir| {
            let p = dir.join("ffmpeg.exe");
            p.is_file().then_some(p)
        });
        let ffprobe = dirs.iter().find_map(|dir| {
            let p = dir.join("ffprobe.exe");
            p.is_file().then_some(p)
        });
        assert!(ffmpeg.is_none(), "wrong dir should not find ffmpeg");
        assert!(ffprobe.is_none(), "wrong dir should not find ffprobe");
    }

    /// [Test] pinned_build_dirs returns non-empty candidates.
    #[test]
    fn pinned_build_dirs_returns_candidates() {
        let dirs = pinned_build_dirs(PINNED_BUILD_DIR);
        assert!(!dirs.is_empty(), "should have at least one candidate dir");
        // The manifest-dir candidate should be present.
        let manifest_candidate = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(PINNED_BUILD_DIR)
            .join("bin");
        assert!(
            dirs.contains(&manifest_candidate),
            "manifest-dir candidate should be in list: {:?}",
            dirs
        );
    }
}
