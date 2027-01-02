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
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::process::Stdio;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tokio::process::Command;
use ner_color::source::{ConversionBackend, DecodedColorMetadata, SourceColorMetadata};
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
    /// Codec name from the `Video:` probe line (e.g. `h264`, `hevc`).
    pub(crate) codec: Option<String>,
    /// Codec profile from the `Video:` probe line (e.g. `High`, `Main 10`).
    pub(crate) profile: Option<String>,
    /// Pixel format from the `Video:` probe line (e.g. `yuv420p`,
    /// `yuv420p10le`). Bit depth is derived from this, not guessed.
    pub(crate) pixel_format: Option<String>,
    /// Source colour metadata captured from the ffprobe header query (EO08
    /// increment 2b). The `ffmpeg -i` line collapses colour tags
    /// ambiguously, so the exact `color_range`/`color_space`/`color_transfer`/
    /// `color_primaries` fields are read from ffprobe instead.
    pub(crate) color: SourceColorMetadata,
}

/// Upper bound for one synchronous ffmpeg probe (`-i` header read).
pub const FFMPEG_PROBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Upper bound for ONE synchronous ffmpeg frame-decode attempt.
pub const FFMPEG_DECODE_TIMEOUT: Duration = Duration::from_secs(15);

/// Kill an ffmpeg child that exceeded its budget and reap it.
pub(crate) fn kill_child_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let pid = child.id();
        let _ = StdCommand::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
    // Additive: records into the thread-local still timeline when a private
    // still decode is in flight; a no-op for all other ffmpeg callers.
    crate::still_timeline::note_child_killed_and_reaped();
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
                    crate::still_timeline::note_cancel_observed();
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

/// Collect a spawned child's piped output with a bounded lifecycle:
/// stderr and stdout both drain on their own threads (stdout prefix
/// of at most `cap` bytes retained, remainder sunk so the child can
/// never block on a full pipe), while this thread polls the child
/// against `timeout` and `cancel`. Cancellation or timeout kills and
/// reaps the child (`kill_child_tree`) and joins both drains before
/// returning the canonical cancel sentinel / typed `FfmpegTimeout`.
/// Used by the one-shot audio/image decode paths, which previously
/// read stdout to EOF before touching stderr (pipe deadlock) and had
/// no deadline at all.
pub(crate) fn collect_piped_child_output(
    child: &mut std::process::Child,
    mut stdout_buf: Vec<u8>,
    cap: u64,
    timeout: Duration,
    cancel: &dyn Fn() -> bool,
    op: &'static str,
    path: &Path,
) -> Result<(Vec<u8>, std::process::ExitStatus, String)> {
    use std::io::Read as _;
    let mut stderr = child.stderr.take();
    let stderr_drain = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(handle) = stderr.as_mut() {
            let _ = handle.read_to_end(&mut buf);
        }
        buf
    });
    let Some(mut stdout) = child.stdout.take() else {
        kill_child_tree(child);
        let _ = stderr_drain.join();
        anyhow::bail!("child produced no stdout");
    };
    let stdout_drain = std::thread::spawn(move || {
        let _ = stdout.by_ref().take(cap).read_to_end(&mut stdout_buf);
        let _ = std::io::copy(&mut stdout, &mut std::io::sink());
        stdout_buf
    });
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if cancel() {
                    crate::still_timeline::note_cancel_observed();
                    kill_child_tree(child);
                    let _ = stdout_drain.join();
                    let _ = stderr_drain.join();
                    return Err(preview_cancel_error());
                }
                if Instant::now() >= deadline {
                    kill_child_tree(child);
                    let _ = stdout_drain.join();
                    let _ = stderr_drain.join();
                    return Err(FfmpegTimeout::TimedOut {
                        op,
                        timeout,
                        path: path.display().to_string(),
                    }
                    .into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => {
                kill_child_tree(child);
                let _ = stdout_drain.join();
                let _ = stderr_drain.join();
                return Err(e).context("failed to wait for child");
            }
        }
    };
    let stdout_buf = stdout_drain.join().unwrap_or_default();
    let stderr_bytes = stderr_drain.join().unwrap_or_default();
    Ok((
        stdout_buf,
        status,
        String::from_utf8_lossy(&stderr_bytes).into_owned(),
    ))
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

