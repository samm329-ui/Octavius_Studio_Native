use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::{PreviewDecodeConfig, SourceDecodePolicy, VideoFrame, VideoProvider};
use ner_color::source::DecodedColorMetadata;

/// Prefetched frames held ahead of consumption. Shallow on purpose (see
/// module docs): 8 frames ≈ 8× `w*h*4` bytes (2.4 MB at 320×240).
pub(crate) const PREFETCH_CAP: usize = 8;

/// Forward jumps within this many frames are served by decoding-and-discarding
/// from the live stream (no respawn); larger jumps restart the child.
///
/// A HEALTHY live stream decodes forward and will eventually reach any target
/// ahead of its cursor. Killing it merely because the playhead is temporarily
/// further ahead pays a cold spawn (0.74–2.30 s at 4K) and restarts the window
/// BEHIND the playhead — the feedback loop that produced the packaged 202
/// misses / 13 restarts. Within this bound the stream is kept and allowed to
/// catch up; the peek still serves only frames within ±½ frame of the target,
/// so extending coverage can never publish a stale frame. Backward seeks and
/// dead streams still reposition/respawn.
pub(crate) const WINDOW_ADVANCE_MAX_FRAMES: i64 = 480;

/// A sequential read that produces nothing within this long kills the stream
/// and falls back to single-frame decode. Stream *open* reuses
/// [`FFMPEG_DECODE_TIMEOUT`] for first-frame arrival instead.
pub(crate) const STREAM_READ_TIMEOUT: Duration = Duration::from_secs(5);

/// No-arrival cutoff inside the wait episode: when the live child pushes no
/// frame at all for this long, it is stalled (not slow) — a healthy local
/// spawn produces its first frame in well under a second, and a flowing
/// stream pushes constantly even while the waiter discards stale fronts.
/// Kill + single-frame fallback instead of parking the full 5 s. The outer
/// `STREAM_READ_TIMEOUT` still bounds slow-but-moving streams; this only
/// short-circuits the silent child (the 5.3 s mid-clip freeze signature).
pub(crate) const NO_ARRIVAL_CUTOFF: Duration = Duration::from_millis(600);

/// If a spawned streaming child has produced 0 frames after this long, the
/// background warmer treats its startup as stalled and respawns (with backoff).
pub(crate) const STREAM_STARTUP_TIMEOUT: Duration = Duration::from_millis(2500);

/// If a streaming child that previously produced frames stops producing for
/// this long while its buffer is below capacity, treat it as a runtime stall.
pub(crate) const STREAM_RUNTIME_STALL: Duration = Duration::from_millis(2000);

/// Maximum consecutive zero-progress stall respawns before backing off to
/// avoid an uncontrolled restart loop on genuinely slow/broken streams.
pub(crate) const MAX_CONSECUTIVE_STALL_RESPAWNS: u32 = 3;

/// HW→SW demotion predicate (provider-scoped, latched for provider lifetime).
///
/// Demotes only when ALL hold: the policy actually selected hardware, the
/// child pushed ZERO frames, the child is DEAD (it exited — a refusal, not
/// a slow-but-live startup), and zero-progress stall respawns reached the
/// established cap. A live slow child can never satisfy `child_dead`, so
/// elapsed time alone can never demote (condition: slow ≠ refused).
pub(crate) fn should_demote_hw(
    hwaccel: Option<&str>,
    pushed: u64,
    child_dead: bool,
    consecutive_stalls: u32,
) -> bool {
    hwaccel.is_some()
        && pushed == 0
        && child_dead
        && consecutive_stalls >= MAX_CONSECUTIVE_STALL_RESPAWNS
}

/// The backend a spawn should actually use: the latched demotion wins over
/// the policy's original selection; otherwise unchanged opt-in semantics.
pub(crate) fn effective_hwaccel<'a>(
    policy: &'a SourceDecodePolicy,
    demoted: bool,
) -> Option<&'a str> {
    if demoted {
        None
    } else {
        policy.hwaccel
    }
}

