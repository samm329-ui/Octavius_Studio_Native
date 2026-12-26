use std::sync::atomic::Ordering;
use std::sync::Arc;

use anyhow::Result;
use tracing::{debug, info};

use crate::VideoFrame;

use super::lag::REANCHOR_LAG_FRAMES;
use super::types::*;

/// True when a frame discarded by the non-blocking peek is far enough behind
/// the request to indicate a sustained decode-rate deficit (synthetic PTS
/// lag), rather than ordinary one-frame jitter.
pub(crate) fn discard_is_lag(
    old_pts_ms: f64,
    target_ms: f64,
    frame_duration_ms: f64,
) -> bool {
    target_ms - old_pts_ms > frame_duration_ms * REANCHOR_LAG_FRAMES
}

/// Stage C: record one non-blocking peek outcome into the shared `perf()`
/// registry. When sampling is off this is ONE relaxed atomic read — no sample
/// is built and no buffer mutex is taken. When on, the buffer state is read
/// under the same short lock the peek already uses.
fn note_decode_peek(
    shared: Option<&Arc<Shared>>,
    consumer: &str,
    requested_ms: f64,
    hit: bool,
    frame: Option<&VideoFrame>,
    reason: &str,
) {
    let p = ner_protocol::perf::perf();
    if !p.is_enabled() {
        return;
    }
    let mut sample = ner_protocol::perf::DecodeSample {
        event_kind: "peek".to_string(),
        provider_key: consumer.to_string(),
        requested_pts_ms: requested_ms,
        // v13 Phase 1: honest domain names. `requested_pts_ms` is retained as
        // a deprecated alias for old readers; it actually holds source time.
        requested_source_ms: requested_ms,
        target_source_media_us: (requested_ms * 1000.0) as i64,
        hit,
        miss_reason: if hit {
            String::new()
        } else {
            reason.to_string()
        },
        at_ms: ner_protocol::perf::now_ms(),
        ..Default::default()
    };
    if let Some(f) = frame {
        // Returned-frame dimensions recorded independently from the delivered
        // VideoFrame — never inferred from source metadata or config.
        sample.returned_pts_ms = f.pts_ms;
        sample.returned_w = f.width;
        sample.returned_h = f.height;
        sample.returned_bytes = f.data.len() as u64;
    }
    if let Some(sh) = shared {
        if let Ok(buf) = sh.buf.lock() {
            if let (Some(front), Some(back)) = (buf.front(), buf.back()) {
                sample.buffer_earliest_ms = front.pts_ms;
                sample.buffer_latest_ms = back.pts_ms;
                sample.buffer_coverage_ms = back.pts_ms - front.pts_ms;
            }
            sample.buffer_depth = buf.len() as u32;
        }
        if let Ok(pushed) = sh.pushed.lock() {
            sample.pushed = *pushed;
        }
        if let Ok(served) = sh.served_count.lock() {
            sample.served = *served;
        }
        sample.first_pts_ms = sh.first_pts_ms;
        sample.stream_seek_source_ms = sh.first_pts_ms;
    }
    p.record_decode(sample);
}

impl StreamingVideoProvider {
    /// Non-blocking peek outcomes since construction: `(hits, misses)`.
    /// A healthy playing stream shows hits climbing and misses only around
    /// seeks and stream (re)opens; misses climbing every tick means the
    /// decoder cannot keep up and the renderer is holding frames.
    pub fn try_peek_stats(&self) -> (u64, u64) {
        (
            self.try_hits.load(Ordering::Relaxed),
            self.try_misses.load(Ordering::Relaxed),
        )
    }

    /// How many live source windows this cursor currently holds.
    ///
    /// One cursor can hold more than one window when a transition's two sides
    /// map to distant timestamps in the same source. The count is the
    /// capacity that [`Self::capacity_deferrals`] measures against.
    pub fn live_window_count(&self) -> usize {
        match &*lock_state(&self.state, "live_window_count") {
            StreamState::Live(streams) => streams.len(),
            StreamState::Idle => 0,
        }
    }

    /// This provider's current adaptive live-window limit.
    fn adaptive_window_limit(&self) -> usize {
        adaptive_live_stream_limit(
            self.width,
            self.height,
            self.source_bit_depth,
            self.decode_policy.threads,
            self.decode_policy.hwaccel,
            ner_protocol::resource_pressure::current_pressure_tier(),
        )
    }

