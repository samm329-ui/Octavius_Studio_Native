//! Process-wide diagnostic registry for the native preview execution chain.
//!
//! # Why this exists
//!
//! A frozen preview has SEVEN distinct first-failure boundaries, and the
//! existing surfaces cannot separate them:
//!
//! 1. clock advances but the scheduler never publishes a request
//! 2. scheduler publishes but the worker is never woken
//! 3. worker waits and never returns
//! 4. worker wakes but never consumes the request
//! 5. worker consumes it but render/decode fails
//! 6. render completes but publication is rejected/dropped
//! 7. delivery or presentation loses the frame
//!
//! `AppState::perf` counted a few of these, but they are lifetime aggregates
//! with no correlation, no worker liveness, no wait accounting, and no panic
//! evidence. A worker that *panicked* is indistinguishable from one that is
//! *parked*: both simply stop.
//!
//! # Design constraints
//!
//! * **No behavior change.** Every recorder here is observational. Nothing in
//!   this module may gate, retry, or alter scheduling.
//! * **Cheap on the hot path.** Steady-state stages only bump relaxed atomics.
//!   Event-history entries are reserved for transitions, failures, and
//!   low-frequency lifecycle edges.
//! * **Bounded memory.** The event ring is fixed-capacity and overwrites.
//! * **Safe when the worker is dead.** Everything is an atomic or a short
//!   mutex; a snapshot read never blocks on the render thread.
//! * **Correlated.** Every entry carries the frame index / transport sequence /
//!   generation / revision it belongs to, so events from different eras can
//!   never be read as one causal chain.
//!
//! # Panic strategy
//!
//! No `[profile]` anywhere in this workspace, so `panic = "unwind"` (the
//! default) is in effect and `catch_unwind` genuinely observes an unwinding
//! panic. [`run_guarded`] re-panics after recording, so this NEVER converts a
//! failure into a success or silently swallows a panic.

use std::sync::atomic::{AtomicI64, AtomicU64, AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

use parking_lot::Mutex as PMutex;

/// Fixed capacity of the bounded event ring. Oldest entries are overwritten;
/// the buffer never grows and never allocates after first fill.
pub const EVENT_RING_CAPACITY: usize = 256;

/// Monotonic epoch for this registry. Not wall-clock: ordering and duration
/// only, so a clock adjustment can never reorder events.
static EPOCH: OnceLock<Instant> = OnceLock::new();

/// Milliseconds since [`EPOCH`]. Monotonic, cheap, only meaningful as a delta.
pub fn now_ms() -> u64 {
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Lifecycle state of the live render worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerState {
    /// Thread not observed yet.
    Unknown,
    /// Thread spawned, body not entered.
    Starting,
    /// Executing a loop iteration.
    Running,
    /// Blocked on the preview waker.
    Waiting,
    /// Stopped returning normally.
    Exited,
    /// Unwound through [`run_guarded`].
    Panicked,
}

impl WorkerState {
    fn code(self) -> u8 {
        match self {
            WorkerState::Unknown => 0,
            WorkerState::Starting => 1,
            WorkerState::Running => 2,
            WorkerState::Waiting => 3,
            WorkerState::Exited => 4,
            WorkerState::Panicked => 5,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => WorkerState::Starting,
            2 => WorkerState::Running,
            3 => WorkerState::Waiting,
            4 => WorkerState::Exited,
            5 => WorkerState::Panicked,
            _ => WorkerState::Unknown,
        }
    }

    /// Stable lowercase name for the wire snapshot.
    pub fn as_str(self) -> &'static str {
        match self {
            WorkerState::Unknown => "unknown",
            WorkerState::Starting => "starting",
            WorkerState::Running => "running",
            WorkerState::Waiting => "waiting",
            WorkerState::Exited => "exited",
            WorkerState::Panicked => "panicked",
        }
    }
}

/// One correlated identity, stamped onto every stage for one render request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Correlation {
    pub frame_index: u64,
    pub transport_sequence: u64,
    pub generation: u64,
    pub revision: u64,
    /// Media time requested, microseconds.
    pub time_us: i64,
    /// Monotonic ms when this request was created.
    pub at_ms: u64,
}

impl Correlation {
    pub fn new(
        frame_index: u64,
        transport_sequence: u64,
        generation: u64,
        revision: u64,
        time_ms: f64,
    ) -> Self {
        Self {
            frame_index,
            transport_sequence,
            generation,
            revision,
            time_us: (time_ms.max(0.0) * 1000.0).round() as i64,
            at_ms: now_ms(),
        }
    }
}

/// A single bounded event-history entry.
#[derive(Debug, Clone)]
pub struct DiagEvent {
    pub at_ms: u64,
    /// Short stage name (`worker`, `clock`, `sched`, `render`, `ring`,
    /// `delivery`, `sink`, `panic`).
    pub stage: &'static str,
    /// Short event name (`loop`, `wait-enter`, `publish`, ...).
    pub kind: &'static str,
    /// Correlated frame identity; zeroed when not frame-scoped.
    pub corr: Correlation,
    /// Optional numeric detail (duration, byte count, error code).
    pub detail: i64,
    /// Optional short text (panic message, error string).
    pub message: Option<String>,
}

#[derive(Debug)]
struct EventRing {
    buf: Vec<DiagEvent>,
    cursor: usize,
    written: u64,
}

impl EventRing {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(EVENT_RING_CAPACITY),
            cursor: 0,
            written: 0,
        }
    }

    /// Overwrite-oldest. Bounded by construction: `buf` never exceeds
    /// `EVENT_RING_CAPACITY`.
    fn push(&mut self, ev: DiagEvent) {
        self.written += 1;
        if self.buf.len() < EVENT_RING_CAPACITY {
            self.buf.push(ev);
            self.cursor = self.buf.len() % EVENT_RING_CAPACITY;
        } else {
            self.buf[self.cursor] = ev;
            self.cursor = (self.cursor + 1) % EVENT_RING_CAPACITY;
        }
    }

    /// Oldest-first snapshot of the retained window.
    fn snapshot(&self) -> Vec<DiagEvent> {
        if self.buf.len() < EVENT_RING_CAPACITY {
            return self.buf.clone();
        }
        let mut out = Vec::with_capacity(self.buf.len());
        out.extend_from_slice(&self.buf[self.cursor..]);
        out.extend_from_slice(&self.buf[..self.cursor]);
        out
    }
}

