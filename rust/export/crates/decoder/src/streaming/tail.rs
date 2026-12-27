use std::sync::atomic::Ordering;

use anyhow::Result;
use tracing::{debug, info, warn};

use crate::is_tail_zone;

use super::types::*;

impl StreamingVideoProvider {
    /// The media's REAL last frame (the last video packet's PTS), when the
    /// probe established it.
    ///
    /// This is the media's actual decoded frame range — the bound a request
    /// must be clamped to. The container's duration is NOT it: the container
    /// routinely overshoots the video stream's end (observed 9.11 s container
    /// vs 9.0757 s last packet, and a longer audio track makes the gap
    /// arbitrary).
    pub fn last_frame_pts_ms(&self) -> Option<f64> {
        self.last_pts_ms
    }

    /// How many ffmpeg seeks the PERSISTENT single-frame fallback spent on
    /// tail-zone requests.
    ///
    /// One per tail request is the target; two means the first seek landed in
    /// the container's dead zone and a second spawn had to step back to a
    /// frame that exists — the 341 ms / 449 ms media fetch that turned one
    /// transition frame into a 936 ms render.
    pub fn fallback_tail_attempts(&self) -> u64 {
        self.fallback
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .as_ref()
            .map(|provider| provider.tail_attempts())
            .unwrap_or(0)
    }

    /// Background priming for the live path (see
    /// [`FrameProvider::prime_for`]): runs on the warmer thread, which owns
    /// no frame budget. Two cases:
    ///
    /// * Dead tail: run end-of-stream discovery NOW and memoize the held
    ///   frame under the requested index, so the live peek serves it as a
    ///   cache HIT instead of missing every tail tick. Skips silently when
    ///   the index is already memoized (one discovery per index, not one per
    ///   warmer drain).
    /// * Live stream: ensure a covering child WITHOUT consuming anything —
    ///   no buffer pops, no drop-late, no waits. The reader fills the buffer
    ///   on its own; the live tick consumes in order.
    ///
    /// `consumer` names the clip the request belongs to. The consumer's own
    /// window is repositioned for it; another consumer's window is never
    /// touched (see [`Self::ensure_live_shared`]).
    pub(crate) fn prime_for_stream(&self, time_ms: f64, consumer: &str) {
        let tick = self.live_tick.load(Ordering::Relaxed);
        let target_ms = self.clamp_target(time_ms);
        if self.cache.lock().unwrap().contains_key(&(time_ms.to_bits() as i64)) {
            return;
        }
        let frame_duration_ms = self.frame_duration_ms();
        // Cooperative generation boundary: a superseded prime must not spawn
        // a replacement child after a seek/transition has already moved on.
        if self.cancel_requested() {
            return;
        }
        // A lag episode detected by the non-blocking peek means this
        // consumer's window is permanently behind the wall-clock playhead.
        // Coverage cannot see it (stale discards advance `last_served_ms`), so
        // bypass the coverage check and re-anchor THIS consumer's own window
        // off the render thread. Stale protection stays intact: the new child
        // starts exactly at the requested source time and serves only frames
        // inside the half-frame tolerance.
        if self.reanchor_lagging_window(time_ms, frame_duration_ms, consumer, tick) {
            return;
        }
        // Coverage is judged against the CONSUMER's own window when the
        // caller named one: another clip's window may sit at a different
        // source position, and "some window covers it" is not the same
        // answer as "MY window covers it".
        let covered = {
            let state = lock_state(&self.state, "prime_for.covered");
            match &*state {
                StreamState::Live(streams) => {
                    let owned_exists = !consumer.is_empty()
                        && streams.iter().any(|stream| stream.consumer == consumer);
                    streams.iter().any(|stream| {
                        if owned_exists && stream.consumer != consumer {
                            return false;
                        }
                        let dead = *stream.shared.dead.lock().unwrap();
                        let held_last = dead && self.last_pts_ms.is_some_and(|last| {
                            stream.shared.buf.lock().unwrap().front()
                                .is_some_and(|frame| frame.pts_ms + 0.001 >= last && frame.pts_ms <= target_ms + 0.000001)
                        });
                        (held_last || !dead) && Self::shared_covers(&stream.shared, target_ms, frame_duration_ms)
                    })
                }
                StreamState::Idle => false,
            }
        };
        if covered {
            return;
        }
        let prime_t0 = std::time::Instant::now();
        match self.ensure_live_shared(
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
        ) {
            Ok(_) => {
                info!(
                    target: "native_preview",
                    live_tick = tick,
                    requested_source_ms = time_ms,
                    target_ms = target_ms,
                    consumer = consumer,
                    prime_us = prime_t0.elapsed().as_micros() as u64,
                    restarts = self.stream_restarts(),
                    live_windows = self.live_window_count(),
                    "video.prime-stream-ready",
                );
                // Stage C: sampled prime latency and restart count.
                if ner_protocol::perf::perf().is_enabled() {
                    ner_protocol::perf::perf().record_decode(ner_protocol::perf::DecodeSample {
                        event_kind: "prime".to_string(),
                        provider_key: consumer.to_string(),
                        requested_pts_ms: time_ms,
                        prime_us: prime_t0.elapsed().as_micros() as u64,
                        restart_count: self.stream_restarts(),
                        at_ms: ner_protocol::perf::now_ms(),
                        ..Default::default()
                    });
                }
            }
            Err(e) => {
                warn!(
                    target: "native_preview",
                    live_tick = tick,
                    requested_source_ms = time_ms,
                    target_ms = target_ms,
                    consumer = consumer,
                    live_windows = self.live_window_count(),
                    capacity_deferrals = self.capacity_deferrals(),
                    recycled = self.recycled_windows(),
                    error = format!("{e:#}"),
                    "video.prime-stream-failed",
                );
            }
        }
    }

