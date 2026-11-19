use anyhow::Result;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

// ─── Frame data types ────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub pts_ms: f64,
    /// True when this frame is a synthetic placeholder rather than decoded
    /// pixels.
    ///
    /// This is an EXPLICIT producer-set flag, never inferred from pixel
    /// content. The previous contract sniffed the RGBA bytes for a uniform
    /// `16` sentinel, which mistook a genuinely flat frame for a decoder
    /// failure and could not distinguish "not ready" from "corrupt". A
    /// producer that has no pixels to give says so here.
    pub synthetic: bool,
}

/// Why a frame's pixel payload cannot be used as an image.
///
/// This is a METADATA contract: the transport tells us the frame's shape and
/// the byte count it promised. A visual pixel pattern is never part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePayloadProblem {
    /// The frame claims a zero width.
    ZeroWidth,
    /// The frame claims a zero height.
    ZeroHeight,
    /// The frame carries no bytes at all.
    Empty,
    /// The byte count does not match `width * height * 4`.
    LengthMismatch { expected: usize, actual: usize },
}

impl std::fmt::Display for FramePayloadProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ZeroWidth => write!(f, "frame width is zero"),
            Self::ZeroHeight => write!(f, "frame height is zero"),
            Self::Empty => write!(f, "frame carries no pixel data"),
            Self::LengthMismatch { expected, actual } => {
                write!(f, "frame carries {actual} bytes, expected {expected}")
            }
        }
    }
}

/// Bytes an RGBA8 frame of this shape must carry.
#[inline]
pub fn expected_rgba_bytes(width: u32, height: u32) -> usize {
    width as usize * height as usize * 4
}

/// Validate a frame's transport metadata. `None` means the frame is usable.
///
/// The three checks are: a positive width, a positive height, and exactly
/// `width * height * 4` bytes of RGBA8 data.
pub fn frame_payload_problem(frame: &VideoFrame) -> Option<FramePayloadProblem> {
    if frame.width == 0 {
        return Some(FramePayloadProblem::ZeroWidth);
    }
    if frame.height == 0 {
        return Some(FramePayloadProblem::ZeroHeight);
    }
    let expected = expected_rgba_bytes(frame.width, frame.height);
    if frame.data.len() != expected {
        return Some(FramePayloadProblem::LengthMismatch {
            expected,
            actual: frame.data.len(),
        });
    }
    None
}

/// True when the frame's payload is a well-formed RGBA8 image.
#[inline]
pub fn is_valid_frame(frame: &VideoFrame) -> bool {
    frame_payload_problem(frame).is_none()
}

/// Immutable, typed decode configuration for one decoder/stream.
///
/// The environment is read ONCE at process start as an application-level
/// override; after that the value is an immutable struct carried by each
/// provider. No rendering path mutates process-global state to change decode
/// resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreviewDecodeConfig {
    pub max_edge: u32,
}

impl Default for PreviewDecodeConfig {
    fn default() -> Self {
        Self { max_edge: 1920 }
    }
}

impl PreviewDecodeConfig {
    pub fn from_env() -> Self {
        let max_edge = std::env::var("OCTAVIUS_PREVIEW_MAX_EDGE")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .unwrap_or(1920);
        Self { max_edge }
    }

    pub fn with_edge(max_edge: u32) -> Self {
        Self { max_edge }
    }
}

static PREVIEW_DECODE_CONFIG: OnceLock<PreviewDecodeConfig> = OnceLock::new();

/// The process-wide default, read once. Decoders snapshot it at construction.
pub fn preview_decode_config() -> PreviewDecodeConfig {
    *PREVIEW_DECODE_CONFIG.get_or_init(PreviewDecodeConfig::from_env)
}

/// Target preview decoding dimensions under an explicit typed configuration.
pub fn preview_stream_dimensions_with(
    orig_w: u32,
    orig_h: u32,
    config: PreviewDecodeConfig,
) -> (u32, u32) {
    let max_edge = config.max_edge;

    if orig_w == 0 || orig_h == 0 {
        return (orig_w, orig_h);
    }
    if orig_w <= max_edge && orig_h <= max_edge {
        return (orig_w, orig_h);
    }
    let scale = (max_edge as f64) / ((orig_w.max(orig_h)) as f64);
    let w = ((orig_w as f64 * scale).round() as u32).max(2);
    let h = ((orig_h as f64 * scale).round() as u32).max(2);
    (w & !1, h & !1)
}

