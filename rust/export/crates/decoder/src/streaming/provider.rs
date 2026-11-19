use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use tracing::{debug, info, warn};

use crate::{
    is_tail_zone, probe_video_sync_with_timeout, FrameProvider, VideoFrame, VideoProvider,
    FFMPEG_PROBE_TIMEOUT,
};

use super::types::*;

impl StreamingVideoProvider {
    /// Blocking open with the default probe budget. The stream itself starts
    /// lazily on the first `get_frame`, so open stays fast.
    ///
    /// # Errors
    ///
    /// Returns the probe failure when the file is not a readable video.
    pub fn open_blocking(path: &Path) -> Result<Self> {
        Self::open_blocking_with_timeout(path, FFMPEG_PROBE_TIMEOUT)
    }

    /// Blocking open with a caller-supplied probe budget (same contract as
    /// `VideoProvider::open_blocking_with_timeout`, so the media cache can
    /// pass its remaining snapshot budget straight through).
    ///
    /// # Errors
    ///
    /// Returns the probe failure (including the killed-child timeout) when the
    /// file cannot be probed within `timeout`.
    pub fn open_blocking_with_timeout(path: &Path, timeout: Duration) -> Result<Self> {
        let info = probe_video_sync_with_timeout(path, timeout)?;
        info!(
            "Video (streaming): {}x{} @ {:.2}fps, {:.1}s",
            info.width,
            info.height,
            info.fps,
            info.duration_ms / 1000.0
        );
        Ok(Self {
            width: info.width,
            height: info.height,
            duration_ms: info.duration_ms,
            fps: info.fps,
            last_pts_ms: info.last_pts_ms,
            path: path.to_path_buf(),
            cache: Mutex::new(HashMap::new()),
            cache_size: VideoProvider::DEFAULT_CACHE_SIZE,
            decode_config: Mutex::new(crate::preview_decode_config()),
            state: Mutex::new(StreamState::Idle),
            ensure_lock: Mutex::new(()),
            restarts: AtomicU64::new(0),
            try_hits: AtomicU64::new(0),
            try_misses: AtomicU64::new(0),
            live_tick: AtomicU64::new(0),
            ops: Mutex::new(std::collections::VecDeque::new()),
            stalls: Mutex::new(crate::DecodeStallSummary::default()),
            cancel_flag: Mutex::new(None),
            dead_tail_from_ms: Mutex::new(None),
            fallback: Mutex::new(None),
            capacity_deferrals: AtomicU64::new(0),
            window_recycles: AtomicU64::new(0),
            last_miss_reason: Mutex::new(String::new()),
            read_seq: AtomicU64::new(0),
            frame_index: AtomicU64::new(0),
        })
    }

    /// Drain and clear the stall records collected while diagnosis was on.
    pub fn take_stream_op_records(&self) -> Vec<StreamOpRecord> {
        self.ops.lock().unwrap().drain(..).collect()
    }

    /// Lifetime stall totals, independent of the drainable record ring.
    pub fn stall_summary(&self) -> crate::DecodeStallSummary {
        *self.stalls.lock().unwrap()
    }

    /// Store one stall record, evicting the oldest past the ring cap.
    /// Callers gate on the diagnosis flag; this never runs in production.
    pub(crate) fn push_op_record(&self, rec: StreamOpRecord) {
        {
            let mut ops = self.ops.lock().unwrap();
            if ops.len() >= OP_RECORD_CAP {
                ops.pop_front();
            }
            ops.push_back(rec.clone());
        }
        // Fold into the lifetime totals on the same path, so a drained ring
        // never loses the only copy of the evidence.
        let mut stalls = self.stalls.lock().unwrap();
        stalls.calls += 1;
        if rec.tail_skip {
            stalls.tail_skips += 1;
        } else if rec.cache_hit {
            stalls.cache_hits += 1;
        } else if rec.covered {
            stalls.covered += 1;
        } else {
            stalls.respawns += 1;
        }
        if rec.timed_out {
            stalls.timeouts += 1;
        }
        if rec.stalled {
            stalls.stall_cutoffs += 1;
        }
        if rec.fallback {
            stalls.fallbacks += 1;
        }
        stalls.kill_us += rec.kill_us;
        stalls.spawn_us += rec.spawn_us;
        stalls.wait_us += rec.wait_us;
        if rec.total_us > stalls.max_total_us {
            stalls.max_total_us = rec.total_us;
        }
    }

