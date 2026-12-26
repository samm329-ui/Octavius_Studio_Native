//! Bounded single-producer/single-consumer ring of interleaved stereo `f32`
//! PCM used between the session render worker (producer) and the output
//! callback / device-free pull (consumer).
//!
//! Design contract (Batch 2B Stage B):
//! * Preallocated storage, atomic monotonic frame counters. No allocation
//!   after construction.
//! * Interleaved stereo `f32` (L,R,L,R,…), one "frame" per counter tick.
//! * The producer NEVER overwrites unread frames — it writes at most the
//!   currently-free capacity and reports what it could not fit. Backpressure
//!   is therefore explicit and the consumer never waits for the producer.
//! * Indices wrap with modulo; counters never wrap (u64 frames at 48 kHz ⇒
//!   ~12 million years of playback).
//! * Internal storage uses `AtomicU32` bit patterns (`f32::to_bits` /
//!   `from_bits`) so both sides can share `&self` without `unsafe` and without
//!   any blocking lock. On x86 these are plain `mov` loads/stores.
//! * Slot stability: a slot is only read after the producer releases it
//!   (`write` store) and only recycled after the consumer releases it
//!   (`read` store); producer and consumer touch disjoint index ranges, so
//!   there is no data race by construction. The consumer is additionally
//!   single-threaded per session (guarded by `SharedIo::consumer_busy`).
//! * Generation flushes (seek / stop / live-parameter fallback switch) call
//!   [`PcmRing::flush`], which drops all queued frames by setting
//!   `read := write`. The consumer additionally discards its whole fill on a
//!   generation change, so no stale frame can reach the device.

use std::sync::atomic::{AtomicU64, AtomicU32, Ordering};

/// Immutable snapshot of the ring's observable counters for diagnostics.
#[derive(Debug, Clone, Copy)]
pub struct RingStats {
    pub capacity_frames: u64,
    pub occupancy_frames: u64,
    pub high_water_frames: u64,
    pub underrun_frames: u64,
    pub blocks_produced: u64,
    pub producer_frames_total: u64,
    pub consumer_frames_total: u64,
}

pub struct PcmRing {
    /// Interleaved stereo samples, `capacity_frames * 2` entries, as raw f32 bits.
    buf: Box<[AtomicU32]>,
    /// Source-frame advance (fixed point ×256) of each output frame.
    /// Published with the samples so rate changes cannot reinterpret queued audio.
    rates: Box<[AtomicU32]>,
    capacity_frames: u64,
    /// Monotonic count of frames consumed (consumer-side).
    read: AtomicU64,
    /// Monotonic count of frames produced (producer-side).
    write: AtomicU64,
    /// Peak occupancy ever observed, in frames.
    high_water: AtomicU64,
    /// Frames the consumer had to fill with silence because the ring was empty.
    underrun_frames: AtomicU64,
    /// Completed blocks written by the producer (BLOCK-sized writes counted here).
    blocks_produced: AtomicU64,
}

impl PcmRing {
    /// Allocate a ring able to hold `capacity_frames` stereo frames.
    pub fn new(capacity_frames: usize) -> Self {
        let cap = capacity_frames.max(2) as u64;
        let mut buf = Vec::with_capacity(cap as usize * 2);
        buf.resize_with(cap as usize * 2, || AtomicU32::new(0));
        Self {
            buf: buf.into_boxed_slice(),
            rates: (0..cap).map(|_| AtomicU32::new(256)).collect(),
            capacity_frames: cap,
            read: AtomicU64::new(0),
            write: AtomicU64::new(0),
            high_water: AtomicU64::new(0),
            underrun_frames: AtomicU64::new(0),
            blocks_produced: AtomicU64::new(0),
        }
    }

    pub fn capacity_frames(&self) -> usize {
        self.capacity_frames as usize
    }

    pub fn allocated_bytes(&self) -> u64 {
        ((self.buf.len() + self.rates.len()) * std::mem::size_of::<AtomicU32>()) as u64
    }