/// Byte budget for `StreamingVideoProvider::cache` (dead-tail/EOF memoization).
pub(crate) const DEFAULT_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// Wait granularity while watching for arrivals: the waiter parks in slices
/// of at most this long so the no-arrival cutoff is checked promptly. A
/// single 5 s park would defer the cutoff to the outer deadline and defeat
/// it; spurious wakeups at this cadence are a handful of condvar rounds per
/// request.
pub(crate) const ARRIVAL_CHECK_SLICE: Duration = Duration::from_millis(250);

/// Wait-episode bound for requests inside the source-boundary dead-zone
/// (last ~7 frames of the container duration). There the video stream may
/// already be exhausted while the container claims more media, and a child
/// can stall without frames or EOF. 800 ms still covers any healthy local
/// seek many times over; on expiry the single-frame fallback (with
/// hold-last-frame step-back) takes over instead of blocking preview work
/// for the full 5 s.
pub(crate) const DEAD_ZONE_READ_TIMEOUT: Duration = Duration::from_millis(800);

/// One-shot switch for per-`get_frame` stall diagnosis. Off by default:
/// production pays a single atomic load per call and nothing else. The
/// harness enables it around reproduction runs and drains the records after.
pub(crate) static DIAGNOSE_STREAM: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Enable or disable streaming stall diagnosis (measurement only).
pub fn set_stream_diagnosis(on: bool) {
    DIAGNOSE_STREAM.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether streaming stall diagnosis is currently armed.
///
/// Read by the shell so a snapshot can say "the decode counters are zero
/// because diagnosis is off" instead of letting a zero be misread as "decode is
/// healthy".
pub fn streaming_diagnosis_enabled() -> bool {
    DIAGNOSE_STREAM.load(std::sync::atomic::Ordering::Relaxed)
}

/// Per-`get_frame` stall record: which phase consumed the wall time.
/// Diagnostic only — pushed solely while diagnosis is enabled, ring-capped so
/// a long reproduction run cannot grow memory.
#[derive(Debug, Clone)]
pub struct StreamOpRecord {
    /// Caller-requested timestamp.
    pub requested_ms: f64,
    /// EOF-clamped timestamp actually served.
    pub target_ms: f64,
    /// Memoize-cache frame index.
    pub frame_idx: i64,
    /// Served from the memoize cache (no stream interaction).
    pub cache_hit: bool,
    /// Live child covered the request (no kill/respawn).
    pub covered: bool,
    /// Child restarts before/after this call.
    pub restarts_before: u64,
    pub restarts_after: u64,
    /// Prefetch buffer length when the call arrived.
    pub buf_len_at_entry: usize,
    /// Prefetched frames discarded as older than the request.
    pub discarded: u64,
    /// `kill_child_tree` wall time (0 when no kill).
    pub kill_us: u64,
    /// `spawn_stream` wall time, including reader-thread startup (0 when none).
    pub spawn_us: u64,
    /// Total time parked in the buffer-wait loop.
    pub wait_us: u64,
    /// Wait-loop iterations (each parks up to `STREAM_READ_TIMEOUT`).
    pub wait_rounds: u32,
    /// A wait round exhausted `STREAM_READ_TIMEOUT`.
    pub timed_out: bool,
    /// The child pushed nothing for `NO_ARRIVAL_CUTOFF` mid-wait (stalled,
    /// not slow): killed early instead of parking the full timeout.
    pub stalled: bool,
    /// The stream was observed dead while waiting.
    pub dead_seen: bool,
    /// Served through the single-frame fallback path.
    pub fallback: bool,
    /// Served through the known-dead-tail short-circuit below (no child was
    /// spawned, no wait episode ran — the memo already proved the region).
    /// Counted separately from `fallback` so diagnosis can tell "stream
    /// repositioned" apart from "dead region skipped outright".
    pub tail_skip: bool,
    /// Fallback wall time (0 when none).
    pub fallback_us: u64,
    /// PTS handed to the renderer (None on error).
    pub served_pts_ms: Option<f64>,
    /// Whole-`get_frame` wall time.
    pub total_us: u64,
    /// Whether the call succeeded.
    pub ok: bool,
    /// Correlated live tick (`FrameProvider::note_live_tick`) at call time:
    /// which render-loop tick this request belongs to. Zero for stills and
    /// tests that never noted a tick.
    pub live_tick: u64,
}

/// Ring capacity for stall records; oldest evicted first.
pub(crate) const OP_RECORD_CAP: usize = 1024;

/// Pixel format a streaming child delivers on stdout.
///
/// The live preview transport is RGBA8; the canonical high-precision path uses
/// integer 16-bit RGBA (`rgba64le`, straight alpha) so a >8-bit source is never
/// quantised to 8 bits. Carried on [`Shared`] so a consumer can never
/// reinterpret bytes from the wrong format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StreamPixelFormat {
    Rgba8,
    Rgba16,
}

