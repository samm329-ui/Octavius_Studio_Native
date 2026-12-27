use super::*;
use anyhow::{Context, Result};
use ner_color::source::{ConversionBackend, DecodedColorMetadata};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command as StdCommand;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::sync::Weak;
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};

/// CPU fallback must never ask ffmpeg for "all cores" (`-threads 0`). On a
/// memory-constrained desktop that spawns enough decoder threads to exhaust
/// the process heap, and the OOM handler aborts the editor with
/// STATUS_STACK_BUFFER_OVERRUN instead of returning a typed decode error.
/// Two threads keep preview decoding bounded; an explicit env value is capped
/// so a misconfiguration cannot reintroduce the crash.
const DEFAULT_CPU_DECODE_THREADS: u32 = 2;
const MAX_CPU_DECODE_THREADS: u32 = 4;
/// Cached resolved decode thread count (`0` means not yet latched because
/// neither an env override nor `system_headroom()` was available).
static CPU_DECODE_THREADS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static LOGICAL_CORES: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

/// Default CPU decode threads from detected capacity: half the logical cores,
/// floored at the historical 2 and capped at [`MAX_CPU_DECODE_THREADS`].
/// Constrained-RAM machines AND unknown RAM (`0`, unpublished before the first
/// governor tick or in headless CLIs) stay at 2 regardless of cores — every
/// decode thread carries frame buffers, and the Phase 1 heap-exhaustion crash
/// came from unbounded fan-out; unknown headroom must never assume Standard.
pub(crate) fn default_cpu_decode_threads(cores: usize, total_ram_bytes: u64) -> u32 {
    if total_ram_bytes == 0
        || ner_protocol::resource_pressure::machine_memory_class(total_ram_bytes)
            == ner_protocol::resource_pressure::MemoryClass::Constrained
    {
        return DEFAULT_CPU_DECODE_THREADS;
    }
    ((cores / 2) as u32).clamp(DEFAULT_CPU_DECODE_THREADS, MAX_CPU_DECODE_THREADS)
}

/// Pure resolver returning `(threads, should_latch)`.
///
/// Only latches when an explicit valid env override is set or when real host
/// RAM (`> 0`) has been published by the governor, so an early call while
/// `system_headroom()` is `None` never permanently freezes the process config.
pub(crate) fn resolve_cpu_decode_threads(
    env_override: Option<&str>,
    cores: usize,
    total_ram_bytes: Option<u64>,
) -> (u32, bool) {
    if let Some(threads) = env_override
        .and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|threads| *threads > 0 && *threads <= MAX_CPU_DECODE_THREADS)
    {
        return (threads, true);
    }
    match total_ram_bytes {
        Some(ram) if ram > 0 => (default_cpu_decode_threads(cores, ram), true),
        _ => (DEFAULT_CPU_DECODE_THREADS, false),
    }
}

pub(crate) fn cpu_decode_threads() -> u32 {
    let cached = CPU_DECODE_THREADS.load(Ordering::Relaxed);
    if cached > 0 {
        return cached;
    }
    let env_val = std::env::var("OCTAVIUS_CPU_DECODE_THREADS").ok();
    let cores = *LOGICAL_CORES.get_or_init(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    });
    let total_ram = ner_protocol::resource_pressure::system_headroom()
        .map(|h| h.total_physical_bytes);
    let (threads, should_latch) =
        resolve_cpu_decode_threads(env_val.as_deref(), cores, total_ram);
    if should_latch {
        CPU_DECODE_THREADS.store(threads, Ordering::Relaxed);
    }
    threads
}

#[cfg(test)]
mod cpu_decode_threads_tests {
    use super::*;

    #[test]
    fn cpu_decode_threads_is_bounded() {
        let threads = cpu_decode_threads();
        assert!(threads > 0, "CPU decode must use at least one thread");
        assert!(
            threads <= MAX_CPU_DECODE_THREADS,
            "CPU decode must never expand to all cores"
        );
    }

    #[test]
    fn default_decode_threads_adapt_to_cores_and_memory_class() {
        const GIB: u64 = 1024 * 1024 * 1024;
        // Constrained RAM: always the historical 2, whatever the cores.
        assert_eq!(default_cpu_decode_threads(32, 8 * GIB), 2);
        // Standard/Large: half the cores, floored at 2, capped at 4.
        assert_eq!(default_cpu_decode_threads(2, 16 * GIB), 2);
        assert_eq!(default_cpu_decode_threads(4, 16 * GIB), 2);
        assert_eq!(default_cpu_decode_threads(8, 16 * GIB), 4);
        assert_eq!(default_cpu_decode_threads(64, 64 * GIB), 4);
        // Unknown RAM (0): stay conservative at 2 (never assume Standard).
        assert_eq!(default_cpu_decode_threads(0, 0), 2);
        assert_eq!(default_cpu_decode_threads(8, 0), 2);
        assert_eq!(default_cpu_decode_threads(32, 0), 2);
    }

    #[test]
    fn unknown_headroom_does_not_latch_decode_threads() {
        const GIB: u64 = 1024 * 1024 * 1024;
        // Unpublished / zero RAM stays conservative and MUST NOT latch.
        assert_eq!(resolve_cpu_decode_threads(None, 8, None), (2, false));
        assert_eq!(resolve_cpu_decode_threads(None, 8, Some(0)), (2, false));
        // Invalid env overrides are ignored and still do not latch unknown RAM.
        assert_eq!(resolve_cpu_decode_threads(Some("0"), 8, None), (2, false));
        assert_eq!(resolve_cpu_decode_threads(Some("99"), 8, None), (2, false));
        assert_eq!(resolve_cpu_decode_threads(Some("abc"), 8, None), (2, false));
        // Valid env override latches immediately.
        assert_eq!(resolve_cpu_decode_threads(Some("3"), 8, None), (3, true));
        // Real published RAM latches to the correct class value.
        assert_eq!(resolve_cpu_decode_threads(None, 8, Some(8 * GIB)), (2, true));
        assert_eq!(resolve_cpu_decode_threads(None, 8, Some(16 * GIB)), (4, true));
    }
}

#[cfg(test)]
mod fallback_geometry_tests {
    use super::*;

    /// Regression: the truncated-data, hold-last and output-seek sites
    /// labelled frames with the SOURCE dimensions (self.width/height)
    /// over stream-dimension buffers. Every served frame must carry
    /// the geometry its bytes were actually decoded at.
    #[test]
    fn served_frames_carry_stream_dimensions_not_source_dimensions() {
        let frame = stream_video_frame(vec![0u8; 320 * 180 * 4], 320, 180, 42.0);
        assert_eq!((frame.width, frame.height), (320, 180));
        assert_eq!(frame.data.len(), 320 * 180 * 4);
        assert_eq!(frame.pts_ms, 42.0);
        assert!(!frame.synthetic);
    }

    /// Regression: hold-last and output-seek fallback commands omitted
    /// the scale filter, so in scaled live configurations their
    /// `len == expected` (stream-size) guard could never pass.
    #[test]
    fn fallback_scale_filter_matches_stream_geometry() {
        let mut cmd = StdCommand::new("ffmpeg");
        add_stream_scale_filter(&mut cmd, 640, 360, 1920, 1080);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.iter().any(|a| a == "-vf"), "args: {args:?}");
        assert!(
            args.iter().any(|a| a == "scale=640:360"),
            "args: {args:?}"
        );

        // Full geometry (stream == source): no filter, as in the main ladder.
        let mut cmd = StdCommand::new("ffmpeg");
        add_stream_scale_filter(&mut cmd, 1920, 1080, 1920, 1080);
        let args: Vec<String> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(
            !args.iter().any(|a| a.contains("scale=")),
            "args: {args:?}"
        );
    }
}