    /// Frames currently queued (producer − consumer). Monotonic counters make
    /// this exact; it can transiently under/overflow only in the presence of
    /// a consumer/producer logic bug, never as a wrapped counter.
    pub fn occupancy_frames(&self) -> u64 {
        let w = self.write.load(Ordering::Acquire);
        let r = self.read.load(Ordering::Acquire);
        w.saturating_sub(r)
    }

    /// Frames free for the producer.
    pub fn available_write_frames(&self) -> u64 {
        self.capacity_frames - self.occupancy_frames()
    }

    /// Peak occupancy observed so far.
    pub fn high_water_frames(&self) -> u64 {
        self.high_water.load(Ordering::Acquire)
    }

    /// Frames zero-filled by the consumer due to starvation.
    pub fn underrun_frames(&self) -> u64 {
        self.underrun_frames.load(Ordering::Acquire)
    }

    /// Add to the underrun counter (consumer calls once per starved frame).
    pub fn add_underrun(&self, frames: u64) {
        if frames > 0 {
            self.underrun_frames.fetch_add(frames, Ordering::Relaxed);
        }
    }

    /// Producer: write up to `pcm.len() / 2` complete stereo frames. Returns
    /// the number of frames actually written. Never writes into occupied
    /// space; callers must pre-check `available_write_frames` for a whole block.
    pub fn write_block(&self, pcm: &[f32]) -> usize {
        self.write_block_at_rate(pcm, 256)
    }

    pub fn write_block_at_rate(&self, pcm: &[f32], rate_x256: u64) -> usize {
        debug_assert!(pcm.len() % 2 == 0, "interleaved stereo input");
        let want = (pcm.len() / 2) as u64;
        if want == 0 {
            return 0;
        }
        let space = self.available_write_frames();
        let n = want.min(space);
        let w = self.write.load(Ordering::Acquire);
        let cap = self.capacity_frames;
        for k in 0..n {
            let idx = ((w + k) % cap) as usize * 2;
            self.buf[idx].store(pcm[k as usize * 2].to_bits(), Ordering::Relaxed);
            self.buf[idx + 1].store(pcm[k as usize * 2 + 1].to_bits(), Ordering::Relaxed);
            self.rates[((w + k) % cap) as usize].store(rate_x256.clamp(1, u32::MAX as u64) as u32, Ordering::Relaxed);
        }
        self.write.store(w + n, Ordering::Release);
        self.update_high_water(self.occupancy_frames());
        if n == want {
            self.blocks_produced.fetch_add(1, Ordering::Relaxed);
        }
        n as usize
    }

    /// Consumer: pop one stereo frame. Returns `false` when the ring is empty.
    /// Callers (single consumer) handle the empty case by zero-filling the
    /// remainder of the device buffer and calling [`PcmRing::add_underrun`].
    pub fn read_frame(&self) -> Option<[f32; 2]> {
        self.read_frame_with_rate().map(|(frame, _)| frame)
    }

    pub fn read_frame_with_rate(&self) -> Option<([f32; 2], u64)> {
        let r = self.read.load(Ordering::Acquire);
        let w = self.write.load(Ordering::Acquire);
        if r >= w {
            return None;
        }
        let idx = (r % self.capacity_frames) as usize * 2;
        let l = f32::from_bits(self.buf[idx].load(Ordering::Acquire));
        let rr = f32::from_bits(self.buf[idx + 1].load(Ordering::Acquire));
        let rate = self.rates[(r % self.capacity_frames) as usize].load(Ordering::Relaxed) as u64;
        self.read.store(r + 1, Ordering::Release);
        Some(([l, rr], rate))
    }

    /// Inspect the next frame while the single consumer owns the ring.
    pub(crate) fn peek_frame_at(&self, offset: usize) -> Option<[f32; 2]> {
        let r = self.read.load(Ordering::Acquire);
        let frame = r.saturating_add(offset as u64);
        if frame >= self.write.load(Ordering::Acquire) {
            return None;
        }
        let idx = (frame % self.capacity_frames) as usize * 2;
        Some([
            f32::from_bits(self.buf[idx].load(Ordering::Relaxed)),
            f32::from_bits(self.buf[idx + 1].load(Ordering::Relaxed)),
        ])
    }