    /// How many requests were DEFERRED because the live-window pool was full.
    ///
    /// A non-zero count is the capacity diagnosis: the project asked for more
    /// concurrent source windows than one cursor can serve. The answer was a
    /// typed deferral — never an eviction of a cursor another consumer may
    /// still be reading, and never a frame from the wrong timestamp.
    pub fn capacity_deferrals(&self) -> u64 {
        self.capacity_deferrals.load(Ordering::Relaxed)
    }

    /// How often a window was recycled to make room for a request the pool
    /// could not otherwise serve. A non-zero count means the pool WAS full
    /// at least once and the request was rescued instead of being deferred
    /// forever (see [`Self::window_recycles`]).
    pub fn recycled_windows(&self) -> u64 {
        self.window_recycles.load(Ordering::Relaxed)
    }

    /// Open (or reuse) the live source window for `time_ms`.
    ///
    /// Returns the typed capacity error ([`CAPACITY_EXHAUSTED`]) when every
    /// live-window slot is already taken. The caller can recognise the
    /// outcome by the error's prefix — the request was DEFERRED, not served
    /// from the wrong timestamp, and no cursor was evicted to make room.
    ///
    /// This is the same path the background warmer takes; it is public so the
    /// capacity contract can be asserted directly rather than inferred from a
    /// log line.
    pub fn ensure_source_window(&self, time_ms: f64) -> Result<()> {
        self.ensure_live_shared(
            time_ms,
            self.frame_duration_ms(),
            true,
            true,
            "",
            ner_protocol::perf::RespawnCause::RequestedSeek {
                from: ner_protocol::perf::StillSourceRef::default(),
                to: ner_protocol::perf::StillSourceRef::from_source_ms(time_ms),
                generation: 0,
            },
        )
        .map(|_| ())
    }

    /// Open (or reuse) the live source window for `time_ms` on behalf of a
    /// named consumer (the clip's own provider key).
    ///
    /// The consumer's OWN window is repositioned for it; another consumer's
    /// window is never moved. This is the contract the preview relies on:
    /// two clips of the same file that are live at the same instant each
    /// hold a source position, and neither may steal the other's cursor.
    pub fn ensure_source_window_for(&self, consumer: &str, time_ms: f64) -> Result<()> {
        self.ensure_live_shared(
            time_ms,
            self.frame_duration_ms(),
            true,
            true,
            consumer,
            ner_protocol::perf::RespawnCause::RequestedSeek {
                from: ner_protocol::perf::StillSourceRef::default(),
                to: ner_protocol::perf::StillSourceRef::from_source_ms(time_ms),
                generation: 0,
            },
        )
        .map(|_| ())
    }

    /// Latch HW→SW demotion when repeated startup deaths reach the stall
    /// cap (`should_demote_hw`). Provider-scoped and permanent for this
    /// provider's lifetime: the same source/codec/backend would refuse in
    /// every consumer window, so windows never demote independently.
    /// Returns true exactly once — on the call that latches.
    pub(crate) fn maybe_demote_hw(
        &self,
        pushed: u64,
        child_dead: bool,
        consecutive_stalls: u32,
    ) -> bool {
        if !should_demote_hw(self.decode_policy.hwaccel, pushed, child_dead, consecutive_stalls) {
            return false;
        }
        if self.hw_demoted.swap(true, Ordering::Relaxed) {
            return false; // already latched earlier in this provider's life
        }
        self.hw_demotions.fetch_add(1, Ordering::Relaxed);
        tracing::warn!(
            backend = ?self.decode_policy.hwaccel,
            policy_reason = self.decode_policy.reason,
            consecutive_stalls,
            "video.hw-demoted: repeated zero-frame startup deaths at stall cap; \
             falling back to software decode for this provider's lifetime"
        );
        true
    }