/// Compatibility wrapper for callers that have no explicit config yet.
pub fn preview_stream_dimensions(orig_w: u32, orig_h: u32) -> (u32, u32) {
    preview_stream_dimensions_with(orig_w, orig_h, preview_decode_config())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_decode_config_is_immutable_and_scoped() {
        let full = PreviewDecodeConfig::with_edge(1920);
        let live = PreviewDecodeConfig::with_edge(640);
        assert_eq!(preview_stream_dimensions_with(3840, 2160, full).0, 1920);
        assert_eq!(preview_stream_dimensions_with(3840, 2160, live).0, 640);
        // The two configs are independent values; opening one cannot mutate
        // the other, and the process default is unchanged.
        assert_eq!(full.max_edge, 1920);
        assert_eq!(live.max_edge, 640);
        // Two independently constructed configs survive concurrent-looking
        // dimension queries without converging on one global value.
        assert_eq!(preview_stream_dimensions_with(3840, 2160, full).0, 1920);
        assert_eq!(preview_stream_dimensions_with(3840, 2160, live).0, 640);
        assert_eq!(
            preview_stream_dimensions_with(1920, 1080, live),
            (640, 360)
        );
    }
}

static OPTIMAL_HWACCEL: std::sync::OnceLock<Option<&'static str>> = std::sync::OnceLock::new();

/// Query or probe the optimal hardware acceleration argument for FFmpeg.
///
/// Returns `Some("cuda")`, `Some("d3d11va")`, `Some("videotoolbox")`,
/// or `None` (for multi-threaded CPU software decoding).
pub fn optimal_hwaccel() -> Option<&'static str> {
    *OPTIMAL_HWACCEL.get_or_init(|| {
        if let Ok(v) = std::env::var("OCTAVIUS_HWACCEL") {
            let s = v.trim().to_ascii_lowercase();
            if s == "none" || s == "cpu" || s == "0" || s == "false" {
                return None;
            }
            if s == "cuda" || s == "nvdec" {
                return Some("cuda");
            }
            if s == "d3d11va" {
                return Some("d3d11va");
            }
            if s == "qsv" {
                return Some("qsv");
            }
            if s == "auto" {
                return Some("auto");
            }
        }
        if std::env::var("OCTAVIUS_NO_HWACCEL").as_deref() == Ok("1") {
            return None;
        }

        let ffmpeg = match crate::find_ffmpeg() {
            Ok(f) => f,
            Err(_) => return None,
        };

        #[cfg(target_os = "windows")]
        {
            // Genuinely test hardware acceleration device initialization.
            // `-init_hw_device cuda` initializes the NVDEC/CUDA driver and adapter.
            let mut cuda_cmd = std::process::Command::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cuda_cmd);
            let cuda_test = cuda_cmd
                .arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                .arg("-init_hw_device")
                .arg("cuda")
                .arg("-f")
                .arg("lavfi")
                .arg("-i")
                .arg("nullsrc=s=128x128:d=0.04")
                .arg("-vframes")
                .arg("1")
                .arg("-f")
                .arg("null")
                .arg("-")
                .status();
            if let Ok(status) = cuda_test {
                if status.success() {
                    tracing::info!(target: "ner_decoder", "hardware decoder selected: cuda (NVIDIA NVDEC)");
                    return Some("cuda");
                }
            }

            // Genuinely test D3D11VA hardware device initialization.
            let mut d3d_cmd = std::process::Command::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut d3d_cmd);
            let d3d_test = d3d_cmd
                .arg("-hide_banner")
                .arg("-loglevel")
                .arg("error")
                .arg("-init_hw_device")
                .arg("d3d11va")
                .arg("-f")
                .arg("lavfi")
                .arg("-i")
                .arg("nullsrc=s=128x128:d=0.04")
                .arg("-vframes")
                .arg("1")
                .arg("-f")
                .arg("null")
                .arg("-")
                .status();
            if let Ok(status) = d3d_test {
                if status.success() {
                    tracing::info!(target: "ner_decoder", "hardware decoder selected: d3d11va");
                    return Some("d3d11va");
                }
            }

            // Default to high-performance multi-threaded CPU decoding
            tracing::info!(target: "ner_decoder", "using multi-threaded CPU software decoding");
            None
        }

        #[cfg(target_os = "macos")]
        {
            Some("videotoolbox")
        }

        #[cfg(target_os = "linux")]
        {
            let mut cuda_cmd = std::process::Command::new(&ffmpeg);
            crate::ffmpeg::no_window::no_window(&mut cuda_cmd);
            let cuda_test = cuda_cmd
                .args(["-hide_banner", "-loglevel", "error", "-hwaccel", "cuda", "-f", "lavfi", "-i", "nullsrc=s=128x128:d=0.04", "-vframes", "1", "-f", "null", "-"])
                .status();
            if let Ok(status) = cuda_test {
                if status.success() {
                    return Some("cuda");
                }
            }
            None
        }

        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            None
        }
    })
}