    /// Remember the proven end-of-stream floor on the PERSISTENT fallback.
    ///
    /// The one-shot leg is handed an already-clamped position, so it cannot
    /// see the container's overshoot and cannot prove the tail is dead. The
    /// streaming leg CAN see it (it knows the raw request), so it pushes the
    /// evidence down here — and every later tail request is then served from
    /// the held final frame with ZERO spawns.
    pub(crate) fn note_fallback_eos(&self, rescued_pts_ms: f64) {
        let fallback = self
            .fallback
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        if let Some(provider) = fallback {
            provider.note_eos_floor(rescued_pts_ms);
        }
    }

    /// Resolve a request in the source tail through the single-frame path.
    ///
    /// The tail frame is memoized under the REQUESTED index, so the next
    /// request for the same position is a cache hit — the tail is paid for
    /// once per provider, not once per frame.
    pub(crate) fn resolve_tail_frame(
        &self,
        requested_ms: f64,
        target_ms: f64,
        frame_idx: i64,
        tick: u64,
    ) -> Result<crate::VideoFrame> {
        let t0 = std::time::Instant::now();
        let outcome = self.single_frame_fallback(target_ms);
        match outcome {
            Ok(frame) => {
                // The dead-tail floor is judged against the RAW request, not
                // the clamped decode position: the clamp erased exactly the
                // overshoot that proves the tail is dead. The floor is what
                // lets every LATER tail request be served from the held frame
                // with zero spawns.
                if frame.pts_ms < requested_ms - self.frame_duration_ms() * 0.5
                    && requested_ms >= self.effective_duration_ms() - self.frame_duration_ms() * 7.0
                {
                    self.note_dead_tail(frame.pts_ms);
                    self.note_fallback_eos(frame.pts_ms);
                }
                self.remember_frame(frame_idx, &frame);
                info!(
                    target: "native_preview",
                    live_tick = tick,
                    frame_index = self.frame_index.load(Ordering::Relaxed),
                    requested_source_ms = requested_ms,
                    target_ms = target_ms,
                    served_pts_ms = frame.pts_ms,
                    tail_us = t0.elapsed().as_micros() as u64,
                    "video.tail-resolved-offline",
                );
                Ok(frame)
            }
            Err(e) => {
                warn!(
                    target: "native_preview",
                    live_tick = tick,
                    frame_index = self.frame_index.load(Ordering::Relaxed),
                    requested_source_ms = requested_ms,
                    target_ms = target_ms,
                    tail_us = t0.elapsed().as_micros() as u64,
                    error = format!("{e:#}"),
                    "video.tail-resolve-failed",
                );
                Err(e)
            }
        }
    }