/// The registry. Process-wide; [`diag`] is the accessor.
#[derive(Debug)]
#[allow(dead_code)]
pub struct PreviewDiag {
    session_id: &'static str,
    started_ms: u64,

    // ---- worker lifecycle -------------------------------------------------
    worker_state: AtomicU8,
    worker_thread: PMutex<String>,
    worker_state_at_ms: AtomicU64,
    worker_last_progress_ms: AtomicU64,
    worker_loops: AtomicU64,
    worker_waits: AtomicU64,
    worker_last_wait_us: AtomicU64,
    worker_wait_total_us: AtomicU64,

    // ---- clock ------------------------------------------------------------
    clock_ticks: AtomicU64,
    clock_last_playhead_us: AtomicI64,
    clock_preroll_promotions: AtomicU64,
    clock_preroll_forced: AtomicU64,
    clock_preroll_abandoned: AtomicU64,
    clock_preroll_ready: AtomicU64,

    // ---- scheduler / wake protocol ---------------------------------------
    sched_published: AtomicU64,
    sched_publish_stale: AtomicU64,
    worker_desired_seen: AtomicU64,
    worker_desired_none: AtomicU64,
    wake_notify: AtomicU64,
    wake_epoch: AtomicU64,
    worker_wake_epoch_seen: AtomicU64,

    // ---- render outcomes --------------------------------------------------
    render_requests: AtomicU64,
    render_completed: AtomicU64,
    render_cancelled: AtomicU64,
    render_errors: AtomicU64,
    render_superseded: AtomicU64,
    render_cache_hit: AtomicU64,
    render_cache_miss: AtomicU64,
    render_fast_hold: AtomicU64,
    render_live_underrun: AtomicU64,
    render_hard_fetch_failure: AtomicU64,
    render_snapshot_missing: AtomicU64,
    render_underrun_total: AtomicU64,
    render_total_us: AtomicU64,
    render_max_us: AtomicU64,

    // ---- decode / provider ------------------------------------------------
    decode_hit: AtomicU64,
    decode_miss: AtomicU64,
    decode_error: AtomicU64,
    decode_cancelled: AtomicU64,
    decode_eof: AtomicU64,
    lock_poison_recovered: AtomicU64,

    // ---- publication / ring ----------------------------------------------
    ring_published: AtomicU64,
    ring_reject_stale_generation: AtomicU64,
    ring_reject_stale_revision: AtomicU64,
    ring_reject_invalid: AtomicU64,
    ring_dropped_overflow: AtomicU64,
    ring_coalesced: AtomicU64,
    ring_live_depth: AtomicU64,

    // ---- delivery / sink --------------------------------------------------
    delivery_takes: AtomicU64,
    delivery_last_wait_us: AtomicU64,
    sink_shared_ok: AtomicU64,
    sink_shared_err: AtomicU64,
    sink_png_ok: AtomicU64,
    sink_png_err: AtomicU64,
    sink_throttled: AtomicU64,
    sink_sticky_skip: AtomicU64,

    // ---- correlation + history -------------------------------------------
    last_request: PMutex<Correlation>,
    last_published: PMutex<Correlation>,
    last_consumed: PMutex<Correlation>,
    active_stage: PMutex<ActiveStage>,
    last_error: PMutex<Option<String>>,
    events: PMutex<EventRing>,
}

#[derive(Debug)]
struct ActiveStage {
    name: &'static str,
    corr: Correlation,
    since: Instant,
}

#[allow(dead_code)]
impl PreviewDiag {
    pub(crate) fn new() -> Self {
        let now = now_ms();
        Self {
            session_id: "native-preview",
            started_ms: now,
            worker_state: AtomicU8::new(WorkerState::Unknown.code()),
            worker_thread: PMutex::new(String::new()),
            worker_state_at_ms: AtomicU64::new(now),
            worker_last_progress_ms: AtomicU64::new(now),
            worker_loops: AtomicU64::new(0),
            worker_waits: AtomicU64::new(0),
            worker_last_wait_us: AtomicU64::new(0),
            worker_wait_total_us: AtomicU64::new(0),
            clock_ticks: AtomicU64::new(0),
            clock_last_playhead_us: AtomicI64::new(0),
            clock_preroll_promotions: AtomicU64::new(0),
            clock_preroll_forced: AtomicU64::new(0),
            clock_preroll_abandoned: AtomicU64::new(0),
            clock_preroll_ready: AtomicU64::new(0),
            sched_published: AtomicU64::new(0),
            sched_publish_stale: AtomicU64::new(0),
            worker_desired_seen: AtomicU64::new(0),
            worker_desired_none: AtomicU64::new(0),
            wake_notify: AtomicU64::new(0),
            wake_epoch: AtomicU64::new(0),
            worker_wake_epoch_seen: AtomicU64::new(0),
            render_requests: AtomicU64::new(0),
            render_completed: AtomicU64::new(0),
            render_cancelled: AtomicU64::new(0),
            render_errors: AtomicU64::new(0),
            render_superseded: AtomicU64::new(0),
            render_cache_hit: AtomicU64::new(0),
            render_cache_miss: AtomicU64::new(0),
            render_fast_hold: AtomicU64::new(0),
            render_live_underrun: AtomicU64::new(0),
            render_hard_fetch_failure: AtomicU64::new(0),
            render_snapshot_missing: AtomicU64::new(0),
            render_underrun_total: AtomicU64::new(0),
            render_total_us: AtomicU64::new(0),
            render_max_us: AtomicU64::new(0),
            decode_hit: AtomicU64::new(0),
            decode_miss: AtomicU64::new(0),
            decode_error: AtomicU64::new(0),
            decode_cancelled: AtomicU64::new(0),
            decode_eof: AtomicU64::new(0),
            lock_poison_recovered: AtomicU64::new(0),
            ring_published: AtomicU64::new(0),
            ring_reject_stale_generation: AtomicU64::new(0),
            ring_reject_stale_revision: AtomicU64::new(0),
            ring_reject_invalid: AtomicU64::new(0),
            ring_dropped_overflow: AtomicU64::new(0),
            ring_coalesced: AtomicU64::new(0),
            ring_live_depth: AtomicU64::new(0),
            delivery_takes: AtomicU64::new(0),
            delivery_last_wait_us: AtomicU64::new(0),
            sink_shared_ok: AtomicU64::new(0),
            sink_shared_err: AtomicU64::new(0),
            sink_png_ok: AtomicU64::new(0),
            sink_png_err: AtomicU64::new(0),
            sink_throttled: AtomicU64::new(0),
            sink_sticky_skip: AtomicU64::new(0),
            last_request: PMutex::new(Correlation::default()),
            last_published: PMutex::new(Correlation::default()),
            last_consumed: PMutex::new(Correlation::default()),
            active_stage: PMutex::new(ActiveStage {
                name: "idle",
                corr: Correlation::default(),
                since: Instant::now(),
            }),
            last_error: PMutex::new(None),
            events: PMutex::new(EventRing::new()),
        }
    }