/// Build the frame served for a decode at negotiated stream geometry.
/// `stream_w`/`stream_h` are the dimensions the buffer was actually
/// decoded at — never the provider's source dimensions. Every return
/// site in `decode_frame_sync_with_timeout` goes through here so the
/// label cannot drift from the byte geometry again. (The truncated,
/// hold-last and output-seek sites previously labelled stream buffers
/// with source dimensions.)
fn stream_video_frame(data: Vec<u8>, stream_w: u32, stream_h: u32, pts_ms: f64) -> VideoFrame {
    VideoFrame {
        width: stream_w,
        height: stream_h,
        data,
        pts_ms,
        synthetic: false,
    }
}

/// Append `-vf scale=stream_w:stream_h` iff the negotiated stream
/// geometry differs from the source geometry — the exact condition
/// the main ladder has always used. Fallback commands must apply the
/// same filter, or their byte-count guard (`len == expected` at
/// stream size) is unreachable in scaled configurations.
fn add_stream_scale_filter(
    cmd: &mut StdCommand,
    stream_w: u32,
    stream_h: u32,
    width: u32,
    height: u32,
) {
    if stream_w != width || stream_h != height {
        cmd.arg("-vf").arg(format!("scale={stream_w}:{stream_h}"));
    }
}

// ─── VideoProvider (ffmpeg CLI) ──────────────────────────────────────────────

/// Reject source colour tags that have no qualified high-precision decode
/// interpretation. Shared by every precision-aware FFmpeg provider so the
/// failure is explicit and identical across one-shot and streaming paths.
pub(crate) fn ensure_supported_high_precision_color(
    color: &DecodedColorMetadata,
) -> Result<()> {
    for (name, tag) in [
        ("matrix", crate::frame::unsupported_source_matrix(color)),
        ("range", color.source.range.unsupported_name()),
        ("transfer", color.source.transfer.unsupported_name()),
        ("primaries", color.source.primaries.unsupported_name()),
    ] {
        if let Some(raw) = tag {
            anyhow::bail!("unsupported high-precision source {name} tag: {raw}");
        }
    }
    Ok(())
}

/// Decode one frame as 16-bit RGBA samples straight from the source file —
/// no intermediate RGBA8 transport — and wrap it in the canonical contract.
///
/// Shared by `VideoProvider` and `StreamingVideoProvider` so both FFmpeg
/// decode paths retain identical precision, colour metadata and timestamp
/// semantics. FFmpeg converts the source matrix and range to full-range RGB,
/// but emits 16-bit components so 10/12/16-bit samples do not cross the
/// legacy RGBA8 transport. Transfer and primaries retain the probed source
/// interpretation in `color`.
pub(crate) fn decode_high_precision_canonical(
    path: &Path,
    width: u32,
    height: u32,
    time_ms: f64,
    threads: u32,
    color: &DecodedColorMetadata,
    cancel_requested: &dyn Fn() -> bool,
) -> Result<ner_color::frame::CanonicalFrame> {
    use ner_color::frame::{
        AlphaMode, CanonicalFrame, FrameDescriptor, FrameTimestamp, PixelFormat, TimeBase,
    };

    if !time_ms.is_finite() || time_ms < 0.0 {
        anyhow::bail!("invalid high-precision decode timestamp {time_ms}");
    }
    if cancel_requested() {
        return Err(preview_cancel_error());
    }
    let mut cmd = StdCommand::new(find_ffmpeg()?);
    crate::ffmpeg::no_window::no_window(&mut cmd);
    cmd.args(["-hide_banner", "-loglevel", "error", "-threads"])
        .arg(threads.to_string())
        .arg("-ss")
        .arg(format!("{:.6}", time_ms / 1000.0))
        .arg("-i")
        .arg(path)
        .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgba64le", "-"]);
    let output = run_ffmpeg_bounded(
        &mut cmd,
        FFMPEG_DECODE_TIMEOUT,
        "decode-rgba64",
        path,
        cancel_requested,
    )?;
    if !output.status.success() {
        anyhow::bail!(
            "high-precision decode failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    let mut descriptor = FrameDescriptor::tight(
        width,
        height,
        PixelFormat::Rgba16,
        AlphaMode::Straight,
        color.color,
    )?;
    descriptor.source_color = Some(color.clone());
    let micros = (time_ms * 1000.0).round();
    if micros >= i64::MIN as f64 && micros <= i64::MAX as f64 {
        descriptor.timestamp = Some(FrameTimestamp {
            time_base: TimeBase::MICROSECONDS,
            pts: micros as i64,
        });
    }
    CanonicalFrame::new(descriptor, output.stdout).map_err(Into::into)
}

pub struct VideoProvider {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) duration_ms: f64,
    pub(crate) fps: f64,
    pub(crate) path: PathBuf,
    /// Content-derived identity of the source (R0-B2 source scope). Memo
    /// keys include it, so identical content at different paths agrees and an
    /// in-place edit anywhere in the file cannot reuse stale frames.
    pub(crate) source_identity: std::sync::Mutex<crate::media_identity::SourceIdentity>,
    pub(crate) cache: std::sync::Mutex<HashMap<(crate::media_identity::MediaContentId, i64), VideoFrame>>,
    pub(crate) cache_size: usize,
    /// Byte accounting for `cache` (Phase 2 / Increment 2C). Same
    /// `DecoderMemo` category as the streaming provider's memo: both are
    /// provider-owned memoized decoded frames evicted by their owner, so
    /// splitting them into two counters would fragment one semantic class.
    /// `Arc` so a test can observe the RAII zeroing after the provider is
    /// dropped.
    pub(crate) memo_accounting:
        std::sync::Arc<ner_protocol::resource_pressure::SubsystemAccounting>,
    /// Immutable decode configuration captured when this provider was opened.
    /// Never re-read from the process environment.
    pub(crate) decode_config: std::sync::Mutex<PreviewDecodeConfig>,
    /// Still-scoped decode geometry (WP2.2). `None` = stills use
    /// `decode_config`. Only the private still decode reads this.
    pub(crate) still_decode_config: std::sync::Mutex<Option<PreviewDecodeConfig>>,
    /// Per-source decode policy chosen at open. Reused for every retry rung,
    /// so a failed HW attempt falls back to bounded software without
    /// re-probing capabilities or re-spawning an expensive session.
    pub(crate) decode_policy: crate::SourceDecodePolicy,
    /// Current render generation's cancellation flag (weak: the shell owns
    /// it). Checked between decode rungs so a superseded request aborts
    /// before burning the next ffmpeg spawn instead of after the whole
    /// ladder. `None` (the default) decodes normally.
    pub(crate) cancel_flag: std::sync::Mutex<Option<Weak<AtomicBool>>>,
    /// Tail-zone requests seen (source-boundary fast path below). Read via
    /// `stall_summary` as `calls`; one-shot providers have no streaming leg,
    /// so every other field stays zero by construction.
    pub(crate) tail_requests: AtomicU64,
    /// Tail-zone requests resolved to a real frame (rung-1 hit or hold-last
    /// rescue). Read via `stall_summary` as `fallbacks`.
    pub(crate) tail_resolves: AtomicU64,
    /// EVERY ffmpeg seek spent on a tail-zone request.
    ///
    /// The honest cost of a tail: one spawn is the target (the seek lands on
    /// a frame that exists). Two means the first seek hit the container's
    /// dead zone and a second spawn had to step back to a real frame — the
    /// 341 ms / 449 ms media fetch that turned one transition frame into a
    /// 936 ms render.
    pub(crate) tail_attempts: AtomicU64,
    /// Lowest source timestamp at/above which decode already proved there is
    /// no frame (end-of-stream floor, per asset). Requests here return the
    /// cached final frame with zero ffmpeg spawns instead of re-running the
    /// hold-last recovery ladder on the playback-critical path. `None` until
    /// the first proven tail rescue or served hold.
    pub(crate) eos_from_ms: std::sync::Mutex<Option<f64>>,
    /// Last successfully decoded frame (pixels plus TRUE pts). Served
    /// verbatim for requests at/above [`Self::eos_from_ms`]; updated on every
    /// successful decode so the held frame is always the freshest real one.
    pub(crate) last_good: std::sync::Mutex<Option<VideoFrame>>,
    /// The media's REAL last frame (the last video packet's PTS), when the
    /// probe could establish it.
    ///
    /// The tail seek lands HERE, so it lands on a frame that exists. Without
    /// it the tail seek uses the container's estimate, which routinely
    /// overshoots the video stream's end and makes ffmpeg return zero bytes.
    pub(crate) last_pts_ms: Option<f64>,
    /// Source colour metadata captured at probe time plus the measured FFmpeg
    /// conversion record (EO08 increment 2b). Exposed through
    /// [`FrameProvider::decoded_color`].
    pub(crate) color: DecodedColorMetadata,
    /// Depth of the probed source samples. The legacy `get_frame` path remains
    /// RGBA8; `get_canonical_frame` uses this to retain high-bit-depth input.
    pub(crate) source_bit_depth: u8,
    source_alpha: ner_color::frame::AlphaMode,
}

