//! Bounded, generation-safe still acquisition (v13 Phase 4).
//!
//! One dedicated consumer, at most ONE blocking decode in flight, bounded
//! queue with newest-wins admission. Shared lookup is strictly non-blocking
//! (`try_get_frame_for`); the only blocking path is a private cancellable
//! one-shot provider. Cancellation sets ONLY the private child's flag.

use super::still_acquisition_types::*;
use ner_decoder::DecodeTimeline;
use parking_lot::{Condvar, Mutex};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

/// A caller's handle to one submitted still request.
pub struct StillTicket {
    pub request_id: u64,
    pub cancel: Arc<std::sync::atomic::AtomicBool>,
    completion: Arc<StillCompletion>,
}
impl StillTicket {
    pub fn wait(self, executor: &StillExecutor, deadline: Instant) -> std::result::Result<ner_decoder::VideoFrame, StillError> {
        self.wait_detailed(executor, deadline, None).0
    }

    /// Wait for the RGBA8 transport outcome, preserving the decoder cause.
    pub fn wait_detailed(
        self,
        executor: &StillExecutor,
        deadline: Instant,
        extra_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    ) -> (
        std::result::Result<ner_decoder::VideoFrame, StillError>,
        Option<String>,
    ) {
        match executor.wait_outcome(self.request_id, self.cancel, self.completion.clone(), deadline, extra_cancel) {
            (Ok(StillOutcome::Frame(frame)), cause) => (Ok(frame), cause),
            (Ok(StillOutcome::Canonical(_)), cause) => (Err(StillError::DecodeFailed), cause),
            (Err(e), cause) => (Err(e), cause),
        }
    }

    /// Wait for the canonical outcome, preserving the decoder cause.
    pub fn wait_canonical_detailed(
        self,
        executor: &StillExecutor,
        deadline: Instant,
        extra_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    ) -> (
        std::result::Result<ner_decoder::CanonicalFrame, StillError>,
        Option<String>,
    ) {
        match executor.wait_outcome(self.request_id, self.cancel, self.completion.clone(), deadline, extra_cancel) {
            (Ok(StillOutcome::Canonical(frame)), cause) => (Ok(frame), cause),
            (Ok(StillOutcome::Frame(_)), cause) => (Err(StillError::InvalidCanonicalFrame), cause),
            (Err(e), cause) => (Err(e), cause),
        }
    }
}