impl StreamPixelFormat {
    pub(crate) const fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgba8 => 4,
            Self::Rgba16 => 8,
        }
    }

    pub(crate) const fn ffmpeg_pix_fmt(self) -> &'static str {
        match self {
            Self::Rgba8 => "rgba",
            Self::Rgba16 => "rgba64le",
        }
    }
}

/// Byte budget for the dedicated canonical (16-bit) stream buffer. Bounds the
/// queued raw frames independent of resolution; a frame larger than the whole
/// budget still gets capacity one (it must never deadlock or silently drop
/// precision).
pub(crate) const CANONICAL_STREAM_MAX_BYTES: usize = 64 * 1024 * 1024;

/// Queue depth for the canonical stream at `frame_bytes`, in
/// `1..=PREFETCH_CAP`. Pure so the byte-bounded policy is pinned without a
/// live pipeline.
pub(crate) fn canonical_stream_capacity(frame_bytes: usize) -> usize {
    if frame_bytes == 0 {
        return 1;
    }
    (CANONICAL_STREAM_MAX_BYTES / frame_bytes).clamp(1, PREFETCH_CAP)
}

/// Reader/writer state for one live child, shared with its reader thread.
pub(crate) struct Shared {
    pub(crate) buf: Mutex<VecDeque<VideoFrame>>,
    /// The pixel format of every buffer this child produces. A consumer must
    /// match it before interpreting `VideoFrame.data` (RGBA8 vs integer RGBA16).
    pub(crate) pixel_format: StreamPixelFormat,
    /// Bounded pool of recycled frame byte buffers (capped at `PREFETCH_CAP`)
    /// so discarded stale frames don't churn multi-MB heap allocations.
    pub(crate) free_buffers: Mutex<Vec<Vec<u8>>>,
    pub(crate) cvar: Condvar,
    pub(crate) shutdown: Mutex<bool>,
    pub(crate) dead: Mutex<bool>,
    /// PTS the stream assigns to the next pushed frame.
    pub(crate) next_pts_ms: Mutex<f64>,
    /// Frames pushed by the reader since spawn. The waiter's no-arrival
    /// cutoff keys off this (not the buffer length, which also moves when
    /// the waiter itself discards stale fronts): only a child producing
    /// nothing counts as stalled.
    pub(crate) pushed: Mutex<u64>,
    /// PTS of the last frame handed to (or discarded for) the renderer.
    /// Lives here — not on `Stream` — so the wait episode and the peek path
    /// can read/update it from the shared handle WITHOUT holding the
    /// provider-level `state` lock (which must never be held across a slow
    /// operation, or the live peek blocks on whoever holds it).
    /// Initialized to `seek − one frame` so the first request is sequential.
    pub(crate) last_served_ms: Mutex<f64>,
    /// PTS of the FIRST frame this child can ever produce: the position the
    /// ffmpeg child was seeked to.
    ///
    /// WHY THIS EXISTS — the coverage bug it closes
    /// -----------------------------------------
    /// `last_served_ms` starts at `seek − one frame`, so the old coverage
    /// test (`target − last_served` inside `[-1.5 frames, +90 frames]`)
    /// claimed that a child seeked to 33 ms COVERED a request for 0 ms. It
    /// never could: the child's first frame IS 33 ms, and ffmpeg will not
    /// produce anything before its seek position. A warmer that believed the
    /// child covered the request therefore never repositioned it, and the
    /// live peek missed the frame forever.
    ///
    /// That is exactly the transition's incoming side: the clip is pulled
    /// back to the window start, the evaluator freezes its source time at
    /// the in-point (0 ms), and the warmer had already opened the child one
    /// frame ahead — so the incoming layer stayed empty for the whole first
    /// half of the blend.
    ///
    /// With `first_pts_ms` the coverage test is honest: a child can serve
    /// `[first_pts − half a frame, …]` and nothing before it.
    pub(crate) first_pts_ms: f64,
    /// Monotonic counter of frames this child has handed to the renderer.
    /// Read by the pool's recycling rule to tell "a consumer is reading
    /// this window" from "this window is stale".
    pub(crate) served_count: Mutex<u64>,
    pub(crate) frame_duration_ms: f64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) spawned_at: std::time::Instant,
    pub(crate) last_frame_produced_at: Mutex<Option<std::time::Instant>>,
    pub(crate) last_frame_consumed_at: Mutex<Option<std::time::Instant>>,
    pub(crate) last_produced_pts_ms: Mutex<Option<f64>>,
    pub(crate) buffer_high_watermark: AtomicUsize,
    pub(crate) dropped_stale: AtomicU64,
    /// A lag episode detected by the non-blocking peek. The producer assigns
    /// synthetic PTS (`seek + frames_produced * fd`), so under a sustained
    /// decode-rate deficit every frame arrives older than the wall-clock
    /// playhead and is discarded as stale. `last_served_ms` is advanced by
    /// those discards, which makes `shared_covers` report a lagging window as
    /// covering. The warmer consumes this flag and re-anchors the consumer's
    /// own window instead of trusting that false coverage.
    pub(crate) reanchor_target_ms: Mutex<Option<f64>>,
}