    /// How often the ffmpeg child was (re)spawned. Diagnostic/test counter:
    /// sequential playback must not increase it, seeks must increase it by one
    /// per large jump.
    pub fn stream_restarts(&self) -> u64 {
        self.restarts.load(Ordering::Relaxed)
    }

    /// The most recent peek-miss reason, as a short stable token.
    pub fn last_miss_reason(&self) -> String {
        self.last_miss_reason
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// Record a peek-miss reason so the next diagnostic read can name it.
    pub(crate) fn note_miss_reason(&self, reason: &str) {
        let mut slot = self
            .last_miss_reason
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *slot != reason {
            *slot = reason.to_string();
        }
    }
}

impl FrameProvider for StreamingVideoProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn set_decode_config(&self, config: crate::PreviewDecodeConfig) {
        *self.decode_config.lock().unwrap() = config;
    }

    fn decode_config(&self) -> crate::PreviewDecodeConfig {
        *self.decode_config.lock().unwrap()
    }

    fn duration_ms(&self) -> f64 {
        self.duration_ms
    }

    fn fps(&self) -> f64 {
        self.fps
    }

    /// The streaming leg's cumulative stall totals, so a caller holding
    /// `Arc<dyn FrameProvider>` can attribute decode cost without a downcast.
    fn stall_summary(&self) -> Option<crate::DecodeStallSummary> {
        Some(self.stall_summary())
    }

    /// Non-blocking peek for the live fast path: buffer peek only, never a
    /// spawn, kill, join, fallback decode, or wait. Dispatches through
    /// `Arc<dyn FrameProvider>` with no downcast.
    fn try_get_frame(&self, time_ms: f64) -> Option<VideoFrame> {
        self.try_peek_frame(time_ms, "")
    }

    /// Non-blocking peek for a NAMED consumer (the clip's own provider key).
    ///
    /// Only the window OWNED by that consumer may answer the request. A
    /// provider that holds windows for several clips must never let one
    /// clip read another clip's cursor: that cursor may sit at a different
    /// source timestamp, and the renderer would publish the wrong picture.
    fn try_get_frame_for(&self, consumer: &str, time_ms: f64) -> Option<VideoFrame> {
        self.try_peek_frame(time_ms, consumer)
    }

    /// Background priming (warmer thread): EOS discovery for dead tails,
    /// stream ensure for live ranges — both strictly non-consuming, so the
    /// primer can never starve the live tick it warms.
    fn prime_for(&self, time_ms: f64) {
        self.prime_for_stream(time_ms, "");
    }

    /// Background priming for a NAMED consumer (the clip's own provider
    /// key). The consumer's own window is opened/repositioned for it; no
    /// other consumer's window is touched.
    fn prime_for_consumer(&self, consumer: &str, time_ms: f64) {
        self.prime_for_stream(time_ms, consumer);
    }

    /// The provider's live-stream diagnostics, so a caller holding
    /// `Arc<dyn FrameProvider>` can explain a missing frame without a
    /// downcast.
    fn stream_diagnostics(&self) -> Option<crate::StreamDiagnostics> {
        Some(crate::StreamDiagnostics {
            live_windows: self.live_window_count(),
            capacity_deferrals: self.capacity_deferrals(),
            recycled_windows: self.recycled_windows(),
            restarts: self.stream_restarts(),
            try_hits: self.try_hits.load(Ordering::Relaxed),
            try_misses: self.try_misses.load(Ordering::Relaxed),
            last_miss_reason: self.last_miss_reason(),
        })
    }