/// Optional cross-process cache for the pinned-tool validation result. The
/// shell points this at its app-data directory. Without it (tests, plain CLI
/// use) behavior is exactly the old full validation path.
const FFMPEG_VALIDATION_CACHE_ENV: &str = "OCTAVIUS_FFMPEG_VALIDATION_CACHE";

fn binary_identity(path: &Path) -> Option<(u64, u128)> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    Some((
        meta.len(),
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
    ))
}

/// True only when one serialized cache line still describes the exact pinned
/// pair: expected content hashes, pinned version, both absolute paths, both
/// byte lengths and both modification timestamps.
///
/// Field order is the order written by [`remember_validation`]:
///   0 ffmpeg hash, 1 ffprobe hash, 2 version,
///   3 ffmpeg path, 4 ffmpeg len, 5 ffprobe path, 6 ffprobe len,
///   7 ffmpeg mtime, 8 ffprobe mtime.
fn cache_entry_matches(
    line: &str,
    build: &resolver::PinnedBuild,
    ffmpeg_identity: (u64, u128),
    ffprobe_identity: (u64, u128),
) -> bool {
    let parts: Vec<&str> = line.split('\t').collect();
    if parts.len() != 9 {
        return false;
    }
    if parts[0] != build.expected_ffmpeg_hash
        || parts[1] != build.expected_ffprobe_hash
        || parts[2] != build.expected_version
        || Path::new(parts[3]) != build.ffmpeg
        || Path::new(parts[5]) != build.ffprobe
    {
        return false;
    }
    // A previous version compared the wrong fields here (ffprobe length
    // against the ffmpeg mtime, etc.), so every lookup missed and both
    // ~101 MB binaries were re-hashed on every launch.
    parts[4].parse::<u64>().ok() == Some(ffmpeg_identity.0)
        && parts[6].parse::<u64>().ok() == Some(ffprobe_identity.0)
        && parts[7].parse::<u128>().ok() == Some(ffmpeg_identity.1)
        && parts[8].parse::<u128>().ok() == Some(ffprobe_identity.1)
}

/// Reuse a previous validation only when the pinned identity, both absolute
/// paths, both byte lengths and both modification timestamps still match.
fn cached_validation(build: &resolver::PinnedBuild) -> Option<crate::ffmpeg::version::ValidatedBuild>
{
    let cache_path = std::env::var_os(FFMPEG_VALIDATION_CACHE_ENV)?;
    let text = std::fs::read_to_string(PathBuf::from(cache_path)).ok()?;
    let ffmpeg_identity = binary_identity(&build.ffmpeg)?;
    let ffprobe_identity = binary_identity(&build.ffprobe)?;

    if text
        .lines()
        .any(|line| cache_entry_matches(line, build, ffmpeg_identity, ffprobe_identity))
    {
        return Some(crate::ffmpeg::version::ValidatedBuild {
            ffmpeg: build.ffmpeg.clone(),
            ffprobe: build.ffprobe.clone(),
            version: build.expected_version.to_string(),
            ffmpeg_hash: build.expected_ffmpeg_hash.to_string(),
            ffprobe_hash: build.expected_ffprobe_hash.to_string(),
        });
    }
    None
}

fn remember_validation(
    build: &resolver::PinnedBuild,
    validated: &crate::ffmpeg::version::ValidatedBuild,
) {
    let Some(cache_path) = std::env::var_os(FFMPEG_VALIDATION_CACHE_ENV) else {
        return;
    };
    let cache_path = PathBuf::from(cache_path);
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let (Some(ffmpeg_identity), Some(ffprobe_identity)) = (
        binary_identity(&build.ffmpeg),
        binary_identity(&build.ffprobe),
    ) else {
        return;
    };
    let line = format!(
        "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
        build.expected_ffmpeg_hash,
        build.expected_ffprobe_hash,
        validated.version,
        build.ffmpeg.display(),
        ffmpeg_identity.0,
        build.ffprobe.display(),
        ffprobe_identity.0,
        ffmpeg_identity.1,
        ffprobe_identity.1
    );
    // Deliberately not a hash of the binaries: the cache stores only the
    // metadata identity of a build that was fully validated once.
    let _ = std::fs::write(cache_path, line);
}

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
    let validated = if let Some(cached) = cached_validation(&build) {
        cached
    } else {
        match resolver::validate_pinned_build(&build) {
            Ok(validated) => {
                remember_validation(&build, &validated);
                validated
            }
            Err(error) => return Err(error),
        }
    };
    Ok(VALIDATED_RUNTIME.get_or_init(|| validated))
}