/// Classify a decoder error into the still error taxonomy, preserving the
/// cause string separately for the caller's diagnostics (WP3.2).
fn classify_still_error(err: &anyhow::Error, cancelled: bool) -> StillError {
    let msg = format!("{err:#}");
    if msg.contains("unsupported precision") || msg.contains("no qualified canonical") {
        StillError::UnsupportedPrecision
    } else if msg.contains("InvalidCanonicalFrame") {
        StillError::InvalidCanonicalFrame
    } else if msg.contains("timed out") {
        StillError::Timeout
    } else if cancelled {
        StillError::Cancelled
    } else {
        StillError::DecodeFailed
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerStatus { Ready, Busy, Quarantined }

struct Queued {
    req: StillRequest,
    completion: Arc<StillCompletion>,
}
struct State {
    pending: VecDeque<Queued>,
    inflight: Option<Queued>,
    newest: StillIdentity,
    status: WorkerStatus,
    /// Set when quarantined: the current worker MUST retire after its decode,
    /// never be reused, regardless of what the decode returns.
    retire: bool,
    shutdown: bool,
    live_underrun: bool,
    cancel_requested_us: u64,
    timeline: CancellationTimeline,
    /// Bounded history of timelines for actually-cancelled requests.
    cancelled_timelines: VecDeque<CancellationTimeline>,
}
struct Inner {
    state: Mutex<State>,
    wake: Condvar,
    decode: Box<dyn StillDecode>,
    counters: StillCounters,
    cancel_bound: std::time::Duration,
}

/// Bounded single-flight still executor.
pub struct StillExecutor {
    inner: Arc<Inner>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl StillExecutor {
    pub fn new(decode: Box<dyn StillDecode>) -> Self {
        Self::with_cancel_bound(decode, CANCEL_TO_RELEASE_BOUND)
    }

    /// Test/configurable cancellation-to-release bound. Production uses
    /// `CANCEL_TO_RELEASE_BOUND`; short bounds make the quarantine path
    /// deterministically testable without a multi-second wall wait.
    pub fn with_cancel_bound(decode: Box<dyn StillDecode>, cancel_bound: std::time::Duration) -> Self {
        let inner = Arc::new(Inner {
            state: Mutex::new(State {
                pending: VecDeque::new(), inflight: None,
                newest: StillIdentity {
                    request_id: 0, generation: 0, revision: 0,
                    provider_key: String::new(), source_ref: ner_protocol::perf::StillSourceRef::default(),
                },
                status: WorkerStatus::Ready, retire: false, shutdown: false, live_underrun: false,
                cancel_requested_us: 0, timeline: CancellationTimeline::default(),
                cancelled_timelines: VecDeque::with_capacity(16),
            }),
            wake: Condvar::new(), decode, counters: StillCounters::default(), cancel_bound,
        });
        let worker = Self::spawn_worker(Arc::clone(&inner));
        Self { inner, worker: Mutex::new(Some(worker)) }
    }

    fn spawn_worker(inner: Arc<Inner>) -> JoinHandle<()> {
        std::thread::Builder::new()
            .name("still-acquisition".into())
            .spawn(move || Self::worker_loop(inner))
            .expect("still worker spawn")
    }

    fn worker_loop(inner: Arc<Inner>) {
        loop {
            let queued = {
                let mut s = inner.state.lock();
                loop {
                    if s.shutdown { return; }
                    if s.live_underrun {
                        inner.counters.add(StillCounter::ParkedForLive);
                        inner.wake.wait(&mut s);
                        continue;
                    }
                    if let Some(q) = s.pending.pop_front() { break q; }
                    inner.wake.wait(&mut s);
                }
            };
            let mut s = inner.state.lock();
            s.inflight = Some(Queued { req: queued.req.clone(), completion: Arc::clone(&queued.completion) });
            s.status = WorkerStatus::Busy;
            // Reset the whole interval table per request: a prior cancellation
            // must never appear on a fresh request's timeline.
            s.timeline = CancellationTimeline { next_request_start_us: now_us(), ..Default::default() };
            let req = queued.req;
            let completion = queued.completion;
            drop(s);

            req.diagnostic("decoder_start", || serde_json::Value::Null);
            let timeline = Arc::new(if crate::preview_production_diag::enabled() {
                DecodeTimeline::with_diagnostics()
            } else { DecodeTimeline::default() });
            // A panicking decoder must not kill the single worker and strand
            // all future stills as Busy forever.
            let canonical_req = req.canonical;
            let decode_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if canonical_req {
                    inner
                        .decode
                        .decode_canonical(&req, Arc::clone(&timeline))
                        .map(StillOutcome::Canonical)
                } else {
                    inner
                        .decode
                        .decode(&req, Arc::clone(&timeline))
                        .map(StillOutcome::Frame)
                }
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("still decoder panicked")));

            let mut s = inner.state.lock();
            // Layer-4 publication gate: strict EPOCH equality (generation,
            // revision, request_id). A single still render may acquire several
            // dependencies (multi-clip composition) under one epoch; they share
            // the epoch and must not reject one another. provider_key/source_ref
            // stay in StillIdentity for asset invalidation via epoch changes and
            // for diagnostics. Supersession is across epochs only.
            let publish = s.newest.generation == req.generation
                && s.newest.revision == req.revision
                && s.newest.request_id == req.request_id;
            // REUSABLE: the completed frame still satisfies the CURRENT
            // request when only the epoch moved but the cursor+source time did
            // not. Discarding it as Stale throws away exactly the pixels the
            // current request wants. (Register F5.)
            let reusable = s.newest.provider_key == req.provider_key
                && s.newest.source_ref == req.source_ref;
            req.diagnostic("decoder_end", || {
                let (pts, synthetic) = match &decode_result {
                    Ok(StillOutcome::Frame(f)) => (Some(f.pts_ms), Some(f.synthetic)),
                    _ => (None, None),
                };
                let error = decode_result.as_ref().err().map(|e| format!("{e:#}"));
                let stages: Vec<_> = timeline.diagnostic_stages().iter().map(|s|
                    serde_json::json!({"stage":s.stage,"elapsed_us":s.elapsed_us,"detail":s.detail})
                ).collect();
                serde_json::json!({"pts_ms":pts,"synthetic":synthetic,"original_error":error,
                    "epoch_current":publish,"same_target_reusable":reusable,
                    "stages_from_decoder_start":stages})
            });
            let (result, cause) = match decode_result {
                Ok(outcome) if publish || reusable => {
                    inner.counters.add(StillCounter::Delivered);
                    super::still_acquisition_types::STILL_GLOBAL_DELIVERED.fetch_add(1, Ordering::Relaxed);
                    (Ok(outcome), None)
                }
                Ok(_) => {
                    inner.counters.add(StillCounter::RejectedStale);
                    (Err(StillError::Stale), None)
                }
                Err(e) => {
                    let cancelled = req.cancel.load(Ordering::Acquire);
                    let classified = classify_still_error(&e, cancelled);
                    match classified {
                        StillError::Cancelled => inner.counters.add(StillCounter::CancelledInflight),
                        StillError::Timeout => inner.counters.add(StillCounter::TimedOut),
                        StillError::UnsupportedPrecision | StillError::InvalidCanonicalFrame => {
                            inner.counters.add(StillCounter::DecodeFailed)
                        }
                        _ => inner.counters.add(StillCounter::DecodeFailed),
                    }
                    (Err(classified), Some(format!("{e:#}")))
                }
            };
            s.timeline.cancel_observed_us = timeline.cancel_observed_us();
            s.timeline.child_terminated_us = timeline.child_terminated_us();
            s.timeline.child_reaped_us = timeline.child_reaped_us();
            if s.cancel_requested_us != 0 {
                s.timeline.worker_released_us = now_us();
                let finished = s.timeline;
                if s.cancelled_timelines.len() == 16 { s.cancelled_timelines.pop_front(); }
                s.cancelled_timelines.push_back(finished);
                publish_cancel_to_perf(finished);
            }
            s.inflight = None;
            completion.set_with_cause(result, cause);
            // A quarantined worker MUST retire; never flip back to Ready and
            // process another decode while its old child may still be active.
            if s.retire {
                return;
            }
            s.status = WorkerStatus::Ready;
            s.cancel_requested_us = 0;
        }
    }

    /// Admit a request. Never blocks on the worker. Newest-wins on full.
    /// After [`Self::shutdown`] every request is rejected immediately.
    pub fn submit(&self, req: StillRequest) -> StillTicket {
        req.diagnostic("still_submit", || serde_json::Value::Null);
        if self.inner.state.lock().shutdown {
            self.inner.counters.add(StillCounter::Unavailable);
            let completion = Arc::new(StillCompletion::new());
            completion.set(Err(StillError::Cancelled));
            return StillTicket {
                request_id: req.request_id,
                cancel: Arc::clone(&req.cancel),
                completion,
            };
        }
        // T7: a quarantined worker used to retire permanently because nothing
        // in production called `recover()`. Restart it as soon as the old
        // thread has confirmed finished; otherwise every later still stays
        // Busy forever.
        let quarantined = self.inner.state.lock().status == WorkerStatus::Quarantined;
        if quarantined {
            let _ = self.recover();
        }
        let identity = req.identity();
        let request_id = req.request_id;
        let cancel = Arc::clone(&req.cancel);
        let completion = Arc::new(StillCompletion::new());
        let mut s = self.inner.state.lock();
        self.inner.counters.add(StillCounter::Submitted);

        s.pending.retain(|q| {
            if is_older(&q.req.identity(), &identity) {
                q.req.cancel.store(true, Ordering::Release);
                q.completion.set(Err(StillError::Cancelled));
                self.inner.counters.add(StillCounter::CancelledPending);
                false
            } else { true }
        });
        if let Some(inf) = s.inflight.as_ref() {
            // Cancel the in-flight decode only when it is genuinely OBSOLETE.
            // A newer request for the SAME cursor+source time is REUSABLE: it
            // will be served by exactly this decode, so cancelling it kills the
            // work the current request needs. (Register F5.)
            if is_older(&inf.req.identity(), &identity) && !same_decode_target(&inf.req, &req) {
                inf.req.diagnostic("cancel_requested", || serde_json::json!({"reason":"newer_different_target"}));
                inf.req.cancel.store(true, Ordering::Release);
                s.cancel_requested_us = now_us();
                s.timeline.cancel_requested_us = s.cancel_requested_us;
            }
        }
        if s.pending.len() >= STILL_QUEUE_CAPACITY {
            if s.pending.iter().all(|q| !is_older(&q.req.identity(), &identity)) {
                // Admission refused because nothing here is superseded by this
                // request: that is UNAVAILABLE, not CANCELLED. Classifying it
                // as Cancelled hid a capacity refusal inside the cancellation
                // bucket. (Register F5: distinguishable outcomes.)
                self.inner.counters.add(StillCounter::Unavailable);
                completion.set(Err(StillError::Unavailable));
                return StillTicket { request_id, cancel, completion };
            }
            let dropped = s.pending.pop_front().expect("full queue");
            dropped.req.cancel.store(true, Ordering::Release);
            dropped.completion.set(Err(StillError::Cancelled));
            self.inner.counters.add(StillCounter::CancelledPending);
        }
        s.pending.push_back(Queued { req, completion: Arc::clone(&completion) });
        self.inner.counters.set_max(StillCounter::PeakPending, s.pending.len() as u64);
        if is_newer(&identity, &s.newest) { s.newest = identity; }
        drop(s);
        self.inner.wake.notify_all();
        StillTicket { request_id, cancel, completion }
    }

    /// Wait for a submitted still. Bounded; quarantines an overdue worker.
    /// `extra_cancel` is the render job's scheduler token (WP4.1): when the
    /// scheduler supersedes this render, the wait wakes promptly, cancels
    /// the private decode, and returns `Cancelled` instead of riding out
    /// the full ticket deadline. Polled in short slices only when present.
    pub fn wait_outcome(
        &self,
        request_id: u64,
        cancel: Arc<std::sync::atomic::AtomicBool>,
        completion: Arc<StillCompletion>,
        deadline: Instant,
        extra_cancel: Option<Arc<std::sync::atomic::AtomicBool>>,
    ) -> (
        std::result::Result<StillOutcome, StillError>,
        Option<String>,
    ) {
        loop {
            if let Some(r) = completion.result.lock().take() {
                let cause = completion.cause.lock().take();
                return (r, cause);
            }
            if let Some(extra) = &extra_cancel {
                if extra.load(Ordering::Acquire) {
                    // Scheduler superseded this render: stop the private
                    // decode now. The worker observes the flag (2 ms GStreamer
                    // poll / ffmpeg kill) and completes into a drained slot.
                    cancel.store(true, Ordering::Release);
                    return (Err(StillError::Cancelled), None);
                }
            }
            let now = Instant::now();
            if now >= deadline {
                // A caller that gave up must stop its own decode rather than
                // monopolise the single worker for the full ladder budget.
                cancel.store(true, Ordering::Release);
                {
                    let mut s = self.inner.state.lock();
                    let inflight_is_mine = s.inflight.as_ref()
                        .is_some_and(|q| q.req.request_id == request_id);
                    if inflight_is_mine && s.cancel_requested_us == 0 {
                        s.cancel_requested_us = now_us();
                        s.timeline.cancel_requested_us = s.cancel_requested_us;
                    }
                }
                self.quarantine_if_overdue();
                self.inner.counters.add(StillCounter::TimedOut);
                return (Err(StillError::Timeout), None);
            }
            let slice = match &extra_cancel {
                Some(_) => std::time::Duration::from_millis(25).min(deadline.saturating_duration_since(now)),
                None => deadline.saturating_duration_since(now),
            };
            let mut guard = completion.result.lock();
            let _ = completion.cvar.wait_for(&mut guard, slice);
        }
    }

    fn quarantine_if_overdue(&self) {
        let mut s = self.inner.state.lock();
        let overdue = s.cancel_requested_us != 0
            && s.status == WorkerStatus::Busy
            && now_us().saturating_sub(s.cancel_requested_us) > self.inner.cancel_bound.as_micros() as u64;
        if overdue {
            s.status = WorkerStatus::Quarantined;
            s.retire = true;
            s.timeline.worker_quarantined_us = now_us();
            self.inner.counters.add(StillCounter::Quarantined);
            super::still_acquisition_types::STILL_GLOBAL_QUARANTINED.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Set/clear the live-underrun priority gate.
    pub fn set_live_underrun(&self, active: bool) {
        self.inner.state.lock().live_underrun = active;
        self.inner.wake.notify_all();
    }

    /// Recover a quarantined worker only after the old thread is confirmed
    /// finished (no child may still be active). Otherwise `Unavailable`.
    pub fn recover(&self) -> std::result::Result<(), StillError> {
        if self.inner.state.lock().status != WorkerStatus::Quarantined { return Ok(()); }
        let mut wh = self.worker.lock();
        if !wh.as_ref().is_some_and(|h| h.is_finished()) {
            self.inner.counters.add(StillCounter::Unavailable);
            return Err(StillError::Unavailable);
        }
        let old = wh.take().expect("quarantined worker handle");
        bounded_join(old);
        *wh = Some(Self::spawn_worker(Arc::clone(&self.inner)));
        let mut s = self.inner.state.lock();
        s.status = WorkerStatus::Ready;
        s.retire = false;
        Ok(())
    }

    pub fn counters(&self) -> StillSnapshot { self.inner.counters.snapshot() }
    pub fn last_timeline(&self) -> CancellationTimeline { self.inner.state.lock().timeline }
    /// Bounded history of cancellation interval tables (newest last).
    pub fn cancelled_timelines(&self) -> Vec<CancellationTimeline> {
        self.inner.state.lock().cancelled_timelines.iter().copied().collect()
    }
    pub fn worker_status(&self) -> WorkerStatus { self.inner.state.lock().status }

    /// Close admission, cancel queued/in-flight stills, wake the worker and
    /// join it within `timeout`. Returns the surviving worker label when the
    /// deadline expires; the handle is retained for a later retry.
    pub fn shutdown(&self, timeout: std::time::Duration) -> Vec<&'static str> {
        {
            let mut s = self.inner.state.lock();
            s.shutdown = true;
            while let Some(q) = s.pending.pop_front() {
                q.req.cancel.store(true, Ordering::Release);
                q.completion.set(Err(StillError::Cancelled));
                self.inner.counters.add(StillCounter::CancelledPending);
            }
            if let Some(inf) = s.inflight.as_ref() {
                inf.req.cancel.store(true, Ordering::Release);
            }
        }
        self.inner.wake.notify_all();
        let Some(handle) = self.worker.lock().take() else {
            return Vec::new();
        };
        let deadline = Instant::now() + timeout;
        loop {
            if handle.is_finished() {
                let _ = handle.join();
                return Vec::new();
            }
            if Instant::now() >= deadline {
                *self.worker.lock() = Some(handle);
                return vec!["still-acquisition"];
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

impl Drop for StillExecutor {
    fn drop(&mut self) {
        let survivors = self.shutdown(JOIN_BUDGET);
        if !survivors.is_empty() {
            tracing::warn!(
                target: "lifecycle",
                survivors = ?survivors,
                "StillExecutor dropped with a surviving worker"
            );
        }
    }
}

#[cfg(test)]
mod shutdown_tests {
    use super::*;

    struct IdleDecode;

    impl StillDecode for IdleDecode {
        fn decode(
            &self,
            _req: &StillRequest,
            _timeline: Arc<DecodeTimeline>,
        ) -> anyhow::Result<ner_decoder::VideoFrame> {
            anyhow::bail!("idle worker must not decode")
        }
    }

    struct UnusedProvider;

    impl ner_decoder::FrameProvider for UnusedProvider {
        fn dimensions(&self) -> (u32, u32) {
            (1, 1)
        }

        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
            anyhow::bail!("shutdown admission must not reach the provider")
        }
    }

    fn request() -> StillRequest {
        let provider: Arc<dyn ner_decoder::FrameProvider> = Arc::new(UnusedProvider);
        StillRequest {
            diagnostic_id: 0,
            parent_render_request_id: None,
            request_id: 1,
            generation: 1,
            revision: 0,
            provider_key: "clip".to_string(),
            source_ref: ner_protocol::perf::StillSourceRef::from_source_ms(0.0),
            source_ms: 0.0,
            quality: crate::preview_loop::StillQuality::Delivered,
            canonical: false,
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            correlation: crate::preview_diag::Correlation::new(1, 0, 1, 0, 0.0),
            provider,
        }
    }

    #[test]
    fn diagnostic_identity_keeps_parent_and_still_sequences_distinct() {
        let mut req = request();
        req.diagnostic_id = 13;
        req.parent_render_request_id = Some(77);
        let fields = req.diagnostic_fields(serde_json::Value::Null);
        assert_eq!(fields["parent_render_request_id"], 77);
        assert_eq!(fields["still_request_id"], 1);
        assert_eq!(fields["acquisition_id"], 13);
        assert_eq!(fields["generation"], 1);
    }

    #[test]
    fn shutdown_closes_admission_and_is_idempotent() {
        let executor = StillExecutor::new(Box::new(IdleDecode));
        assert!(executor
            .shutdown(std::time::Duration::from_secs(2))
            .is_empty());
        assert!(executor.worker.lock().is_none());
        let ticket = executor.submit(request());
        let outcome = ticket.wait(
            &executor,
            Instant::now() + std::time::Duration::from_millis(500),
        );
        assert!(matches!(outcome, Err(StillError::Cancelled)));
        assert!(
            executor
                .shutdown(std::time::Duration::from_secs(2))
                .is_empty(),
            "repeated shutdown is safe"
        );
    }
}