impl VideoProvider {
    pub(crate) const DEFAULT_CACHE_SIZE: usize = 32;

    /// How many ffmpeg seeks this provider spent on tail-zone requests.
    ///
    /// One per tail request is the target; two means the first seek landed in
    /// the container's dead zone and a second spawn had to step back to a
    /// frame that exists — the 341 ms / 449 ms media fetch that turned one
    /// transition frame into a 936 ms render.
    pub fn tail_attempts(&self) -> u64 {
        self.tail_attempts.load(Ordering::Relaxed)
    }

    /// Remember a proven end-of-stream floor for this asset.
    ///
    /// The floor is what lets every request at/above it be served from the
    /// held final frame with ZERO ffmpeg spawns. The streaming leg knows the
    /// overshoot (it sees the raw request); the one-shot leg does not,
    /// because it is handed an already-clamped position — so the streaming
    /// leg pushes the evidence down here.
    pub fn note_eos_floor(&self, rescued_pts_ms: f64) {
        self.note_eos(rescued_pts_ms);
    }

    /// Build without probing (probe already done at open): the streaming
    /// fallback's persistent instance and unit tests share this so every
    /// construction site carries the EOS memo fields by construction.
    pub(crate) fn from_parts(
        width: u32,
        height: u32,
        duration_ms: f64,
        fps: f64,
        path: PathBuf,
    ) -> Self {
        Self::from_parts_with_last_pts(width, height, duration_ms, fps, path, None)
    }

    /// [`Self::from_parts`] with the media's real last frame.
    ///
    /// `last_pts_ms` is the last video packet's PTS: the tail seek lands on
    /// it, so the tail resolves in ONE spawn instead of a zero-byte seek plus
    /// a step-back.
    /// Still-scoped geometry when installed, else the provider config. Only
    /// the private still decode consumes this (WP2.2).
    pub(crate) fn still_decode_config_or_live(&self) -> PreviewDecodeConfig {
        self.still_decode_config
            .lock()
            .unwrap()
            .unwrap_or_else(|| self.decode_config())
    }

    pub(crate) fn from_parts_with_last_pts(
        width: u32,
        height: u32,
        duration_ms: f64,
        fps: f64,
        path: PathBuf,
        last_pts_ms: Option<f64>,
    ) -> Self {
        let source_identity = crate::media_identity::SourceIdentity::open(&path);
        Self {
            width,
            height,
            duration_ms,
            fps,
            path,
            source_identity: std::sync::Mutex::new(source_identity),
            cache: std::sync::Mutex::new(HashMap::new()),
            cache_size: Self::DEFAULT_CACHE_SIZE,
            memo_accounting: std::sync::Arc::new(
                ner_protocol::resource_pressure::SubsystemAccounting::new(
                    ner_protocol::resource_pressure::SubsystemMemory::DecoderMemo,
                ),
            ),
            decode_config: std::sync::Mutex::new(preview_decode_config()),
            still_decode_config: std::sync::Mutex::new(None),
            // Geometry-only software policy for construction sites that did
            // not run a probe (streaming fallback instance, unit tests).
            decode_policy: choose_source_decode_policy(
                &crate::SourceDecodeInfo {
                    width,
                    height,
                    fps_milli: (fps * 1000.0).round().max(0.0) as u32,
                    ..Default::default()
                },
                &Default::default(),
                None,
            ),
            cancel_flag: std::sync::Mutex::new(None),
            tail_requests: AtomicU64::new(0),
            tail_resolves: AtomicU64::new(0),
            tail_attempts: AtomicU64::new(0),
            eos_from_ms: std::sync::Mutex::new(None),
            last_good: std::sync::Mutex::new(None),
            last_pts_ms,
            // Explicit fallback until a probe installs the real metadata.
            color: DecodedColorMetadata::transport_default(),
            source_bit_depth: 8,
            source_alpha: ner_color::frame::AlphaMode::Opaque,
        }
    }

    /// Set the captured source colour metadata (probe result).
    pub(crate) fn with_color(mut self, color: DecodedColorMetadata) -> Self {
        self.color = color;
        self
    }

    pub async fn open(path: &Path) -> Result<Self> {
        let info = probe_video(path).await?;
        info!(
            "Video: {}x{} @ {:.2}fps, {:.1}s",
            info.width,
            info.height,
            info.fps,
            info.duration_ms / 1000.0
        );
        let mut provider = Self::from_parts_with_last_pts(
            info.width,
            info.height,
            info.duration_ms,
            info.fps,
            path.to_path_buf(),
            info.last_pts_ms,
        );
        // Full per-source policy from the probe's codec/profile/pixel format;
        // `from_parts` above installed the geometry-only software fallback.
        provider.decode_policy = crate::ffmpeg::decode_policy_for(&info);
        provider.color = info.decoded_color(ConversionBackend::FfmpegSwscale);
        provider.source_bit_depth = info.decode_info().bit_depth;
        provider.source_alpha = crate::frame::source_rgba8_alpha(info.pixel_format.as_deref());
        Ok(provider)
    }

    /// Blocking constructor — the preview path's entry point.
    ///
    /// The native preview opens providers from the shell's own threads (the
    /// render loop, the Tauri command thread), where there is no async context
    /// to await in and no executor to block on. Same probe, same result as
    /// [`VideoProvider::open`]; only the wait differs. Callers cache the
    /// provider, so this spawns ffmpeg once per distinct source.
    pub fn open_blocking(path: &Path) -> Result<Self> {
        Self::open_blocking_with_timeout(path, FFMPEG_PROBE_TIMEOUT)
    }

    /// Blocking open with a caller-supplied probe budget.
    ///
    /// Carries the snapshot's remaining budget into the probe so enabling
    /// native preview can never stall on one source past the whole-snapshot
    /// deadline. Fails fast (no spawn) on a non-positive budget.
    pub fn open_blocking_with_timeout(path: &Path, timeout: Duration) -> Result<Self> {
        let info = probe_video_sync_with_timeout(path, timeout)?;
        info!(
            "Video (blocking): {}x{} @ {:.2}fps, {:.1}s",
            info.width,
            info.height,
            info.fps,
            info.duration_ms / 1000.0
        );
        let mut provider = Self::from_parts(
            info.width,
            info.height,
            info.duration_ms,
            info.fps,
            path.to_path_buf(),
        );
        provider.decode_policy = crate::ffmpeg::decode_policy_for(&info);
        provider.color = info.decoded_color(ConversionBackend::FfmpegSwscale);
        provider.source_bit_depth = info.decode_info().bit_depth;
        provider.source_alpha = crate::frame::source_rgba8_alpha(info.pixel_format.as_deref());
        Ok(provider)
    }

    pub fn with_cache_size(mut self, size: usize) -> Self {
        self.cache_size = size;
        self
    }

    /// Bytes retained by the memo: the sum of every entry's ACTUAL
    /// allocation (`data.capacity()`), never width×height×4.
    pub(crate) fn memo_retained_bytes(&self) -> usize {
        let cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        cache.values().map(|f| f.data.capacity()).sum()
    }