/// One retained canonical response, released with its stream or next request.
pub(crate) struct CanonicalHeld {
    pub(crate) request_bits: u64,
    pub(crate) frame: VideoFrame,
    pub(crate) _accounting: ner_protocol::resource_pressure::SubsystemAccounting,
}

/// One live ffmpeg child plus its reader plumbing.
pub(crate) struct Stream {
    pub(crate) canonical_last_request: Option<u64>,
    pub(crate) canonical_held: Option<CanonicalHeld>,
    pub(crate) child: Child,
    pub(crate) reader: Option<JoinHandle<()>>,
    pub(crate) stderr: Option<JoinHandle<()>>,
    pub(crate) shared: Arc<Shared>,
    /// The CONSUMER this window belongs to — the clip's own provider key
    /// (`{src}\u{1}{clip_id}`), or an empty string for the legacy
    /// consumer-less path.
    ///
    /// One window per consumer is what makes a cursor safe to share: two
    /// clips of the same file that are live at the same instant need two
    /// source positions, and each consumer owns the window that serves it.
    /// A window is only ever repositioned for ITS OWN consumer, so a
    /// reposition can never move the cursor another clip is reading.
    pub(crate) consumer: String,
    /// The provider-wide read counter's value when this window was opened.
    /// The window is QUIET (safe to recycle) while its own served count has
    /// not advanced past this mark — i.e. nobody has read it since it was
    /// opened.
    pub(crate) _opened_at_read_seq: u64,
    /// Aggregate-admission hold for this child (Phase 4.2). Released by
    /// `kill_stream` once the child is dead and threads joined; the guard's
    /// own `Drop` backstops every other exit path.
    pub(crate) window_guard: Option<GlobalWindowGuard>,
}