/// Probe the validated build's encoder/muxer/filter/hwaccel sets.
///
/// The canonical export capability source. Exported here so the muxer never
/// re-implements its own `ffmpeg -encoders` parse.
pub fn capabilities() -> anyhow::Result<std::sync::Arc<FfmpegCapabilities>> {
    let build = validated_runtime()?;
    capabilities::probe_capabilities(build)
        .map_err(|e| anyhow::anyhow!("ffmpeg capability probe failed: {e}"))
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
    let mut info = parse_video_info(&stderr)?;
    info.color = probe_color_metadata_async(path).await;
    Ok(info)
}

/// ffprobe header query for the four source colour tags. `unknown` is
/// reported by ffprobe when the stream does not specify a tag.
const COLOR_PROBE_ARGS: [&str; 8] = [
    "-v",
    "error",
    "-select_streams",
    "v:0",
    "-show_entries",
    "stream=color_range,color_space,color_transfer,color_primaries",
    "-of",
    "default=nw=1:nk=0",
];

/// Read the source colour tags with ffprobe. A failed probe yields
/// `SourceColorMetadata::missing()` (tags reported as Missing, never guessed).
async fn probe_color_metadata_async(path: &Path) -> SourceColorMetadata {
    let Ok(ffprobe) = find_ffprobe() else {
        return SourceColorMetadata::missing();
    };
    let mut cmd = Command::new(&ffprobe);
    cmd.args(COLOR_PROBE_ARGS).arg(path);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    match cmd.output().await {
        Ok(output) if output.status.success() => {
            parse_ffprobe_color_output(&String::from_utf8_lossy(&output.stdout))
        }
        Ok(output) => {
            tracing::debug!(
                target: "native_preview",
                status = ?output.status.code(),
                "ffprobe.color_probe_failed"
            );
            SourceColorMetadata::missing()
        }
        Err(error) => {
            tracing::debug!(
                target: "native_preview",
                error = %error,
                "ffprobe.color_probe_spawn_failed"
            );
            SourceColorMetadata::missing()
        }
    }
}

/// Blocking twin of [`probe_color_metadata_async`] under the probe budget.
fn probe_color_metadata_sync(path: &Path, timeout: Duration) -> SourceColorMetadata {
    let Ok(ffprobe) = find_ffprobe() else {
        return SourceColorMetadata::missing();
    };
    let mut cmd = StdCommand::new(&ffprobe);
    no_window::no_window(&mut cmd);
    cmd.args(COLOR_PROBE_ARGS).arg(path);
    let output = match run_ffmpeg_bounded(
        &mut cmd,
        timeout.min(FFMPEG_PROBE_TIMEOUT),
        "probe-color",
        path,
        &|| false,
    ) {
        Ok(output) => output,
        Err(error) => {
            tracing::debug!(
                target: "native_preview",
                error = %error,
                "ffprobe.color_probe_failed"
            );
            return SourceColorMetadata::missing();
        }
    };
    if !output.status.success() {
        return SourceColorMetadata::missing();
    }
    parse_ffprobe_color_output(&String::from_utf8_lossy(&output.stdout))
}

/// Parse `ffprobe -show_entries
/// stream=color_range,color_space,color_transfer,color_primaries
/// -of default=nw=1:nk=0` output into source colour metadata.
///
/// Pure and side-effect-free. Absent fields stay `Missing`; `unknown` stays
/// `Unspecified`; names outside the supported set are preserved verbatim as
/// `Unsupported`.
pub(crate) fn parse_ffprobe_color_output(stdout: &str) -> SourceColorMetadata {
    let mut range = None;
    let mut matrix = None;
    let mut transfer = None;
    let mut primaries = None;
    for line in stdout.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "color_range" => range = Some(value.to_string()),
            "color_space" => matrix = Some(value.to_string()),
            "color_transfer" => transfer = Some(value.to_string()),
            "color_primaries" => primaries = Some(value.to_string()),
            _ => {}
        }
    }
    SourceColorMetadata::from_raw_tags(
        range.as_deref(),
        matrix.as_deref(),
        transfer.as_deref(),
        primaries.as_deref(),
    )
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
    info.color = probe_color_metadata_sync(path, timeout);
    if let Some((last_pts, origin_ms, stream_end)) = probe_video_timing(path, info.duration_ms, timeout) {
        info.last_pts_ms = Some(last_pts);
        if origin_ms.abs() > 0.001 {
            // FFmpeg's container duration can include a nonzero start offset
            // (for example Matroska). The stream clock is normalized to the
            // container start by the timestamped decoder.
            let video_end = stream_end.unwrap_or(last_pts + 1000.0 / info.fps.max(1.0));
            if info.duration_ms > video_end + 1000.0 / info.fps.max(1.0) {
                info.duration_ms = video_end;
            }
        }
    }
    if let Some(key) = probe_cache_key(path) {
        if let Ok(mut map) = probe_cache().lock() {
            map.insert(key, info.clone());
        }
    }
    Ok(info)
}