    /// Detect whether an active stream window has stalled (either during
    /// startup before any frame is produced, or mid-stream when production
    /// stops while buffer slots are available). Respects
    /// `MAX_CONSECUTIVE_STALL_RESPAWNS` and exponential startup backoff to
    /// prevent uncontrolled restart loops on legitimately slow streams.
    pub(crate) fn detect_stream_stall(
        shared: &Shared,
        consecutive_stalls: u32,
    ) -> Option<&'static str> {
        if consecutive_stalls >= MAX_CONSECUTIVE_STALL_RESPAWNS {
            return None;
        }
        let pushed = *shared.pushed.lock().unwrap();
        if pushed == 0 {
            let backoff_factor = 1u32 << consecutive_stalls.min(2);
            let startup_budget = STREAM_STARTUP_TIMEOUT * backoff_factor;
            if shared.spawned_at.elapsed() >= startup_budget {
                return Some("startup-stall");
            }
            return None;
        }
        let buf_len = shared.buf.lock().unwrap().len();
        if buf_len < PREFETCH_CAP
            && shared
                .last_frame_produced_at
                .lock()
                .unwrap()
                .is_some_and(|t| t.elapsed() >= STREAM_RUNTIME_STALL)
        {
            return Some("runtime-stall");
        }
        None
    }

    /// Exactly one round of the `get_frame` wait loop — discard stale fronts,
    /// serve an in-tolerance front — with no waiting, no fallback decode, no
    /// spawn, no kill, and no join. The `state` lock is held only to clone
    /// the live child's shared handle (microseconds); every slow operation
    /// (child spawn/teardown, EOS discovery) belongs to [`Self::prime_for`]
    /// on the background warmer thread. A peek that spawned or killed inline
    /// measured hundreds of milliseconds of "decode" on the live render
    /// thread — the 1,122.5 ms live overrun in the Oct log.
    ///
    /// Opening or repositioning the child is FORBIDDEN here. An uncovered,
    /// dead, or absent child reports a miss so the caller holds its last
    /// frame; the warmer's prime pass (fed by the same warm queue every live
    /// tick) performs the kill/spawn off-loop.
    ///
    /// `consumer` names the clip this peek belongs to (its provider key).
    /// When the provider holds windows for more than one consumer, only the
    /// window OWNED by this consumer may serve the request — otherwise a peek
    /// could read another clip's cursor and return the wrong source
    /// timestamp. An empty consumer keeps the legacy "any window may serve"
    /// behaviour.
    pub(crate) fn try_peek_frame(&self, time_ms: f64, consumer: &str) -> Option<VideoFrame> {
        let tick = self.live_tick.load(Ordering::Relaxed);
        let frame_idx = self.frame_index(time_ms);
        if let Some(hit) = self.cache.lock().unwrap().get(&frame_idx).cloned() {
            self.try_hits.fetch_add(1, Ordering::Relaxed);
            note_decode_peek(None, consumer, time_ms, true, Some(&hit), "");
            return Some(hit);
        }
        let frame_duration_ms = self.frame_duration_ms();
        let target_ms = self.clamp_target(time_ms);
        // Proven dead tail: never spawn, reposition, or wait here. Serve the
        // held final frame when the persistent fallback already memoized it;
        // otherwise miss so the caller holds its last frame (the blocking
        // path resolves through the step-back fallback). Either way this tick
        // costs no child and no decode — without this, every tail tick past
        // coverage killed a healthy stream and spawned a dead child.
        //
        // The fallback handle is cloned under a microsecond lock and queried
        // OUTSIDE it: the slot lock is held across whole fallback decodes by
        // `single_frame_fallback` (serializing same-asset rescues), and a
        // peek parked on it would block on a multi-second decode.
        if self.tail_wait_skippable(time_ms) {
            let fallback = self
                .fallback
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone();
            return match fallback.and_then(|provider| provider.eos_cached(time_ms)) {
                Some(frame) => {
                    self.remember_frame(frame_idx, &frame);
                    self.try_hits.fetch_add(1, Ordering::Relaxed);
                    note_decode_peek(None, consumer, time_ms, true, Some(&frame), "");
                    Some(frame)
                }
                None => {
                    self.try_misses.fetch_add(1, Ordering::Relaxed);
                    self.note_miss_reason("dead-tail-unmemoized");
                    note_decode_peek(None, consumer, time_ms, false, None, "dead-tail-unmemoized");
                    debug!(
                        target: "native_preview",
                        live_tick = tick,
                        frame_index = self.frame_index.load(Ordering::Relaxed),
                        requested_source_ms = time_ms,
                        target_ms = target_ms,
                        consumer = consumer,
                        "video.peek-miss reason=dead-tail-unmemoized",
                    );
                    None
                }
            };
        }
        // Clone the live handle under a short lock, then work on the clone
        // with NO provider-level lock held. Uncovered/dead/absent children
        // are the warmer's job (prime), never this tick's.
        //
        // WINDOW OWNERSHIP: when this provider holds a window OWNED by this
        // consumer, only that window may answer — another clip's window may
        // sit at a different source timestamp. When it holds none (a
        // provider serving a single position, or a caller that never named a
        // consumer), any covering window may answer, exactly as before: the
        // coverage check still guarantees the frame comes from the requested
        // source timestamp.
        let shared = {
            let state = lock_state(&self.state, "try_get_frame.peek");
            match &*state {
                StreamState::Live(streams) => {
                    let owned_exists = !consumer.is_empty()
                        && streams.iter().any(|stream| stream.consumer == consumer);
                    streams
                        .iter()
                        .filter(|stream| !owned_exists || stream.consumer == consumer)
                        .find_map(|stream| {
                            (!*stream.shared.dead.lock().unwrap()
                                && Self::shared_covers(
                                    &stream.shared,
                                    target_ms,
                                    frame_duration_ms,
                                ))
                            .then(|| Arc::clone(&stream.shared))
                        })
                }
                StreamState::Idle => None,
            }
        };
        let Some(shared) = shared else {
            self.try_misses.fetch_add(1, Ordering::Relaxed);
            self.note_miss_reason("stream-not-covering");
            note_decode_peek(None, consumer, time_ms, false, None, "stream-not-covering");
            debug!(
                target: "native_preview",
                live_tick = tick,
                frame_index = self.frame_index.load(Ordering::Relaxed),
                requested_source_ms = time_ms,
                target_ms = target_ms,
                consumer = consumer,
                live_windows = self.live_window_count(),
                capacity_deferrals = self.capacity_deferrals(),
                restarts = self.stream_restarts(),
                "video.peek-miss reason=stream-not-covering",
            );
            return None;
        };
        let tol = frame_duration_ms * 0.5;
        let mut buf = shared.buf.lock().unwrap();
        // Drop-late at the source: fronts older than the request are already
        // late and must never be presented — discard exactly like the wait
        // loop's first round, then serve an in-tolerance front or miss.
        // Cheap (pointer moves under one short lock); the reader is woken so
        // freed slots keep it producing toward the target.
        let mut freed = false;
        let mut lag_detected = false;
        while buf.front().is_some_and(|f| f.pts_ms < target_ms - tol) {
            if let Some(old) = buf.pop_front() {
                // A single late frame is jitter; a whole run of frames whose
                // synthetic PTS trails the wall-clock request by several frame
                // intervals means the decoder cannot keep up and this window
                // will never catch up on its own. Flag it for the warmer,
                // which can re-anchor off the render thread. Stale protection
                // is unchanged: the frame is still discarded, never served.
                if discard_is_lag(old.pts_ms, target_ms, frame_duration_ms) {
                    lag_detected = true;
                }
                *shared.last_served_ms.lock().unwrap() = old.pts_ms;
                shared.dropped_stale.fetch_add(1, Ordering::Relaxed);
                let mut pool = shared.free_buffers.lock().unwrap();
                if pool.len() < PREFETCH_CAP {
                    pool.push(old.data);
                }
                freed = true;
            }
        }
        if lag_detected {
            shared.note_lag(target_ms, frame_duration_ms);
        }
        if freed {
            shared.cvar.notify_one();
        }
        let hit = match buf.front() {
            Some(front) if (front.pts_ms - target_ms).abs() <= tol => {
                let hit = buf.pop_front().expect("front checked");
                *shared.last_served_ms.lock().unwrap() = hit.pts_ms;
                *shared.last_frame_consumed_at.lock().unwrap() = Some(std::time::Instant::now());
                {
                    let mut served = shared.served_count.lock().unwrap();
                    *served += 1;
                }
                shared.cvar.notify_one();
                Some(hit)
            }
            _ => None,
        };
        drop(buf);
        match hit {
            Some(frame) => {
                note_decode_peek(Some(&shared), consumer, time_ms, true, Some(&frame), "");
                // PHASE 2: no memoization on a normal live hit. Playback is
                // monotonic, so this frame index is never requested again; the
                // old `memoize(frame_idx, frame.clone())` copied the entire
                // RGBA payload (~2-4 MB at the governed preview edge) on every
                // delivered frame for no reuse. Dead-tail / EOF frames ARE still
                // memoized (see `windows.rs:128`, `tail.rs`) where re-requests
                // are real. A repeated same-index request now falls through to
                // the stream buffer or the random-access fallback — correct,
                // just one decode instead of a permanent in-memory clone.
                self.try_hits.fetch_add(1, Ordering::Relaxed);
                Some(frame)
            }
            None => {
                self.try_misses.fetch_add(1, Ordering::Relaxed);
                self.note_miss_reason("buffer-empty");
                note_decode_peek(Some(&shared), consumer, time_ms, false, None, "buffer-empty");
                debug!(
                    target: "native_preview",
                    live_tick = tick,
                    frame_index = self.frame_index.load(Ordering::Relaxed),
                    requested_source_ms = time_ms,
                    target_ms = target_ms,
                    consumer = consumer,
                    "video.peek-miss reason=buffer-empty",
                );
                None
            }
        }
    }

    /// Ensure a live child covers `target_ms`, performing kill/spawn work
    /// OUTSIDE the provider-level lock and swapping under it. Used by the
    /// blocking path (`get_frame`) and the background primer
    /// (`prime_for`) — never by the live peek. Returns the shared handle the
    /// caller then works on lock-free, plus (covered, kill_us, spawn_us) for
    /// the stall record.
    ///
    /// `replace_dead`: the primer passes true (recovering a dead child is
    /// its job); `get_frame` passes false so a dead child keeps serving its
    /// buffered frames first and falls back exactly like before — an eager
    /// respawn here would restart the child at every tail tick (the
    /// sequential-playback single-child contract) and re-run EOF discovery
    /// per frame.
    pub(crate) fn ensure_live_shared(
        &self,
        target_ms: f64,
        frame_duration_ms: f64,
        replace_dead: bool,
        allow_concurrent_windows: bool,
        consumer: &str,
        cause: ner_protocol::perf::RespawnCause,
    ) -> Result<(Arc<Shared>, bool, u64, u64)> {
        self.ensure_live_shared_inner(
            target_ms,
            frame_duration_ms,
            replace_dead,
            allow_concurrent_windows,
            consumer,
            cause,
            false,
        )
    }

    /// Re-anchor the consumer's own window even though `shared_covers` says it
    /// covers the target. Used only after the peek observed a synthetic-PTS
    /// lag episode: stale discards advance `last_served_ms`, so the coverage
    /// predicate cannot see that the child is permanently behind.
    pub(crate) fn reposition_live_shared(
        &self,
        target_ms: f64,
        frame_duration_ms: f64,
        consumer: &str,
    ) -> Result<(Arc<Shared>, bool, u64, u64)> {
        self.ensure_live_shared_inner(
            target_ms,
            frame_duration_ms,
            true,
            true,
            consumer,
            ner_protocol::perf::RespawnCause::StaleWindow {
                coverage_us: 0,
                to: ner_protocol::perf::StillSourceRef::from_source_ms(target_ms),
                discarded_frames: 0,
            },
            true,
        )
    }

    fn ensure_live_shared_inner(
        &self,
        target_ms: f64,
        frame_duration_ms: f64,
        replace_dead: bool,
        allow_concurrent_windows: bool,
        consumer: &str,
        cause: ner_protocol::perf::RespawnCause,
        force_reposition: bool,
    ) -> Result<(Arc<Shared>, bool, u64, u64)> {
        let _ensure = self.ensure_lock.lock().unwrap_or_else(|p| p.into_inner());
        // Fast path: clone the handle and go. A covering child qualifies,
        // as does a dead one with the request at/after the last served
        // frame when the caller has no replacement duty: the wait episode
        // drains the remaining buffer, observes `dead`, and falls back —
        // an eager respawn here would restart the child at every tail tick
        // (EOF churn: the sequential-playback single-child contract).
        // Genuine repositions fall through to the replace path below: an
        // uncovered live child (a seek), a dead child under the primer, and
        // a backward seek over a dead child (target behind last served).
        if !force_reposition {
            let state = lock_state(&self.state, "ensure_live_shared.fast-path");
            if let StreamState::Live(streams) = &*state {
                // The consumer's OWN window answers its request; a window
                // owned by another consumer is used only when this consumer
                // has none yet (a single-position provider, or a first prime).
                let owned_exists = !consumer.is_empty()
                    && streams.iter().any(|stream| stream.consumer == consumer);
                let consecutive = self.consecutive_stall_respawns.load(Ordering::Relaxed);
                let mut detected_stall: Option<(&'static str, u64, bool)> = None;
                if let Some(stream) = streams
                    .iter()
                    .filter(|stream| !owned_exists || stream.consumer == consumer)
                    .find(|stream| {
                        let dead = *stream.shared.dead.lock().unwrap();
                        let pushed = *stream.shared.pushed.lock().unwrap();
                        let stall_reason = if replace_dead {
                            Self::detect_stream_stall(&stream.shared, consecutive)
                        } else {
                            None
                        };
                        if let Some(reason) = stall_reason {
                            detected_stall = Some((reason, pushed, dead));
                        }
                        // The coverage test is the ONE test — it knows the
                        // child's first frame, so it never claims to cover a
                        // request the child cannot produce.
                        let covers =
                            Self::shared_covers(&stream.shared, target_ms, frame_duration_ms);
                        let served = *stream.shared.last_served_ms.lock().unwrap();
                        (covers && stall_reason.is_none() && (!dead || !replace_dead))
                            || (dead
                                && !replace_dead
                                && target_ms >= served - frame_duration_ms * 1.5)
                    })
                {
                    if *stream.shared.pushed.lock().unwrap() > 0 {
                        self.consecutive_stall_respawns.store(0, Ordering::Relaxed);
                    }
                    return Ok((Arc::clone(&stream.shared), true, 0, 0));
                }
                if let Some((reason, pushed, child_dead)) = detected_stall {
                    let next_consecutive = if pushed == 0 {
                        self.consecutive_stall_respawns
                            .fetch_add(1, Ordering::Relaxed)
                            + 1
                    } else {
                        self.consecutive_stall_respawns.store(0, Ordering::Relaxed);
                        0
                    };
                    // HW→SW demotion: only repeated zero-frame startup
                    // DEATHS at the established cap latch it (a live slow
                    // child never satisfies child_dead). Latched here, it
                    // takes effect in this same call's slow-path spawn.
                    self.maybe_demote_hw(pushed, child_dead, next_consecutive);
                    self.stall_respawns.fetch_add(1, Ordering::Relaxed);
                    tracing::warn!(
                        target: "native_preview",
                        reason = reason,
                        pushed = pushed,
                        consecutive_stalls = next_consecutive,
                        consumer = consumer,
                        target_ms = target_ms,
                        "video.stream-stall-respawn"
                    );
                }
            }
        }
        // The live primer may keep a second stream for the two sides of a
        // transition that map to distant timestamps in the same source. The
        // blocking random-access path retains the original single-cursor
        // behavior: each uncovered seek replaces the child, preserving its
        // exact seek/PTS semantics.
        //
        // CAPACITY EXHAUSTION IS EXPLICIT. When the pool is full, the request
        // is DEFERRED with a typed error — never served by evicting a cursor
        // that another consumer may still be reading.
        //
        // The old behaviour killed the "furthest" stream and spawned a new
        // one in its place. That is a silent eviction of a resource whose
        // owner is not known to this provider: the stream that was killed may
        // be the one the render is currently reading, and the next frame of
        // that clip pays a full respawn. Deferring is honest — the request
        // simply is not warmed, and the render path opens the window it needs
        // on its own terms.
        //
        // What this can NEVER do is publish a frame from the wrong source
        // timestamp: `try_peek_frame` only serves a stream whose buffered
        // range COVERS the requested timestamp, and the blocking path
        // replaces its cursor rather than serving a stale frame.
        //
        // ONE WINDOW PER CONSUMER (the `consumer` argument)
        // ---------------------------------------------------
        // When the caller names a consumer (the clip's own provider key), the
        // pool becomes OWNED: the consumer's own window is repositioned for
        // it, never another consumer's. Without that, a provider serving two
        // clips of the same file kept BOTH windows forever, the pool filled
        // up, and every later request was deferred — a permanent starvation,
        // because the live path only peeks and never opens a window.
        //
        // RECYCLING (the escape hatch)
        // ----------------------------
        // When the pool is full and the consumer has no window of its own,
        // a window that NOBODY has read since it was opened is recycled: it
        // cannot be the cursor the render is reading, so taking it cannot
        // move a live picture. The count of recycles is exposed so the
        // terminal can show that the pool was rescued rather than starved.
        let mut recycled: Option<Stream> = None;
        let mut repositioned = false;
        let window_limit = self.adaptive_window_limit();
        let old = {
            let mut state = lock_state(&self.state, "ensure_live_shared.slow-path");
            match &mut *state {
                // PER-CONSUMER POOL: the consumer's OWN window is repositioned
                // for it — never another consumer's. Without this a provider
                // serving two clips of the same file kept BOTH windows
                // forever, the pool filled up, and every later request was
                // deferred: a permanent starvation, because the live path
                // only peeks and never opens a window.
                StreamState::Live(streams) if allow_concurrent_windows && !consumer.is_empty() => {
                    if let Some(index) = streams
                        .iter()
                        .position(|stream| stream.consumer == consumer)
                    {
                        // The consumer's own window: moving it cannot disturb
                        // another clip.
                        recycled = Some(streams.remove(index));
                        repositioned = true;
                        None
                    } else if streams.len() < window_limit {
                        // Room for one more window: open one for this consumer.
                        None
                    } else if let Some(index) = streams
                        .iter()
                        .position(|stream| Self::window_is_quiet(stream))
                    {
                        // The pool is full and no window of ours exists: take
                        // one that NOBODY has read since it was opened. It
                        // cannot be the cursor the render is reading, so
                        // taking it cannot move a picture that is on screen.
                        recycled = Some(streams.remove(index));
                        None
                    } else {
                        let open = streams.len();
                        drop(state);
                        self.capacity_deferrals.fetch_add(1, Ordering::Relaxed);
                        ner_protocol::perf::perf().decoder_capacity_deferred();
                        return Err(anyhow::anyhow!(
                            "{CAPACITY_EXHAUSTED}: {open} live source windows are already open \
                             (max {window_limit}); the request for {target_ms} ms is DEFERRED, \
                             not served by evicting a cursor another consumer may still be reading",
                        ));
                    }
                }
                StreamState::Live(streams) if allow_concurrent_windows => {
                    if streams.len() < window_limit {
                        None
                    } else {
                        let open = streams.len();
                        drop(state);
                        self.capacity_deferrals.fetch_add(1, Ordering::Relaxed);
                        ner_protocol::perf::perf().decoder_capacity_deferred();
                        return Err(anyhow::anyhow!(
                            "{CAPACITY_EXHAUSTED}: {open} live source windows are already open \
                             (max {window_limit}); the request for {target_ms} ms is DEFERRED, \
                             not served by evicting a cursor another consumer may still be reading",
                        ));
                    }
                }
                StreamState::Live(_) => match std::mem::replace(&mut *state, StreamState::Idle) {
                    StreamState::Live(streams) => Some(streams),
                    StreamState::Idle => None,
                },
                StreamState::Idle => None,
            }
        };
        let mut kill_us = 0u64;
        if let Some(mut stream_or_streams) = old {
            let kill_t0 = std::time::Instant::now();
            for stream in &mut stream_or_streams {
                Self::kill_stream(stream);
            }
            kill_us = kill_t0.elapsed().as_micros() as u64;
        }
        if let Some(mut victim) = recycled.take() {
            let kill_t0 = std::time::Instant::now();
            Self::kill_stream(&mut victim);
            kill_us += kill_t0.elapsed().as_micros() as u64;
            if repositioned {
                debug!(
                    target: "native_preview",
                    live_tick = self.live_tick.load(Ordering::Relaxed),
                    consumer = consumer,
                    target_ms = target_ms,
                    "video.window-repositioned (the consumer's own window)",
                );
            } else {
                self.window_recycles.fetch_add(1, Ordering::Relaxed);
                ner_protocol::perf::perf().decoder_window_recycled();
                info!(
                    target: "native_preview",
                    live_tick = self.live_tick.load(Ordering::Relaxed),
                    consumer = consumer,
                    target_ms = target_ms,
                    "video.window-recycled (the recycled window had not been read since it was opened)",
                );
            }
        }
        let spawn_t0 = std::time::Instant::now();
        let stream = self.spawn_stream(target_ms, consumer, cause)?;
        let spawn_us = spawn_t0.elapsed().as_micros() as u64;
        let shared = Arc::clone(&stream.shared);
        {
            let mut state = lock_state(&self.state, "ensure_live_shared.install");
            match &mut *state {
                StreamState::Idle => *state = StreamState::Live(vec![stream]),
                StreamState::Live(streams) => streams.push(stream),
            }
            ner_protocol::perf::perf().decoder_windows_live(Self::streams_len(&state));
        }
        debug!(
            target: "native_preview",
            live_tick = self.live_tick.load(Ordering::Relaxed),
            target_ms = target_ms,
            consumer = consumer,
            kill_us = kill_us,
            spawn_us = spawn_us,
            restarts = self.stream_restarts(),
            live_windows = self.live_window_count(),
            "video.stream-ensure",
        );
        Ok((shared, false, kill_us, spawn_us))
    }

    /// True when nobody has read this window since it was opened.
    ///
    /// A window whose own served count has not advanced past the
    /// provider-wide read counter it was opened at is provably not the
    /// cursor the live tick is reading — so recycling it cannot move a
    /// picture that is on screen.
    pub(crate) fn window_is_quiet(stream: &Stream) -> bool {
        let served = *stream.shared.served_count.lock().unwrap();
        served == 0
    }

    /// How many source windows the provider currently holds.
    pub(crate) fn streams_len(state: &StreamState) -> u64 {
        match state {
            StreamState::Live(streams) => streams.len() as u64,
            StreamState::Idle => 0,
        }
    }

    /// True when a live child can serve `target_ms` right now.
    ///
    /// The blocking path asks this BEFORE it opens a child: a request in the
    /// source tail that no child covers has no streaming answer (the child's
    /// first frame would be past the end of the stream), so it goes straight
    /// to the single-frame path instead of paying for a doomed spawn.
    pub(crate) fn has_covering_window(&self, target_ms: f64) -> bool {
        let frame_duration_ms = self.frame_duration_ms();
        let state = lock_state(&self.state, "has_covering_window");
        match &*state {
            StreamState::Live(streams) => streams.iter().any(|stream| {
                !*stream.shared.dead.lock().unwrap()
                    && Self::shared_covers(&stream.shared, target_ms, frame_duration_ms)
            }),
            StreamState::Idle => false,
        }
    }

    pub(crate) fn frame_index(&self, time_ms: f64) -> i64 {
        (time_ms * self.fps / 1000.0).round() as i64
    }

    pub(crate) fn frame_duration_ms(&self) -> f64 {
        if self.fps > 0.0 {
            1000.0 / self.fps
        } else {
            33.333
        }
    }

    /// Same EOF clamp as the single-frame path: never ask ffmpeg for a
    /// timestamp past the last decodable frame.
    ///
    /// With the probe's last-packet PTS this is the media's REAL last frame;
    /// without it, the container's estimate (one frame back).
    pub(crate) fn clamp_target(&self, target_ms: f64) -> f64 {
        let max_ms = self
            .last_pts_ms
            .unwrap_or_else(|| (self.duration_ms - self.frame_duration_ms()).max(0.0));
        target_ms.min(max_ms)
    }

    /// The media's effective duration: the VIDEO stream's real end when the
    /// probe established it, otherwise the container's duration.
    ///
    /// Every "how close to the end are we?" question must be asked about the
    /// VIDEO: a file with a longer audio track has a container that runs on
    /// past the last picture.
    pub(crate) fn effective_duration_ms(&self) -> f64 {
        match self.last_pts_ms {
            Some(last) => (last + self.frame_duration_ms()).max(0.0),
            None => self.duration_ms,
        }
    }

    pub(crate) fn memoize(&self, frame_idx: i64, frame: VideoFrame) {
        let bytes = frame.data.len();
        if matches!(
            ner_protocol::resource_pressure::check_memory_budget_no_reclaim(bytes as u64),
            ner_protocol::resource_pressure::MemoryBudgetCheck::OverBudget { .. }
        ) {
            return;
        }
        let mut cache = self.cache.lock().unwrap();
        if let Some(old) = cache.remove(&frame_idx) {
            self.memo_bytes
                .fetch_sub(old.data.len(), Ordering::Relaxed);
        }
        if bytes <= self.memo_byte_budget {
            cache.insert(frame_idx, frame);
            self.memo_bytes.fetch_add(bytes, Ordering::Relaxed);
        }
        while cache.len() > self.cache_size
            || self.memo_bytes.load(Ordering::Relaxed) > self.memo_byte_budget
        {
            let Some(min_key) = cache.keys().min().copied() else {
                break;
            };
            if let Some(old) = cache.remove(&min_key) {
                self.memo_bytes
                    .fetch_sub(old.data.len(), Ordering::Relaxed);
            }
        }
        self.memo_accounting
            .set(self.memo_bytes.load(Ordering::Relaxed) as u64);
    }

    /// True when the live child can serve `target_ms` without restarting:
    /// sequential next frames, same-frame tolerance, and forward jumps inside
    /// the decode-and-discard window. Anything else (idle, backward, far
    /// forward) needs a fresh child positioned at the request.
    /// Coverage from the shared handle alone (no `state` lock needed): the
    /// peek path and the primer use this after cloning the `Arc`, so neither
    /// ever holds the provider-level lock across anything slow.
    ///
    /// The child's FIRST frame is its seek position — it can never produce
    /// anything earlier. That lower bound is enforced here (see
    /// [`Shared::first_pts_ms`]): without it a child seeked one frame ahead
    /// claimed to cover the frame the renderer was asking for, so the
    /// warmer never repositioned it and the frame never arrived.
    pub(crate) fn shared_covers(shared: &Shared, target_ms: f64, frame_duration_ms: f64) -> bool {
        let served = *shared.last_served_ms.lock().unwrap();
        let diff = target_ms - served;
        if diff < -frame_duration_ms * 1.5
            || diff > frame_duration_ms * WINDOW_ADVANCE_MAX_FRAMES as f64
        {
            return false;
        }
        // The child can only ever produce frames at or after its seek
        // position. Half a frame of slack absorbs the seek's own rounding.
        target_ms >= shared.first_pts_ms - frame_duration_ms * 0.5
    }

    /// Stall predicate for the wait episode: the child pushed nothing since
    /// `last_progress`. Pure so the cutoff wiring is unit-testable without
    /// spawning ffmpeg.
    pub(crate) fn arrival_stalled(
        last_progress: std::time::Instant,
        now: std::time::Instant,
    ) -> bool {
        now.duration_since(last_progress) > NO_ARRIVAL_CUTOFF
    }
}
