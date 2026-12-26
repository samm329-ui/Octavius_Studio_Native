//! Bounded history of device submissions. Writers hold the session's consumer
//! claim and clock sequence. Readers retry if that sequence changes.

use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const HISTORY: usize = 128;

struct Submission {
    source_start: AtomicU64,
    source_end: AtomicU64,
    frames: AtomicU64,
    callback_ns: AtomicU64,
    delay_frames: AtomicU64,
}

impl Submission {
    fn new() -> Self {
        Self {
            source_start: AtomicU64::new(0),
            source_end: AtomicU64::new(0),
            frames: AtomicU64::new(0),
            callback_ns: AtomicU64::new(0),
            delay_frames: AtomicU64::new(0),
        }
    }
}

pub(crate) struct DeviceClock {
    history: [Submission; HISTORY],
    written: AtomicUsize,
    count: AtomicUsize,
}

impl DeviceClock {
    pub(crate) fn new() -> Self {
        Self {
            history: std::array::from_fn(|_| Submission::new()),
            written: AtomicUsize::new(0),
            count: AtomicUsize::new(0),
        }
    }

    pub(crate) fn reset(&self) {
        self.count.store(0, Ordering::Relaxed);
        self.written.store(0, Ordering::Relaxed);
    }

    pub(crate) fn record(
        &self,
        source_start: u64,
        source_end: u64,
        frames: u64,
        callback_ns: u64,
        delay_frames: u64,
    ) {
        if frames == 0 {
            return;
        }
        let index = self.written.load(Ordering::Relaxed) % HISTORY;
        let slot = &self.history[index];
        slot.source_start.store(source_start, Ordering::Relaxed);
        slot.source_end.store(source_end, Ordering::Relaxed);
        slot.frames.store(frames, Ordering::Relaxed);
        slot.callback_ns.store(callback_ns, Ordering::Relaxed);
        slot.delay_frames.store(delay_frames, Ordering::Relaxed);
        self.written.store((index + 1) % HISTORY, Ordering::Relaxed);
        self.count.store(
            (self.count.load(Ordering::Relaxed) + 1).min(HISTORY),
            Ordering::Relaxed,
        );
    }

    /// Estimate presentation from the device's predicted first-frame time.
    /// A submission spanning a rate change is interpolated across its endpoints.
    pub(crate) fn estimate(&self, now_ns: u64, sample_rate: u32) -> Option<u64> {
        let count = self.count.load(Ordering::Relaxed).min(HISTORY);
        if count == 0 {
            return None;
        }
        let next = self.written.load(Ordering::Relaxed) % HISTORY;
        let latest = &self.history[(next + HISTORY - 1) % HISTORY];
        let elapsed = now_ns.saturating_sub(latest.callback_ns.load(Ordering::Relaxed));
        let elapsed_frames = ((elapsed as u128 * sample_rate as u128) / 1_000_000_000) as u64;
        let delay = latest.delay_frames.load(Ordering::Relaxed);
        let mut back = delay.saturating_sub(elapsed_frames);
        if elapsed_frames >= delay {
            let frames = latest.frames.load(Ordering::Relaxed);
            return Some(interpolate(
                latest,
                (elapsed_frames - delay).min(frames),
                frames,
            ));
        }
        for age in 1..count {
            let slot = &self.history[(next + HISTORY - 1 - age) % HISTORY];
            let frames = slot.frames.load(Ordering::Relaxed);
            if back <= frames {
                return Some(interpolate(slot, frames - back, frames));
            }
            back -= frames;
        }
        Some(
            self.history[(next + HISTORY - count) % HISTORY]
                .source_start
                .load(Ordering::Relaxed),
        )
    }
}

fn interpolate(slot: &Submission, offset: u64, frames: u64) -> u64 {
    let start = slot.source_start.load(Ordering::Relaxed);
    let end = slot.source_end.load(Ordering::Relaxed);
    start.saturating_add(
        ((end.saturating_sub(start) as u128 * offset as u128) / frames.max(1) as u128) as u64,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presentation_uses_submission_history_and_resets() {
        let clock = DeviceClock::new();
        assert_eq!(clock.estimate(0, 48_000), None);
        clock.record(0, 25_600, 100, 0, 0);
        clock.record(25_600, 76_800, 100, 10_000_000, 50);
        assert_eq!(clock.estimate(10_000_000, 48_000), Some(12_800));
        assert_eq!(clock.estimate(11_041_667, 48_000), Some(25_600));
        clock.reset();
        assert_eq!(clock.estimate(20_000_000, 48_000), None);
        clock.record(100_000, 125_600, 100, 20_000_000, 500);
        assert_eq!(clock.estimate(20_000_000, 48_000), Some(100_000));
    }
}