/// The PTS of the media's last video packet, in milliseconds.
pub(crate) fn probe_video_timing(
    path: &Path,
    duration_ms: f64,
    timeout: Duration,
) -> Option<(f64, f64, Option<f64>)> {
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
        .arg("packet=pts_time:format=start_time:stream=start_time,duration")
        .arg("-of")
        .arg("json")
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
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let seconds = |value: &serde_json::Value| {
        value.as_str().and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite())
    };
    let origin = seconds(&data["format"]["start_time"]).unwrap_or(0.0);
    let last = data["packets"].as_array()?.iter()
        .filter_map(|packet| seconds(&packet["pts_time"]))
        .map(|pts| pts - origin).filter(|pts| *pts >= -0.000001)
        .reduce(f64::max)?;
    let stream = data["streams"].as_array()?.first()?;
    let end = seconds(&stream["start_time"]).zip(seconds(&stream["duration"]))
        .map(|(start, duration)| (start - origin + duration) * 1000.0);
    Some((last.max(0.0) * 1000.0, origin * 1000.0, end))
}

pub(crate) fn parse_video_info(output: &str) -> Result<VideoInfo> {
    let mut width = 0u32;
    let mut height = 0u32;
    let mut fps = 30.0f64;
    let mut duration_ms = 0.0f64;
    let mut codec = None;
    let mut profile = None;
    let mut pixel_format = None;

    for line in output.lines() {
        let line = line.trim();
        if line.contains("Video:") {
            // Per-source decode policy needs the codec/profile/pixel format,
            // not just geometry. Parsed from the SAME line the geometry comes
            // from — no second probe and no new subprocess.
            if codec.is_none() {
                let (c, p, f) = parse_video_codec_fields(line);
                codec = c;
                profile = p;
                pixel_format = f;
            }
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
        codec,
        profile,
        pixel_format,
        color: SourceColorMetadata::missing(),
    })
}

/// Parse codec, profile and pixel format from one FFmpeg `Video:` line.
///
/// Pure and side-effect-free so the per-source policy inputs are unit-testable
/// without spawning FFmpeg. A field that cannot be identified stays `None`
/// rather than being guessed — an unknown codec simply falls back to software.
pub(crate) fn parse_video_codec_fields(
    line: &str,
) -> (Option<String>, Option<String>, Option<String>) {
    let Some(pos) = line.find("Video:") else {
        return (None, None, None);
    };
    let tail = line[pos + "Video:".len()..].trim();
    let codec_end = tail
        .find(|c: char| c.is_whitespace() || c == '(')
        .unwrap_or(tail.len());
    let codec = tail[..codec_end].trim();
    if codec.is_empty() {
        return (None, None, None);
    }
    // The first parenthesised group is the profile (e.g. `High`, `Main 10`).
    // Codec-tag groups contain `/` and colour/range groups contain `,`;
    // neither is a profile.
    let mut profile = None;
    let mut rest = tail[codec_end..].trim();
    while let Some(after_open) = rest.strip_prefix('(') {
        let Some(end) = after_open.find(')') else {
            break;
        };
        let group = &after_open[..end];
        if profile.is_none()
            && !group.is_empty()
            && !group.contains('/')
            && !group.contains(',')
        {
            profile = Some(group.trim().to_string());
        }
        rest = after_open[end + 1..].trim();
    }
    // Pixel format is the first comma-delimited field after the groups, with
    // trailing detail such as `(tv, bt709, progressive)` removed.
    rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
    let field = rest.split(',').next().unwrap_or("").trim();
    let pix_end = field.find('(').unwrap_or(field.len());
    let pix = field[..pix_end].trim();
    let looks_like_pixel_format = pix.starts_with("yuv")
        || pix.starts_with("rgb")
        || pix.starts_with("bgr")
        || matches!(pix, "0rgb" | "0bgr")
        || pix.starts_with("gray")
        || pix.starts_with("nv12")
        || pix.starts_with("p010")
        || pix.starts_with("p016")
        || pix.starts_with("ayuv")
        || pix.starts_with("gbrp")
        || pix.starts_with("gbrap")
        || matches!(pix, "rgba" | "bgra" | "argb" | "abgr" | "rgba64le" | "rgba64be"
            | "bgra64le" | "bgra64be" | "ya8" | "ya16le" | "ya16be");
    (
        Some(codec.to_string()),
        profile,
        if looks_like_pixel_format {
            Some(pix.to_string())
        } else {
            None
        },
    )
}