    /// Memo lookup returning a DEEP CLONE: the consumer owns it, and it is
    /// never counted as retained by the cache.
    pub(crate) fn memo_get(
        &self,
        key: &(crate::media_identity::MediaContentId, i64),
    ) -> Option<VideoFrame> {
        let cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        cache.get(key).cloned()
    }

    /// Drop the memo and its accounting (source identity change, tests).
    pub(crate) fn clear_memo(&self) {
        let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        cache.clear();
        self.memo_accounting.set(0);
    }

    /// Insert a decoded frame into the memo. Returns whether it was stored.
    ///
    /// Admission runs OUTSIDE the cache lock so a reclaimer invoked by the
    /// pressure policy can never wait on a lock this thread holds. Under
    /// Critical pressure the count cap halves and the excess is evicted
    /// (owner-side reclamation: `DecoderMemo` is an Exempt reclaimer). The
    /// eviction policy stays oldest-min-key, byte-for-byte the historical one.
    pub(crate) fn memo_insert(
        &self,
        key: (crate::media_identity::MediaContentId, i64),
        frame: VideoFrame,
    ) -> bool {
        use ner_protocol::resource_pressure::{
            current_pressure_tier, check_memory_budget_no_reclaim, MemoryBudgetCheck,
            ResourcePressureTier,
        };
        let incoming = frame.data.capacity();
        let replaced = {
            let cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
            cache.get(&key).map_or(0, |f| f.data.capacity())
        };
        let delta = incoming.saturating_sub(replaced);
        if delta > 0
            && matches!(
                check_memory_budget_no_reclaim(delta as u64),
                MemoryBudgetCheck::OverBudget { .. }
            )
        {
            // Rejected: existing entries and accounting stay untouched.
            return false;
        }
        let mut cache = self.cache.lock().unwrap_or_else(|p| p.into_inner());
        let cap = match current_pressure_tier() {
            ResourcePressureTier::Critical => (self.cache_size / 2).max(1),
            _ => self.cache_size,
        };
        cache.insert(key, frame);
        while cache.len() > cap {
            let Some(min_key) = cache.keys().min().copied() else {
                break;
            };
            cache.remove(&min_key);
        }
        let total: usize = cache.values().map(|f| f.data.capacity()).sum();
        self.memo_accounting.set(total as u64);
        true
    }

    /// Current content identity, refreshing and clearing the memo when the
    /// file changed since the last observation (R0-B2 source scope).
    pub(crate) fn current_source_identity(&self) -> crate::media_identity::MediaContentId {
        let mut identity = self
            .source_identity
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if identity.refresh(&self.path) {
            // Identity changed: no memoized frame may survive, and the
            // retained-byte accounting must return to zero with it.
            self.clear_memo();
        }
        identity.id
    }

    pub(crate) fn decode_frame_sync(&self, target_ms: f64) -> Result<VideoFrame> {
        self.decode_frame_sync_with_timeout(target_ms, FFMPEG_DECODE_TIMEOUT)
    }