    /// Non-destructive tap reader (Phase 5): peeks up to `count` most recent
    /// stereo frames written by the producer without consuming them or taking locks.
    /// Returns the number of frames actually read into `(out_l, out_r)`.
    pub fn peek_recent(&self, count: usize, out_l: &mut [f32], out_r: &mut [f32]) -> usize {
        let w = self.write.load(Ordering::Acquire);
        let r = self.read.load(Ordering::Acquire);
        let queued = w.saturating_sub(r).min(self.capacity_frames);
        let n = (count as u64)
            .min(queued)
            .min(out_l.len() as u64)
            .min(out_r.len() as u64) as usize;
        if n == 0 {
            return 0;
        }
        let start_frame = w - n as u64;
        let cap = self.capacity_frames;
        for i in 0..n {
            let idx = ((start_frame + i as u64) % cap) as usize * 2;
            out_l[i] = f32::from_bits(self.buf[idx].load(Ordering::Relaxed));
            out_r[i] = f32::from_bits(self.buf[idx + 1].load(Ordering::Relaxed));
        }
        n
    }

    /// Producer/control: drop every queued frame. Used on generation changes
    /// (seek, stop, parameter-fallback switch) together with the consumer's
    /// generation check — belt and braces against stale audio reaching the
    /// device. Safe against a racing consumer: monotonic counters keep every
    /// slot access in-range, and the consumer discards its whole fill on a
    /// generation change anyway.
    pub fn flush(&self) {
        let w = self.write.load(Ordering::Acquire);
        self.read.store(w, Ordering::Release);
    }