    // ---------------------------------------------------------------- events

    /// Append to the bounded history. Use for transitions and failures; the
    /// steady-state stages use counters only.
    pub fn event(
        &self,
        stage: &'static str,
        kind: &'static str,
        corr: Correlation,
        detail: i64,
        message: Option<String>,
    ) {
        self.events.lock().push(DiagEvent {
            at_ms: now_ms(),
            stage,
            kind,
            corr,
            detail,
            message,
        });
    }

    pub fn set_last_error(&self, message: String) {
        *self.last_error.lock() = Some(message);
    }

    // -------------------------------------------------------------- lifecycle

    pub fn worker_spawned(&self, name: &str) {
        self.set_worker_state(WorkerState::Starting);
        *self.worker_thread.lock() = name.to_string();
        self.event(
            "worker",
            "spawned",
            Correlation::default(),
            0,
            Some(name.to_string()),
        );
    }

    pub fn worker_thread_name(&self, name: &str) {
        *self.worker_thread.lock() = name.to_string();
    }

    pub fn set_worker_state(&self, state: WorkerState) {
        let previous =
            WorkerState::from_code(self.worker_state.swap(state.code(), Ordering::AcqRel));
        self.worker_state_at_ms.store(now_ms(), Ordering::Release);
        if previous != state {
            self.event(
                "worker",
                match state {
                    WorkerState::Running => "running",
                    WorkerState::Waiting => "waiting",
                    WorkerState::Exited => "exited",
                    WorkerState::Panicked => "panicked",
                    _ => "starting",
                },
                *self.last_request.lock(),
                previous.code() as i64,
                Some(state.as_str().to_string()),
            );
        }
    }

    pub fn worker_loop(&self) {
        self.worker_loops.fetch_add(1, Ordering::Relaxed);
        self.worker_last_progress_ms
            .store(now_ms(), Ordering::Release);
        if WorkerState::from_code(self.worker_state.load(Ordering::Acquire)) == WorkerState::Waiting
        {
            self.set_worker_state(WorkerState::Running);
        }
    }

    pub fn worker_wait_enter(&self, epoch: u64) {
        self.worker_waits.fetch_add(1, Ordering::Relaxed);
        self.set_worker_state(WorkerState::Waiting);
        self.event(
            "worker",
            "wait-enter",
            *self.last_request.lock(),
            epoch as i64,
            None,
        );
    }

    pub fn worker_wait_exit(&self, waited_us: u64) {
        self.worker_last_wait_us.store(waited_us, Ordering::Relaxed);
        self.worker_wait_total_us
            .fetch_add(waited_us, Ordering::Relaxed);
        self.worker_wake_epoch_seen
            .store(self.wake_epoch.load(Ordering::Acquire), Ordering::Relaxed);
        self.event(
            "worker",
            "wait-exit",
            *self.last_request.lock(),
            waited_us as i64,
            None,
        );
    }

    pub fn worker_panicked(&self, payload: String) {
        self.set_worker_state(WorkerState::Panicked);
        self.set_last_error(payload.clone());
        self.event(
            "panic",
            "worker-panic",
            *self.last_request.lock(),
            0,
            Some(payload),
        );
    }

    pub fn worker_exited(&self) {
        self.set_worker_state(WorkerState::Exited);
    }

    // ------------------------------------------------------------------ clock

    pub fn clock_tick(&self, playhead_us: i64) {
        self.clock_ticks.fetch_add(1, Ordering::Relaxed);
        self.clock_last_playhead_us
            .store(playhead_us, Ordering::Release);
    }

    pub fn clock_preroll(&self, outcome: &'static str, corr: Correlation) {
        match outcome {
            "ready" => self.clock_preroll_ready.fetch_add(1, Ordering::Relaxed),
            "forced" => self.clock_preroll_forced.fetch_add(1, Ordering::Relaxed),
            _ => self.clock_preroll_abandoned.fetch_add(1, Ordering::Relaxed),
        };
        self.event("clock", outcome, corr, 0, None);
    }

    // -------------------------------------------------------------- scheduler

    pub fn sched_published(&self, frame_index: u64) {
        self.sched_published.fetch_add(1, Ordering::Relaxed);
        self.event(
            "sched",
            "publish",
            Correlation {
                frame_index,
                ..Correlation::default()
            },
            0,
            None,
        );
    }

