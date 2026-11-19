//! Bounded, correlated decoder measurements (Stage C).
//!
//! Extends the one shared [`crate::perf`] schema with decoder request →
//! returned-frame samples. Both the `ner-decoder` crate (spawn site, buffer
//! coverage, prime/fetch) and `octavius-playback` (PTS mapping, returned dims)
//! already depend on `ner-protocol`, so there is still exactly ONE registry and
//! one sample definition. No second diagnostics architecture.
//!
//! Cost: the ring is gated by `perf().is_enabled()` — when sampling is off the
//! hot path reads one relaxed atomic and returns. Lifetime counters are
//! relaxed atomic bumps at sites that already know the fact.

use std::sync::atomic::AtomicU64;

use serde::{Deserialize, Serialize};

/// Fixed capacity of the decoder-sample ring (oldest overwritten).
pub const DECODE_RING_CAPACITY: usize = 1024;

// v13 Phase 1 vocabulary lives in its own module so this file stays <=320 lines.
pub use crate::perf_decoder_attribution::{
    DecoderOpenKind, DecoderPts, PtsPrecision, RespawnCause, StillSourceRef,
};

/// One decoder observation. `event_kind` is `"spawn"`, `"request"` or
/// `"peek"`. Fields that do not apply to an event are `0`/`false`/empty —
/// never a sentinel — so a report can be read without special cases.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecodeSample {
    pub at_ms: u64,
    pub event_kind: String,
    pub provider_key: String,
    // ---- time mapping (request) ----
    pub timeline_ms: f64,
    pub display_from_ms: f64,
    pub trim_from_ms: f64,
    pub source_ms: f64,
    // ---- PTS (peek / request) ----
    pub requested_pts_ms: f64,
    pub returned_pts_ms: f64,
    pub first_pts_ms: f64,
    pub buffer_earliest_ms: f64,
    pub buffer_latest_ms: f64,
    /// latest − earliest, in milliseconds. The direct measure of how much
    /// source time the decoder buffer actually covers.
    pub buffer_coverage_ms: f64,
    pub buffer_depth: u32,
    pub pushed: u64,
    pub served: u64,
    // ---- dimensions ----
    pub source_w: u32,
    pub source_h: u32,
    /// FFmpeg output dimensions RECORDED AT THE SPAWN SITE from the typed
    /// config — never inferred from source metadata.
    pub spawn_w: u32,
    pub spawn_h: u32,
    /// max_edge from the typed `PreviewDecodeConfig` at the spawn site.
    pub max_edge: u32,
    /// Returned-frame dimensions recorded INDEPENDENTLY from the delivered
    /// `VideoFrame`, not from config or source metadata.
    pub returned_w: u32,
    pub returned_h: u32,
    pub returned_bytes: u64,
    // ---- outcomes ----
    pub hit: bool,
    pub miss_reason: String,
    pub prime_us: u64,
    pub fetch_us: u64,
    pub stall_count: u64,
    pub restart_count: u64,
    pub fallback_count: u64,
    pub requested_fps: f64,
    pub seek_ms: f64,
    // ---- v13 Phase 1: additive restart-attribution fields ----
    /// Whether this spawn was the first window or a replacement, with cause.
    /// `None` for older samples and for non-spawn events.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decoder_open_kind: Option<DecoderOpenKind>,
    #[serde(default)]
    pub target_project_timeline_us: i64,
    #[serde(default)]
    pub target_source_media_us: i64,
    /// Always `None` today: no raw decoder PTS reaches the sample (v13 §Phase 1).
    #[serde(default)]
    pub decoder_pts: Option<DecoderPts>,
    #[serde(default)]
    pub pts_precision: PtsPrecision,
    /// Honest name for the value historically stored in `requested_pts_ms`
    /// (source-media time). Deprecated alias retained for old readers.
    #[serde(default)]
    pub requested_source_ms: f64,
    /// Honest name for the value historically stored in `first_pts_ms`
    /// (stream seek position in source-media time).
    #[serde(default)]
    pub stream_seek_source_ms: f64,
}

impl Default for DecodeSample {
    fn default() -> Self {
        Self {
            at_ms: 0,
            event_kind: String::new(),
            provider_key: String::new(),
            timeline_ms: 0.0,
            display_from_ms: 0.0,
            trim_from_ms: 0.0,
            source_ms: 0.0,
            requested_pts_ms: 0.0,
            returned_pts_ms: 0.0,
            first_pts_ms: 0.0,
            buffer_earliest_ms: 0.0,
            buffer_latest_ms: 0.0,
            buffer_coverage_ms: 0.0,
            buffer_depth: 0,
            pushed: 0,
            served: 0,
            source_w: 0,
            source_h: 0,
            spawn_w: 0,
            spawn_h: 0,
            max_edge: 0,
            returned_w: 0,
            returned_h: 0,
            returned_bytes: 0,
            hit: false,
            miss_reason: String::new(),
            prime_us: 0,
            fetch_us: 0,
            stall_count: 0,
            restart_count: 0,
            fallback_count: 0,
            requested_fps: 0.0,
            seek_ms: 0.0,
            decoder_open_kind: None,
            target_project_timeline_us: 0,
            target_source_media_us: 0,
            decoder_pts: None,
            pts_precision: PtsPrecision::RoundedMsOrSynthetic,
            requested_source_ms: 0.0,
            stream_seek_source_ms: 0.0,
        }
    }
}

/// Bounded overwrite-oldest ring of decode samples.
#[derive(Debug)]
pub struct DecodeRing {
    buf: Vec<DecodeSample>,
    cursor: usize,
    written: u64,
}