    /// True when the installed render-generation flag (if any) has been set:
    /// a newer request superseded this decode. Same weak-flag semantics as
    /// the streaming wait — a dropped flag or no flag means "decode normally".
    pub(crate) fn cancel_requested(&self) -> bool {
        self.cancel_flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    pub(crate) fn frame_duration_ms(&self) -> f64 {
        if self.fps > 0.0 {
            1000.0 / self.fps
        } else {
            33.333
        }
    }

    /// Last timestamp the source can actually produce.
    ///
    /// With the probe's last-packet PTS this is the media's REAL last frame.
    /// Without it, this is a CONTAINER bound — the video stream routinely ends
    /// several frames earlier (observed 9.11 s container vs 9.0757 s last
    /// packet), so hitting it proves nothing about the stream.
    pub(crate) fn last_decodable_ms(&self) -> f64 {
        self.last_pts_ms
            .unwrap_or_else(|| (self.duration_ms - self.frame_duration_ms()).max(0.0))
    }

    /// The media's effective duration: the VIDEO stream's real end when the
    /// probe established it, otherwise the container's duration.
    ///
    /// Every "how close to the end are we?" question must be asked about the
    /// VIDEO, not the container: a file with a longer audio track has a
    /// container that runs on past the last picture, and asking about the
    /// container would put the whole last second of the picture into the
    /// "source tail" fast path.
    pub(crate) fn effective_duration_ms(&self) -> f64 {
        match self.last_pts_ms {
            Some(last) => (last + self.frame_duration_ms()).max(0.0),
            None => self.duration_ms,
        }
    }

    /// True only inside the source-boundary dead zone where a hold rescue is
    /// evidence of end-of-stream rather than a mid-file transient (same guard
    /// the streaming leg uses before memoizing a dead tail).
    pub(crate) fn in_eos_dead_zone(&self, requested_ms: f64) -> bool {
        requested_ms >= self.effective_duration_ms() - self.frame_duration_ms() * 7.0
    }

    /// End-of-stream fast path: a request at/above the memoized floor returns
    /// the cached final frame with zero ffmpeg spawns. `None` when this asset
    /// has no proven floor yet, or no frame has ever decoded (nothing to
    /// hold) — the caller then decodes normally.
    pub(crate) fn eos_cached(&self, target_ms: f64) -> Option<VideoFrame> {
        let floor = (*self
            .eos_from_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))?;
        if target_ms < floor {
            return None;
        }
        self.last_good
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Remember a proven end-of-stream floor: `rescued_pts_ms` is the older
    /// frame hold-last-frame fell back to, so the stream dies just after it.
    /// Folds with `min` — floors only shrink as more evidence arrives, never
    /// grow back over a transient.
    pub(crate) fn note_eos(&self, rescued_pts_ms: f64) {
        let floor = rescued_pts_ms + self.frame_duration_ms();
        let mut slot = self
            .eos_from_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = Some(slot.map_or(floor, |prev| prev.min(floor)));
    }

    /// Record a successful decode: refresh the held final frame, and — only
    /// when the served pixels are genuinely older than requested inside the
    /// dead zone — memoize the end-of-stream floor. A rung-1 hit at the
    /// clamped timestamp is a REAL frame there, never EOS evidence.
    pub(crate) fn note_success(&self, frame: &VideoFrame, requested_ms: f64) {
        *self
            .last_good
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(frame.clone());
        let tol = self.frame_duration_ms() * 0.5;
        if frame.pts_ms < requested_ms - tol && self.in_eos_dead_zone(requested_ms) {
            self.note_eos(frame.pts_ms);
        }
    }

    /// Nearest cached frame at/under `retry_ms` (hold-last ladder probe):
    /// during sequential tail playback the rescue target decoded moments
    /// earlier, so the ladder reuses it instead of re-spawning ffmpeg for the
    /// same bytes.
    pub(crate) fn cache_probe_at_or_before(&self, retry_ms: f64) -> Option<VideoFrame> {
        let cache = self.cache.lock().unwrap();
        cache
            .values()
            .filter(|f| f.pts_ms <= retry_ms + self.frame_duration_ms() * 0.5)
            .max_by(|a, b| {
                a.pts_ms
                    .partial_cmp(&b.pts_ms)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .cloned()
    }

    /// Decode with a caller-supplied per-attempt budget, clamped to
    /// [`FFMPEG_DECODE_TIMEOUT`].
    ///
    /// Each retry gets at most `timeout`, so the whole decode stays within
    /// `attempts × timeout` instead of hanging past the snapshot deadline.
    pub(crate) fn decode_frame_sync_with_timeout(
        &self,
        target_ms: f64,
        timeout: Duration,
    ) -> Result<VideoFrame> {
        let attempt_budget = timeout.min(FFMPEG_DECODE_TIMEOUT);
        let ffmpeg = find_ffmpeg()?;
        let (stream_w, stream_h) = preview_stream_dimensions_with(
            self.width,
            self.height,
            *self.decode_config.lock().unwrap(),
        );
        let expected = (stream_w * stream_h * 4) as usize;
        let duration_sec = self.duration_ms / 1000.0;

        let frame_duration_ms = if self.fps > 0.0 {
            1000.0 / self.fps
        } else {
            33.333
        };
        let max_ms = self.last_decodable_ms();
        let original_target_ms = target_ms;
        // Source-tail fast path (transition-tail stall fix): a request inside
        // the container's trailing dead zone — the container duration
        // routinely overshoots the last video packet by several frames —
        // cannot be served by seeking EARLIER input and decoding forward into
        // the same dead tail. Runs 2 and 3 do exactly that, so on this path
        // they are guaranteed zero-byte spawns on the render-critical path:
        // run the direct seek once, then step back to the last real frame.
        let tail_zone = is_tail_zone(original_target_ms, self.effective_duration_ms(), self.fps);
        let near_end = tail_zone;
        if tail_zone {
            self.tail_requests.fetch_add(1, Ordering::Relaxed);
            debug!(
                target: "native_preview",
                requested_source_ms = original_target_ms,
                clamped_ms = max_ms.min(original_target_ms),
                skipped_rungs = 2,
                "video.decode-tail-fastpath",
            );
            // Proven end-of-stream: serve the cached final frame with zero
            // ffmpeg spawns. This is what keeps a transition tail at 60 fps
            // instead of re-running the recovery ladder for every tick past
            // the last decodable frame.
            if let Some(held) = self.eos_cached(original_target_ms) {
                self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                debug!(
                    target: "native_preview",
                    requested_source_ms = original_target_ms,
                    served_pts_ms = held.pts_ms,
                    "video.decode-eos-cached",
                );
                return Ok(held);
            }
        }

        // Clamp target_ms to the last decodable frame BEFORE any ffmpeg
        // invocation. Without this, ffmpeg's -ss receives a timestamp beyond
        // the source duration and returns black frames instead of the last
        // real frame.
        let target_ms = original_target_ms.min(max_ms);

        // THE TAIL SEEK POSITION — the fix for the zero-byte near-end decode.
        //
        // `max_ms` is the last timestamp the source can produce: the media's
        // REAL last frame when the probe established it, otherwise the
        // container's estimate (which routinely overshoots the video stream's
        // end — observed 9.11 s container vs 9.0757 s last packet).
        //
        // ffmpeg's `-ss T` DISCARDS every frame whose PTS is before T, so a
        // seek at the container's estimate lands 0.04 ms PAST the real last
        // packet and yields ZERO bytes — the observed "frame_too_small: 0
        // bytes" — and the ladder has to spend ANOTHER spawn stepping back
        // to a frame that exists.
        //
        // The seek position therefore depends on WHICH bound applies:
        //
        // * With the real last frame known: seek a hair BEFORE it (50 µs, so
        //   the packet's own rounding can never discard it). One spawn, and
        //   the served PTS is the media's real last frame.
        // * Without it: step back half a frame from the container's estimate,
        //   which lands inside the last frame for the usual one-frame
        //   overshoot. ffmpeg emits the first frame at or after the seek
        //   point, so the real last frame is still what comes out.
        //
        // The step applies ONLY when the request was actually clamped to the
        // end. A request inside the file seeks exactly, as before.
        let seek_ms = if tail_zone && original_target_ms >= max_ms {
            match self.last_pts_ms {
                Some(last) => (last - 0.05).max(0.0),
                None => (max_ms - frame_duration_ms * 0.5).max(0.0),
            }
        } else {
            target_ms
        };

        let time_sec = seek_ms / 1000.0;

        // Attempt 1: direct input seek (fast, works for most keyframe-aligned seeks)
        // Attempt 2: two-stage seek (0.5s earlier input + output seek forward)
        // Attempt 3: two-stage seek (2.0s earlier input + output seek forward)
        //
        // In the source tail zone only attempt 1 runs (see `tail_zone`
        // above): attempts 2-3 decode forward into the same dead tail.
        let offsets = [0.0_f64, 0.5, 2.0];
        let rung_total = if tail_zone { 1 } else { offsets.len() };
        let mut hw_failed = false;

        for (attempt, offset) in offsets.iter().enumerate().take(rung_total) {
            if tail_zone {
                // EVERY seek in the tail zone is a spawn. The count is the
                // honest measure of what a tail request costs: the tail seek
                // position must land on a frame that EXISTS, or the request
                // pays for a zero-byte spawn and then a second one stepping
                // back to a real frame.
                self.tail_attempts.fetch_add(1, Ordering::Relaxed);
            }
            // Cooperative generation boundary: a superseded request must not
            // burn another (up to 15 s) ffmpeg spawn for a frame nobody will
            // display. Checked per rung — and now also INSIDE each run via
            // the flag threaded into `run_ffmpeg_bounded` — so a supersede
            // during a slow child aborts that child instead of waiting it out.
            if self.cancel_requested() {
                debug!(
                    target: "native_preview",
                    path = %self.path.display(),
                    requested_source_ms = target_ms,
                    attempt = attempt + 1,
                    "video.decode-cancelled",
                );
                return Err(preview_cancel_error());
            }
            let mut cmd = StdCommand::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cmd);
            cmd.arg("-hide_banner")
                .arg("-loglevel")
                .arg("error");

            // Per-source policy (chosen once at open). HW is never implicit:
            // it requires an explicit, capability-validated override and a
            // codec this backend can decode. A failed HW attempt simply falls
            // back to bounded software on the next rung, with no re-probe.
            let use_hw = if attempt == 0 && !hw_failed {
                self.decode_policy.hwaccel
            } else {
                None
            };

            if let Some(hw) = use_hw {
                cmd.arg("-hwaccel").arg(hw);
            } else {
                cmd.arg("-threads")
                    .arg(self.decode_policy.threads.to_string());
            }

            if *offset == 0.0 {
                // Direct input seek — current approach
                cmd.arg("-ss")
                    .arg(format!("{:.6}", time_sec))
                    .arg("-i")
                    .arg(&self.path);
            } else {
                // Two-stage seek: input seek earlier for keyframe stability,
                // then output seek forward to the exact requested timestamp.
                let early_sec = (time_sec - offset).max(0.0);
                let fwd_sec = time_sec - early_sec;
                cmd.arg("-ss")
                    .arg(format!("{:.6}", early_sec))
                    .arg("-i")
                    .arg(&self.path)
                    .arg("-ss")
                    .arg(format!("{:.6}", fwd_sec));
            }

            add_stream_scale_filter(&mut cmd, stream_w, stream_h, self.width, self.height);

            cmd.arg("-frames:v")
                .arg("1")
                .arg("-f")
                .arg("rawvideo")
                .arg("-pix_fmt")
                .arg("rgba")
                .arg("-");
            let attempt_t0 = Instant::now();
            let output =
                run_ffmpeg_bounded(&mut cmd, attempt_budget, "decode", &self.path, &|| {
                    self.cancel_requested()
                })
                .context("ffmpeg decode failed")?;
            let attempt_elapsed_us = attempt_t0.elapsed().as_micros() as u64;

            if !output.status.success() {
                if use_hw.is_some() {
                    hw_failed = true;
                    warn!(
                        "[DECODE] Hardware acceleration failed on {}; falling back to CPU software decoding",
                        self.path.display()
                    );
                }
                let stderr = String::from_utf8_lossy(&output.stderr);
                warn!(
                    "[DECODE] attempt={}/{} path={} target_ms={:.2} FAILED: {}",
                    attempt + 1,
                    rung_total,
                    self.path.display(),
                    target_ms,
                    stderr.trim()
                );
                continue;
            }

            let data = output.stdout;
            if data.len() == expected {
                // Move the owned buffer (no duplicate frame-sized copy; a
                // `to_vec()` here is an infallible allocation that aborts
                // under commit exhaustion).
                let frame_data = data;
                diag_capture_rgba(
                    &frame_data,
                    stream_w,
                    stream_h,
                    "pre_native_decoder_output",
                    &format!("t{:.0}", target_ms),
                );
                // Phase 0 frame-identity trace (diagnostic only): which
                // attempt produced the frame, and which (possibly clamped)
                // timestamp its `pts_ms` carries.
                debug!(
                    target: "native_preview",
                    requested_source_ms = original_target_ms,
                    decoded_pts_ms = target_ms,
                    attempt = attempt + 1,
                    attempt_elapsed_us = attempt_elapsed_us,
                    "video.decode",
                );
                if tail_zone {
                    self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                }
                let served = stream_video_frame(frame_data, stream_w, stream_h, target_ms);
                self.note_success(&served, original_target_ms);
                return Ok(served);
            }

            if data.len() < expected {
                warn!(
                    "[DECODE] attempt={}/{} path={} target_ms={:.2} frame_too_small: {} bytes (expected {})",
                    attempt + 1,
                    rung_total,
                    self.path.display(),
                    target_ms,
                    data.len(),
                    expected
                );
                continue;
            }

            // data.len() > expected: truncate to exactly one frame
            // Phase 0 frame-identity trace (diagnostic only).
            debug!(
                target: "native_preview",
                requested_source_ms = original_target_ms,
                decoded_pts_ms = target_ms,
                attempt = attempt + 1,
                attempt_elapsed_us = attempt_elapsed_us,
                data_len = data.len(),
                "video.decode-truncated",
            );
            if tail_zone {
                self.tail_resolves.fetch_add(1, Ordering::Relaxed);
            }
            // Truncate in place (data already owns its allocation; a
            // `to_vec()` copy here is an infallible frame-sized allocation).
            let mut data = data;
            data.truncate(expected);
            // Buffer is stream-geometry bytes (truncated to `expected`);
            // label it with the stream dimensions, not the source's.
            let served = stream_video_frame(data, stream_w, stream_h, target_ms);
            self.note_success(&served, original_target_ms);
            return Ok(served);
        }

        // All three seek strategies exhausted — step back through the last
        // decodable frames as a hold-last-frame fallback (mirrors the
        // preview's HTMLVideoElement clamp / clip_eval trim clamp, and avoids
        // returning near-black for the outgoing tail of BETWEEN transitions
        // on butt-joined clips).
        //
        // A single retry at `max_ms` is NOT enough: the container duration
        // routinely overshoots the video stream end by several frames
        // (observed: duration 9.11s, last packet pts 9.0757s — a ~35ms
        // dead-zone), so `duration - 1 frame` itself decodes to zero bytes.
        // Each step seeks to a strictly earlier, real timestamp — never a
        // fabricated frame — and the first success wins with byte-exact
        // pixels from that timestamp.
        if tail_zone {
            // Bounded: 6 input-seek spawns worst case, each failing fast past
            // EOF, and only on this near-end path. The output-seek fallback
            // below is untouched for non-dead-zone failures (FLV quirk).
            const HOLD_LAST_STEPS: usize = 6;
            for step in 1..=HOLD_LAST_STEPS {
                let retry_ms = (max_ms - frame_duration_ms * step as f64).max(0.0);
                // Another spawn (see `tail_attempts` above).
                self.tail_attempts.fetch_add(1, Ordering::Relaxed);
                if self.cancel_requested() {
                    debug!(
                        target: "native_preview",
                        path = %self.path.display(),
                        requested_source_ms = target_ms,
                        "video.decode-cancelled",
                    );
                    return Err(preview_cancel_error());
                }
                // Sequential tail playback already decoded this rescue
                // target moments earlier: reuse it instead of re-spawning
                // ffmpeg for identical bytes.
                if let Some(held) = self.cache_probe_at_or_before(retry_ms) {
                    warn!(
                        "[DECODE] path={} target_ms={:.2} near_end={} — all {} attempt(s) failed, hold-last-frame step {}/{} at {:.2}ms CACHE HIT (pts {:.2}) — holding last frame",
                        self.path.display(), target_ms, near_end, rung_total, step, HOLD_LAST_STEPS, retry_ms, held.pts_ms,
                    );
                    self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                    self.note_success(&held, original_target_ms);
                    return Ok(held);
                }
                warn!(
                    "[DECODE] path={} target_ms={:.2} near_end={} — all {} attempt(s) failed, hold-last-frame step {}/{} at {:.2}",
                    self.path.display(), target_ms, near_end, rung_total, step, HOLD_LAST_STEPS, retry_ms,
                );
                let time_sec = retry_ms / 1000.0;
                let mut cmd = StdCommand::new(&ffmpeg);
                crate::ffmpeg::no_window::no_window(&mut cmd);
                cmd.arg("-hide_banner")
                    .arg("-loglevel")
                    .arg("error")
                    // Same bounded software policy as the main ladder:
                    // this fallback previously omitted -threads entirely,
                    // leaving ffmpeg's all-cores default unbounded.
                    .arg("-threads")
                    .arg(self.decode_policy.threads.to_string())
                    .arg("-ss")
                    .arg(format!("{:.6}", time_sec))
                    .arg("-i")
                    .arg(&self.path);
                // Same stream geometry as the main ladder, or the
                // `len == expected` guard below can never pass when
                // preview scaling is active.
                add_stream_scale_filter(&mut cmd, stream_w, stream_h, self.width, self.height);
                cmd.arg("-frames:v")
                    .arg("1")
                    .arg("-f")
                    .arg("rawvideo")
                    .arg("-pix_fmt")
                    .arg("rgba")
                    .arg("-");
                let out =
                    run_ffmpeg_bounded(&mut cmd, attempt_budget, "decode", &self.path, &|| {
                        self.cancel_requested()
                    });
                if let Ok(output) = out {
                    if output.status.success() && output.stdout.len() == expected {
                        warn!(
                            "[DECODE] path={} hold-last-frame step {} at {:.2}ms SUCCEEDED — holding last frame",
                            self.path.display(), step, retry_ms,
                        );
                        // Phase 0 frame-identity trace (diagnostic only).
                        // `pts_ms` carries the TRUE timestamp the pixels were
                        // decoded at (`retry_ms`), not the requested one: the
                        // streaming leg's hold detection (`frame.pts_ms <
                        // target - tol`) depends on the difference to memoize
                        // the dead tail, and mislabeling it as the target kept
                        // that memoization dead — every tail tick re-ran this
                        // ladder (the 647.9 ms transition frame in the
                        // 15 Oct capture).
                        debug!(
                            target: "native_preview",
                            requested_source_ms = original_target_ms,
                            decoded_pts_ms = retry_ms,
                            retry_ms = retry_ms,
                            hold_step = step,
                            "video.decode-last-frame",
                        );
                        self.tail_resolves.fetch_add(1, Ordering::Relaxed);
                        // len == expected (guard above): move, do not copy.
                        let served =
                            stream_video_frame(output.stdout, stream_w, stream_h, retry_ms);
                        self.note_success(&served, original_target_ms);
                        return Ok(served);
                    }
                }
            }
        }

        // Last resort: output seek with NO input seek (decode from the start
        // and drop until the target). Input seeks can make some demuxers drop
        // the video stream entirely — observed: FLV/F4V carrying an audio
        // stream returns zero video bytes on `-ss` before `-i` at ANY
        // timestamp, while `-ss` after `-i` decodes correctly. Slower (full
        // decode from 0), so it runs only after every input-seek strategy and
        // the near-end retry have failed.
        //
        // Skipped outright in the tail zone: a full-file decode for a
        // timestamp the container provably has no frame for is seconds of
        // synchronous work on the render-critical path for an answer already
        // known (fail fast; the renderer holds its last frame). Only
        // mid-file failures — where the FLV quirk above genuinely applies —
        // may pay for it.
        if !tail_zone {
            if self.cancel_requested() {
                debug!(
                    target: "native_preview",
                    path = %self.path.display(),
                    requested_source_ms = target_ms,
                    "video.decode-cancelled",
                );
                return Err(preview_cancel_error());
            }
            let mut cmd = StdCommand::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cmd);
            cmd.arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                // Bounded software policy, as in the main ladder and the
                // hold-last fallback above (previously omitted here too).
                .arg("-threads")
                .arg(self.decode_policy.threads.to_string())
                .arg("-i")
                .arg(&self.path)
                .arg("-ss")
                .arg(format!("{:.6}", time_sec));
            add_stream_scale_filter(&mut cmd, stream_w, stream_h, self.width, self.height);
            cmd.arg("-frames:v")
                .arg("1")
                .arg("-f")
                .arg("rawvideo")
                .arg("-pix_fmt")
                .arg("rgba")
                .arg("-");
            let attempt_t0 = Instant::now();
            match run_ffmpeg_bounded(&mut cmd, attempt_budget, "decode", &self.path, &|| {
                self.cancel_requested()
            }) {
                Ok(output) if output.status.success() && output.stdout.len() == expected => {
                    debug!(
                        target: "native_preview",
                        requested_source_ms = original_target_ms,
                        decoded_pts_ms = target_ms,
                        attempt_elapsed_us = attempt_t0.elapsed().as_micros() as u64,
                        "video.decode-output-seek",
                    );
                    // len == expected (guard above): move, do not copy.
                    return Ok(stream_video_frame(
                        output.stdout,
                        stream_w,
                        stream_h,
                        target_ms,
                    ));
                }
                Ok(output) => {
                    warn!(
                        "[DECODE] path={} target_ms={:.2} output-seek fallback failed: status={} bytes={} (expected {})",
                        self.path.display(),
                        target_ms,
                        output.status,
                        output.stdout.len(),
                        expected,
                    );
                }
                Err(e) => {
                    warn!(
                        "[DECODE] path={} target_ms={:.2} output-seek fallback error: {e:#}",
                        self.path.display(),
                        target_ms,
                    );
                }
            }
        }

        // All strategies exhausted: FAIL the frame instead of publishing
        // near-black. A failed primary frame must never become a successful
        // gray frame — the renderer records the error (clip skipped, UI keeps
        // its last frame, next valid request recovers) while a fabricated
        // `Ok` would sail through every success check as valid pixels. The
        // near-EOF hold-last retry and the output-seek fallback above already
        // cover the legitimate tail and seek-averse containers; reaching here
        // means ffmpeg has nothing decodable at this timestamp.
        tracing::error!(
            "[DECODE] path={} target_ms={:.2} (duration={:.2}s) — all decode strategies failed, failing the frame (no gray fallback)",
            self.path.display(), target_ms, duration_sec,
        );
        Err(anyhow::anyhow!(
            "[DECODE] path={} target_ms={:.2}s — ffmpeg returned no decodable frame after all strategies",
            self.path.display(),
            target_ms / 1000.0,
        ))
    }
}

impl FrameProvider for VideoProvider {
    fn canonical_source_bits(&self) -> Option<u8> { Some(self.source_bit_depth) }
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    fn set_decode_config(&self, config: PreviewDecodeConfig) {
        *self.decode_config.lock().unwrap() = config;
    }
    fn decode_config(&self) -> PreviewDecodeConfig {
        *self.decode_config.lock().unwrap()
    }

