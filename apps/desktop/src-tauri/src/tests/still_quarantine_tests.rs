//! Quarantine-and-recovery invariant tests for the Phase 4 still executor.
//!
//! When a still's decode exceeds the cancellation-to-release bound the worker
//! is quarantined: it is never reused while the old child may still be active,
//! and it is only replaced once that child has actually retired. These tests
//! drive that transition with deterministic synthetic decoders (no ffmpeg).

use crate::preview_diag::Correlation;
use crate::preview_loop::StillQuality;
use crate::state::still_acquisition::*;
use crate::state::{StillDecode, StillError, StillRequest};
use anyhow::Result;
use ner_decoder::{DecodeTimeline, FrameProvider, VideoFrame};
use ner_protocol::perf::StillSourceRef;
use parking_lot::{Condvar, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn frame(pts_ms: f64) -> VideoFrame {
    VideoFrame { width: 2, height: 2, data: vec![0u8; 16], pts_ms, synthetic: false }
}

struct TestProvider;
impl FrameProvider for TestProvider {
    fn dimensions(&self) -> (u32, u32) { (2, 2) }
    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> { Ok(frame(time_ms)) }
}

fn request(
    id: u64,
    gen: u64,
    rev: u64,
    key: &str,
    source_ms: f64,
    provider: Arc<dyn FrameProvider>,
) -> (StillRequest, Arc<AtomicBool>) {
    let cancel = Arc::new(AtomicBool::new(false));
    let r = StillRequest {
        diagnostic_id: 0,
        parent_render_request_id: None,
        request_id: id, generation: gen, revision: rev, provider_key: key.to_string(),
        source_ref: StillSourceRef::from_source_ms(source_ms), source_ms,
        quality: StillQuality::Delivered, canonical: false, cancel: Arc::clone(&cancel),
        correlation: Correlation::new(id, 0, gen, rev, source_ms),
        provider,
    };
    (r, cancel)
}

fn deadline(ms: u64) -> Instant { Instant::now() + Duration::from_millis(ms) }

// ── Delayed-termination child → Quarantined, no reuse, recovery gate ───────
#[test]
fn delayed_termination_quarantines_and_requires_reaping() {
    struct StuckDecode { started: Arc<(Mutex<bool>, Condvar)>, done: Arc<AtomicBool> }
    impl StillDecode for StuckDecode {
        fn decode(&self, r: &StillRequest, _t: Arc<DecodeTimeline>) -> Result<VideoFrame> {
            let (m, c) = (&self.started.0, &self.started.1);
            { let mut g = m.lock(); *g = true; c.notify_all(); }
            while !self.done.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(2));
            }
            let _ = r;
            Err(anyhow::anyhow!("eventually failed"))
        }
    }
    let started = Arc::new((Mutex::new(false), Condvar::new()));
    let done = Arc::new(AtomicBool::new(false));
    let ex = StillExecutor::with_cancel_bound(
        Box::new(StuckDecode { started: started.clone(), done: done.clone() }),
        Duration::from_millis(20),
    );
    let p: Arc<dyn FrameProvider> = Arc::new(TestProvider);
    let (a, _) = request(1, 1, 0, "clip", 5_000.0, p.clone());
    let (b, _) = request(2, 2, 0, "clip", 6_000.0, p);
    let _ta = ex.submit(a);
    { let mut g = started.0.lock(); while !*g { started.1.wait(&mut g); } }
    let _tb = ex.submit(b); // supersedes A: cancel flag set, worker stuck
    // The bounded wait triggers the real quarantine check once the short
    // cancellation-to-release bound is exceeded.
    let wait_deadline = Instant::now() + Duration::from_millis(150);
    let ticket = _tb;
    let _ = ticket.wait(&ex, wait_deadline);
    assert_eq!(ex.worker_status(), WorkerStatus::Quarantined);
    assert_eq!(ex.counters().quarantined, 1);
    assert!(ex.last_timeline().worker_quarantined_us > 0);
    // Recovery refused while the old child may still be active.
    assert!(matches!(ex.recover(), Err(StillError::Unavailable)));
    done.store(true, Ordering::Release);
    // After reaping, the original worker finishes and recovery restores it.
    let rec_deadline = Instant::now() + Duration::from_millis(500);
    while Instant::now() < rec_deadline {
        if ex.recover().is_ok() { break; }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(ex.worker_status(), WorkerStatus::Ready);
}

// ── T7: submit() restarts a quarantined worker once it has retired ─────────
#[test]
fn submit_recovers_a_quarantined_worker_without_an_explicit_recover() {
    // A decode that ignores cancellation and stays busy until released: this
    // is what forces the cancellation-to-release bound to be exceeded.
    struct GateDecode {
        started: Arc<(Mutex<bool>, Condvar)>,
        release: Arc<AtomicBool>,
    }
    impl StillDecode for GateDecode {
        fn decode(&self, req: &StillRequest, _t: Arc<DecodeTimeline>) -> Result<VideoFrame> {
            {
                let (m, c) = (&self.started.0, &self.started.1);
                let mut g = m.lock();
                *g = true;
                c.notify_all();
            }
            while !self.release.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(2));
            }
            Ok(frame(req.source_ms))
        }
    }

    let started = Arc::new((Mutex::new(false), Condvar::new()));
    let release = Arc::new(AtomicBool::new(false));
    let ex = StillExecutor::with_cancel_bound(
        Box::new(GateDecode { started: started.clone(), release: release.clone() }),
        Duration::from_millis(20),
    );
    let p: Arc<dyn FrameProvider> = Arc::new(TestProvider);

    // A must be IN FLIGHT (not merely pending) before B supersedes it, so the
    // supersession sets the overdue-cancellation clock.
    let ta = ex.submit(request(1, 1, 0, "clip", 5_000.0, p.clone()).0);
    {
        let mut g = started.0.lock();
        while !*g {
            started.1.wait(&mut g);
        }
    }
    let _tb = ex.submit(request(2, 2, 0, "clip", 6_000.0, p.clone()).0);
    // The bounded wait is what runs the overdue check and quarantines.
    let _ = ta.wait(&ex, Instant::now() + Duration::from_millis(150));
    assert_eq!(ex.worker_status(), WorkerStatus::Quarantined, "worker quarantined");

    // Let the stuck decode finish so the quarantined thread can retire. From
    // here on NOTHING calls `recover()` explicitly: `submit` must do it.
    release.store(true, Ordering::Release);

    // The worker retires asynchronously; retry submits (each newer than the
    // last) until one lands after retirement and auto-recovers the executor.
    let mut delivered = false;
    for attempt in 0..8u64 {
        let id = 3 + attempt;
        let gen = 3 + attempt;
        let ticket = ex.submit(request(id, gen, 0, "clip", 9_000.0, p.clone()).0);
        if ticket.wait(&ex, deadline(400)).is_ok() {
            delivered = true;
            break;
        }
    }
    assert!(delivered, "a later submit restarted the quarantined worker");
    assert_eq!(ex.worker_status(), WorkerStatus::Ready);
}
