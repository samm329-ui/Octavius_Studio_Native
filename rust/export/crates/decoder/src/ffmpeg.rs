//! FFmpeg toolchain facade.
//!
//! Public API re-exported from the `ffmpeg/` submodules:
//! - [`resolver`] — binary discovery and path resolution
//! - [`version`] — version and build-identity validation
//! - [`capabilities`] — cached codec/filter capability detection
//! - [`diagnostics`] — typed, actionable errors
//!
//! Existing bounded-execution helpers (`run_ffmpeg_bounded`, `kill_child_tree`),
//! media probing (`probe_video`, `probe_video_sync_with_timeout`, `parse_video_info`),
//! and diagnostics (`diag_capture_rgba`) remain here — they are unchanged.

pub mod capabilities;
pub mod diagnostics;
pub(crate) mod no_window;
pub mod resolver;
pub mod version;

pub use capabilities::probe_capabilities;
pub use capabilities::FfmpegCapabilities;
pub use diagnostics::{FfmpegIntegrityError, FfmpegMissing, FfmpegTimeout, FfmpegVersionMismatch};
pub use resolver::{
    default_pinned_build, pinned_build_dirs, FfmpegBuildError, PinnedBuild, PINNED_BUILD_DIR,
    PINNED_FFMPEG_HASH, PINNED_FFPROBE_HASH, PINNED_VERSION,
};
pub use version::{parse_version, run_version, validate_build_pair, validate_integrity};

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::process::Command;
use tracing::info;

use crate::types::preview_cancel_error;

// ─── Pinned build identity (recorded values, never read from disk) ─────────

pub const PINNED_ARCHIVE_SHA256: &str =
    "4705843ccaaf54257c16ad90f3e952ece33c17df964ecf7bfdbb0f49c7171077";

pub const PINNED_FFMPEG_EXE_SHA256: &str =
    "3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec";
pub const PINNED_FFPROBE_EXE_SHA256: &str =
    "f0d36ecbbdd3bcfac3efa078c96c7271c2e68b3810595552ac3b7f17e9a65c52";

// ─── Video info ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub(crate) struct VideoInfo {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) fps: f64,
    pub(crate) duration_ms: f64,
    /// The PTS of the LAST video packet — the media's real decoded frame
    /// range, in milliseconds.
    pub(crate) last_pts_ms: Option<f64>,
}

/// Upper bound for one synchronous ffmpeg probe (`-i` header read).
pub const FFMPEG_PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Upper bound for ONE synchronous ffmpeg frame-decode attempt.
pub const FFMPEG_DECODE_TIMEOUT: Duration = Duration::from_secs(15);