#[cfg(test)]
mod codec_field_tests {
    use super::*;

    #[test]
    fn video_info_recognizes_alpha_pixel_formats() {
        for format in ["argb", "rgba", "gbrap", "yuva444p10le"] {
            let line = format!("Stream #0:0: Video: qtrle, {format}, 100x50, 30 fps");
            let (_, _, pixel_format) = parse_video_codec_fields(&line);
            assert_eq!(pixel_format.as_deref(), Some(format));
        }
    }


    #[test]
    fn parses_h264_high_yuv420p_from_a_real_probe_line() {
        let line = "  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 59.94 fps, 59.94 tbr, 1000k tbn";
        assert_eq!(
            parse_video_codec_fields(line),
            (
                Some("h264".to_string()),
                Some("High".to_string()),
                Some("yuv420p".to_string())
            )
        );
    }

    #[test]
    fn parses_10_bit_hevc_and_leaves_unknown_fields_empty() {
        let line = "Stream #0:0: Video: hevc (Main 10) (hvc1 / 0x31637668), yuv420p10le, 3840x2160, 30 fps";
        assert_eq!(
            parse_video_codec_fields(line),
            (
                Some("hevc".to_string()),
                Some("Main 10".to_string()),
                Some("yuv420p10le".to_string())
            )
        );
        assert_eq!(parse_video_codec_fields("no video stream here"), (None, None, None));
    }

    fn color_assert(
        meta: &SourceColorMetadata,
        range: ner_color::source::Tagged<ner_color::Range>,
        matrix: ner_color::source::Tagged<ner_color::Matrix>,
        transfer: ner_color::source::Tagged<ner_color::Transfer>,
        primaries: ner_color::source::Tagged<ner_color::Primaries>,
    ) {
        assert_eq!(meta.range, range);
        assert_eq!(meta.matrix, matrix);
        assert_eq!(meta.transfer, transfer);
        assert_eq!(meta.primaries, primaries);
    }

    #[test]
    fn parses_rec709_limited_and_full_probe_output() {
        use ner_color::source::Tagged;
        use ner_color::{Matrix, Primaries, Range, Transfer};

        let tv = "pix_fmt=yuv420p\ncolor_range=tv\ncolor_space=bt709\ncolor_transfer=bt709\ncolor_primaries=bt709\n";
        let meta = parse_ffprobe_color_output(tv);
        color_assert(
            &meta,
            Tagged::Known(Range::Limited),
            Tagged::Known(Matrix::Bt709),
            Tagged::Known(Transfer::Bt709),
            Tagged::Known(Primaries::Bt709),
        );
        assert_eq!(meta.raw.range.as_deref(), Some("tv"));

        let pc = "pix_fmt=yuv420p\ncolor_range=pc\ncolor_space=bt709\ncolor_transfer=bt709\ncolor_primaries=bt709\n";
        let meta = parse_ffprobe_color_output(pc);
        color_assert(
            &meta,
            Tagged::Known(Range::Full),
            Tagged::Known(Matrix::Bt709),
            Tagged::Known(Transfer::Bt709),
            Tagged::Known(Primaries::Bt709),
        );
    }

