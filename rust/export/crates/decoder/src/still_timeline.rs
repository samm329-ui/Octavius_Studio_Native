//! Cancellation lifecycle timestamps for private one-shot still decoding.
//!
//! Additive and opt-in: `run_ffmpeg_bounded` / `kill_child_tree` write into the
//! thread-local slot only while a still-acquisition decode is in flight. All
//! other ffmpeg users see an empty slot and pay one `RefCell` borrow.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Instant;
use std::time::{SystemTime, UNIX_EPOCH};

fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

/// Lifecycle timestamps of one cancelled/killed ffmpeg child. Zero means "not
/// observed" (e.g. a decode that completed normally without cancellation).
#[derive(Debug, Default)]
pub struct DecodeTimeline {
    pub cancel_observed_us: AtomicU64,
    pub child_terminated_us: AtomicU64,
    pub child_reaped_us: AtomicU64,
    diagnostic_start: Option<Instant>,
    diagnostic_stages: Mutex<Vec<DecodeStage>>,
}

/// Optional, bounded timings for a single production still acquisition.
#[derive(Debug, Clone)]
pub struct DecodeStage {
    pub stage: &'static str,
    pub elapsed_us: u64,
    pub detail: Option<String>,
}

impl DecodeTimeline {
    pub fn diagnostics_enabled(&self) -> bool {
        self.diagnostic_start.is_some()
    }

    pub fn with_diagnostics() -> Self {
        Self { diagnostic_start: Some(Instant::now()), ..Self::default() }
    }

    pub fn mark(&self, stage: &'static str, detail: impl FnOnce() -> Option<String>) {
        let Some(start) = self.diagnostic_start else { return };
        let mut stages = self.diagnostic_stages.lock().unwrap_or_else(|p| p.into_inner());
        // Polling can revisit the same reusable window many times. Preserve
        // space for the terminal frame/queue markers in the bounded trace.
        if stage == "window_reuse" && stages.last().is_some_and(|s| s.stage == stage) {
            return;
        }
        if stages.len() < 32 {
            stages.push(DecodeStage { stage, elapsed_us: start.elapsed().as_micros() as u64, detail: detail() });
        }
    }

    pub fn diagnostic_stages(&self) -> Vec<DecodeStage> {
        self.diagnostic_stages.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn cancel_observed_us(&self) -> u64 {
        self.cancel_observed_us.load(Ordering::Relaxed)
    }
    pub fn child_terminated_us(&self) -> u64 {
        self.child_terminated_us.load(Ordering::Relaxed)
    }
    pub fn child_reaped_us(&self) -> u64 {
        self.child_reaped_us.load(Ordering::Relaxed)
    }
}

thread_local! {
    static CURRENT_TIMELINE: RefCell<Option<Arc<DecodeTimeline>>> = const { RefCell::new(None) };
}

/// RAII scope: installs `timeline` for the current thread for the duration of
/// the decode and ALWAYS clears it, including on panic/unwind.
pub struct TimelineScope {
    _private: (),
}

impl Drop for TimelineScope {
    fn drop(&mut self) {
        CURRENT_TIMELINE.with(|slot| {
            slot.borrow_mut().take();
        });
    }
}

/// Install a timeline for the current thread. The returned guard must be kept
/// alive for the whole decode; nested scopes are not supported (asserted).
pub fn install_timeline(timeline: Arc<DecodeTimeline>) -> TimelineScope {
    CURRENT_TIMELINE.with(|slot| {
        assert!(
            slot.borrow().is_none(),
            "nested still decode timelines are not supported"
        );
        *slot.borrow_mut() = Some(timeline);
    });
    TimelineScope { _private: () }
}

/// Record the instant the cancel flag was observed by the ffmpeg poll loop.
pub(crate) fn note_cancel_observed() {
    CURRENT_TIMELINE.with(|slot| {
        if let Some(t) = slot.borrow().as_ref() {
            t.cancel_observed_us.store(now_us(), Ordering::Relaxed);
        }
    });
}

/// Record child termination (kill issued) and reaping (`wait` completed).
pub(crate) fn note_child_killed_and_reaped() {
    let t = now_us();
    CURRENT_TIMELINE.with(|slot| {
        if let Some(tl) = slot.borrow().as_ref() {
            tl.child_terminated_us.store(t, Ordering::Relaxed);
            tl.child_reaped_us.store(t, Ordering::Relaxed);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_stages_are_opt_in_and_bounded() {
        let off = DecodeTimeline::default();
        off.mark("ignored", || panic!("disabled detail must not be evaluated"));
        assert!(off.diagnostic_stages().is_empty());
        let on = DecodeTimeline::with_diagnostics();
        for _ in 0..40 { on.mark("seek", || Some("original error".into())); }
        let stages = on.diagnostic_stages();
        assert_eq!(stages.len(), 32);
        assert_eq!(stages[0].detail.as_deref(), Some("original error"));
        assert!(stages.windows(2).all(|w| w[0].elapsed_us <= w[1].elapsed_us));
    }

    #[test]
    fn timeline_scope_records_cancel_and_reap_without_leaking() {
        let tl = Arc::new(DecodeTimeline::default());
        {
            let _scope = install_timeline(Arc::clone(&tl));
            note_cancel_observed();
            note_child_killed_and_reaped();
            assert!(tl.cancel_observed_us() > 0);
            assert!(tl.child_terminated_us() > 0);
            assert!(tl.child_reaped_us() > 0);
        }
        // Scope dropped: a later event must not write the retired timeline.
        let before = tl.child_reaped_us();
        note_child_killed_and_reaped();
        assert_eq!(tl.child_reaped_us(), before, "thread-local must be cleared");
    }
}