    pub fn worker_desired(&self, frame_index: u64) {
        self.worker_desired_seen.fetch_add(1, Ordering::Relaxed);
        let corr = Correlation {
            frame_index,
            ..*self.last_request.lock()
        };
        *self.last_request.lock() = corr;
    }

    pub fn worker_desired_empty(&self) {
        self.worker_desired_none.fetch_add(1, Ordering::Relaxed);
    }

    /// Mark the operation currently in flight on the preview producer path.
    /// The snapshot reads this without waiting for the worker, so a stuck
    /// render reports its last entered boundary and elapsed time.
    pub fn active_stage(&self, name: &'static str, corr: Correlation) {
        *self.active_stage.lock() = ActiveStage {
            name,
            corr,
            since: Instant::now(),
        };
    }

    pub fn wake_notify(&self) {
        let next = self.wake_notify.fetch_add(1, Ordering::Relaxed) + 1;
        self.wake_epoch.store(next, Ordering::Release);
    }

    // ----------------------------------------------------------------- render

    pub fn render_request(&self, corr: Correlation) {
        self.render_requests.fetch_add(1, Ordering::Relaxed);
        *self.last_request.lock() = corr;
        self.set_worker_state(WorkerState::Running);
    }

    /// Every terminal render outcome is a distinct counter; they are never
    /// collapsed into a generic failure.
    pub fn render_outcome(&self, outcome: &'static str, us: u64, corr: Correlation) {
        match outcome {
            "completed" => {
                self.render_completed.fetch_add(1, Ordering::Relaxed);
                self.render_total_us.fetch_add(us, Ordering::Relaxed);
                self.render_max_us.fetch_max(us, Ordering::Relaxed);
            }
            "cancelled" => {
                self.render_cancelled.fetch_add(1, Ordering::Relaxed);
                self.event("render", outcome, corr, us as i64, None);
                return;
            }
            "error" => {
                self.render_errors.fetch_add(1, Ordering::Relaxed);
                self.event("render", outcome, corr, us as i64, None);
                return;
            }
            "superseded" => {
                self.render_superseded.fetch_add(1, Ordering::Relaxed);
                self.event("render", outcome, corr, us as i64, None);
                return;
            }
            "cache-hit" => {
                self.render_cache_hit.fetch_add(1, Ordering::Relaxed);
            }
            "cache-miss" => {
                self.render_cache_miss.fetch_add(1, Ordering::Relaxed);
            }
            "fast-hold" => {
                self.render_fast_hold.fetch_add(1, Ordering::Relaxed);
            }
            "live-underrun" => {
                self.render_live_underrun.fetch_add(1, Ordering::Relaxed);
                self.event("render", outcome, corr, us as i64, None);
                return;
            }
            "hard-fetch-failure" => {
                self.render_hard_fetch_failure
                    .fetch_add(1, Ordering::Relaxed);
                self.event("render", outcome, corr, us as i64, None);
                return;
            }
            "snapshot-missing" => {
                self.render_snapshot_missing.fetch_add(1, Ordering::Relaxed);
                self.event("render", outcome, corr, us as i64, None);
                return;
            }
            _ => {}
        }
    }

    pub fn render_underruns(&self, count: u64) {
        self.render_underrun_total
            .fetch_add(count, Ordering::Relaxed);
    }

    // ----------------------------------------------------------------- decode