    fn update_high_water(&self, occ: u64) {
        let mut cur = self.high_water.load(Ordering::Relaxed);
        while occ > cur {
            match self.high_water.compare_exchange_weak(
                cur,
                occ,
                Ordering::AcqRel,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn stats(&self) -> RingStats {
        RingStats {
            capacity_frames: self.capacity_frames,
            occupancy_frames: self.occupancy_frames(),
            high_water_frames: self.high_water_frames(),
            underrun_frames: self.underrun_frames(),
            blocks_produced: self.blocks_produced.load(Ordering::Acquire),
            producer_frames_total: self.write.load(Ordering::Acquire),
            consumer_frames_total: self.read.load(Ordering::Acquire),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_stamps_survive_a_change_and_wrap() {
        let ring = PcmRing::new(3);
        assert_eq!(ring.write_block_at_rate(&[1.0, 1.0, 2.0, 2.0], 128), 2);
        assert_eq!(ring.read_frame_with_rate(), Some(([1.0, 1.0], 128)));
        assert_eq!(ring.write_block_at_rate(&[3.0, 3.0, 4.0, 4.0], 512), 2);
        assert_eq!(ring.read_frame_with_rate(), Some(([2.0, 2.0], 128)));
        assert_eq!(ring.read_frame_with_rate(), Some(([3.0, 3.0], 512)));
        assert_eq!(ring.read_frame_with_rate(), Some(([4.0, 4.0], 512)));
    }

    fn frame(n: u32) -> [f32; 2] {
        [n as f32, -(n as f32)]
    }

    #[test]
    fn wraparound_and_partial_reads_are_correct() {
        let ring = PcmRing::new(4); // tiny capacity to force wrapping
        // Fill 3 frames.
        let pcm: Vec<f32> = [1, 2, 3].iter().flat_map(|&n| [n as f32, -(n as f32)]).collect();
        assert_eq!(ring.write_block(&pcm), 3);
        // Read 2 (wrap leaves 2 free).
        assert_eq!(ring.read_frame(), Some(frame(1)));
        assert_eq!(ring.read_frame(), Some(frame(2)));
        // Write 3 more — the write pointer wraps around the end of storage.
        let pcm: Vec<f32> = [4, 5, 6].iter().flat_map(|&n| [n as f32, -(n as f32)]).collect();
        assert_eq!(ring.write_block(&pcm), 3);
        assert_eq!(ring.read_frame(), Some(frame(3)));
        assert_eq!(ring.read_frame(), Some(frame(4)));
        assert_eq!(ring.read_frame(), Some(frame(5)));
        assert_eq!(ring.read_frame(), Some(frame(6)));
        assert_eq!(ring.read_frame(), None);
    }

    #[test]
    fn full_ring_never_overwrites_unread_frames() {
        let ring = PcmRing::new(2);
        let pcm: Vec<f32> = [10, 20, 30, 40].iter().flat_map(|&n| [n as f32, -(n as f32)]).collect();
        // Only 2 fit.
        assert_eq!(ring.write_block(&pcm), 2);
        assert_eq!(ring.occupancy_frames(), 2);
        // Again: nothing fits, original payload untouched.
        assert_eq!(ring.write_block(&pcm), 0);
        assert_eq!(ring.read_frame(), Some(frame(10)));
        assert_eq!(ring.read_frame(), Some(frame(20)));
        assert_eq!(ring.read_frame(), None);
    }

    #[test]
    fn empty_ring_returns_none_and_underruns_account() {
        let ring = PcmRing::new(8);
        assert_eq!(ring.read_frame(), None);
        ring.add_underrun(3);
        ring.add_underrun(0);
        assert_eq!(ring.underrun_frames(), 3);
    }

    #[test]
    fn peek_recent_reads_latest_frames_without_consuming() {
        let ring = PcmRing::new(8);
        let pcm: Vec<f32> = [1, 2, 3, 4]
            .iter()
            .flat_map(|&n| [n as f32, -(n as f32)])
            .collect();
        assert_eq!(ring.write_block(&pcm), 4);
        assert_eq!(ring.occupancy_frames(), 4);

        let mut out_l = vec![0.0; 2];
        let mut out_r = vec![0.0; 2];
        // Peek the 2 most recent frames (3 and 4)
        let peeked = ring.peek_recent(2, &mut out_l, &mut out_r);
        assert_eq!(peeked, 2);
        assert_eq!(out_l, vec![3.0, 4.0]);
        assert_eq!(out_r, vec![-3.0, -4.0]);

        // Verify occupancy and read pointer are completely untouched
        assert_eq!(ring.occupancy_frames(), 4);
        assert_eq!(ring.read_frame(), Some(frame(1)));
        assert_eq!(ring.read_frame(), Some(frame(2)));
        assert_eq!(ring.read_frame(), Some(frame(3)));
        assert_eq!(ring.read_frame(), Some(frame(4)));
        assert_eq!(ring.read_frame(), None);
    }

    #[test]
    fn stats_track_occupancy_and_high_water() {
        let ring = PcmRing::new(4);
        assert_eq!(ring.stats().capacity_frames, 4);
        let pcm: Vec<f32> = [1, 2, 3].iter().flat_map(|&n| [n as f32, -(n as f32)]).collect();
        ring.write_block(&pcm);
        let s = ring.stats();
        assert_eq!(s.occupancy_frames, 3);
        assert_eq!(s.high_water_frames, 3);
        assert_eq!(s.blocks_produced, 1);
        assert_eq!(s.producer_frames_total, 3);
        assert_eq!(s.consumer_frames_total, 0);
    }

    #[test]
    fn flush_drops_queued_frames_without_touching_producer() {
        let ring = PcmRing::new(8);
        let pcm: Vec<f32> = [7, 8].iter().flat_map(|&n| [n as f32, -(n as f32)]).collect();
        ring.write_block(&pcm);
        assert_eq!(ring.occupancy_frames(), 2);
        ring.flush();
        assert_eq!(ring.occupancy_frames(), 0);
        assert_eq!(ring.read_frame(), None);
        // Producer can immediately reuse the whole capacity.
        let pcm: Vec<f32> = [9, 10, 11, 12].iter().flat_map(|&n| [n as f32, -(n as f32)]).collect();
        assert_eq!(ring.write_block(&pcm), 4);
    }

    #[test]
    fn block_sized_writes_at_capacity_boundary() {
        let ring = PcmRing::new(6);
        // Exactly fill.
        let pcm: Vec<f32> = (1..=6).flat_map(|n| [n as f32, -(n as f32)]).collect();
        assert_eq!(ring.write_block(&pcm), 6);
        assert_eq!(ring.available_write_frames(), 0);
        // Read all, verify order.
        for n in 1..=6 {
            assert_eq!(ring.read_frame(), Some(frame(n)));
        }
    }
}