    #[test]
    fn parses_bt601_and_bt2020_hdr_probe_output() {
        use ner_color::source::Tagged;
        use ner_color::{Matrix, Primaries, Range, Transfer};

        let bt601 = "pix_fmt=yuv420p\ncolor_range=tv\ncolor_space=smpte170m\ncolor_transfer=smpte170m\ncolor_primaries=smpte170m\n";
        color_assert(
            &parse_ffprobe_color_output(bt601),
            Tagged::Known(Range::Limited),
            Tagged::Known(Matrix::Bt601),
            Tagged::Known(Transfer::Bt709),
            Tagged::Known(Primaries::Bt601_525),
        );

        let pq = "pix_fmt=yuv420p\ncolor_range=tv\ncolor_space=bt2020nc\ncolor_transfer=smpte2084\ncolor_primaries=bt2020\n";
        color_assert(
            &parse_ffprobe_color_output(pq),
            Tagged::Known(Range::Limited),
            Tagged::Known(Matrix::Bt2020Ncl),
            Tagged::Known(Transfer::Pq),
            Tagged::Known(Primaries::Bt2020),
        );

        let hlg = "pix_fmt=yuv420p\ncolor_range=tv\ncolor_space=bt2020nc\ncolor_transfer=arib-std-b67\ncolor_primaries=bt2020\n";
        color_assert(
            &parse_ffprobe_color_output(hlg),
            Tagged::Known(Range::Limited),
            Tagged::Known(Matrix::Bt2020Ncl),
            Tagged::Known(Transfer::Hlg),
            Tagged::Known(Primaries::Bt2020),
        );
    }

    #[test]
    fn parses_unknown_and_partial_probe_output_without_guessing() {
        use ner_color::source::Tagged;
        use ner_color::{Matrix, Primaries, Range, Transfer};

        // Untagged AVI: ffprobe reports `unknown` for all four tags.
        let untagged = "pix_fmt=yuv420p\ncolor_range=unknown\ncolor_space=unknown\ncolor_transfer=unknown\ncolor_primaries=unknown\n";
        color_assert(
            &parse_ffprobe_color_output(untagged),
            Tagged::Unspecified,
            Tagged::Unspecified,
            Tagged::Unspecified,
            Tagged::Unspecified,
        );

        // Partially tagged: transfer is unknown, the rest are explicit.
        let partial = "pix_fmt=yuv420p\ncolor_range=tv\ncolor_space=bt709\ncolor_transfer=unknown\ncolor_primaries=bt709\n";
        let meta = parse_ffprobe_color_output(partial);
        color_assert(
            &meta,
            Tagged::Known(Range::Limited),
            Tagged::Known(Matrix::Bt709),
            Tagged::Unspecified,
            Tagged::Known(Primaries::Bt709),
        );
        assert_eq!(meta.raw.transfer.as_deref(), Some("unknown"));

        // No output at all: every tag is Missing, nothing is assumed known.
        let meta = parse_ffprobe_color_output("");
        assert!(meta.all_missing());
        assert_eq!(meta.raw, ner_color::source::RawColorTags::default());
    }

    #[test]
    fn parses_unsupported_colour_names_verbatim() {
        use ner_color::source::Tagged;
        use ner_color::{Matrix, Primaries, Range, Transfer};

        // smpte428 transfer is outside the supported set.
        let smpte428 = "color_range=tv\ncolor_space=bt2020nc\ncolor_transfer=smpte428\ncolor_primaries=bt2020\n";
        let meta = parse_ffprobe_color_output(smpte428);
        color_assert(
            &meta,
            Tagged::Known(Range::Limited),
            Tagged::Known(Matrix::Bt2020Ncl),
            Tagged::Unsupported("smpte428".to_string()),
            Tagged::Known(Primaries::Bt2020),
        );
        assert_eq!(meta.raw.transfer.as_deref(), Some("smpte428"));

        // bt470bg transfer (gamma 2.8) is unsupported; its matrix and
        // primaries are supported.
        let bt470bg = "color_range=tv\ncolor_space=bt470bg\ncolor_transfer=bt470bg\ncolor_primaries=bt470bg\n";
        color_assert(
            &parse_ffprobe_color_output(bt470bg),
            Tagged::Known(Range::Limited),
            Tagged::Known(Matrix::Bt601),
            Tagged::Unsupported("bt470bg".to_string()),
            Tagged::Known(Primaries::Bt601_625),
        );

        // Malformed lines are ignored; no field is invented.
        let junk = "not a key value line\ncolor_range=tv\n";
        let meta = parse_ffprobe_color_output(junk);
        assert_eq!(meta.range, Tagged::Known(Range::Limited));
        assert_eq!(meta.matrix, Tagged::Missing);
        assert_eq!(meta.transfer, Tagged::Missing);
        assert_eq!(meta.primaries, Tagged::Missing);
    }
}