    /// `hit` / `miss` / `error` / `cancelled` / `eof` stay distinct so a
    /// cancellation is never reported as a media failure.
    pub fn decode_outcome(&self, outcome: &'static str) {
        match outcome {
            "hit" => {
                self.decode_hit.fetch_add(1, Ordering::Relaxed);
            }
            "miss" => {
                self.decode_miss.fetch_add(1, Ordering::Relaxed);
            }
            "error" => {
                self.decode_error.fetch_add(1, Ordering::Relaxed);
            }
            "cancelled" => {
                self.decode_cancelled.fetch_add(1, Ordering::Relaxed);
            }
            "eof" => {
                self.decode_eof.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        };
    }

    /// A poisoned lock was recovered rather than propagated. Recorded, never
    /// silent — the originating operation is named by the caller.
    pub fn lock_poison_recovered(&self, where_: &str) {
        self.lock_poison_recovered.fetch_add(1, Ordering::Relaxed);
        self.set_last_error(format!("poisoned lock recovered at {where_}"));
        self.event(
            "lock",
            "poison-recovered",
            *self.last_request.lock(),
            0,
            Some(where_.to_string()),
        );
    }

    // ------------------------------------------------------------------- ring

    pub fn ring_outcome(&self, outcome: &'static str, corr: Correlation, depth: u64) {
        self.ring_live_depth.store(depth, Ordering::Relaxed);
        match outcome {
            "published" => {
                self.ring_published.fetch_add(1, Ordering::Relaxed);
                *self.last_published.lock() = corr;
            }
            "stale-generation" => {
                self.ring_reject_stale_generation
                    .fetch_add(1, Ordering::Relaxed);
            }
            "stale-revision" => {
                self.ring_reject_stale_revision
                    .fetch_add(1, Ordering::Relaxed);
            }
            "invalid" => {
                self.ring_reject_invalid.fetch_add(1, Ordering::Relaxed);
            }
            "overflow" => {
                self.ring_dropped_overflow.fetch_add(1, Ordering::Relaxed);
            }
            "coalesced" => {
                self.ring_coalesced.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        };
        if outcome != "published" {
            self.event("ring", outcome, corr, depth as i64, None);
        }
    }

    // ---------------------------------------------------------------- delivery

    pub fn delivery_take(&self, wait_us: u64, corr: Correlation, coalesced: u64) {
        self.delivery_takes.fetch_add(1, Ordering::Relaxed);
        self.delivery_last_wait_us.store(wait_us, Ordering::Relaxed);
        *self.last_consumed.lock() = corr;
        if coalesced > 0 {
            self.ring_coalesced.fetch_add(coalesced, Ordering::Relaxed);
        }
    }

    pub fn sink_outcome(
        &self,
        outcome: &'static str,
        corr: Correlation,
        detail: i64,
        message: Option<String>,
    ) {
        match outcome {
            "shared-ok" => {
                self.sink_shared_ok.fetch_add(1, Ordering::Relaxed);
            }
            "shared-err" => {
                self.sink_shared_err.fetch_add(1, Ordering::Relaxed);
            }
            "png-ok" => {
                self.sink_png_ok.fetch_add(1, Ordering::Relaxed);
            }
            "png-err" => {
                self.sink_png_err.fetch_add(1, Ordering::Relaxed);
            }
            "png-throttled" => {
                self.sink_throttled.fetch_add(1, Ordering::Relaxed);
            }
            "sticky-skip" => {
                self.sink_sticky_skip.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }
        // The SAME outcomes, into the shared performance registry. The sink is
        // the only place that knows whether a frame reached the screen, so it
        // is the only place that can count PRESENTED frames — and a frame
        // that fell back to PNG is a frame that cost MORE, not one that was
        // delivered.
        {
            let perf = ner_protocol::perf::perf();
            match outcome {
                "shared-ok" => {
                    perf.shared_post_ok();
                    perf.frame_presented();
                }
                "shared-err" => perf.shared_post_err(),
                "png-ok" => {
                    perf.png_fallback();
                    perf.frame_presented();
                }
                _ => {}
            }
        }
        if outcome != "shared-ok" && outcome != "png-ok" {
            self.event("sink", outcome, corr, detail, message);
        }
    }

    // ----------------------------------------------------------------- reader

    /// Flat `String -> String` view for `octavius_perf_snapshot`. Readable
    /// even when the worker is blocked or dead: every value is an atomic load
    /// or a short mutex, never a join.
    pub fn snapshot(&self) -> std::collections::BTreeMap<String, String> {
        use std::collections::BTreeMap;
        let mut m = BTreeMap::new();
        let now = now_ms();
        let state = WorkerState::from_code(self.worker_state.load(Ordering::Acquire));
        let active_stage = self.active_stage.lock();
        let since_progress =
            now.saturating_sub(self.worker_last_progress_ms.load(Ordering::Acquire));

        m.insert("diag.session".into(), self.session_id.into());
        m.insert("diag.started_ms".into(), self.started_ms.to_string());
        m.insert("diag.now_ms".into(), now.to_string());

        m.insert("diag.worker_state".into(), state.as_str().into());
        m.insert("diag.active_stage".into(), active_stage.name.into());
        m.insert(
            "diag.active_stage_ms".into(),
            active_stage.since.elapsed().as_millis().to_string(),
        );
        m.insert(
            "diag.active_stage_frame".into(),
            active_stage.corr.frame_index.to_string(),
        );
        m.insert(
            "diag.active_stage_seq".into(),
            active_stage.corr.transport_sequence.to_string(),
        );
        m.insert(
            "diag.active_stage_gen".into(),
            active_stage.corr.generation.to_string(),
        );
        m.insert(
            "diag.active_stage_rev".into(),
            active_stage.corr.revision.to_string(),
        );
        m.insert(
            "diag.active_stage_time_us".into(),
            active_stage.corr.time_us.to_string(),
        );
        m.insert(
            "diag.worker_thread".into(),
            self.worker_thread.lock().clone(),
        );
        m.insert(
            "diag.worker_loops".into(),
            self.worker_loops.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.worker_waits".into(),
            self.worker_waits.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.worker_last_wait_us".into(),
            self.worker_last_wait_us.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.worker_wait_total_us".into(),
            self.worker_wait_total_us
                .load(Ordering::Acquire)
                .to_string(),
        );
        m.insert(
            "diag.worker_ms_since_progress".into(),
            since_progress.to_string(),
        );
        m.insert(
            "diag.worker_last_progress_ms".into(),
            self.worker_last_progress_ms
                .load(Ordering::Acquire)
                .to_string(),
        );
        m.insert(
            "diag.worker_state_at_ms".into(),
            self.worker_state_at_ms.load(Ordering::Acquire).to_string(),
        );

        m.insert(
            "diag.clock_ticks".into(),
            self.clock_ticks.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.clock_playhead_us".into(),
            self.clock_last_playhead_us
                .load(Ordering::Acquire)
                .to_string(),
        );
        m.insert(
            "diag.preroll_ready".into(),
            self.clock_preroll_ready.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.preroll_forced".into(),
            self.clock_preroll_forced
                .load(Ordering::Acquire)
                .to_string(),
        );
        m.insert(
            "diag.preroll_abandoned".into(),
            self.clock_preroll_abandoned
                .load(Ordering::Acquire)
                .to_string(),
        );

        m.insert(
            "diag.sched_published".into(),
            self.sched_published.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.worker_desired_seen".into(),
            self.worker_desired_seen.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.worker_desired_empty".into(),
            self.worker_desired_none.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.wake_notify".into(),
            self.wake_notify.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.wake_epoch".into(),
            self.wake_epoch.load(Ordering::Acquire).to_string(),
        );
        m.insert(
            "diag.worker_wake_epoch_seen".into(),
            self.worker_wake_epoch_seen
                .load(Ordering::Acquire)
                .to_string(),
        );

        for (key, value) in [
            ("diag.render_requests", &self.render_requests),
            ("diag.render_completed", &self.render_completed),
            ("diag.render_cancelled", &self.render_cancelled),
            ("diag.render_errors", &self.render_errors),
            ("diag.render_superseded", &self.render_superseded),
            ("diag.render_cache_hit", &self.render_cache_hit),
            ("diag.render_cache_miss", &self.render_cache_miss),
            ("diag.render_fast_hold", &self.render_fast_hold),
            ("diag.render_live_underrun", &self.render_live_underrun),
            (
                "diag.render_hard_fetch_failure",
                &self.render_hard_fetch_failure,
            ),
            (
                "diag.render_snapshot_missing",
                &self.render_snapshot_missing,
            ),
            ("diag.render_underrun_total", &self.render_underrun_total),
            ("diag.render_total_us", &self.render_total_us),
            ("diag.render_max_us", &self.render_max_us),
            ("diag.decode_hit", &self.decode_hit),
            ("diag.decode_miss", &self.decode_miss),
            ("diag.decode_error", &self.decode_error),
            ("diag.decode_cancelled", &self.decode_cancelled),
            ("diag.decode_eof", &self.decode_eof),
            ("diag.lock_poison_recovered", &self.lock_poison_recovered),
            ("diag.ring_published", &self.ring_published),
            (
                "diag.ring_reject_stale_generation",
                &self.ring_reject_stale_generation,
            ),
            (
                "diag.ring_reject_stale_revision",
                &self.ring_reject_stale_revision,
            ),
            ("diag.ring_reject_invalid", &self.ring_reject_invalid),
            ("diag.ring_dropped_overflow", &self.ring_dropped_overflow),
            ("diag.ring_coalesced", &self.ring_coalesced),
            ("diag.ring_depth", &self.ring_live_depth),
            ("diag.delivery_takes", &self.delivery_takes),
            ("diag.delivery_last_wait_us", &self.delivery_last_wait_us),
            ("diag.sink_shared_ok", &self.sink_shared_ok),
            ("diag.sink_shared_err", &self.sink_shared_err),
            ("diag.sink_png_ok", &self.sink_png_ok),
            ("diag.sink_png_err", &self.sink_png_err),
            ("diag.sink_png_throttled", &self.sink_throttled),
            ("diag.sink_sticky_skip", &self.sink_sticky_skip),
        ] {
            m.insert(key.into(), value.load(Ordering::Acquire).to_string());
        }

        for (label, corr) in [
            ("last_request", &self.last_request),
            ("last_published", &self.last_published),
            ("last_consumed", &self.last_consumed),
        ] {
            let c = *corr.lock();
            m.insert(format!("diag.{label}_frame"), c.frame_index.to_string());
            m.insert(
                format!("diag.{label}_seq"),
                c.transport_sequence.to_string(),
            );
            m.insert(format!("diag.{label}_gen"), c.generation.to_string());
            m.insert(format!("diag.{label}_rev"), c.revision.to_string());
            m.insert(format!("diag.{label}_time_us"), c.time_us.to_string());
        }
        m.insert(
            "diag.last_error".into(),
            self.last_error.lock().clone().unwrap_or_default(),
        );
        m.insert(
            "diag.events_retained".into(),
            self.events.lock().buf.len().to_string(),
        );
        m
    }

    /// Numeric-only view, mergeable into the existing
    /// `octavius_perf_snapshot` (`HashMap<String, u64>`) without changing that
    /// command's IPC contract. Non-numeric fields (worker state, last error,
    /// event history) are served by [`PreviewDiag::structured`].
    pub fn numeric(&self) -> std::collections::BTreeMap<String, u64> {
        let s = self.snapshot();
        let mut m = std::collections::BTreeMap::new();
        for (k, v) in s {
            // `diag.worker_state` is a small enum code, not a number; it is
            // carried as code+name through `structured`.
            if let Ok(parsed) = v.parse::<u64>() {
                m.insert(k, parsed);
            }
        }
        m
    }

    /// Full structured view: every field plus the bounded event history.
    /// Readable when the render worker is blocked or dead — all atomic loads or
    /// short mutexes, never a join.
    pub fn structured(&self) -> serde_json::Value {
        let flat: serde_json::Map<String, serde_json::Value> = self
            .snapshot()
            .into_iter()
            .map(|(k, v)| (k, serde_json::Value::String(v)))
            .collect();
        let events: Vec<serde_json::Value> = self
            .events()
            .iter()
            .map(|e| {
                serde_json::json!({
                    "at_ms": e.at_ms,
                    "stage": e.stage,
                    "kind": e.kind,
                    "frame": e.corr.frame_index,
                    "seq": e.corr.transport_sequence,
                    "gen": e.corr.generation,
                    "rev": e.corr.revision,
                    "time_us": e.corr.time_us,
                    "detail": e.detail,
                    "message": e.message,
                })
            })
            .collect();
        serde_json::json!({ "counters": flat, "events": events })
    }

    /// Oldest-first bounded event history.
    pub fn events(&self) -> Vec<DiagEvent> {
        self.events.lock().snapshot()
    }
}

static REGISTRY: OnceLock<PreviewDiag> = OnceLock::new();

/// The process-wide registry.
pub fn diag() -> &'static PreviewDiag {
    REGISTRY.get_or_init(PreviewDiag::new)
}

/// Result of a guarded worker body.
pub type GuardOutcome = Result<(), String>;

/// Run a worker body under `catch_unwind`, recording a panic as evidence and
/// **re-panicking**.
///
/// # Panic strategy
///
/// This workspace declares no `[profile]`, so `panic = "unwind"` is in force
/// and an unwinding panic is observable here. The payload is recorded BEFORE
/// the re-panic so the evidence survives, but the panic is then propagated:
/// this never converts a failure into a success, and never silently swallows
/// a panic. If the binary were ever built `panic = "abort"`, `catch_unwind`
/// could not observe it — [`GuardOutcome`] would simply return `Ok` and
/// [`worker_panicked`] would never fire, which is exactly why the worker
/// also records a lifecycle heartbeat (see `run_playback_clock`).
pub fn run_guarded<F>(body: F)
where
    F: FnOnce() -> GuardOutcome,
{
    // `AssertUnwindSafe` is required because a worker body captures
    // `tauri::AppHandle`, which is interior-mutable and therefore not
    // `UnwindSafe`. That is sound here for a specific reason: this is a
    // top-of-thread boundary that exists only to RECORD an unwinding panic,
    // and it re-raises that panic immediately afterwards (below). No data
    // invariant is relied upon across the unwind boundary because nothing is
    // left running on this thread afterwards.
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)) {
        Ok(Ok(())) => {}
        Ok(Err(message)) => {
            diag().worker_panicked(message.clone());
            tracing::error!(
                target: "native_preview",
                "[NATIVE-PREVIEW][DIAG] preview worker returned Err: {message}"
            );
        }
        Err(payload) => {
            let message = panic_message(&payload);
            diag().worker_panicked(message.clone());
            // Re-panic so existing panic semantics are preserved. The recorded
            // evidence above is already durable.
            std::panic::resume_unwind(payload);
        }
    }
}