/// Long-lived video decoder: one ffmpeg child, sequential reads, seeks by
/// restart. Implements [`FrameProvider`] so it drops into
/// `MediaProviderCache` wherever `VideoProvider` does.
pub struct StreamingVideoProvider {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) duration_ms: f64,
    pub(crate) fps: f64,
    /// The media's REAL last frame (the last video packet's PTS), when the
    /// probe established it.
    ///
    /// The container's duration is NOT this: it routinely overshoots the
    /// video stream's end. The tail seek lands HERE, so the tail resolves in
    /// ONE spawn to the real last frame instead of a zero-byte seek plus a
    /// step-back (the 341 ms / 449 ms media fetch).
    pub(crate) last_pts_ms: Option<f64>,
    /// Source colour metadata captured at probe time plus the measured FFmpeg
    /// conversion record (EO08 increment 2b). Exposed through
    /// [`crate::FrameProvider::decoded_color`].
    pub(crate) color: DecodedColorMetadata,
    /// Depth of the probed source samples. The legacy `get_frame` streaming
    /// transport remains RGBA8; `get_canonical_frame` uses this to select the
    /// 16-bit RGBA decode path for high-bit-depth sources.
    pub(crate) source_bit_depth: u8,
    pub(crate) source_alpha: ner_color::frame::AlphaMode,
    /// Source stat bound to the probed geometry and colour metadata.
    pub(crate) source_stat: (u64, u64),
    pub(crate) path: PathBuf,
    pub(crate) cache: Mutex<HashMap<i64, VideoFrame>>,
    pub(crate) cache_size: usize,
    pub(crate) memo_bytes: AtomicUsize,
    pub(crate) memo_byte_budget: usize,
    pub(crate) memo_accounting: ner_protocol::resource_pressure::SubsystemAccounting,
    /// Immutable decode configuration captured at open; never re-read from
    /// the process environment after construction.
    pub(crate) decode_config: Mutex<PreviewDecodeConfig>,
    /// Still-scoped decode geometry (WP2.2), installed only by the still
    /// wrapper. `None` = stills use `decode_config`. Never read by the
    /// streaming leg.
    pub(crate) still_decode_config: Mutex<Option<PreviewDecodeConfig>>,
    /// The dedicated canonical (16-bit RGBA) stream. Separate from the live
    /// window pool by construction: a canonical request can never reuse,
    /// reposition or drain an 8-bit live window, and the live path never sees
    /// this child. Lazily spawned, killed and respawned on reposition, and
    /// byte-bounded by `canonical_stream_capacity`.
    pub(crate) canonical_stream: Mutex<Option<Stream>>,
    /// Export sequential-fetch hint. When set, new memo insertions are
    /// suppressed before any frame payload is cloned; existing memo entries
    /// remain readable. Preview providers leave this false.
    pub(crate) sequential_fetch: AtomicBool,
    /// Per-source decode policy chosen ONCE at open from codec/profile/pixel
    /// format, geometry, the build's advertised `-hwaccels` and an explicit
    /// override. Every respawn reuses it — no repeated HW probing, no blind
    /// hardware selection.
    pub(crate) decode_policy: SourceDecodePolicy,
    pub(crate) state: Mutex<StreamState>,
    /// Serializes slow stream-pool reconfiguration while keeping the state
    /// mutex free during process spawn/teardown and live peeks.
    pub(crate) ensure_lock: Mutex<()>,
    /// Diagnostic: how often the child was (re)spawned. Exposed for tests.
    pub(crate) restarts: AtomicU64,
    /// Non-blocking peek outcomes (`try_get_frame`): hits served a frame,
    /// misses held. Exposed for tests and playback-cadence diagnosis.
    pub(crate) try_hits: AtomicU64,
    pub(crate) try_misses: AtomicU64,
    /// Correlated live-tick identifier (see `FrameProvider::note_live_tick`):
    /// the render worker's per-tick counter, stored once per tick so every
    /// log and stall record from this provider carries the same tick the
    /// worker, graph, and Media node log. Zero when no live tick was noted.
    pub(crate) live_tick: AtomicU64,
    /// Diagnostic: per-call stall records (populated only while
    /// `set_stream_diagnosis(true)`; ring-capped at `OP_RECORD_CAP`).
    pub(crate) ops: Mutex<std::collections::VecDeque<StreamOpRecord>>,
    /// Cumulative fold of every stall record seen while diagnosis was enabled.
    ///
    /// Separate from `ops` because the ring is DRAINED by
    /// `take_stream_op_records`, while this is the lifetime total a throughput
    /// verdict needs: "the child respawned 1,240 times" is the answer, and it
    /// must survive a drain.
    pub(crate) stalls: Mutex<crate::DecodeStallSummary>,
    /// Current render generation's cancellation flag (weak: the worker owns
    /// it). While set, the buffer-wait episode aborts immediately instead of
    /// parking up to `STREAM_READ_TIMEOUT` plus a fallback decode for a frame
    /// nobody will display. Installed/cleared per render call via
    /// [`FrameProvider::set_cancel_flag`]; `None` (the default) waits normally.
    pub(crate) cancel_flag: Mutex<Option<Weak<AtomicBool>>>,
    /// Known-dead source tail: the lowest source timestamp at/above which the
    /// 3-attempt ladder already failed and hold-last-frame rescued (set only
    /// for rescues inside the source-boundary dead-zone — a mid-clip
    /// transient must retry the true target next time, never memorize a lie).
    /// Requests at/above it step back one frame BEFORE the ladder, so a
    /// repeated tail request (loop replay, scrub) pays one direct decode
    /// instead of three guaranteed failures.
    pub(crate) dead_tail_from_ms: Mutex<Option<f64>>,
    /// Persistent single-frame fallback decoder (built from the probe this
    /// stream already did — construction spawns nothing). Shared across calls
    /// so the end-of-stream floor and the held final frame survive between
    /// tail ticks: a fresh fallback per call discarded that memoization and
    /// re-ran the full recovery ladder for EVERY frame past the last
    /// decodable timestamp (the 647.9 ms transition frame in the 15 Oct
    /// capture).
    ///
    /// Wrapped in `Arc` so the live peek path can clone the handle under a
    /// microsecond lock and query the EOS memo OUTSIDE it: the slot lock is
    /// held across whole fallback decodes (serializing same-asset rescues),
    /// and a peek that waited on it would block on a multi-second decode.
    pub(crate) fallback: Mutex<Option<Arc<VideoProvider>>>,
    /// How often a request was DEFERRED because the live-window pool was
    /// full. Exposed for tests and for the capacity diagnosis: a non-zero
    /// count says the project asked for more concurrent source windows than
    /// one cursor can serve, and the answer was a typed deferral rather than
    /// a silent eviction of somebody else's cursor.
    pub(crate) capacity_deferrals: AtomicU64,
    /// How often a window was RECYCLED to make room for a request the pool
    /// could not otherwise serve.
    ///
    /// A recycle is only ever applied to a window that no consumer has read
    /// since it was opened (see [`Stream::opened_at_read_seq`]), so it can
    /// never move a cursor another clip is reading. Without it, a full pool
    /// is a PERMANENT starvation: the live path never opens a window (it
    /// only peeks), so a deferred warm request meant the frame never
    /// arrived — for the rest of the session.
    pub(crate) window_recycles: AtomicU64,
    /// The most recent peek-miss reason, as a short stable token
    /// (`stream-not-covering`, `buffer-empty`, `dead-tail-unmemoized`,
    /// `no-window`). The GPU media node reads it through
    /// [`crate::FrameProvider::stream_diagnostics`] so the terminal can say
    /// WHY a frame was missing instead of only THAT it was.
    pub(crate) last_miss_reason: Mutex<String>,
    /// Provider-wide monotonic counter of frames handed to the renderer.
    /// Each window remembers the counter value at the moment it was opened;
    /// a window whose own served count has not moved past that mark is
    /// QUIET — nobody has read it since it was opened — and is therefore
    /// safe to recycle.
    pub(crate) read_seq: AtomicU64,
    /// The transport frame index the next request belongs to.
    ///
    /// Installed by the shell before every render so a provider-side log
    /// line can be joined with the shell's line for the SAME frame — the
    /// decoder's lines used to carry a worker tick counter while the
    /// shell's carried the transport's frame index, so the two logs could
    /// not be read as one story.
    pub(crate) frame_index: AtomicU64,
    /// Consecutive zero-progress stall respawns (reset when a stream produces frames).
    pub(crate) consecutive_stall_respawns: AtomicU32,
    /// Lifetime count of stall-triggered respawns for this provider.
    pub(crate) stall_respawns: AtomicU64,
    /// HW→SW demotion latch: set once repeated startup deaths reach the
    /// stall cap (`should_demote_hw`), never cleared for this provider's
    /// lifetime. `spawn_stream` consults it via `effective_hwaccel`.
    pub(crate) hw_demoted: AtomicBool,
    /// Times the demotion latch fired (0 or 1 by construction; diagnostic).
    pub(crate) hw_demotions: AtomicU64,
    /// Provider-wide re-anchor cooldown. Must not live on `Shared`: a fresh
    /// child would reset it and a decode-bound source would respawn ffmpeg
    /// every few render ticks.
    pub(crate) last_reanchor_at: Mutex<Option<std::time::Instant>>,
}