impl Default for DecodeRing {
    fn default() -> Self {
        Self::new()
    }
}

impl DecodeRing {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(DECODE_RING_CAPACITY),
            cursor: 0,
            written: 0,
        }
    }

    pub fn push(&mut self, sample: DecodeSample) {
        self.written += 1;
        if self.buf.len() < DECODE_RING_CAPACITY {
            self.buf.push(sample);
            self.cursor = self.buf.len() % DECODE_RING_CAPACITY;
        } else {
            self.buf[self.cursor] = sample;
            self.cursor = (self.cursor + 1) % DECODE_RING_CAPACITY;
        }
    }

    pub fn snapshot(&self) -> Vec<DecodeSample> {
        if self.buf.len() < DECODE_RING_CAPACITY {
            return self.buf.clone();
        }
        let mut out = Vec::with_capacity(self.buf.len());
        out.extend_from_slice(&self.buf[self.cursor..]);
        out.extend_from_slice(&self.buf[..self.cursor]);
        out
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.cursor = 0;
        self.written = 0;
    }

    pub fn written(&self) -> u64 {
        self.written
    }
}

/// Lifetime decode counters. Relaxed atomic bumps at known facts.
#[derive(Debug, Default)]
pub struct DecodeCounters {
    pub spawns: AtomicU64,
    pub hits: AtomicU64,
    pub misses: AtomicU64,
    pub stall_count: AtomicU64,
    pub fallback_count: AtomicU64,
    pub miss_dead_tail: AtomicU64,
    pub miss_not_covering: AtomicU64,
    pub miss_buffer_empty: AtomicU64,
    pub prime_total_us: AtomicU64,
    pub fetch_total_us: AtomicU64,
    // ---- v13 Phase 1: additive restart-cause counters ----
    pub open_initial: AtomicU64,
    pub respawn_requested_seek: AtomicU64,
    pub respawn_buffer_starved: AtomicU64,
    pub respawn_stale_window: AtomicU64,
    pub respawn_dead_process: AtomicU64,
}

/// Plain-values snapshot of the decode counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecodeCounterSnapshot {
    pub spawns: u64,
    pub hits: u64,
    pub misses: u64,
    pub stall_count: u64,
    pub fallback_count: u64,
    pub miss_dead_tail: u64,
    pub miss_not_covering: u64,
    pub miss_buffer_empty: u64,
    pub prime_total_us: u64,
    pub fetch_total_us: u64,
    // ---- v13 Phase 1: additive restart-cause counters ----
    pub open_initial: u64,
    pub respawn_requested_seek: u64,
    pub respawn_buffer_starved: u64,
    pub respawn_stale_window: u64,
    pub respawn_dead_process: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_ring_is_bounded_and_keeps_the_newest() {
        let mut ring = DecodeRing::new();
        for i in 0..(DECODE_RING_CAPACITY as u64 + 9) {
            ring.push(DecodeSample {
                provider_key: i.to_string(),
                ..Default::default()
            });
        }
        let snap = ring.snapshot();
        assert_eq!(snap.len(), DECODE_RING_CAPACITY);
        assert_eq!(snap[0].provider_key, "9");
        assert_eq!(ring.written(), DECODE_RING_CAPACITY as u64 + 9);
    }

    #[test]
    fn phase1_attribution_fields_round_trip_without_inventing_precision() {
        let mut sample = DecodeSample {
            event_kind: "spawn".into(),
            decoder_open_kind: Some(DecoderOpenKind::Respawn(
                RespawnCause::BufferStarved {
                    silent_us: 752_000,
                    underruns: 34,
                    coverage_us: 320_000,
                },
            )),
            target_project_timeline_us: 10_000_000,
            target_source_media_us: 40_000_000,
            requested_source_ms: 40_000.0,
            stream_seek_source_ms: 40_000.0,
            ..Default::default()
        };
        // No raw PTS is available today: never claim precision that was not measured.
        assert_eq!(sample.decoder_pts, None);
        assert_eq!(sample.pts_precision, PtsPrecision::RoundedMsOrSynthetic);
        let json = serde_json::to_string(&sample).expect("serialize sample");
        let back: DecodeSample = serde_json::from_str(&json).expect("deserialize sample");
        assert_eq!(back, sample);
        assert_eq!(StillSourceRef::default().frame_index, -1);
    }

    #[test]
    fn older_serialized_sample_without_attribution_fields_deserializes() {
        let mut value = serde_json::to_value(DecodeSample::default()).expect("to value");
        let obj = value.as_object_mut().expect("object");
        for key in [
            "decoder_open_kind",
            "target_project_timeline_us",
            "target_source_media_us",
            "decoder_pts",
            "pts_precision",
            "requested_source_ms",
            "stream_seek_source_ms",
        ] {
            obj.remove(key);
        }
        let old: DecodeSample = serde_json::from_value(value).expect("old sample deserializes");
        assert_eq!(old.decoder_open_kind, None);
        assert_eq!(old.pts_precision, PtsPrecision::RoundedMsOrSynthetic);
        assert_eq!(old.target_source_media_us, 0);
    }

    #[test]
    fn source_ref_keeps_project_and_source_domains_separate() {
        let r = StillSourceRef::from_source_ms(40_000.0);
        assert_eq!(r.source_media_us, 40_000_000);
        assert_eq!(r.project_timeline_us, 0, "decoder must not invent project time");
        assert_eq!(r.frame_index, -1, "no source frame id from fps");
    }
}