    /// Decode the source TAIL off the render thread and memoize it.
    ///
    /// A tail request (at/after the container's last-decodable estimate) has
    /// no streaming answer: the child's first frame would be past the end of
    /// the stream, so ffmpeg returns zero bytes. The only way to get the
    /// frame is a one-shot decode through the proven single-frame path — and
    /// that path is EXPENSIVE (an ffmpeg spawn, plus the recovery ladder
    /// when the container's estimate overshoots the real last packet).
    ///
    /// Doing it here, on the warmer thread, moves the whole cost off the
    /// render thread: the frame is memoized under the requested index, and
    /// the render's next request is a CACHE HIT. The render thread never
    /// pays for the tail — which is what turned a transition's outgoing
    /// side into an 824 ms frame.
    pub(crate) fn prime_tail_frame(
        &self,
        requested_ms: f64,
        target_ms: f64,
        frame_idx: i64,
        consumer: &str,
        tick: u64,
    ) {
        if self.cache.lock().unwrap().contains_key(&frame_idx) {
            return;
        }
        let prime_t0 = std::time::Instant::now();
        match self.single_frame_fallback(target_ms) {
            Ok(frame) => {
                if frame.pts_ms < target_ms - self.frame_duration_ms() * 0.5
                    && target_ms >= self.effective_duration_ms() - self.frame_duration_ms() * 7.0
                {
                    self.note_dead_tail(frame.pts_ms);
                    self.note_fallback_eos(frame.pts_ms);
                }
                self.remember_frame(frame_idx, &frame);
                info!(
                    target: "native_preview",
                    live_tick = tick,
                    frame_index = self.frame_index.load(Ordering::Relaxed),
                    requested_source_ms = requested_ms,
                    target_ms = target_ms,
                    consumer = consumer,
                    served_pts_ms = frame.pts_ms,
                    prime_us = prime_t0.elapsed().as_micros() as u64,
                    "video.prime-tail-memoized",
                );
            }
            Err(e) => {
                debug!(
                    target: "native_preview",
                    live_tick = tick,
                    frame_index = self.frame_index.load(Ordering::Relaxed),
                    requested_source_ms = requested_ms,
                    target_ms = target_ms,
                    consumer = consumer,
                    error = format!("{e:#}"),
                    "video.prime-tail-failed",
                );
            }
        }
    }

    /// Known-dead tail read: the lowest source timestamp at/above which the
    /// ladder already failed outright (see `note_dead_tail`).
    pub(crate) fn dead_tail_from(&self) -> Option<f64> {
        *self
            .dead_tail_from_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Remember a genuinely dead tail: `rescued_pts_ms` is the older frame
    /// hold-last-frame fell back to, so the tail dies just after it. Folds
    /// with `min` — tails only shrink as more evidence arrives, never grow
    /// back over a transient.
    pub(crate) fn note_dead_tail(&self, rescued_pts_ms: f64) {
        let floor = rescued_pts_ms + self.frame_duration_ms();
        let mut slot = self
            .dead_tail_from_ms
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *slot = Some(slot.map_or(floor, |prev| prev.min(floor)));
    }

    /// Fallback target for a request the dead tail already covers: one frame
    /// earlier, where a real frame exists. Pure so the step-back is testable
    /// without spawning ffmpeg.
    pub(crate) fn dead_tail_step_back(&self, target_ms: f64) -> f64 {
        (target_ms - self.frame_duration_ms()).max(0.0)
    }

    /// Pure gate for the known-dead short-circuit in `get_frame`: a request
    /// at/above the memoized dead-tail floor skips the spawn+wait episode.
    /// Testable without media.
    pub(crate) fn tail_wait_skippable(&self, target_ms: f64) -> bool {
        self.dead_tail_from()
            .is_some_and(|dead_from| target_ms >= dead_from)
    }
}