    fn set_still_decode_config(&self, config: PreviewDecodeConfig) {
        *self.still_decode_config.lock().unwrap() = Some(config);
    }
    fn duration_ms(&self) -> f64 {
        self.duration_ms
    }
    fn fps(&self) -> f64 {
        self.fps
    }

    fn rgba8_alpha_mode(&self) -> ner_color::frame::AlphaMode { self.source_alpha }

    fn decoded_color(&self) -> DecodedColorMetadata {
        self.color.clone()
    }

    fn get_canonical_frame(&self, time_ms: f64) -> Result<ner_color::frame::CanonicalFrame> {
        ensure_supported_high_precision_color(&self.color)?;

        if self.source_bit_depth <= 8 {
            let frame = self.get_frame(time_ms)?;
            return crate::frame::video_frame_to_canonical_with_alpha(&frame, &self.color, self.source_alpha)
                .map_err(Into::into);
        }
        decode_high_precision_canonical(
            &self.path,
            self.width,
            self.height,
            time_ms,
            self.decode_policy.threads,
            &self.color,
            &|| self.cancel_requested(),
        )
    }

    /// Tail-zone EOF status for one-shot providers. `None` until the first
    /// tail-zone request (nothing to report yet — the `None` contract for
    /// "no data" is preserved); afterwards `calls` counts requests that
    /// entered the source-tail fast path and `fallbacks` counts the ones
    /// resolved to a real frame (direct-seek hit or hold-last rescue). Every
    /// other field is zero by construction — a one-shot provider has no
    /// streaming leg to measure, and the zeros say exactly that.
    fn stall_summary(&self) -> Option<DecodeStallSummary> {
        let requests = self.tail_requests.load(Ordering::Relaxed);
        if requests == 0 {
            return None;
        }
        Some(DecodeStallSummary {
            calls: requests,
            fallbacks: self.tail_resolves.load(Ordering::Relaxed),
            ..DecodeStallSummary::default()
        })
    }