impl VideoInfo {
    /// The per-source metadata the decode policy consumes. No extra probe.
    pub(crate) fn decode_info(&self) -> crate::SourceDecodeInfo {
        let pixel_format = self.pixel_format.clone().unwrap_or_default();
        crate::SourceDecodeInfo {
            codec: self.codec.clone().unwrap_or_default(),
            profile: self.profile.clone().unwrap_or_default(),
            bit_depth: crate::SourceDecodeInfo::bit_depth_from_pixel_format(&pixel_format),
            pixel_format,
            width: self.width,
            height: self.height,
            fps_milli: (self.fps * 1000.0).round().max(0.0) as u32,
            color: self.color.clone(),
        }
    }

    /// Colour metadata for frames decoded by `backend` from this source
    /// (EO08 increment 2b): captured source tags plus the measured backend
    /// conversion record.
    pub(crate) fn decoded_color(&self, backend: ConversionBackend) -> DecodedColorMetadata {
        let mut color = DecodedColorMetadata::backend_converted(self.color.clone(), backend);
        // H.273 gbr denotes identity RGB components. Qualify only known RGB
        // layouts with a full-range tag; retain all original source tags.
        let rgb_layout = self.pixel_format.as_deref().is_some_and(|format| {
            format.starts_with("gbrp") || format.starts_with("gbrap") ||
                matches!(format, "rgb24" | "bgr24" | "rgb0" | "bgr0" | "0rgb" | "0bgr"
                    | "rgba" | "bgra" | "argb" | "abgr" | "rgb48le" | "rgb48be"
                    | "bgr48le" | "bgr48be" | "rgba64le" | "rgba64be" | "bgra64le" | "bgra64be")
        });
        // The GStreamer preview bridge currently delivers RGBA8. Restrict its
        // identity treatment to 8-bit RGB layouts until higher-depth conversion
        // is independently qualified.
        let verified_backend = matches!(backend, ConversionBackend::FfmpegSwscale)
            || (matches!(backend, ConversionBackend::GStreamerConvert)
                && self.pixel_format.as_deref().is_some_and(|format| {
                    matches!(format, "rgb24" | "bgr24" | "rgb0" | "bgr0" | "0rgb" | "0bgr"
                        | "rgba" | "bgra" | "argb" | "abgr" | "gbrp" | "gbrap")
                }));
        if verified_backend && rgb_layout
            && color.source.matrix.unsupported_name() == Some("gbr")
            && matches!(color.source.range, ner_color::source::Tagged::Known(ner_color::Range::Full))
        {
            color.conversion.yuv_to_rgb = false;
            color.conversion.matrix = ner_color::source::ConversionChoice::Identity;
        }
        color
    }
}

/// Explicit hardware override, if any. `OCTAVIUS_PREVIEW_HWACCEL` (the preview
/// path's own switch) takes precedence over the older `OCTAVIUS_HWACCEL`;
/// an explicit software choice wins over either. These remain OPT-IN only —
/// the policy never enables hardware implicitly.
fn explicit_hardware_override() -> Option<String> {
    if std::env::var("OCTAVIUS_NO_HWACCEL").as_deref() == Ok("1") {
        return None;
    }
    for name in ["OCTAVIUS_PREVIEW_HWACCEL", "OCTAVIUS_HWACCEL"] {
        if let Ok(raw) = std::env::var(name) {
            let value = raw.trim().to_ascii_lowercase();
            if matches!(value.as_str(), "none" | "cpu" | "0" | "false") {
                return None;
            }
            if !value.is_empty() {
                return Some(value);
            }
        }
    }
    None
}