/// Kill an ffmpeg child that exceeded its budget and reap it.
pub(crate) fn kill_child_tree(child: &mut std::process::Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Run one ffmpeg child to completion with a hard wall-clock budget.
pub(crate) fn run_ffmpeg_bounded(
    command: &mut StdCommand,
    timeout: Duration,
    op: &'static str,
    path: &Path,
    cancel: &dyn Fn() -> bool,
) -> Result<std::process::Output> {
    use std::io::Read as _;

    tracing::debug!(
        target: "native_preview",
        op,
        timeout_ms = timeout.as_millis() as u64,
        path = %path.display(),
        "ffmpeg.start",
    );
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().context("failed to spawn ffmpeg")?;

    let mut stdout = child.stdout.take();
    let stdout_drain = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(handle) = stdout.as_mut() {
            let _ = handle.read_to_end(&mut buf);
        }
        buf
    });
    let mut stderr = child.stderr.take();
    let stderr_drain = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(handle) = stderr.as_mut() {
            let _ = handle.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait().context("failed to wait on ffmpeg")? {
            Some(status) => {
                let stdout = stdout_drain.join().unwrap_or_default();
                let stderr = stderr_drain.join().unwrap_or_default();
                return Ok(std::process::Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            None => {
                if cancel() {
                    kill_child_tree(&mut child);
                    let _ = stdout_drain.join();
                    let _ = stderr_drain.join();
                    tracing::debug!(
                        target: "native_preview",
                        op,
                        path = %path.display(),
                        "ffmpeg.cancelled",
                    );
                    return Err(preview_cancel_error());
                }
                if Instant::now() >= deadline {
                    kill_child_tree(&mut child);
                    let _ = stdout_drain.join();
                    let _ = stderr_drain.join();
                    tracing::warn!(
                        target: "native_preview",
                        op,
                        timeout_ms = timeout.as_millis() as u64,
                        path = %path.display(),
                        "ffmpeg.timeout",
                    );
                    return Err(FfmpegTimeout::TimedOut {
                        op,
                        timeout,
                        path: path.display().to_string(),
                    }
                    .into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// Split a raw `PATH` value into directory entries, tolerating the malformed
/// shapes real Windows installers leave behind.
pub fn split_path_entries(raw: &std::ffi::OsStr) -> Vec<PathBuf> {
    resolver::split_path_entries(raw)
}

/// Canonical native tool resolver — the ONE implementation shared by the
/// decoder, the muxer, and the native application (`octavius-media`).
///
/// Resolution order (deterministic — every step is a fixed, inspectable rule):
/// 1. `env_var` override (installer / user setting)
/// 2. **Packaged Tauri resource** — `exe_dir/<PINNED_BUILD_DIR>/bin/<name>`
/// 3. Bundled next to the executable (`exe_dir/<name>` and `exe_dir/ffmpeg/<name>`)
/// 4. Filesystem PATH scan
/// 5. Well-known install locations
/// 6. Well-known unix locations
/// 7. `where`/`which` fallback
pub fn resolve_tool(env_var: &str, names: &[&str], unix_paths: &[&str]) -> Option<String> {
    resolver::resolve_tool(env_var, names, unix_paths, Some(PINNED_BUILD_DIR))
}

/// Resolve ffmpeg, preferring the packaged pinned build.
///
/// The resolved pair is validated (integrity + version + pairing) on first
/// use and cached for the lifetime of the process. Environment overrides are
/// honored but the selected binary is still validated against the pinned
/// checksums.
pub fn find_ffmpeg() -> Result<String> {
    let build = validated_runtime()?;
    Ok(build.ffmpeg.to_string_lossy().to_string())
}

/// Resolve ffprobe, preferring the packaged pinned build.
///
/// See [`find_ffmpeg`] for validation and caching behavior.
pub fn find_ffprobe() -> Result<String> {
    let build = validated_runtime()?;
    Ok(build.ffprobe.to_string_lossy().to_string())
}

/// Cached validated runtime identity — resolved once per process.
static VALIDATED_RUNTIME: OnceLock<crate::ffmpeg::version::ValidatedBuild> = OnceLock::new();

/// Resolve and validate the FFmpeg/FFprobe pair, caching the result.
///
/// Resolution order: env override → packaged Tauri resource → bundled next to
/// exe → PATH scan → well-known dirs → unix paths → where/which. The resolved
/// pair is validated against pinned SHA-256 checksums and version pairing.
fn validated_runtime() -> Result<&'static crate::ffmpeg::version::ValidatedBuild, FfmpegBuildError>
{
    if let Some(build) = VALIDATED_RUNTIME.get() {
        return Ok(build);
    }
    let build = resolver::default_pinned_build();
    match resolver::validate_pinned_build(&build) {
        Ok(validated) => Ok(VALIDATED_RUNTIME.get_or_init(|| validated)),
        Err(e) => Err(e),
    }
}

pub(crate) async fn probe_video(path: &Path) -> Result<VideoInfo> {
    let ffmpeg = find_ffmpeg()?;
    let mut cmd = Command::new(&ffmpeg);
    cmd.arg("-i").arg(path).arg("-hide_banner");
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let output = cmd
        .output()
        .await
        .context("Failed to run ffmpeg")?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    parse_video_info(&stderr)
}

/// Process-global probe cache, keyed by canonical path + size + mtime.
///
/// The same file is probed repeatedly during one interpreter life: the media
/// snapshot rebuild opens every provider (each spawns ffprobe), the attach
/// path probes again for its still, and the warm pool registration reprobes.
/// On a 4K file that is 3+ full probes per boot — the content key, not a
/// TTL, is the correctness boundary: a replaced file with the same name
/// re-probes because size/mtime moved.
static PROBE_CACHE: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<(std::path::PathBuf, u64, u64), VideoInfo>>,
> = std::sync::OnceLock::new();

fn probe_cache() -> &'static std::sync::Mutex<std::collections::HashMap<(std::path::PathBuf, u64, u64), VideoInfo>> {
    PROBE_CACHE.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

fn probe_cache_key(path: &Path) -> Option<(std::path::PathBuf, u64, u64)> {
    let canonical = path.canonicalize().ok()?;
    let meta = std::fs::metadata(&canonical).ok()?;
    let size = meta.len();
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((canonical, size, mtime_ns))
}

/// Blocking twin of [`probe_video`], for callers that are not on an async runtime.
pub(crate) fn probe_video_sync_with_timeout(path: &Path, timeout: Duration) -> Result<VideoInfo> {
    if timeout.is_zero() {
        return Err(FfmpegTimeout::TimedOut {
            op: "probe",
            timeout,
            path: path.display().to_string(),
        }
        .into());
    }
    if let Some(key) = probe_cache_key(path) {
        if let Some(cached) = probe_cache().lock().ok().and_then(|m| m.get(&key).cloned()) {
            return Ok(cached);
        }
    }
    let ffmpeg = find_ffmpeg()?;
    let mut cmd = StdCommand::new(&ffmpeg);
    no_window::no_window(&mut cmd);
    cmd.arg("-i").arg(path).arg("-hide_banner");
    let output = run_ffmpeg_bounded(
        &mut cmd,
        timeout.min(FFMPEG_PROBE_TIMEOUT),
        "probe",
        path,
        &|| false,
    )
    .context("Failed to run ffmpeg")?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut info = parse_video_info(&stderr)?;
    info.last_pts_ms = probe_last_video_pts(path, info.duration_ms, timeout);
    if let Some(key) = probe_cache_key(path) {
        if let Ok(mut map) = probe_cache().lock() {
            map.insert(key, info.clone());
        }
    }
    Ok(info)
}

/// The PTS of the media's last video packet, in milliseconds.
pub(crate) fn probe_last_video_pts(
    path: &Path,
    duration_ms: f64,
    timeout: Duration,
) -> Option<f64> {
    let ffprobe = find_ffprobe().ok()?;
    let start_sec = (duration_ms / 1000.0 - 2.0).max(0.0);
    let mut cmd = StdCommand::new(&ffprobe);
    no_window::no_window(&mut cmd);
    cmd.arg("-v")
        .arg("error")
        .arg("-read_intervals")
        .arg(format!("{start_sec:.3}"))
        .arg("-select_streams")
        .arg("v:0")
        .arg("-show_entries")
        .arg("packet=pts_time")
        .arg("-of")
        .arg("csv=p=0")
        .arg(path);
    let output = run_ffmpeg_bounded(
        &mut cmd,
        timeout.min(FFMPEG_PROBE_TIMEOUT),
        "probe-last-pts",
        path,
        &|| false,
    )
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    stdout
        .lines()
        .filter_map(|line| line.trim().parse::<f64>().ok())
        .filter(|pts| pts.is_finite() && *pts >= 0.0)
        .fold(None::<f64>, |acc, pts| {
            Some(match acc {
                Some(best) if best >= pts => best,
                _ => pts,
            })
        })
        .map(|pts| pts * 1000.0)
}

pub(crate) fn parse_video_info(output: &str) -> Result<VideoInfo> {
    let mut width = 0u32;
    let mut height = 0u32;
    let mut fps = 30.0f64;
    let mut duration_ms = 0.0f64;

    for line in output.lines() {
        let line = line.trim();
        if line.contains("Video:") {
            for word in line.split_whitespace() {
                if let Some(x_pos) = word.find('x') {
                    let before = &word[..x_pos];
                    let after = &word[x_pos + 1..];
                    let before_clean: String =
                        before.chars().take_while(|c| c.is_ascii_digit()).collect();
                    let after_clean: String =
                        after.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let (Ok(w), Ok(h)) =
                        (before_clean.parse::<u32>(), after_clean.parse::<u32>())
                    {
                        if w > 0 && h > 0 {
                            width = w;
                            height = h;
                            break;
                        }
                    }
                }
            }
            if let Some(pos) = line.find(" fps") {
                let before = &line[..pos];
                if let Some(sp) = before.rfind(' ') {
                    let fps_str = &before[sp + 1..];
                    if fps_str.contains('/') {
                        let parts: Vec<&str> = fps_str.split('/').collect();
                        if parts.len() == 2 {
                            if let (Ok(n), Ok(d)) = (
                                parts[0].trim().parse::<f64>(),
                                parts[1].trim().parse::<f64>(),
                            ) {
                                if d > 0.0 {
                                    fps = n / d;
                                }
                            }
                        }
                    } else if let Ok(f) = fps_str.parse::<f64>() {
                        fps = f;
                    }
                }
            }
        }
        if let Some(pos) = line.find("Duration: ") {
            let dur = &line[pos + 10..];
            if let Some(end) = dur.find(|c: char| !c.is_ascii_digit() && c != ':' && c != '.') {
                duration_ms = parse_duration_ms(&dur[..end]);
            }
        }
    }

    if width == 0 || height == 0 {
        anyhow::bail!("Could not parse video dimensions");
    }
    Ok(VideoInfo {
        width,
        height,
        fps,
        duration_ms,
        last_pts_ms: None,
    })
}

pub(crate) fn parse_duration_ms(dur: &str) -> f64 {
    let parts: Vec<&str> = dur.split(':').collect();
    if parts.len() == 3 {
        if let (Ok(h), Ok(m), Ok(s)) = (
            parts[0].parse::<f64>(),
            parts[1].parse::<f64>(),
            parts[2].parse::<f64>(),
        ) {
            return (h * 3600.0 + m * 60.0 + s) * 1000.0;
        }
    }
    0.0
}

// ─── Diagnostic capture (gated by NATIVE_DIAG env var) ───────────────────────

pub(crate) fn is_diagnostic_enabled() -> bool {
    std::env::var("NATIVE_DIAG").is_ok()
}

pub(crate) fn diag_capture_rgba(data: &[u8], width: u32, height: u32, label: &str, frame_id: &str) {
    if !is_diagnostic_enabled() {
        return;
    }
    let dir = Path::new("diag_dump");
    let _ = std::fs::create_dir_all(dir);

    let rgba_path = dir.join(format!("{}_{}_{}x{}.rgba", label, frame_id, width, height));
    let _ = std::fs::write(&rgba_path, data);

    let n = data.len() / 4;
    let mut r_min = 255u8;
    let mut r_max = 0u8;
    let mut r_sum = 0u64;
    let mut g_min = 255u8;
    let mut g_max = 0u8;
    let mut g_sum = 0u64;
    let mut b_min = 255u8;
    let mut b_max = 0u8;
    let mut b_sum = 0u64;
    let mut a_min = 255u8;
    let mut a_max = 0u8;
    let mut a_sum = 0u64;
    for chunk in data.chunks(4) {
        let (r, g, b, a) = (chunk[0], chunk[1], chunk[2], chunk[3]);
        r_min = r_min.min(r);
        r_max = r_max.max(r);
        r_sum += r as u64;
        g_min = g_min.min(g);
        g_max = g_max.max(g);
        g_sum += g as u64;
        b_min = b_min.min(b);
        b_max = b_max.max(b);
        b_sum += b as u64;
        a_min = a_min.min(a);
        a_max = a_max.max(a);
        a_sum += a as u64;
    }
    let nf = n as f64;
    info!(
        "[DIAG] {} {} {}x{} bytes={} R({}-{})/G({}-{})/B({}-{})/A({}-{}) mean=({:.0},{:.0},{:.0},{:.0})",
        label, frame_id, width, height, data.len(),
        r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max,
        r_sum as f64 / nf, g_sum as f64 / nf, b_sum as f64 / nf, a_sum as f64 / nf,
    );
}
