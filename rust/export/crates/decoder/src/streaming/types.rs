use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::{PreviewDecodeConfig, VideoFrame, VideoProvider};

/// Prefetched frames held ahead of consumption. Shallow on purpose (see
/// module docs): 8 frames ≈ 8× `w*h*4` bytes (2.4 MB at 320×240).
pub(crate) const PREFETCH_CAP: usize = 8;

/// Forward jumps within this many frames are served by decoding-and-discarding
/// from the live stream (no respawn); larger jumps restart the child.
pub(crate) const FORWARD_DISCARD_MAX_FRAMES: i64 = 90;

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

/// Reader/writer state for one live child, shared with its reader thread.
pub(crate) struct Shared {
    pub(crate) buf: Mutex<VecDeque<VideoFrame>>,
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
}

/// One live ffmpeg child plus its reader plumbing.
pub(crate) struct Stream {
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
    pub(crate) path: PathBuf,
    pub(crate) cache: Mutex<HashMap<i64, VideoFrame>>,
    pub(crate) cache_size: usize,
    /// Immutable decode configuration captured at open; never re-read from
    /// the process environment after construction.
    pub(crate) decode_config: Mutex<PreviewDecodeConfig>,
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
}

pub(crate) enum StreamState {
    Idle,
    Live(Vec<Stream>),
}

/// A transition may have two clip instances backed by the same source but
/// positioned at unrelated source times. One sequential FFmpeg cursor cannot
/// serve both; retain a cursor per visible side and recycle stale windows.
pub(crate) const MAX_LIVE_STREAMS: usize = 2;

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
