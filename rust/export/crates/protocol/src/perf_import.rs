//! Bounded, correlated measurements for media ingestion (Stage A).
//!
//! This extends the one shared performance schema in [`crate::perf`] with the
//! import path, which happens before any preview frame exists and therefore
//! cannot be expressed as a [`crate::perf::FrameSample`]. It lives in the same
//! crate so there is still exactly ONE definition of a performance sample and
//! ONE bounded registry (`perf()`) that owns the ring and counters.
//!
//! Cost: recording one import is a single bounded-ring push (imports are
//! low-frequency), and the counters are relaxed atomic bumps at sites that
//! already know the fact. When the ring is disabled the hot path is one
//! relaxed atomic read. Nothing in this module gates, retries or alters the
//! import algorithm — it is purely observational.

use std::sync::atomic::AtomicU64;

use serde::{Deserialize, Serialize};

/// Fixed capacity of the import-sample ring. Oldest samples are overwritten.
pub const IMPORT_RING_CAPACITY: usize = 512;

/// Deduplication outcome of one ingest, as a stable wire code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DedupeResult {
    /// First import of these bytes: no stored copy existed.
    Miss,
    /// Identical bytes already stored at the content-addressed name.
    Hit,
    /// A truncated/mismatched stored copy was found and re-staged.
    Restaged,
}

impl Default for DedupeResult {
    fn default() -> Self {
        Self::Miss
    }
}

impl DedupeResult {
    pub fn code(self) -> u8 {
        match self {
            Self::Miss => 0,
            Self::Hit => 1,
            Self::Restaged => 2,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Miss => "miss",
            Self::Hit => "hit",
            Self::Restaged => "restaged",
        }
    }
}

/// One import job's measured stages, in microseconds unless noted.
///
/// Every field is a measurement, never an estimate. Queue waiting time is
/// kept SEPARATE from processing time: a job that waited 15 s and processed
/// 5 s is a different problem from one that processed 20 s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportSample {
    /// Monotonic ms since the diagnostics epoch.
    pub at_ms: u64,
    /// Monotonic id of this import request, for correlation across stages.
    pub request_id: u64,
    pub dedupe_result: DedupeResult,
    /// True when another media job was queued or active during this import.
    pub under_contention: bool,
    /// Source file size in bytes.
    pub bytes: u64,
    /// Time from command start to acquiring the global `import_slot`.
    pub slot_wait_us: u64,
    /// Single SHA-256 source-hash pass.
    pub hash_us: u64,
    /// `fs::copy` into content-addressed storage (zero on a dedupe hit).
    pub copy_us: u64,
    /// ffprobe metadata extraction.
    pub probe_us: u64,
    /// Project-store insertion / commit.
    pub commit_us: u64,
    /// Queue wait for a secondary media job (thumbnail/blob/audio), if any.
    pub media_job_wait_us: u64,
    /// Kind of secondary media job, when one was contending.
    pub media_job_kind: String,
    /// Whole import, command start to finish.
    pub total_us: u64,
}

impl Default for ImportSample {
    fn default() -> Self {
        Self {
            at_ms: 0,
            request_id: 0,
            dedupe_result: DedupeResult::default(),
            under_contention: false,
            bytes: 0,
            slot_wait_us: 0,
            hash_us: 0,
            copy_us: 0,
            probe_us: 0,
            commit_us: 0,
            media_job_wait_us: 0,
            media_job_kind: String::new(),
            total_us: 0,
        }
    }
}

/// Bounded overwrite-oldest ring of import samples.
#[derive(Debug)]
pub struct ImportRing {
    buf: Vec<ImportSample>,
    cursor: usize,
    written: u64,
}

impl Default for ImportRing {
    fn default() -> Self {
        Self::new()
    }
}

impl ImportRing {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(IMPORT_RING_CAPACITY),
            cursor: 0,
            written: 0,
        }
    }

    pub fn push(&mut self, sample: ImportSample) {
        self.written += 1;
        if self.buf.len() < IMPORT_RING_CAPACITY {
            self.buf.push(sample);
            self.cursor = self.buf.len() % IMPORT_RING_CAPACITY;
        } else {
            self.buf[self.cursor] = sample;
            self.cursor = (self.cursor + 1) % IMPORT_RING_CAPACITY;
        }
    }

    pub fn snapshot(&self) -> Vec<ImportSample> {
        if self.buf.len() < IMPORT_RING_CAPACITY {
            return self.buf.clone();
        }
        let mut out = Vec::with_capacity(self.buf.len());
        out.extend_from_slice(&self.buf[self.cursor..]);
        out.extend_from_slice(&self.buf[..self.cursor]);
        out
    }

    pub fn written(&self) -> u64 {
        self.written
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.cursor = 0;
        self.written = 0;
    }
}

/// Lifetime import counters — relaxed atomic bumps at known facts.
#[derive(Debug, Default)]
pub struct ImportCounters {
    pub imports: AtomicU64,
    pub dedupe_hits: AtomicU64,
    pub dedupe_misses: AtomicU64,
    pub dedupe_restages: AtomicU64,
    pub under_contention: AtomicU64,
    pub bytes_ingested: AtomicU64,
    pub slot_wait_total_us: AtomicU64,
    pub hash_total_us: AtomicU64,
    pub copy_total_us: AtomicU64,
    pub probe_total_us: AtomicU64,
    pub commit_total_us: AtomicU64,
}

/// Plain-values snapshot of the import counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportCounterSnapshot {
    pub imports: u64,
    pub dedupe_hits: u64,
    pub dedupe_misses: u64,
    pub dedupe_restages: u64,
    pub under_contention: u64,
    pub bytes_ingested: u64,
    pub slot_wait_total_us: u64,
    pub hash_total_us: u64,
    pub copy_total_us: u64,
    pub probe_total_us: u64,
    pub commit_total_us: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_import_ring_is_bounded_and_keeps_the_newest() {
        let mut ring = ImportRing::new();
        for i in 0..(IMPORT_RING_CAPACITY as u64 + 7) {
            ring.push(ImportSample {
                request_id: i,
                ..Default::default()
            });
        }
        assert_eq!(ring.snapshot().len(), IMPORT_RING_CAPACITY);
        assert_eq!(ring.snapshot()[0].request_id, 7);
        assert_eq!(ring.written(), IMPORT_RING_CAPACITY as u64 + 7);
    }

    #[test]
    fn dedupe_results_have_stable_distinct_codes() {
        let codes = [
            DedupeResult::Miss.code(),
            DedupeResult::Hit.code(),
            DedupeResult::Restaged.code(),
        ];
        assert_eq!(codes, [0, 1, 2]);
        assert_eq!(DedupeResult::Hit.as_str(), "hit");
    }
}