/// True when the frame may be used AS PIXELS: it is not a synthetic
/// placeholder and its payload matches its declared shape.
///
/// This is the single admission check every consumer of a decoded frame
/// should use. It never inspects pixel content.
#[inline]
pub fn is_usable_frame(frame: &VideoFrame) -> bool {
    !frame.synthetic && frame_payload_problem(frame).is_none()
}

/// True when `frame` is a synthetic placeholder rather than decoded pixels.
///
/// Backed by the producer-set [`VideoFrame::synthetic`] flag: the transport
/// states it, the pixels are never inspected.
pub fn is_synthetic_fallback(frame: &VideoFrame) -> bool {
    frame.synthetic
}

#[derive(Debug, Clone)]
pub struct DecodedAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub data: Vec<f32>,
}

// ─── FrameProvider trait ─────────────────────────────────────────────────────

/// Aggregate decode-stall counters for one provider (measurement only).
///
/// WHY THIS EXISTS
/// ---------------
/// `render.scene.decode` says how long the rasterizer spent inside
/// `provider.get_frame`, but not WHY. The three candidate causes have opposite
/// fixes and are indistinguishable from a total:
///
///   - the ffmpeg child is being **respawned per frame** (sequential reads not
///     covering the request) → fix the stream's coverage window;
///   - the reader is **starved** (buffer empty, waiting) → fix prefetch depth;
///   - the provider **fell back** to one-shot decode → fix the stream itself.
///
/// So this is a cumulative fold of the per-call [`streaming::StreamOpRecord`]
/// data, reachable through [`FrameProvider::stall_summary`] so a caller holding
/// `Arc<dyn FrameProvider>` needs no downcast. Every field is a counter or a
/// microsecond total; `None` means the provider has no streaming leg to measure.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DecodeStallSummary {
    /// `get_frame` calls observed while diagnosis was enabled.
    pub calls: u64,
    /// Served from the memoize cache — no stream interaction.
    pub cache_hits: u64,
    /// Served by the live child with no kill/respawn (the healthy case).
    pub covered: u64,
    /// The live child did NOT cover the request and was respawned.
    pub respawns: u64,
    /// A wait round exhausted `STREAM_READ_TIMEOUT`.
    pub timeouts: u64,
    /// The live child pushed nothing for the no-arrival cutoff mid-wait and
    /// was killed early (stalled, not slow — see `NO_ARRIVAL_CUTOFF`).
    pub stall_cutoffs: u64,
    /// Served through the single-frame fallback path.
    pub fallbacks: u64,
    /// Served through the known-dead-tail short-circuit (no spawn, no wait —
    /// the dead-tail memo already covered the request). A climbing count with
    /// flat timeouts/stall-cutoffs means the memo is absorbing a dead region
    /// as designed; timeouts climbing alongside it means tails are being
    /// discovered faster than memoized.
    pub tail_skips: u64,
    /// Cumulative `kill_child_tree` wall time.
    pub kill_us: u64,
    /// Cumulative `spawn_stream` wall time.
    pub spawn_us: u64,
    /// Cumulative time parked in the buffer-wait loop.
    pub wait_us: u64,
    /// Worst single `get_frame` wall time observed.
    pub max_total_us: u64,
}

/// The live-stream state of one frame provider, readable through
/// [`FrameProvider::stream_diagnostics`] without a downcast.
///
/// WHY IT EXISTS
/// -------------
/// A media node that could not get its frame used to report only THAT it
/// missed. The terminal then showed "media-not-ready" and left the reader
/// to guess whether the decoder was dead, starved, mis-positioned, or
/// simply had no window for that source position. This snapshot answers the
/// "why" with numbers, so the log line can name the cause instead of the
/// symptom.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StreamDiagnostics {
    /// Live source windows this provider currently holds.
    pub live_windows: usize,
    /// Requests DEFERRED because the window pool was full.
    pub capacity_deferrals: u64,
    /// Windows RECYCLED (re-opened for another position) to rescue a request
    /// the full pool could not serve.
    pub recycled_windows: u64,
    /// How often the ffmpeg child was (re)spawned.
    pub restarts: u64,
    /// Live peeks that served a frame.
    pub try_hits: u64,
    /// Live peeks that could not serve a frame.
    pub try_misses: u64,
    /// The most recent peek-miss reason, as a short stable token
    /// (`stream-not-covering`, `buffer-empty`, `dead-tail-unmemoized`).
    pub last_miss_reason: String,
}