pub(crate) enum StreamState {
    Idle,
    Live(Vec<Stream>),
}

/// Hard ceiling on concurrent live FFmpeg windows per provider. The working
/// limit is adaptive (see [`adaptive_live_stream_limit`]); this bounds it.
pub(crate) const MAX_LIVE_STREAMS: usize = 4;

/// Adaptive live-window limit for one provider.
///
/// Resolution is the dominant cost: a 1080p-class source may hold more
/// concurrent windows, 4K-class sources stay at two, and anything larger at
/// one. CPU decode threads cap software concurrency (hardware decode does
/// not consume the same CPU budget, but its surface download still does, so
/// it never widens the resolution cap). High-bit-depth sources stay at two.
/// Elevated pressure caps at two; Critical at one, leaving the current
/// consumer able to progress while optional additional windows defer.
pub(crate) fn adaptive_live_stream_limit(
    width: u32,
    height: u32,
    bit_depth: u8,
    threads: u32,
    hwaccel: Option<&str>,
    pressure: ner_protocol::resource_pressure::ResourcePressureTier,
) -> usize {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    let pixels = u64::from(width) * u64::from(height);
    let mut limit = if pixels <= 1920 * 1080 {
        MAX_LIVE_STREAMS
    } else if pixels <= 3840 * 2160 {
        2
    } else {
        1
    };
    if bit_depth > 8 {
        limit = limit.min(2);
    }
    if hwaccel.is_none() && threads <= 2 {
        limit = limit.min(2);
    }
    match pressure {
        ResourcePressureTier::Normal => limit,
        ResourcePressureTier::Elevated => limit.min(2),
        ResourcePressureTier::Critical => 1,
    }
    .clamp(1, MAX_LIVE_STREAMS)
}