    /// Store the render worker's per-tick counter for correlated logging.
    fn note_live_tick(&self, tick: u64) {
        self.live_tick.store(tick, Ordering::Relaxed);
    }

    /// The transport frame index the next request belongs to.
    fn frame_context(&self) -> Option<u64> {
        Some(self.frame_index.load(Ordering::Relaxed))
    }

    /// Install the transport frame index of the frame being rendered.
    fn note_frame_index(&self, frame_index: u64) {
        self.frame_index.store(frame_index, Ordering::Relaxed);
    }

    /// Install (or clear) the render generation's cancellation flag; the
    /// buffer-wait episode in `get_frame` observes it every round.
    fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>) {
        *self
            .cancel_flag
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            cancel.map(|flag| Arc::downgrade(&flag));
    }

    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> {
        // Cooperative generation boundary at entry: a superseded request must
        // not even reach the child spawn or wait episode — return the cancel
        // sentinel immediately, mirroring the rung checks inside decode.
        if self.cancel_requested() {
            return Err(crate::preview_cancel_error());
        }
        // total, no control-flow effect). The record is built and stored only
        // while diagnosis is enabled; production pays one atomic load.
        let diagnose = DIAGNOSE_STREAM.load(std::sync::atomic::Ordering::Relaxed);
        let total_t0 = std::time::Instant::now();
        let frame_idx = self.frame_index(time_ms);
        if let Some(hit) = self.cache.lock().unwrap().get(&frame_idx).cloned() {
            if diagnose {
                self.push_op_record(StreamOpRecord {
                    requested_ms: time_ms,
                    target_ms: time_ms,
                    frame_idx,
                    cache_hit: true,
                    covered: true,
                    restarts_before: self.stream_restarts(),
                    restarts_after: self.stream_restarts(),
                    buf_len_at_entry: 0,
                    discarded: 0,
                    kill_us: 0,
                    spawn_us: 0,
                    wait_us: 0,
                    wait_rounds: 0,
                    timed_out: false,
                    stalled: false,
                    dead_seen: false,
                    fallback: false,
                    tail_skip: false,
                    fallback_us: 0,
                    served_pts_ms: Some(hit.pts_ms),
                    total_us: total_t0.elapsed().as_micros() as u64,
                    ok: true,
                    live_tick: self.live_tick.load(Ordering::Relaxed),
                });
            }
            return Ok(hit);
        }
        let frame_duration_ms = self.frame_duration_ms();
        let target_ms = self.clamp_target(time_ms);
        let restarts_before = self.stream_restarts();

        // Known-dead tail short-circuit (transition-tail stall fix): the
        // ladder already proved this region holds no frame and
        // `note_dead_tail` memoized the floor. Spawning a child and waiting
        // out the stall-cutoff/timeout buys nothing but 600–800 ms per fresh
        // frame index — during a transition tail that is EVERY tick — and
        // always ends in the same step-back fallback. Resolve straight
        // through it: no spawn, no wait, one bounded decode.
        if self.tail_wait_skippable(time_ms) {
            let skip_t0 = std::time::Instant::now();
            let outcome = self.single_frame_fallback(target_ms);
            let fallback_us = skip_t0.elapsed().as_micros() as u64;
            let (served_pts_ms, ok, result) = match outcome {
                Ok(frame) => {
                    if frame.pts_ms < time_ms - frame_duration_ms * 0.5
                        && time_ms >= self.effective_duration_ms() - frame_duration_ms * 7.0
                    {
                        self.note_dead_tail(frame.pts_ms);
                    }
                    self.memoize(frame_idx, frame.clone());
                    (Some(frame.pts_ms), true, Ok(frame))
                }
                Err(e) => (None, false, Err(e)),
            };
            if diagnose {
                self.push_op_record(StreamOpRecord {
                    requested_ms: time_ms,
                    target_ms,
                    frame_idx,
                    cache_hit: false,
                    covered: false,
                    restarts_before,
                    restarts_after: restarts_before,
                    buf_len_at_entry: 0,
                    discarded: 0,
                    kill_us: 0,
                    spawn_us: 0,
                    wait_us: 0,
                    wait_rounds: 0,
                    timed_out: false,
                    stalled: false,
                    dead_seen: false,
                    fallback: true,
                    tail_skip: true,
                    fallback_us,
                    served_pts_ms,
                    total_us: total_t0.elapsed().as_micros() as u64,
                    ok,
                    live_tick: self.live_tick.load(Ordering::Relaxed),
                });
            }
            return result;
        }

        // Ensure a live child positioned at (or before) the request. The
        // returned shared handle is worked on WITHOUT the provider-level
        // `state` lock from here on: the wait episode below parks on the
        // child's condvar for up to seconds, and any thread holding `state`
        // across that park (the old code did) blocks every live peek on the
        // mutex — the 1,122.5 ms "non-blocking" overrun in the Oct log, where
        // the render thread waited on the warmer's blocking decode.
        let tick = self.live_tick.load(Ordering::Relaxed);
        // A TAIL REQUEST WITH NO COVERING CHILD HAS NO STREAMING ANSWER.
        //
        // The child's first frame would be at the seek position, which is
        // past the last decodable packet: ffmpeg produces ZERO bytes, the
        // child dies, and the request STILL has to fall back — after paying
        // for a doomed spawn plus the fallback. The single-frame path
        // resolves the same request in one spawn, because it can step the
        // seek back to a frame that exists (see the tail seek position).
        //
        // A child that already covers the request is a different case: it is
        // playing forward and will deliver the frame from its buffer, so the
        // streaming path stays.
        if is_tail_zone(time_ms, self.effective_duration_ms(), self.fps)
            && !self.has_covering_window(target_ms)
        {
            return self.resolve_tail_frame(time_ms, target_ms, frame_idx, tick);
        }
        let (shared, covered, kill_us, spawn_us) = self.ensure_live_shared(
            target_ms,
            frame_duration_ms,
            false,
            false,
            "",
            ner_protocol::perf::RespawnCause::RequestedSeek {
                from: ner_protocol::perf::StillSourceRef::default(),
                to: ner_protocol::perf::StillSourceRef::from_source_ms(target_ms),
                generation: 0,
            },
        )?;
        let buf_len_at_entry;
        let mut discarded = 0u64;
        let wait_us;
        let mut wait_rounds = 0u32;
        let mut timed_out = false;
        let mut stalled = false;
        let mut dead_seen = false;
        let mut cancelled = false;
        let served = {
            // Dead-zone short timeout (source-boundary fix): within ~7
            // frames of the container end the video stream itself may
            // already be exhausted (container duration > stream end —
            // observed 9.11s vs last packet 9.0757s). A child spawned there
            // can produce nothing — neither frames nor EOF — parking this
            // request for the whole STREAM_READ_TIMEOUT (5 s) before the
            // fallback runs. Bound the wait episode here so the
            // single-frame fallback (which holds the last decodable frame
            // via step-back) takes over promptly. A live stream that
            // already covers the target (sequential tail playback) keeps
            // the full timeout — frames are flowing, nothing is skipped.
            let dead_zone = target_ms >= self.duration_ms - frame_duration_ms * 7.0 && !covered;
            let read_timeout = if dead_zone {
                debug!(
                    target: "native_preview",
                    live_tick = tick,
                    requested_source_ms = time_ms,
                    target_ms = target_ms,
                    "video.stream-dead-zone-short-timeout",
                );
                DEAD_ZONE_READ_TIMEOUT
            } else {
                STREAM_READ_TIMEOUT
            };
            let tol = frame_duration_ms * 0.5;
            // Buffer level at entry (diagnostic only); stale-frame discarding
            // happens inside the wait loop below, every round.
            buf_len_at_entry = shared.buf.lock().unwrap().len();
            // Wait episode: plain `wait_timeout` (NOT `wait_timeout_while`) so
            // every reader push wakes this loop to discard stale frames and
            // re-check the front. `wait_timeout_while` would keep sleeping
            // through pushes whose frames are all older than the target (its
            // predicate only exits on match/dead) — the exact 5 s deadlock
            // this diagnoses. One deadline bounds the whole episode, matching
            // the old single-shot timeout semantics.
            //
            // NOTE: no provider-level lock is held here (see above). The
            // episode works purely on the cloned shared handle; a concurrent
            // prime may replace the child mid-wait, in which case this
            // waiter observes `dead` and falls back — correct pixels, never
            // a deadlock.
            let wait_t0 = std::time::Instant::now();
            let deadline = wait_t0 + read_timeout;
            // No-arrival cutoff: track reader output (not buffer length, which
            // the discards below also move). A child that pushes nothing for
            // NO_ARRIVAL_CUTOFF is stalled, not slow — kill it and fall back
            // instead of parking the full outer timeout.
            let mut last_pushed = *shared.pushed.lock().unwrap();
            let mut last_progress = wait_t0;
            let mut buf = shared.buf.lock().unwrap();
            let outcome = loop {
                // Discard stale frames EVERY round and wake the reader when
                // slots free up — not just at entry. The reader parks at
                // PREFETCH_CAP; a jump ahead of the prefetch horizon would
                // otherwise leave it parked on stale frames while this loop
                // waits for a PTS that can never arrive (5 s timeout). Per
                // round discarding keeps the reader producing toward the
                // target; only genuinely stalled/dead children still time out.
                let mut freed = false;
                while buf.front().is_some_and(|f| f.pts_ms < target_ms - tol) {
                    if let Some(old) = buf.pop_front() {
                        *shared.last_served_ms.lock().unwrap() = old.pts_ms;
                        discarded += 1;
                        freed = true;
                    }
                }
                if freed {
                    shared.cvar.notify_one();
                }
                if let Some(front) = buf.front() {
                    if (front.pts_ms - target_ms).abs() <= tol {
                        let hit = buf.pop_front().expect("front checked");
                        *shared.last_served_ms.lock().unwrap() = hit.pts_ms;
                        // Wake the reader: one slot freed under backpressure.
                        shared.cvar.notify_one();
                        break Some(hit);
                    }
                }
                if *shared.dead.lock().unwrap() {
                    dead_seen = true;
                    break None;
                }
                // Cooperative generation boundary: the worker superseded this
                // request mid-wait. Abort NOW — no timeout countdown, no
                // fallback decode — so the render thread advances to the
                // newer frame instead of freezing behind a stalled source.
                if self.cancel_requested() {
                    cancelled = true;
                    break None;
                }
                // Stalled child (not slow stream): nothing pushed since the
                // cutoff window opened. Kill + fall back now — the outer
                // deadline stays the bound for streams that ARE moving.
                let pushed_now = *shared.pushed.lock().unwrap();
                if pushed_now != last_pushed {
                    last_pushed = pushed_now;
                    last_progress = std::time::Instant::now();
                } else if Self::arrival_stalled(last_progress, std::time::Instant::now()) {
                    stalled = true;
                    warn!(
                        target: "native_preview",
                        live_tick = tick,
                        requested_source_ms = target_ms,
                        silent_ms = last_progress.elapsed().as_millis() as u64,
                        "video.stream-stall-no-arrival",
                    );
                    break None;
                }
                wait_rounds += 1;
                if std::time::Instant::now() >= deadline {
                    timed_out = true;
                    warn!(
                        target: "native_preview",
                        live_tick = tick,
                        requested_source_ms = target_ms,
                        "video.stream-read-timeout",
                    );
                    break None;
                }
                // Park in slices, not one shot to the deadline: a single 5 s
                // park would defer the cutoff above to the outer deadline and
                // defeat it. The deadline still bounds the whole episode.
                let remaining = deadline - std::time::Instant::now();
                let park = remaining.min(ARRIVAL_CHECK_SLICE);
                let (guard, _) = shared.cvar.wait_timeout(buf, park).unwrap();
                buf = guard;
                // Any wakeup (reader push, shutdown, dead, spurious, or slice
                // expiry) falls through to the discard/match above; the
                // deadline bounds us.
            };
            wait_us = wait_t0.elapsed().as_micros() as u64;
            outcome
        };

        let restarts_after = self.stream_restarts();
        let mut fallback = false;
        let mut fallback_us = 0u64;
        let mut served_pts_ms: Option<f64> = None;
        let mut ok = true;
        let result = match served {
            Some(frame) => {
                self.memoize(frame_idx, frame.clone());
                served_pts_ms = Some(frame.pts_ms);
                Ok(frame)
            }
            None => {
                if cancelled {
                    // Superseded mid-wait: park the (possibly stalled) child
                    // NOW so the newer request reopens lazily instead of
                    // inheriting it — then fail fast with NO fallback decode.
                    // A 15 s single-frame rescue for a frame nobody will
                    // display is exactly the worker freeze this observes.
                    // Canonical sentinel (see `crate::preview_cancel_error`)
                    // so renderers recognize cancellation vs failure.
                    // Parked with no provider lock held (see `park_stream`),
                    // so a concurrent live peek never waits on thread joins.
                    self.park_stream();
                    ok = false;
                    Err(crate::preview_cancel_error())
                } else {
                    // Dead or stalled stream: park it (reopens lazily on the next
                    // request) and serve this frame through single-frame decode.
                    // A fallback failure returns Err — never a fabricated frame.
                    self.park_stream();
                    fallback = true;
                    let fallback_t0 = std::time::Instant::now();
                    let outcome = self.single_frame_fallback(target_ms);
                    fallback_us = fallback_t0.elapsed().as_micros() as u64;
                    match outcome {
                        Ok(frame) => {
                            // Hold-last rescue (served an older frame than
                            // asked): the tail at/above the request is dead.
                            // Memorize it ONLY in the source-boundary
                            // dead-zone — a mid-clip transient must retry the
                            // true target next time, never memorize a lie.
                            // Future tail requests step back BEFORE the
                            // ladder (see `single_frame_fallback`) instead of
                            // re-running three guaranteed failures.
                            if frame.pts_ms < target_ms - frame_duration_ms * 0.5
                                && target_ms >= self.duration_ms - frame_duration_ms * 7.0
                            {
                                self.note_dead_tail(frame.pts_ms);
                            }
                            self.memoize(frame_idx, frame.clone());
                            served_pts_ms = Some(frame.pts_ms);
                            Ok(frame)
                        }
                        Err(e) => {
                            ok = false;
                            Err(e)
                        }
                    }
                }
            }
        };
        if diagnose {
            self.push_op_record(StreamOpRecord {
                requested_ms: time_ms,
                target_ms,
                frame_idx,
                cache_hit: false,
                covered,
                restarts_before,
                restarts_after,
                buf_len_at_entry,
                discarded,
                kill_us,
                spawn_us,
                wait_us,
                wait_rounds,
                timed_out,
                stalled,
                dead_seen,
                fallback,
                tail_skip: false,
                fallback_us,
                served_pts_ms,
                total_us: total_t0.elapsed().as_micros() as u64,
                ok,
                live_tick: tick,
            });
        }
        result
    }
}

impl Drop for StreamingVideoProvider {
    fn drop(&mut self) {
        self.park_stream();
    }
}