    /// Install (or clear) the render generation's cancellation flag; the
    /// one-shot decode ladder observes it between rungs. Weak reference, so
    /// a dropped generation can never pin the flag alive — and a dead weak
    /// reference simply decodes normally.
    fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>) {
        *self
            .cancel_flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            cancel.map(|flag| Arc::downgrade(&flag));
    }

    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> {
        let source_identity = self.current_source_identity();
        let frame_idx = (time_ms * self.fps / 1000.0).round() as i64;
        let memo_key = (source_identity, frame_idx);
        // Phase 0 frame-identity trace (diagnostic only): requested source
        // time → quantized cache key. No behavior change.
        debug!(
            target: "native_preview",
            requested_source_ms = time_ms,
            requested_frame_idx = frame_idx,
            provider_fps = self.fps,
            "video.request",
        );
        if let Some(cached) = self.memo_get(&memo_key) {
            debug!(
                target: "native_preview",
                requested_source_ms = time_ms,
                requested_frame_idx = frame_idx,
                decoded_pts_ms = cached.pts_ms,
                "video.cache-hit",
            );
            return Ok(cached);
        }
        // Diagnostic only: wall time of the ffmpeg decode (cache misses only).
        let decode_t0 = Instant::now();
        let frame = self.decode_frame_sync(time_ms)?;
        debug!(
            target: "native_preview",
            requested_source_ms = time_ms,
            requested_frame_idx = frame_idx,
            decoded_pts_ms = frame.pts_ms,
            data_len = frame.data.len(),
            decode_elapsed_us = decode_t0.elapsed().as_micros() as u64,
            "video.decode-result",
        );
        // Memoization is best-effort: a rejected insertion (hard ceiling)
        // still returns the decoded frame to the caller.
        let _ = self.memo_insert(memo_key, frame.clone());
        Ok(frame)
    }

    fn decode_still_for(
        &self,
        _consumer: &str,
        source_ms: f64,
        cancel: Arc<AtomicBool>,
        timeline: Arc<crate::DecodeTimeline>,
        timeout: std::time::Duration,
    ) -> Result<VideoFrame> {
        crate::decode_still_once(crate::PrivateStillSpec {
            path: self.path.clone(),
            width: self.width,
            height: self.height,
            duration_ms: self.duration_ms,
            fps: self.fps,
            last_pts_ms: self.last_pts_ms,
            source_ms,
            decode_config: Some(self.still_decode_config_or_live()),
            cancel,
            timeline,
            timeout,
        })
    }
}

#[cfg(test)]
mod source_identity_tests {
    use super::*;