/// Aggregate ceiling on simultaneously live streaming windows across ALL
/// providers in both engines (FFmpeg children and GStreamer pipelines).
///
/// The per-provider limit bounds one provider; without this gate N providers
/// could each hold their full per-provider allowance at once. The ceiling
/// shrinks under the existing `resource_pressure` tiers (the sole pressure
/// authority — this gate consumes its tier, it does not add a second one):
/// Normal 16, Elevated 8, Critical 4. Admission is enforced at actual
/// spawn/build time by [`WindowLimiter`], not merely by policy arithmetic:
/// a denied gated admission returns the typed capacity error and spawns
/// nothing. Canonical and still windows are Essential — counted, never
/// denied — so a precision request cannot be starved by live-pool pressure;
/// they still release their slot on teardown like every other window.
pub(crate) fn global_live_stream_ceiling(
    pressure: ner_protocol::resource_pressure::ResourcePressureTier,
) -> usize {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    match pressure {
        ResourcePressureTier::Normal => 16,
        ResourcePressureTier::Elevated => 8,
        ResourcePressureTier::Critical => 4,
    }
}

/// Per-codec concurrency cap for the GStreamer provider, from the probe's
/// `codec_name` (existing pipeline information — no new source of truth).
///
/// AV1 and VP9 software decode are the heaviest per-window CPU costs in the
/// supported codec set, so a software-decoded AV1/VP9 source holds ONE
/// window; every other codec (including unknown/empty, where there is no
/// evidence to penalise) is uncapped here and governed by
/// [`adaptive_live_stream_limit`] alone. Returns the cap to `.min()` with
/// the adaptive limit; `usize::MAX` means "no codec term".
pub(crate) fn codec_window_cap(codec: &str) -> usize {
    match codec.trim().to_ascii_lowercase().as_str() {
        "av1" | "vp9" => 1,
        _ => usize::MAX,
    }
}

/// Counting admission gate for live streaming windows. Pure counter plus
/// CAS acquire, so the policy is testable on a local instance without
/// touching the process-wide static.
#[derive(Debug)]
pub(crate) struct WindowLimiter {
    live: AtomicUsize,
}

impl WindowLimiter {
    pub(crate) const fn new() -> Self {
        Self {
            live: AtomicUsize::new(0),
        }
    }