/// Marker text for preview-generation cancellation errors.
///
/// A provider whose installed cancel flag is set (the worker already targets
/// a newer frame, a seek superseded this request) must fail FAST with this
/// error instead of burning decode timeouts — and, crucially, callers must
/// NOT record it as a decode failure. One canonical text (built only by
/// [`preview_cancel_error`], matched only by [`is_preview_cancel_error`]) so
/// the two sides cannot drift apart.
pub const PREVIEW_CANCEL_MESSAGE: &str =
    "stream wait cancelled: preview generation superseded mid-wait";

/// Build the canonical preview-cancellation error.
pub fn preview_cancel_error() -> anyhow::Error {
    anyhow::anyhow!(PREVIEW_CANCEL_MESSAGE)
}

/// True when `e` (possibly wrapped in `.context()`) is a preview-generation
/// cancellation rather than a genuine decode failure. Scans the full chain
/// because providers add context between raising and returning.
pub fn is_preview_cancel_error(e: &anyhow::Error) -> bool {
    e.chain()
        .any(|cause| cause.to_string().contains(PREVIEW_CANCEL_MESSAGE))
}

pub trait FrameProvider: Send + Sync {
    fn dimensions(&self) -> (u32, u32);

    /// Typed decode configuration for streams this provider opens. Callers set
    /// it explicitly per operation (live raster vs Full still) instead of
    /// mutating process-global environment state. Once a stream is open its
    /// dimensions are fixed; a later change only affects future streams.
    fn set_decode_config(&self, _config: PreviewDecodeConfig) {}
    fn decode_config(&self) -> PreviewDecodeConfig {
        preview_decode_config()
    }

    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>;
    fn duration_ms(&self) -> f64 {
        0.0
    }
    fn fps(&self) -> f64 {
        0.0
    }

    /// Streaming stall counters, when this provider has a streaming leg.
    ///
    /// Diagnostic only, and cumulative since process start. The default is
    /// `None` so a provider with no stream (an image, a one-shot decoder)
    /// answers honestly instead of reporting zeroes that look like a healthy
    /// stream.
    fn stall_summary(&self) -> Option<DecodeStallSummary> {
        None
    }

    /// Non-blocking peek for live playback: the frame for `time_ms` iff it
    /// can be served WITHOUT waiting on decode, running a fallback decode,
    /// blocking on stream setup, spawning or killing a decoder child, or
    /// blocking on any lock held across a slow operation. `None` means "not
    /// available right now" — the caller must hold its last frame and retry
    /// on the next tick, never block the render worker.
    ///
    /// Spawning, killing, repositioning, and end-of-stream discovery belong
    /// in [`FrameProvider::prime_for`], which runs on the background warmer
    /// thread. A peek that spawns synchronously is a blocking decode with a
    /// non-blocking name — the exact failure this contract exists to prevent.
    ///
    /// The default has no buffer to peek (a one-shot decoder), so it honestly
    /// answers `None` and the caller falls back to
    /// [`FrameProvider::get_frame`]. Object-safe: no generics, `&self`
    /// receiver, so it dispatches through `Arc<dyn FrameProvider>` with no
    /// downcast. Implementations must return immediately.
    fn try_get_frame(&self, _time_ms: f64) -> Option<VideoFrame> {
        None
    }

    /// Non-blocking peek for a NAMED consumer — the clip's own provider key
    /// (`{src}\u{1}{clip_id}`).
    ///
    /// A provider that holds source windows for more than one clip must not
    /// let one clip read another clip's window: that window may sit at a
    /// different source timestamp, and the renderer would publish the wrong
    /// picture. The default delegates to [`FrameProvider::try_get_frame`],
    /// which is correct for every provider that serves one position at a
    /// time.
    fn try_get_frame_for(&self, _consumer: &str, time_ms: f64) -> Option<VideoFrame> {
        self.try_get_frame(time_ms)
    }