    #[test]
    fn in_place_change_refreshes_identity_and_clears_the_memo() {
        let path = std::env::temp_dir().join(format!(
            "octavius-src-identity-{}.mp4",
            std::process::id()
        ));
        std::fs::write(&path, vec![1u8; 4096]).unwrap();
        let provider = VideoProvider::from_parts(2, 2, 1000.0, 30.0, path.clone());
        let first = provider.current_source_identity();
        assert_ne!(first, crate::media_identity::MediaContentId::UNKNOWN);
        assert!(provider.memo_insert(
            (first, 0),
            VideoFrame {
                width: 2,
                height: 2,
                data: vec![1u8; 16],
                pts_ms: 0.0,
                synthetic: false,
            },
        ));
        assert!(provider.memo_accounting.get() > 0);
        // A changed size guarantees a stat change (mtime resolution may be coarse).
        std::fs::write(&path, vec![2u8; 8192]).unwrap();
        let second = provider.current_source_identity();
        assert_ne!(first, second, "a changed file must produce a new source identity");
        assert!(
            provider.cache.lock().unwrap().is_empty(),
            "a changed source must never reuse memoized frames"
        );
        assert_eq!(
            provider.memo_accounting.get(),
            0,
            "invalidation must release the memo's accounting too"
        );
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod memo_accounting_tests {
    use super::*;
    use ner_protocol::resource_pressure::{
        publish_system_headroom_with, ResourcePressureTier, SystemHeadroom,
        DEFAULT_HARD_CEILING_BYTES, DEFAULT_SOFT_CEILING_BYTES,
    };

    fn provider(cache_size: usize) -> VideoProvider {
        VideoProvider::from_parts(2, 2, 1000.0, 30.0, PathBuf::from("x.mp4"))
            .with_cache_size(cache_size)
    }

    fn frame(capacity: usize) -> VideoFrame {
        let mut data = Vec::with_capacity(capacity);
        data.resize(capacity, 1u8);
        VideoFrame {
            width: 2,
            height: 2,
            data,
            pts_ms: 0.0,
            synthetic: false,
        }
    }

    fn key(i: i64) -> (crate::media_identity::MediaContentId, i64) {
        (crate::media_identity::MediaContentId::UNKNOWN, i)
    }

    /// Serializes tests asserting on process-global pressure state.
    fn serial_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn publish_system_tier(tier: ResourcePressureTier) {
        let avail = if tier == ResourcePressureTier::Critical {
            0
        } else {
            8 * 1024 * 1024 * 1024
        };
        let headroom = SystemHeadroom {
            total_physical_bytes: 8 * 1024 * 1024 * 1024,
            available_physical_bytes: avail,
            commit_available_bytes: avail,
        };
        // 4 samples satisfy both the rise (2) and fall (4) latch streaks.
        for _ in 0..4 {
            publish_system_headroom_with(headroom, Some(tier));
        }
    }

    #[test]
    fn empty_memo_accounts_zero() {
        let p = provider(4);
        assert_eq!(p.memo_retained_bytes(), 0);
        assert_eq!(p.memo_accounting.get(), 0);
    }

    #[test]
    fn single_insertion_accounts_capacity() {
        let p = provider(4);
        assert!(p.memo_insert(key(0), frame(1000)));
        assert_eq!(p.memo_retained_bytes(), 1000);
        assert_eq!(p.memo_accounting.get(), 1000);
    }

    #[test]
    fn multiple_frames_sum_exactly() {
        let p = provider(4);
        assert!(p.memo_insert(key(0), frame(100)));
        assert!(p.memo_insert(key(1), frame(2500)));
        assert!(p.memo_insert(key(2), frame(40)));
        assert_eq!(p.memo_retained_bytes(), 2640);
        assert_eq!(p.memo_accounting.get(), 2640);
    }

    #[test]
    fn replacement_counts_latest_once() {
        let p = provider(4);
        assert!(p.memo_insert(key(7), frame(1000)));
        assert!(p.memo_insert(key(7), frame(300)));
        assert_eq!(p.memo_retained_bytes(), 300);
        assert_eq!(p.memo_accounting.get(), 300);
        assert_eq!(p.memo_get(&key(7)).unwrap().data.capacity(), 300);
    }

    #[test]
    fn eviction_keeps_min_key_policy_and_bytes() {
        let p = provider(2);
        assert!(p.memo_insert(key(5), frame(100)));
        assert!(p.memo_insert(key(3), frame(100)));
        assert!(p.memo_insert(key(1), frame(100)));
        assert!(p.memo_get(&key(1)).is_none(), "min key evicted first");
        assert!(p.memo_get(&key(5)).is_some());
        assert_eq!(p.memo_retained_bytes(), 200);
        assert_eq!(p.memo_accounting.get(), 200);
    }

    #[test]
    fn rejected_admission_preserves_existing() {
        let _lock = serial_lock();
        let p = provider(4);
        assert!(p.memo_insert(key(0), frame(1000)));
        ner_protocol::resource_pressure::set_memory_ceilings(1, 1);
        let inserted = p.memo_insert(key(1), frame(500));
        ner_protocol::resource_pressure::set_memory_ceilings(
            DEFAULT_SOFT_CEILING_BYTES,
            DEFAULT_HARD_CEILING_BYTES,
        );
        assert!(!inserted, "admission must reject at a 1-byte ceiling");
        assert!(p.memo_get(&key(1)).is_none());
        assert_eq!(p.memo_retained_bytes(), 1000);
        assert_eq!(p.memo_accounting.get(), 1000);
    }

    #[test]
    fn consumer_clone_is_not_counted() {
        let p = provider(4);
        assert!(p.memo_insert(key(0), frame(800)));
        let hit = p.memo_get(&key(0)).expect("hit");
        assert_ne!(
            hit.data.as_ptr(),
            p.cache.lock().unwrap()[&key(0)].data.as_ptr(),
            "lookup must return a deep clone, never the cached allocation"
        );
        assert_eq!(p.memo_accounting.get(), 800, "clone not counted");
    }

    #[test]
    fn active_consumer_survives_clear() {
        let p = provider(4);
        assert!(p.memo_insert(key(0), frame(64)));
        let held = p.memo_get(&key(0)).expect("hit");
        p.clear_memo();
        assert_eq!(p.memo_accounting.get(), 0);
        assert_eq!(held.data.len(), 64, "consumer owns its clone");
    }

    #[test]
    fn clear_and_drop_return_accounting_to_zero() {
        let p = provider(4);
        // Weak, not Arc: holding a strong clone would keep the accounting
        // alive past the provider and hide whether Drop actually ran.
        let observed = std::sync::Arc::downgrade(&p.memo_accounting);
        assert!(p.memo_insert(key(0), frame(512)));
        assert_eq!(observed.upgrade().unwrap().get(), 512);
        p.clear_memo();
        assert_eq!(observed.upgrade().unwrap().get(), 0);
        assert!(p.memo_insert(key(0), frame(256)));
        drop(p);
        assert!(
            observed.upgrade().is_none(),
            "accounting drops with the provider, running its zeroing Drop"
        );
    }

    #[test]
    fn concurrent_insert_lookup_reconciles() {
        let p = std::sync::Arc::new(provider(32));
        let mut handles = Vec::new();
        for t in 0..4i64 {
            let p = std::sync::Arc::clone(&p);
            handles.push(std::thread::spawn(move || {
                for i in 0..40i64 {
                    let k = key(t * 100 + i);
                    let _ = p.memo_insert(k, frame(200));
                    let _ = p.memo_get(&k);
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(p.memo_retained_bytes(), 32 * 200);
        assert_eq!(p.memo_accounting.get() as usize, p.memo_retained_bytes());
    }

    #[test]
    fn critical_pressure_halves_cap() {
        let _lock = serial_lock();
        let p = provider(4);
        publish_system_tier(ResourcePressureTier::Critical);
        for i in 0..5 {
            let _ = p.memo_insert(key(i), frame(100));
        }
        publish_system_tier(ResourcePressureTier::Normal);
        assert!(
            p.memo_retained_bytes() <= 200,
            "Critical halves the count cap: {}",
            p.memo_retained_bytes()
        );
        assert_eq!(p.memo_accounting.get() as usize, p.memo_retained_bytes());
    }
}