    pub(crate) fn live(&self) -> usize {
        self.live.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Atomically take one slot iff `live < ceiling`.
    fn try_acquire_count(&self, ceiling: usize) -> bool {
        use std::sync::atomic::Ordering;
        loop {
            let cur = self.live.load(Ordering::Relaxed);
            if cur >= ceiling {
                return false;
            }
            if self
                .live
                .compare_exchange_weak(cur, cur + 1, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                return true;
            }
        }
    }

    /// Unconditionally take one slot (Essential admissions).
    fn acquire_count(&self) {
        self.live.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// Return one slot; saturating so a double release can never underflow.
    fn release_count(&self) {
        let _ = self.live.fetch_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |cur| Some(cur.saturating_sub(1)),
        );
    }
}

/// The process-wide aggregate window limiter shared by both decoder engines.
pub(crate) static GLOBAL_WINDOW_LIMITER: WindowLimiter = WindowLimiter::new();

/// RAII hold on one aggregate window slot.
///
/// Created at spawn/build admission, released by [`Self::release`] on the
/// graceful teardown path (`kill_stream` / GStreamer `close`) and by `Drop`
/// on every other path (failed spawn, provider drop, abandoned arc), so a
/// slot can neither leak nor be double-returned: the release is idempotent
/// and saturating.
pub(crate) struct GlobalWindowGuard {
    limiter: &'static WindowLimiter,
    released: AtomicBool,
}

impl GlobalWindowGuard {
    /// Gated admission: `Some` guard iff a slot was taken under `ceiling`.
    pub(crate) fn try_acquire(limiter: &'static WindowLimiter, ceiling: usize) -> Option<Self> {
        if limiter.try_acquire_count(ceiling) {
            Some(Self {
                limiter,
                released: AtomicBool::new(false),
            })
        } else {
            None
        }
    }

    /// Essential admission: always count the window, never deny it.
    pub(crate) fn counted(limiter: &'static WindowLimiter) -> Self {
        limiter.acquire_count();
        Self {
            limiter,
            released: AtomicBool::new(false),
        }
    }

    /// Return the slot now. Idempotent; `Drop` is the backstop.
    pub(crate) fn release(&self) {
        if !self.released.swap(true, std::sync::atomic::Ordering::AcqRel) {
            self.limiter.release_count();
        }
    }
}

impl Drop for GlobalWindowGuard {
    fn drop(&mut self) {
        self.release();
    }
}

/// The stable prefix of the typed capacity error.
///
/// A caller can recognise the outcome by this prefix without matching the
/// whole message, and the message never changes meaning: the request was
/// DEFERRED because every live window slot is taken. It was not served from
/// the wrong timestamp, and no cursor was evicted to make room.
pub const CAPACITY_EXHAUSTED: &str = "decoder-cursor-capacity-exhausted";

/// Acquire the stream-state lock, RECORDING poison evidence without changing
/// the existing lock semantics.
///
/// # Why this exists
///
/// `state` is taken by the live render peek, the blocking `get_frame`, AND
/// the warmer's `prime_for`. A panic while any of them holds the mutex
/// poisons it, and every later `state.lock().unwrap()` then panics too —
/// silently killing the render loop and the warmer together, with no further
/// output.
///
/// # Semantics preserved
///
/// This does NOT recover a poisoned lock and does NOT change what happens
/// next: the `.unwrap()` still runs and still panics. All it adds is one
/// `ERROR` line naming the exact operation that hit the poison, so the
/// originating operation is identifiable instead of inferred.
pub(crate) fn lock_state<'a>(
    lock: &'a std::sync::Mutex<StreamState>,
    at: &str,
) -> std::sync::MutexGuard<'a, StreamState> {
    // `is_poisoned` is a non-locking query, so this adds evidence without
    // changing what the `.unwrap()` below does or panics with.
    if lock.is_poisoned() {
        tracing::error!(
            target: "native_preview",
            provider = "StreamingVideoProvider",
            operation = at,
            "[NATIVE-PREVIEW][DIAG] poisoned stream-state lock at {at}; \
             an earlier panic held this mutex. Propagating unchanged.",
        );
    }
    lock.lock().unwrap()
}