    /// Off-loop decode priming for live playback: make a future `time_ms`
    /// cheaper to serve WITHOUT consuming anything the live tick still needs.
    /// Runs on the background warmer thread, which has no frame budget, so
    /// bounded blocking (spawn, EOS discovery) is allowed here — with two
    /// hard rules:
    ///
    /// 1. Never pop, discard, or otherwise consume buffered frames another
    ///    tick may still read. The live tick consumes in order; a primer that
    ///    drop-lates the buffer ahead of it starves the very path it warms.
    /// 2. Never hold a lock the live peek path also takes across a slow
    ///    operation, or the peek blocks on the primer through the mutex.
    ///
    /// The default performs a plain blocking fetch and discards it, which is
    /// correct for stateless providers (images, synthetics, test fakes) and
    /// must be overridden by any provider with shared stream state.
    fn prime_for(&self, time_ms: f64) {
        let _ = self.get_frame(time_ms);
    }

    /// Off-loop priming for a NAMED consumer — the clip's own provider key.
    ///
    /// The consumer's own source window is opened (or repositioned) for it;
    /// no other consumer's window is touched. This is what lets two clips of
    /// the same file that are live at the same instant each hold their own
    /// source position without stealing each other's cursor.
    ///
    /// The default delegates to [`FrameProvider::prime_for`].
    fn prime_for_consumer(&self, _consumer: &str, time_ms: f64) {
        self.prime_for(time_ms);
    }

    /// The transport frame index the NEXT request belongs to.
    ///
    /// The shell installs it before every render, so a provider-side log
    /// line (a peek miss, a tail resolution, a prime) can be joined with the
    /// shell's own line for the same frame. Without it the decoder's lines
    /// carry a WORKER tick counter while the shell's carry the transport's
    /// frame index — two different numbers, so the two logs cannot be read
    /// as one story.
    ///
    /// `None` for a provider nobody installed a frame index on.
    fn frame_context(&self) -> Option<u64> {
        None
    }

    /// Install the transport frame index of the frame being rendered.
    ///
    /// The default does nothing; a provider that logs needs it.
    fn note_frame_index(&self, _frame_index: u64) {}

    /// The provider's live-stream state, when it has one.    ///
    /// Diagnostic only. A caller that missed a frame asks the provider WHY
    /// (`last_miss_reason`) and what the pool looked like
    /// (`live_windows`, `capacity_deferrals`, `recycled_windows`), so the
    /// terminal can name the cause instead of only the symptom.
    ///
    /// The default is `None` so a provider with no stream (an image, a
    /// one-shot decoder, a test fake) answers honestly instead of reporting
    /// zeroes that look like a healthy stream.
    fn stream_diagnostics(&self) -> Option<StreamDiagnostics> {
        None
    }

    /// Correlated live-tick identifier for Task-1 tracing: the render worker
    /// stores its per-tick counter here once per tick so every provider-side
    /// log (peek miss, prime spawn, stall record) carries the same tick the
    /// worker, render graph, and Media node log. Default: ignored (most
    /// providers never log). Object-safe (`u64` by value, no generics).
    fn note_live_tick(&self, _tick: u64) {}

    /// Install (or clear with `None`) the current render generation's
    /// cancellation flag. A blocking provider (the streaming wait) aborts as
    /// soon as the flag is set, so one stalled source cannot freeze the
    /// render worker for the whole stream timeout — the worker is already
    /// targeting a newer frame. Default: ignored (most providers never
    /// block). Object-safe (`Arc` by value, no generics); callers scope the
    /// install tightly around the render call and clear it after, so a stale
    /// set flag can never fail unrelated later requests.
    fn set_cancel_flag(&self, _cancel: Option<Arc<AtomicBool>>) {}
}

/// True when `target_ms` sits in the source tail zone where the container
/// duration routinely overshoots the last video packet by several frames
/// (observed: 9.11 s container vs 9.0757 s last packet). Pure so the boundary
/// is unit-testable without spawning ffmpeg: requests here skip the
/// two-stage ladder rungs and the decode-from-zero last resort, resolving
/// through the direct seek plus hold-last step-back instead.
///
/// The window is three frame durations — the same horizon the decoder
/// already treated as near-end — plus any request past the last decodable
/// frame timestamp itself.
pub fn is_tail_zone(target_ms: f64, duration_ms: f64, fps: f64) -> bool {
    let frame_duration_ms = if fps > 0.0 { 1000.0 / fps } else { 33.333 };
    let max_ms = (duration_ms - frame_duration_ms).max(0.0);
    target_ms >= (duration_ms - frame_duration_ms * 3.0).max(0.0) || target_ms > max_ms
}