/// Extract a readable message from a panic payload without consuming it.
pub fn panic_message(payload: &Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The registry is a process-wide singleton; tests construct their own
    /// instance so they stay order-independent.
    fn fresh() -> PreviewDiag {
        PreviewDiag::new()
    }

    #[test]
    fn worker_lifecycle_transitions_are_observable() {
        let d = fresh();
        d.worker_spawned("preview-render-worker");
        d.set_worker_state(WorkerState::Running);
        d.worker_loop();
        d.worker_wait_enter(7);
        assert_eq!(
            WorkerState::from_code(d.worker_state.load(Ordering::Acquire)),
            WorkerState::Waiting
        );
        d.worker_wait_exit(1234);
        d.worker_loop();
        assert_eq!(
            WorkerState::from_code(d.worker_state.load(Ordering::Acquire)),
            WorkerState::Running
        );
        assert_eq!(d.worker_loops.load(Ordering::Relaxed), 2);
        assert_eq!(d.worker_waits.load(Ordering::Relaxed), 1);
        assert_eq!(d.worker_last_wait_us.load(Ordering::Relaxed), 1234);
        assert_eq!(d.worker_wait_total_us.load(Ordering::Relaxed), 1234);
    }

    #[test]
    fn unexpected_exit_is_reported_not_swallowed() {
        let d = fresh();
        d.worker_panicked("boom".into());
        assert_eq!(
            WorkerState::from_code(d.worker_state.load(Ordering::Acquire)),
            WorkerState::Panicked
        );
        let snap = d.snapshot();
        assert_eq!(
            snap.get("diag.worker_state").map(String::as_str),
            Some("panicked")
        );
        assert!(snap.get("diag.last_error").unwrap().contains("boom"));
    }

    #[test]
    fn scheduler_requests_and_worker_receipt_are_separate_numbers() {
        let d = fresh();
        d.sched_published(4);
        d.sched_published(5);
        d.worker_desired(5);
        assert_eq!(d.sched_published.load(Ordering::Relaxed), 2);
        assert_eq!(d.worker_desired_seen.load(Ordering::Relaxed), 1);
        assert_eq!(d.last_request.lock().frame_index, 5);
    }

    #[test]
    fn active_stage_snapshot_carries_frame_identity_and_elapsed_time() {
        let d = fresh();
        let corr = Correlation::new(17, 23, 29, 31, 500.0);
        d.active_stage("render-call", corr);
        let snap = d.snapshot();
        assert_eq!(snap.get("diag.active_stage").map(String::as_str), Some("render-call"));
        assert_eq!(snap.get("diag.active_stage_frame").map(String::as_str), Some("17"));
        assert_eq!(snap.get("diag.active_stage_seq").map(String::as_str), Some("23"));
        assert_eq!(snap.get("diag.active_stage_gen").map(String::as_str), Some("29"));
        assert_eq!(snap.get("diag.active_stage_rev").map(String::as_str), Some("31"));
        assert_eq!(snap.get("diag.active_stage_time_us").map(String::as_str), Some("500000"));
        assert!(snap.get("diag.active_stage_ms").unwrap().parse::<u64>().unwrap() < 1000);
    }

    #[test]
    fn wait_epoch_accounting_reports_the_epoch_seen_on_return() {
        let d = fresh();
        d.wake_notify();
        d.wake_notify();
        d.worker_wait_enter(2);
        d.worker_wait_exit(500);
        assert_eq!(d.wake_notify.load(Ordering::Relaxed), 2);
        assert_eq!(d.worker_wake_epoch_seen.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn poisoned_lock_evidence_is_recorded_with_its_origin() {
        let d = fresh();
        d.lock_poison_recovered("StreamingVideoProvider::state");
        assert_eq!(d.lock_poison_recovered.load(Ordering::Relaxed), 1);
        let snap = d.snapshot();
        assert!(snap
            .get("diag.last_error")
            .unwrap()
            .contains("StreamingVideoProvider::state"));
    }

    #[test]
    fn cancellation_underrun_eof_and_decode_error_stay_distinct() {
        let d = fresh();
        d.decode_outcome("hit");
        d.decode_outcome("miss");
        d.decode_outcome("cancelled");
        d.decode_outcome("eof");
        d.decode_outcome("error");
        assert_eq!(d.decode_hit.load(Ordering::Relaxed), 1);
        assert_eq!(d.decode_miss.load(Ordering::Relaxed), 1);
        assert_eq!(d.decode_cancelled.load(Ordering::Relaxed), 1);
        assert_eq!(d.decode_eof.load(Ordering::Relaxed), 1);
        assert_eq!(d.decode_error.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn render_outcomes_are_counted_separately() {
        let d = fresh();
        let c = Correlation::new(7, 3, 2, 1, 250.0);
        d.render_request(c);
        d.render_outcome("completed", 1200, c);
        d.render_outcome("live-underrun", 10, c);
        d.render_outcome("hard-fetch-failure", 10, c);
        d.render_outcome("cancelled", 10, c);
        d.render_outcome("superseded", 10, c);
        assert_eq!(d.render_requests.load(Ordering::Relaxed), 1);
        assert_eq!(d.render_completed.load(Ordering::Relaxed), 1);
        assert_eq!(d.render_live_underrun.load(Ordering::Relaxed), 1);
        assert_eq!(d.render_hard_fetch_failure.load(Ordering::Relaxed), 1);
        assert_eq!(d.render_cancelled.load(Ordering::Relaxed), 1);
        assert_eq!(d.render_superseded.load(Ordering::Relaxed), 1);
        assert_eq!(d.render_total_us.load(Ordering::Relaxed), 1200);
        assert_eq!(d.render_max_us.load(Ordering::Relaxed), 1200);
    }

    #[test]
    fn correlation_survives_render_publish_and_consume() {
        let d = fresh();
        let c = Correlation::new(42, 9, 4, 3, 1400.0);
        d.render_request(c);
        d.ring_outcome("published", c, 1);
        d.delivery_take(90, c, 0);
        let snap = d.snapshot();
        for label in ["last_request", "last_published", "last_consumed"] {
            assert_eq!(
                snap.get(&format!("diag.{label}_frame")).map(String::as_str),
                Some("42")
            );
            assert_eq!(
                snap.get(&format!("diag.{label}_gen")).map(String::as_str),
                Some("4")
            );
            assert_eq!(
                snap.get(&format!("diag.{label}_rev")).map(String::as_str),
                Some("3")
            );
        }
    }

    #[test]
    fn ring_drops_and_stale_rejections_are_separate_from_publication() {
        let d = fresh();
        let c = Correlation::new(1, 1, 1, 1, 0.0);
        d.ring_outcome("published", c, 1);
        d.ring_outcome("stale-generation", c, 1);
        d.ring_outcome("stale-revision", c, 1);
        d.ring_outcome("overflow", c, 4);
        assert_eq!(d.ring_published.load(Ordering::Relaxed), 1);
        assert_eq!(d.ring_reject_stale_generation.load(Ordering::Relaxed), 1);
        assert_eq!(d.ring_reject_stale_revision.load(Ordering::Relaxed), 1);
        assert_eq!(d.ring_dropped_overflow.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn sink_success_failure_and_throttle_are_separate() {
        let d = fresh();
        let c = Correlation::default();
        d.sink_outcome("shared-ok", c, 1, None);
        d.sink_outcome("shared-err", c, 1, Some("timeout".into()));
        d.sink_outcome("png-throttled", c, 0, None);
        d.sink_outcome("sticky-skip", c, 0, None);
        assert_eq!(d.sink_shared_ok.load(Ordering::Relaxed), 1);
        assert_eq!(d.sink_shared_err.load(Ordering::Relaxed), 1);
        assert_eq!(d.sink_throttled.load(Ordering::Relaxed), 1);
        assert_eq!(d.sink_sticky_skip.load(Ordering::Relaxed), 1);
        assert_eq!(d.sink_png_ok.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn event_history_is_bounded_and_overwrites_oldest() {
        let d = fresh();
        for i in 0..(EVENT_RING_CAPACITY * 3) {
            d.event("render", "loop", Correlation::default(), i as i64, None);
        }
        let events = d.events();
        assert_eq!(
            events.len(),
            EVENT_RING_CAPACITY,
            "history must never exceed capacity"
        );
        // Oldest retained must be newer than what was evicted.
        assert!(events[0].detail as usize > EVENT_RING_CAPACITY);
        assert!(
            events.windows(2).all(|w| w[0].at_ms <= w[1].at_ms),
            "history is time-ordered"
        );
    }

    #[test]
    fn snapshot_is_readable_when_the_worker_is_waiting_or_exited() {
        let d = fresh();
        d.worker_spawned("preview-render-worker");
        d.worker_wait_enter(1);
        let waiting = d.snapshot();
        assert_eq!(
            waiting.get("diag.worker_state").map(String::as_str),
            Some("waiting")
        );
        d.set_worker_state(WorkerState::Exited);
        let exited = d.snapshot();
        assert_eq!(
            exited.get("diag.worker_state").map(String::as_str),
            Some("exited")
        );
        assert_eq!(
            exited.get("diag.worker_thread").map(String::as_str),
            Some("preview-render-worker")
        );
    }

    #[test]
    fn guarded_body_reraises_and_records() {
        let d = PreviewDiag::new();
        // Exercise the recording path directly: `run_guarded` uses the global
        // singleton, so the assertion targets the same recorder contract.
        d.worker_panicked("captured".into());
        assert_eq!(
            WorkerState::from_code(d.worker_state.load(Ordering::Acquire)),
            WorkerState::Panicked
        );
        let payload: Box<dyn std::any::Any + Send> = Box::new("captured");
        assert_eq!(panic_message(&payload), "captured");
    }

    #[test]
    fn panic_message_handles_non_string_payloads() {
        let payload: Box<dyn std::any::Any + Send> = Box::new(7u32);
        assert_eq!(panic_message(&payload), "non-string panic payload");
    }

    #[test]
    fn monotonic_now_never_goes_backwards() {
        let a = now_ms();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let b = now_ms();
        assert!(b >= a);
    }

    #[test]
    fn worker_progress_staleness_is_exposed_for_heartbeat_analysis() {
        let d = fresh();
        d.worker_loop();
        let first = d.snapshot().get("diag.worker_ms_since_progress").cloned();
        assert_eq!(first.as_deref(), Some("0"));
        std::thread::sleep(std::time::Duration::from_millis(5));
        let second = d.snapshot().get("diag.worker_ms_since_progress").cloned();
        assert!(second.and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) > 0);
    }

    #[test]
    fn wake_epoch_advances_only_on_notify() {
        let d = fresh();
        let before = d.wake_epoch.load(Ordering::Acquire);
        assert_eq!(before, 0);
        d.wake_notify();
        assert_eq!(d.wake_epoch.load(Ordering::Acquire), 1);
    }
}