/// Choose this source's decode policy. The capability probe runs ONLY when an
/// explicit HW override is present; the software default pays no probe.
pub(crate) fn decode_policy_for(info: &VideoInfo) -> crate::SourceDecodePolicy {
    let override_hw = explicit_hardware_override();
    let hwaccels = if override_hw.is_some() {
        capabilities()
            .ok()
            .map(|caps| caps.hwaccels.clone())
            .unwrap_or_default()
    } else {
        HashSet::new()
    };
    crate::choose_source_decode_policy(&info.decode_info(), &hwaccels, override_hw.as_deref())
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

#[cfg(test)]
mod validation_cache_tests {
    use super::*;
    use std::path::PathBuf;

    fn build() -> resolver::PinnedBuild {
        resolver::PinnedBuild {
            ffmpeg: PathBuf::from(r"C:\pinned\ffmpeg.exe"),
            ffprobe: PathBuf::from(r"C:\pinned\ffprobe.exe"),
            expected_ffmpeg_hash: "aaa",
            expected_ffprobe_hash: "bbb",
            expected_version: "9.0.2",
        }
    }

    fn cache_line() -> String {
        [
            "aaa",
            "bbb",
            "9.0.2",
            r"C:\pinned\ffmpeg.exe",
            "100",
            r"C:\pinned\ffprobe.exe",
            "90",
            "1000",
            "2000",
        ]
        .join("\t")
    }

    #[test]
    fn matches_only_when_paths_sizes_and_mtimes_are_identical() {
        let pinned = build();
        assert!(cache_entry_matches(
            &cache_line(),
            &pinned,
            (100, 1000),
            (90, 2000)
        ));

        // A changed byte length invalidates (replaced binary).
        assert!(!cache_entry_matches(
            &cache_line(),
            &pinned,
            (101, 1000),
            (90, 2000)
        ));
        assert!(!cache_entry_matches(
            &cache_line(),
            &pinned,
            (100, 1000),
            (91, 2000)
        ));

        // A changed mtime invalidates (touched/replaced binary).
        assert!(!cache_entry_matches(
            &cache_line(),
            &pinned,
            (100, 1001),
            (90, 2000)
        ));
        assert!(!cache_entry_matches(
            &cache_line(),
            &pinned,
            (100, 1000),
            (90, 2001)
        ));

        // A different resolved path invalidates.
        let mut other = build();
        other.ffmpeg = PathBuf::from(r"C:\other\ffmpeg.exe");
        assert!(!cache_entry_matches(
            &cache_line(),
            &other,
            (100, 1000),
            (90, 2000)
        ));

        // Corrupt/malformed cache content can never produce a hit.
        assert!(!cache_entry_matches(
            "corrupted-cache-entry-not-parseable",
            &pinned,
            (100, 1000),
            (90, 2000)
        ));
        assert!(!cache_entry_matches(
            "aaa\tbbb\t9.0.2",
            &pinned,
            (100, 1000),
            (90, 2000)
        ));
    }

    #[test]
    fn wrong_pinned_identity_never_matches() {
        let mut other = build();
        other.expected_ffmpeg_hash = "different";
        assert!(!cache_entry_matches(
            &cache_line(),
            &other,
            (100, 1000),
            (90, 2000)
        ));

        let mut other = build();
        other.expected_version = "9.0.3";
        assert!(!cache_entry_matches(
            &cache_line(),
            &other,
            (100, 1000),
            (90, 2000)
        ));
    }
}

#[cfg(test)]
mod rgb_identity_tests {
    use super::*;
    use ner_color::source::ConversionChoice;

    fn info(format: &str, range: &str) -> VideoInfo {
        VideoInfo {
            width: 64, height: 36, fps: 24.0, duration_ms: 1000.0,
            last_pts_ms: None, codec: Some("ffv1".into()), profile: None,
            pixel_format: Some(format.into()),
            color: SourceColorMetadata::from_raw_tags(Some(range), Some("gbr"), None, None),
        }
    }

    #[test]
    fn identity_requires_rgb_layout_and_full_range() {
        let backend = ConversionBackend::FfmpegSwscale;
        for format in ["bgr0", "gbrp16le", "gbrap10le"] {
            let line = format!("Stream #0:0: Video: ffv1, {format}(pc, gbr), 64x36, 24 fps");
            assert_eq!(parse_video_codec_fields(&line).2.as_deref(), Some(format));
            let color = info(format, "pc").decoded_color(backend);
            assert_eq!(color.conversion.matrix, ConversionChoice::Identity);
            assert!(!color.conversion.yuv_to_rgb);
            assert_eq!(crate::frame::unsupported_source_matrix(&color), None);
        }
        for color in [
            info("yuv444p", "pc").decoded_color(backend),
            info("bgr0", "tv").decoded_color(backend),
            info("gbrp16le", "pc").decoded_color(ConversionBackend::GStreamerConvert),
        ] {
            assert_eq!(crate::frame::unsupported_source_matrix(&color), Some("gbr"));
        }
        for format in ["bgr0", "gbrp", "rgba"] {
            let color = info(format, "pc").decoded_color(ConversionBackend::GStreamerConvert);
            assert_eq!(color.conversion.matrix, ConversionChoice::Identity);
            assert!(!color.conversion.yuv_to_rgb);
            assert_eq!(crate::frame::unsupported_source_matrix(&color), None);
        }
    }
}
