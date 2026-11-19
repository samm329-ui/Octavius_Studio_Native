//! Canonical preview-performance diagnostics.
//!
//! # Why this lives here
//!
//! Every engine crate already depends on `ner-protocol`
//! (`ner-gpu`, `ner-renderer`, `ner-decoder`, `ner-audio`, `ner-evaluation`),
//! and the desktop shell depends on the engine crates. Putting the schema here
//! means ONE definition of "a frame sample" is shared by the export engine,
//! the playback engine and the shell — no second diagnostics system, and no
//! per-crate copy of the same struct that can drift.
//!
//! # What it must answer
//!
//! 1. **Where is the frame budget being spent?** — every stage is timed in
//!    microseconds and reported with a median, p90, p95 and a max, plus the
//!    share of the 33.3 ms budget.
//! 2. **Which resources are growing or repeatedly allocated?** — the counter
//!    registry tracks decoder lifetime, cache hits/misses/evictions, render
//!    target allocations and bytes, so a leak shows up as a monotonic counter.
//! 3. **Is the bottleneck CPU, GPU, decoding, memory pressure or frame
//!    delivery?** — the totals name the dominant stage and classify it.
//! 4. **Which change would produce the largest measurable improvement?** —
//!    the stages are ranked by cost, so the biggest number is the biggest
//!    candidate.
//!
//! # Determinism
//!
//! Percentiles use the **nearest-rank** method on a sorted copy: for `n`
//! samples, the p-th percentile is the element at index
//! `ceil(p/100 * n) - 1`. No interpolation, no estimator choice, so the same
//! samples always produce the same numbers — which is what makes two runs
//! comparable.
//!
//! # Cost on the hot path
//!
//! Recording a frame is one `push` into a fixed-capacity ring: a bounds
//! check, a store, and a cursor bump. The ring never allocates after it is
//! full, and reading it never blocks the render thread (the ring is behind a
//! short mutex and the counters are atomics).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

// Import (Stage A) extends this same schema and the same `perf()` registry;
// re-exported here so consumers use one namespace (`ner_protocol::perf::*`).
pub use crate::perf_import::{
    DedupeResult, ImportCounterSnapshot, ImportCounters, ImportRing, ImportSample,
};
pub use crate::perf_decoder::{
    DecodeCounterSnapshot, DecodeCounters, DecodeRing, DecodeSample, DecoderOpenKind, DecoderPts,
    PtsPrecision, RespawnCause, StillSourceRef,
};
use crate::perf_import::IMPORT_RING_CAPACITY;
use crate::perf_decoder::DECODE_RING_CAPACITY;

/// Fixed capacity of the frame-sample ring. Oldest samples are overwritten;
/// the buffer never grows and never allocates after first fill.
pub const PERF_RING_CAPACITY: usize = 4096;

/// The frame budget a 30 fps preview must hold, in microseconds.
pub const DEFAULT_BUDGET_US: u64 = 33_333;

/// Every timed stage, in pipeline order.
///
/// This list is the ONE place a stage is named. The totals, the console
/// summary, the JSON report and the panel all read it, so a stage can never
/// be timed in one place and reported under another name.
pub const STAGES: [&str; 12] = [
    "snapshot",
    "evaluation",
    "decode",
    "effect",
    "transition",
    "composite",
    "grade",
    "readback",
    "scale",
    "png",
    "gpu_execute",
    "delivery",
];

/// The stage names that make up the "render" part of the budget (everything
/// that happens between the snapshot and the pixels leaving the renderer).
pub const RENDER_STAGES: [&str; 10] = [
    "snapshot",
    "evaluation",
    "decode",
    "effect",
    "transition",
    "composite",
    "grade",
    "readback",
    "scale",
    "png",
];

/// One frame's deterministic numbers.
///
/// Every field is a measurement, never an estimate. A field that does not
/// apply to a frame is `0` — never a sentinel — so a report can be summed and
/// compared without special cases.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct FrameSample {
    /// Monotonic ms since the diagnostics epoch.
    pub at_ms: u64,
    /// The timeline frame this sample is for.
    pub frame_index: u64,
    /// The transport sequence that requested it.
    pub transport_sequence: u64,
    /// The render generation (a newer generation supersedes an older one).
    pub generation: u64,
    /// The project revision the frame was built from.
    pub revision: u64,
    /// Media time requested, microseconds.
    pub time_us: i64,
    /// The raster the renderer worked at.
    pub raster_width: u32,
    pub raster_height: u32,
    /// The size the frame was presented at.
    pub out_width: u32,
    pub out_height: u32,

    // ── stage timings, microseconds ──────────────────────────────────────
    pub snapshot_us: u64,
    pub evaluation_us: u64,
    pub decode_us: u64,
    pub effect_us: u64,
    pub transition_us: u64,
    pub composite_us: u64,
    pub grade_us: u64,
    pub readback_us: u64,
    pub scale_us: u64,
    pub png_us: u64,
    pub gpu_execute_us: u64,
    /// Time from the worker taking the request to the pixels being handed to
    /// the sink (queue wait + render + publish).
    pub delivery_us: u64,
    /// Wall time for the whole frame, request to publish.
    pub total_us: u64,
    /// Time the request waited for the worker to pick it up.
    pub queue_us: u64,

    // ── what the frame was made of ───────────────────────────────────────
    /// Clips the evaluation considered visible.
    pub visible_clips: u32,
    /// Media nodes in the render graph.
    pub media_nodes: u32,
    /// Effect nodes in the render graph.
    pub effect_nodes: u32,
    /// Pipelines compiled for THIS frame (first use only).
    pub pipeline_builds: u32,
    /// Live decode underruns that frame suffered.
    pub underruns: u32,
    /// The frame was served from the pixel cache.
    pub cache_hit: bool,
    /// The frame missed the budget.
    pub deadline_miss: bool,
    /// The frame reached the sink and was presented.
    pub presented: bool,
    /// The frame was superseded before it could be presented.
    pub superseded: bool,

    // ── transition state ─────────────────────────────────────────────────
    pub transition_active: bool,
    /// 0..=1 progress through the transition.
    pub transition_progress_milli: u32,
    /// The outgoing side's local media time, ms.
    pub transition_out_local_ms: f64,
    /// The incoming side's local media time, ms.
    pub transition_in_local_ms: f64,

    // ── resource state at the time of the frame ──────────────────────────
    /// Decoder cursors currently open.
    pub decoders_live: u32,
    /// Cumulative decoder respawns.
    pub decoder_restarts: u64,
    /// Bytes handed to the sink for this frame.
    pub bytes_out: u64,
}

impl FrameSample {
    /// The measured time of one named stage.
    pub fn stage_us(&self, stage: &str) -> u64 {
        match stage {
            "snapshot" => self.snapshot_us,
            "evaluation" => self.evaluation_us,
            "decode" => self.decode_us,
            "effect" => self.effect_us,
            "transition" => self.transition_us,
            "composite" => self.composite_us,
            "grade" => self.grade_us,
            "readback" => self.readback_us,
            "scale" => self.scale_us,
            "png" => self.png_us,
            "gpu_execute" => self.gpu_execute_us,
            "delivery" => self.delivery_us,
            _ => 0,
        }
    }

    /// True when this frame missed the budget.
    pub fn missed(&self, budget_us: u64) -> bool {
        self.total_us > budget_us
    }
}

/// The percentile summary of one stage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageStats {
    pub count: u64,
    pub median_us: u64,
    pub p90_us: u64,
    pub p95_us: u64,
    pub max_us: u64,
    pub mean_us: u64,
    /// The median as a fraction of the frame budget (0..=1, may exceed 1).
    pub share_of_budget_milli: u32,
    /// The median as a fraction of the median total frame time (0..=1).
    pub share_of_frame_milli: u32,
}

/// The nearest-rank percentile of an already-sorted slice.
///
/// `index = ceil(p / 100 * n) - 1`, clamped to the slice. Deterministic and
/// interpolation-free, so two runs over the same samples always agree.
pub fn nearest_rank(sorted: &[u64], percentile: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let n = sorted.len() as f64;
    let rank = (percentile / 100.0 * n).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

/// Build the stats for one stage from the samples that measured it.
pub fn stage_stats(samples: &[FrameSample], stage: &str, budget_us: u64) -> StageStats {
    let mut values: Vec<u64> = samples.iter().map(|s| s.stage_us(stage)).collect();
    values.sort_unstable();
    if values.is_empty() {
        return StageStats::default();
    }
    let median_us = nearest_rank(&values, 50.0);
    let sum: u128 = values.iter().map(|v| *v as u128).sum();
    let mean_us = (sum / values.len() as u128) as u64;

    // The frame-time denominator is the median TOTAL, so "share of frame" says
    // "what fraction of a typical frame is this stage".
    let mut totals: Vec<u64> = samples.iter().map(|s| s.total_us).collect();
    totals.sort_unstable();
    let median_total = nearest_rank(&totals, 50.0).max(1);

    StageStats {
        count: values.len() as u64,
        median_us,
        p90_us: nearest_rank(&values, 90.0),
        p95_us: nearest_rank(&values, 95.0),
        max_us: *values.last().unwrap_or(&0),
        mean_us,
        share_of_budget_milli: ((median_us as u128 * 1000) / budget_us.max(1) as u128) as u32,
        share_of_frame_milli: ((median_us as u128 * 1000) / median_total as u128) as u32,
    }
}

/// The resource-lifecycle counters.
///
/// Every counter is monotonic except `*_live`, which is a level. A leak shows
/// up as a `live` counter that only goes up, and as an allocation counter
/// that grows with the frame count.
#[derive(Debug, Default)]
pub struct PerfCounters {
    pub decoders_live: AtomicU64,
    pub decoder_opens: AtomicU64,
    pub decoder_closes: AtomicU64,
    pub decoder_restarts: AtomicU64,
    pub decoder_frames_delivered: AtomicU64,
    pub decoder_bytes_delivered: AtomicU64,
    /// Requests DEFERRED because the decoder's source-window pool was full.
    ///
    /// A non-zero count is the capacity diagnosis: the project asked for
    /// more concurrent source windows than one cursor can serve. It is the
    /// counter that turns "the transition's incoming side had no frame" from
    /// an inference into a measurement.
    pub decoder_capacity_deferrals: AtomicU64,
    /// Windows RECYCLED to rescue a request the full pool could not serve.
    ///
    /// A recycle is only ever applied to a window nobody has read since it
    /// was opened, so it can never move a cursor another clip is reading.
    /// `deferrals` climbing while `recycles` stays flat means the pool is
    /// full of windows that ARE being read — a real contention, not a leak.
    pub decoder_window_recycles: AtomicU64,
    /// The highest number of concurrent source windows ever open on one
    /// provider. The pool is bounded per provider; this says how close to
    /// the bound the project actually ran.
    pub decoder_peak_windows: AtomicU64,

    pub cache_hits: AtomicU64,
    pub cache_misses: AtomicU64,
    pub cache_evictions: AtomicU64,
    pub cache_bytes: AtomicU64,

    pub render_target_allocations: AtomicU64,
    pub render_target_live: AtomicU64,
    pub render_target_bytes: AtomicU64,
    pub texture_allocations: AtomicU64,
    pub texture_live: AtomicU64,
    pub pipeline_builds: AtomicU64,

    pub frames_requested: AtomicU64,
    pub frames_rendered: AtomicU64,
    pub frames_presented: AtomicU64,
    pub frames_superseded: AtomicU64,
    pub frames_coalesced: AtomicU64,
    pub frames_dropped: AtomicU64,
    pub live_underruns: AtomicU64,
    pub hard_decode_failures: AtomicU64,
    pub decode_cancelled: AtomicU64,

    pub shared_post_ok: AtomicU64,
    pub shared_post_err: AtomicU64,
    pub png_fallbacks: AtomicU64,
    /// ORPV wire bytes actually handed to the channel (header + RGBA).
    pub orpv_bytes_total: AtomicU64,
    pub orpv_frames: AtomicU64,

    pub audio_mix_us: AtomicU64,
    pub audio_mixes: AtomicU64,
    pub audio_buffer_samples: AtomicU64,
}

/// A snapshot of the resource counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceSnapshot {
    pub decoders_live: u64,
    pub decoder_opens: u64,
    pub decoder_closes: u64,
    pub decoder_restarts: u64,
    pub decoder_frames_delivered: u64,
    pub decoder_bytes_delivered: u64,
    pub decoder_capacity_deferrals: u64,
    pub decoder_window_recycles: u64,
    pub decoder_peak_windows: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_evictions: u64,
    pub cache_bytes: u64,
    pub render_target_allocations: u64,
    pub render_target_live: u64,
    pub render_target_bytes: u64,
    pub texture_allocations: u64,
    pub texture_live: u64,
    pub pipeline_builds: u64,
    pub frames_requested: u64,
    pub frames_rendered: u64,
    pub frames_presented: u64,
    pub frames_superseded: u64,
    pub frames_coalesced: u64,
    pub frames_dropped: u64,
    pub live_underruns: u64,
    pub hard_decode_failures: u64,
    pub decode_cancelled: u64,
    pub shared_post_ok: u64,
    pub shared_post_err: u64,
    pub png_fallbacks: u64,
    pub orpv_bytes_total: u64,
    pub orpv_frames: u64,
    pub audio_mixes: u64,
    pub audio_mix_us: u64,
    pub audio_buffer_samples: u64,
}

/// The bounded frame-sample ring.
#[derive(Debug)]
pub struct PerfRing {
    buf: Vec<FrameSample>,
    cursor: usize,
    written: u64,
}

impl Default for PerfRing {
    fn default() -> Self {
        Self::new()
    }
}

impl PerfRing {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(PERF_RING_CAPACITY),
            cursor: 0,
            written: 0,
        }
    }

    /// Overwrite-oldest. Bounded by construction.
    pub fn push(&mut self, sample: FrameSample) {
        self.written += 1;
        if self.buf.len() < PERF_RING_CAPACITY {
            self.buf.push(sample);
            self.cursor = self.buf.len() % PERF_RING_CAPACITY;
        } else {
            self.buf[self.cursor] = sample;
            self.cursor = (self.cursor + 1) % PERF_RING_CAPACITY;
        }
    }

    /// Oldest-first snapshot of the retained window.
    pub fn snapshot(&self) -> Vec<FrameSample> {
        if self.buf.len() < PERF_RING_CAPACITY {
            return self.buf.clone();
        }
        let mut out = Vec::with_capacity(self.buf.len());
        out.extend_from_slice(&self.buf[self.cursor..]);
        out.extend_from_slice(&self.buf[..self.cursor]);
        out
    }

    /// How many samples were ever pushed (may exceed the retained window).
    pub fn written(&self) -> u64 {
        self.written
    }

    /// How many samples are retained.
    pub fn retained(&self) -> usize {
        self.buf.len()
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.cursor = 0;
        self.written = 0;
    }
}

/// The full report — the JSON contract the UI and the console read.
///
/// Field names are stable: the panel, the console summary and the exported
/// file all read THIS struct, so they can never disagree about a number.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PerfReport {
    /// The schema version of this report.
    pub schema_version: u32,
    /// A session identifier, so two reports can be told apart.
    pub session_id: String,
    /// Monotonic ms since the diagnostics epoch when this report was made.
    pub generated_at_ms: u64,
    /// The frame budget the deadlines were judged against.
    pub budget_us: u64,
    /// How many frames were retained in the ring.
    pub frame_count: u64,
    /// How many frames were ever pushed.
    pub frames_observed: u64,
    /// Frames whose total exceeded the budget.
    pub deadline_misses: u64,
    /// `deadline_misses / frame_count`, in milli (0..=1000).
    pub deadline_miss_rate_milli: u32,
    /// Frames superseded before presentation.
    pub dropped_frames: u64,
    /// The stage with the largest median, or `""` when there are no frames.
    pub dominant_stage: String,
    /// A one-line classification of the bottleneck.
    pub verdict: String,
    /// Per-stage percentile summaries, keyed by stage name.
    pub stages: std::collections::BTreeMap<String, StageStats>,
    /// The resource-lifecycle counters.
    pub resources: ResourceSnapshot,
    /// The retained per-frame samples, oldest first.
    pub frames: Vec<FrameSample>,
    /// Stage A: retained import samples, oldest first.
    pub import_samples: Vec<ImportSample>,
    /// Stage A: lifetime import counters.
    pub import_counters: ImportCounterSnapshot,
    /// Stage C: retained decoder samples, oldest first.
    pub decode_samples: Vec<DecodeSample>,
    /// Stage C: lifetime decoder counters.
    pub decode_counters: DecodeCounterSnapshot,
}

impl PerfReport {
    /// Build the report from the retained samples and the counters.
    pub fn build(
        session_id: &str,
        generated_at_ms: u64,
        budget_us: u64,
        samples: &[FrameSample],
        resources: ResourceSnapshot,
        frames_observed: u64,
        import_samples: Vec<ImportSample>,
        import_counters: ImportCounterSnapshot,
        decode_samples: Vec<DecodeSample>,
        decode_counters: DecodeCounterSnapshot,
    ) -> Self {
        let mut stages = std::collections::BTreeMap::new();
        for stage in STAGES {
            stages.insert(stage.to_string(), stage_stats(samples, stage, budget_us));
        }

        let deadline_misses = samples.iter().filter(|s| s.missed(budget_us)).count() as u64;
        let dropped_frames = samples.iter().filter(|s| s.superseded).count() as u64;

        // The dominant stage is the largest MEDIAN among the render stages —
        // a median, not a max, so one spike cannot name the bottleneck.
        let dominant = RENDER_STAGES
            .iter()
            .map(|s| (stage_stats(samples, s, budget_us).median_us, *s))
            .max_by(|a, b| a.0.cmp(&b.0))
            .filter(|(us, _)| *us > 0)
            .map(|(_, s)| s.to_string())
            .unwrap_or_default();

        let verdict = classify(samples, &stages, budget_us);

        Self {
            schema_version: 2,
            session_id: session_id.to_string(),
            generated_at_ms,
            budget_us,
            frame_count: samples.len() as u64,
            frames_observed,
            deadline_misses,
            deadline_miss_rate_milli: if samples.is_empty() {
                0
            } else {
                ((deadline_misses as u128 * 1000) / samples.len() as u128) as u32
            },
            dropped_frames,
            dominant_stage: dominant,
            verdict,
            stages,
            resources,
            frames: samples.to_vec(),
            import_samples,
            import_counters,
            decode_samples,
            decode_counters,
        }
    }
}

/// Classify the bottleneck from the stage medians.
///
/// The classification is deliberately coarse and DETERMINISTIC: it names the
/// subsystem, not a guess. "balanced" is a real answer — it means no single
/// stage dominates and the cost is spread.
pub fn classify(
    samples: &[FrameSample],
    stages: &std::collections::BTreeMap<String, StageStats>,
    budget_us: u64,
) -> String {
    if samples.is_empty() {
        return "no frames".to_string();
    }
    let median_total = {
        let mut totals: Vec<u64> = samples.iter().map(|s| s.total_us).collect();
        totals.sort_unstable();
        nearest_rank(&totals, 50.0)
    };
    if median_total == 0 {
        return "no timing".to_string();
    }

    let median_of = |name: &str| stages.get(name).map(|s| s.median_us).unwrap_or(0);

    // Delivery is measured OUTSIDE the render stages, so it is compared
    // against the render total to see whether the frame was late before it
    // was even rendered.
    let render_median: u64 = RENDER_STAGES.iter().map(|s| median_of(s)).sum();
    let delivery_median = median_of("delivery");

    if delivery_median * 2 > render_median.max(1) {
        return "frame-delivery-bound".to_string();
    }
    if median_of("decode") * 2 > render_median.max(1) {
        return "decode-bound".to_string();
    }
    if median_of("composite") * 2 > render_median.max(1) {
        return "composite-bound".to_string();
    }
    if median_of("readback") * 2 > render_median.max(1) {
        return "readback-bound".to_string();
    }
    if median_of("effect") * 2 > render_median.max(1) {
        return "effect-bound".to_string();
    }
    if median_of("png") * 2 > render_median.max(1) {
        return "png-fallback-bound".to_string();
    }
    if median_total > budget_us {
        return "over-budget-spread".to_string();
    }
    "balanced".to_string()
}

/// The process-wide diagnostics registry.
#[derive(Debug, Default)]
pub struct Perf {
    ring: Mutex<PerfRing>,
    counters: PerfCounters,
    /// Stage A: bounded import-sample ring and lifetime counters.
    import_ring: Mutex<ImportRing>,
    import_counters: ImportCounters,
    /// Stage C: bounded decoder-sample ring and lifetime counters.
    decode_ring: Mutex<DecodeRing>,
    decode_counters: DecodeCounters,
    /// Monotonic source of import request ids, for cross-stage correlation.
    import_request_seq: AtomicU64,
    /// Requested playback FPS in milli (per-mille not needed; 1/1000 fps),
    /// set by the shell render loop so every decode sample can carry it.
    requested_fps_milli: AtomicU64,
    /// Whether frame SAMPLES are retained.
    ///
    /// The per-frame ring is opt-in: the hot path reads ONE relaxed atomic and
    /// returns when it is off. The resource COUNTERS are always on — they are
    /// atomic bumps at sites that already exist, so they cost nothing, and a
    /// report that has lifetime totals but no per-frame samples is still
    /// worth reading.
    enabled: AtomicBool,
    /// Whether this process has a per-frame sample producer (see
    /// [`Perf::claim_producer`]).
    producer: AtomicBool,
}

/// The environment variable that turns the per-frame ring on at startup.
pub const PERF_ENV: &str = "OCTAVIUS_PREVIEW_PERF";

static PERF: OnceLock<Perf> = OnceLock::new();

/// The process-wide diagnostics registry.
pub fn perf() -> &'static Perf {
    PERF.get_or_init(|| {
        let enabled = std::env::var_os(PERF_ENV)
            .map(|v| {
                let v = v.to_string_lossy().to_ascii_lowercase();
                v == "1" || v == "true" || v == "on" || v == "yes"
            })
            .unwrap_or(false);
        Perf {
            enabled: AtomicBool::new(enabled),
            ..Default::default()
        }
    })
}

impl Perf {
    /// Are per-frame samples being retained?
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    /// Turn the per-frame ring on or off. Turning it off does NOT discard
    /// what is already retained, and it does NOT reset the counters.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    /// Claim the right to record the per-frame samples.
    ///
    /// Returns `true` for the FIRST caller and `false` for every later one.
    ///
    /// WHY THIS EXISTS: in the desktop shell, the RENDERER and the SHELL both
    /// know the frame's timings, and both would otherwise record it — two
    /// samples for one frame would corrupt every percentile. The shell claims
    /// the producer role at startup (it has the queue and delivery stages the
    /// renderer cannot see), so the renderer stays quiet. In the EXPORT
    /// runtime there is no shell, so the renderer claims the role and records
    /// the bake.
    ///
    /// The two run in different processes, so this never couples them.
    pub fn claim_producer(&self) -> bool {
        self.producer
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Does this process have a sample producer?
    pub fn has_producer(&self) -> bool {
        self.producer.load(Ordering::Acquire)
    }

    /// Record one frame. One bounds check and one store on the hot path.
    ///
    /// Disabled: ONE relaxed atomic read, then return. The mutex is not
    /// taken, so the render thread is never blocked by a reader.
    pub fn record(&self, sample: FrameSample) {
        if !self.is_enabled() {
            return;
        }
        let mut ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.push(sample);
    }

    /// The retained samples, oldest first.
    pub fn samples(&self) -> Vec<FrameSample> {
        let ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.snapshot()
    }

    /// How many samples were ever pushed.
    pub fn observed(&self) -> u64 {
        let ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.written()
    }

    /// Drop every retained sample. The counters are NOT reset — a reset of
    /// the ring and a reset of the counters are different operations, and
    /// conflating them would make a "before/after" comparison meaningless.
    pub fn clear_samples(&self) {
        let mut ring = self.ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.clear();
    }

    /// Read the resource counters.
    pub fn resources(&self) -> ResourceSnapshot {
        let c = &self.counters;
        let g = |a: &AtomicU64| a.load(Ordering::Relaxed);
        ResourceSnapshot {
            decoders_live: g(&c.decoders_live),
            decoder_opens: g(&c.decoder_opens),
            decoder_closes: g(&c.decoder_closes),
            decoder_restarts: g(&c.decoder_restarts),
            decoder_frames_delivered: g(&c.decoder_frames_delivered),
            decoder_bytes_delivered: g(&c.decoder_bytes_delivered),
            decoder_capacity_deferrals: g(&c.decoder_capacity_deferrals),
            decoder_window_recycles: g(&c.decoder_window_recycles),
            decoder_peak_windows: g(&c.decoder_peak_windows),
            cache_hits: g(&c.cache_hits),
            cache_misses: g(&c.cache_misses),
            cache_evictions: g(&c.cache_evictions),
            cache_bytes: g(&c.cache_bytes),
            render_target_allocations: g(&c.render_target_allocations),
            render_target_live: g(&c.render_target_live),
            render_target_bytes: g(&c.render_target_bytes),
            texture_allocations: g(&c.texture_allocations),
            texture_live: g(&c.texture_live),
            pipeline_builds: g(&c.pipeline_builds),
            frames_requested: g(&c.frames_requested),
            frames_rendered: g(&c.frames_rendered),
            frames_presented: g(&c.frames_presented),
            frames_superseded: g(&c.frames_superseded),
            frames_coalesced: g(&c.frames_coalesced),
            frames_dropped: g(&c.frames_dropped),
            live_underruns: g(&c.live_underruns),
            hard_decode_failures: g(&c.hard_decode_failures),
            decode_cancelled: g(&c.decode_cancelled),
            shared_post_ok: g(&c.shared_post_ok),
            shared_post_err: g(&c.shared_post_err),
            png_fallbacks: g(&c.png_fallbacks),
            orpv_bytes_total: g(&c.orpv_bytes_total),
            orpv_frames: g(&c.orpv_frames),
            audio_mixes: g(&c.audio_mixes),
            audio_mix_us: g(&c.audio_mix_us),
            audio_buffer_samples: g(&c.audio_buffer_samples),
        }
    }

    /// Build the report.
    pub fn report(&self, session_id: &str, budget_us: u64) -> PerfReport {
        let samples = self.samples();
        PerfReport::build(
            session_id,
            now_ms(),
            budget_us,
            &samples,
            self.resources(),
            self.observed(),
            self.import_samples(),
            self.import_counters(),
            self.decode_samples(),
            self.decode_counters(),
        )
    }

    // ── Stage A: import measurement ────────────────────────────────────

    /// Allocate the next import request id. Monotonic, cheap, and unique for
    /// the process lifetime so import stages can be correlated across crates.
    pub fn next_import_request_id(&self) -> u64 {
        self.import_request_seq.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// Record one completed import job into the bounded ring and update the
    /// lifetime counters. Imports are low-frequency, so one ring push is fine.
    pub fn record_import(&self, sample: ImportSample) {
        let c = &self.import_counters;
        c.imports.fetch_add(1, Ordering::Relaxed);
        match sample.dedupe_result {
            DedupeResult::Miss => {
                c.dedupe_misses.fetch_add(1, Ordering::Relaxed);
            }
            DedupeResult::Hit => {
                c.dedupe_hits.fetch_add(1, Ordering::Relaxed);
            }
            DedupeResult::Restaged => {
                c.dedupe_restages.fetch_add(1, Ordering::Relaxed);
            }
        }
        if sample.under_contention {
            c.under_contention.fetch_add(1, Ordering::Relaxed);
        }
        c.bytes_ingested
            .fetch_add(sample.bytes, Ordering::Relaxed);
        c.slot_wait_total_us
            .fetch_add(sample.slot_wait_us, Ordering::Relaxed);
        c.hash_total_us.fetch_add(sample.hash_us, Ordering::Relaxed);
        c.copy_total_us.fetch_add(sample.copy_us, Ordering::Relaxed);
        c.probe_total_us.fetch_add(sample.probe_us, Ordering::Relaxed);
        c.commit_total_us
            .fetch_add(sample.commit_us, Ordering::Relaxed);
        if self.is_enabled() {
            let mut ring = self
                .import_ring
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            ring.push(sample);
        }
    }

    /// Retained import samples, oldest first.
    pub fn import_samples(&self) -> Vec<ImportSample> {
        let ring = self
            .import_ring
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        ring.snapshot()
    }

    /// Lifetime import counters.
    pub fn import_counters(&self) -> ImportCounterSnapshot {
        let c = &self.import_counters;
        let g = |a: &AtomicU64| a.load(Ordering::Relaxed);
        ImportCounterSnapshot {
            imports: g(&c.imports),
            dedupe_hits: g(&c.dedupe_hits),
            dedupe_misses: g(&c.dedupe_misses),
            dedupe_restages: g(&c.dedupe_restages),
            under_contention: g(&c.under_contention),
            bytes_ingested: g(&c.bytes_ingested),
            slot_wait_total_us: g(&c.slot_wait_total_us),
            hash_total_us: g(&c.hash_total_us),
            copy_total_us: g(&c.copy_total_us),
            probe_total_us: g(&c.probe_total_us),
            commit_total_us: g(&c.commit_total_us),
        }
    }

    /// Drop retained import samples. Counters are NOT reset.
    pub fn clear_import_samples(&self) {
        let mut ring = self
            .import_ring
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        ring.clear();
    }

    /// Capacity of the import ring, for bounded-memory assertions.
    pub fn import_ring_capacity(&self) -> usize {
        IMPORT_RING_CAPACITY
    }

    // ── Stage C: decoder measurement ───────────────────────────────────

    /// Set the currently requested playback FPS (milli-fps). The shell render
    /// loop stamps this each tick so decode samples can carry the request's FPS.
    pub fn set_requested_fps(&self, fps: f64) {
        self.requested_fps_milli
            .store((fps.max(0.0) * 1000.0).round() as u64, Ordering::Relaxed);
    }

    /// Record one decoder observation (spawn / request / peek) and update the
    /// lifetime counters. The ring push is gated by the sampling switch.
    pub fn record_decode(&self, mut sample: DecodeSample) {
        if sample.requested_fps == 0.0 {
            sample.requested_fps =
                self.requested_fps_milli.load(Ordering::Relaxed) as f64 / 1000.0;
        }
        let c = &self.decode_counters;
        match sample.event_kind.as_str() {
            "spawn" => {
                c.spawns.fetch_add(1, Ordering::Relaxed);
            }
            "peek" => {
                if sample.hit {
                    c.hits.fetch_add(1, Ordering::Relaxed);
                } else {
                    c.misses.fetch_add(1, Ordering::Relaxed);
                    match sample.miss_reason.as_str() {
                        "dead-tail-unmemoized" => {
                            c.miss_dead_tail.fetch_add(1, Ordering::Relaxed);
                        }
                        "stream-not-covering" => {
                            c.miss_not_covering.fetch_add(1, Ordering::Relaxed);
                        }
                        "buffer-empty" => {
                            c.miss_buffer_empty.fetch_add(1, Ordering::Relaxed);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        if sample.stall_count > 0 {
            c.stall_count
                .fetch_add(sample.stall_count, Ordering::Relaxed);
        }
        if sample.fallback_count > 0 {
            c.fallback_count
                .fetch_add(sample.fallback_count, Ordering::Relaxed);
        }
        c.prime_total_us
            .fetch_add(sample.prime_us, Ordering::Relaxed);
        c.fetch_total_us
            .fetch_add(sample.fetch_us, Ordering::Relaxed);
        if self.is_enabled() {
            let mut ring = self
                .decode_ring
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            ring.push(sample);
        }
    }

    /// Retained decode samples, oldest first.
    pub fn decode_samples(&self) -> Vec<DecodeSample> {
        let ring = self.decode_ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.snapshot()
    }

    /// Lifetime decode counters.
    pub fn decode_counters(&self) -> DecodeCounterSnapshot {
        let c = &self.decode_counters;
        let g = |a: &AtomicU64| a.load(Ordering::Relaxed);
        DecodeCounterSnapshot {
            spawns: g(&c.spawns),
            hits: g(&c.hits),
            misses: g(&c.misses),
            stall_count: g(&c.stall_count),
            fallback_count: g(&c.fallback_count),
            miss_dead_tail: g(&c.miss_dead_tail),
            miss_not_covering: g(&c.miss_not_covering),
            miss_buffer_empty: g(&c.miss_buffer_empty),
            prime_total_us: g(&c.prime_total_us),
            fetch_total_us: g(&c.fetch_total_us),
            open_initial: g(&c.open_initial),
            respawn_requested_seek: g(&c.respawn_requested_seek),
            respawn_buffer_starved: g(&c.respawn_buffer_starved),
            respawn_stale_window: g(&c.respawn_stale_window),
            respawn_dead_process: g(&c.respawn_dead_process),
        }
    }

    /// Drop retained decode samples. Counters are NOT reset.
    pub fn clear_decode_samples(&self) {
        let mut ring = self.decode_ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.clear();
    }

    /// Capacity of the decode ring, for bounded-memory assertions.
    pub fn decode_ring_capacity(&self) -> usize {
        DECODE_RING_CAPACITY
    }

    // ── counter bumps ───────────────────────────────────────────────────
    //
    // One relaxed atomic bump each. They are called from the sites that
    // ALREADY know the fact, so the diagnostic costs no extra work in the
    // subsystem — only the bump.

    /// A decoder cursor was opened.
    pub fn decoder_opened(&self) {
        let c = &self.counters;
        c.decoder_opens.fetch_add(1, Ordering::Relaxed);
        c.decoders_live.fetch_add(1, Ordering::Relaxed);
    }

    /// A source-window request was DEFERRED because the pool was full.
    pub fn decoder_capacity_deferred(&self) {
        self.counters
            .decoder_capacity_deferrals
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A source window was recycled to rescue a request the full pool could
    /// not serve.
    pub fn decoder_window_recycled(&self) {
        self.counters
            .decoder_window_recycles
            .fetch_add(1, Ordering::Relaxed);
    }

    /// The number of source windows a single provider holds right now. The
    /// peak is recorded so the report can say how close to the bound the
    /// project actually ran.
    pub fn decoder_windows_live(&self, live: u64) {
        let c = &self.counters;
        let mut peak = c.decoder_peak_windows.load(Ordering::Relaxed);
        while live > peak {
            match c.decoder_peak_windows.compare_exchange_weak(
                peak,
                live,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => peak = actual,
            }
        }
    }

    /// A decoder cursor was closed.
    pub fn decoder_closed(&self) {
        let c = &self.counters;
        c.decoder_closes.fetch_add(1, Ordering::Relaxed);
        // Saturating: a double close must not underflow the level into a
        // huge number, which would read as "a leak" in the report.
        let _ = c
            .decoders_live
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                Some(v.saturating_sub(1))
            });
    }

    /// A decoder child was killed and respawned.
    pub fn decoder_restarted(&self) {
        self.counters
            .decoder_restarts
            .fetch_add(1, Ordering::Relaxed);
    }

    /// Attribute one stream open (v13 Phase 1). Exactly one cause counter is
    /// bumped; `Initial` is never counted as a restart. This is additive: the
    /// existing `decoder_opens` / `decoder_restarts` counters are unchanged, so
    /// behaviour-neutral instrumentation keeps their counts identical.
    pub fn note_decoder_open_kind(&self, kind: DecoderOpenKind) {
        let c = &self.decode_counters;
        let counter = match kind {
            DecoderOpenKind::Initial => &c.open_initial,
            DecoderOpenKind::Respawn(RespawnCause::RequestedSeek { .. }) => {
                &c.respawn_requested_seek
            }
            DecoderOpenKind::Respawn(RespawnCause::BufferStarved { .. }) => {
                &c.respawn_buffer_starved
            }
            DecoderOpenKind::Respawn(RespawnCause::StaleWindow { .. }) => &c.respawn_stale_window,
            DecoderOpenKind::Respawn(RespawnCause::DeadProcess { .. }) => &c.respawn_dead_process,
        };
        counter.fetch_add(1, Ordering::Relaxed);
    }

    /// A decoder delivered a frame.
    pub fn decoder_frame_delivered(&self, bytes: u64) {
        let c = &self.counters;
        c.decoder_frames_delivered.fetch_add(1, Ordering::Relaxed);
        c.decoder_bytes_delivered
            .fetch_add(bytes, Ordering::Relaxed);
    }

    /// The pixel cache served a frame.
    pub fn cache_hit(&self) {
        self.counters.cache_hits.fetch_add(1, Ordering::Relaxed);
    }

    /// The pixel cache missed.
    pub fn cache_miss(&self) {
        self.counters.cache_misses.fetch_add(1, Ordering::Relaxed);
    }

    /// The pixel cache evicted an entry.
    pub fn cache_evicted(&self, bytes: u64) {
        let c = &self.counters;
        c.cache_evictions.fetch_add(1, Ordering::Relaxed);
        let _ = c
            .cache_bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                Some(v.saturating_sub(bytes))
            });
    }

    /// A render target was allocated.
    pub fn render_target_allocated(&self, bytes: u64) {
        let c = &self.counters;
        c.render_target_allocations.fetch_add(1, Ordering::Relaxed);
        c.render_target_live.fetch_add(1, Ordering::Relaxed);
        c.render_target_bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    /// A render target was released.
    pub fn render_target_released(&self, bytes: u64) {
        let c = &self.counters;
        let _ = c
            .render_target_live
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                Some(v.saturating_sub(1))
            });
        let _ = c
            .render_target_bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                Some(v.saturating_sub(bytes))
            });
    }

    /// A texture was allocated.
    pub fn texture_allocated(&self) {
        let c = &self.counters;
        c.texture_allocations.fetch_add(1, Ordering::Relaxed);
        c.texture_live.fetch_add(1, Ordering::Relaxed);
    }

    /// A texture was released.
    pub fn texture_released(&self) {
        let _ =
            self.counters
                .texture_live
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
                    Some(v.saturating_sub(1))
                });
    }

    /// Pipelines were compiled.
    pub fn pipelines_built(&self, count: u64) {
        self.counters
            .pipeline_builds
            .fetch_add(count, Ordering::Relaxed);
    }

    /// A frame was requested.
    pub fn frame_requested(&self) {
        self.counters
            .frames_requested
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A frame was rendered.
    pub fn frame_rendered(&self) {
        self.counters
            .frames_rendered
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A frame reached the sink and was presented.
    pub fn frame_presented(&self) {
        self.counters
            .frames_presented
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A frame was superseded before presentation.
    pub fn frame_superseded(&self) {
        self.counters
            .frames_superseded
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A frame was coalesced away at the sink.
    pub fn frame_coalesced(&self) {
        self.counters
            .frames_coalesced
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A frame was dropped.
    pub fn frame_dropped(&self) {
        self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
    }

    /// Live decode underruns occurred.
    pub fn live_underruns(&self, count: u64) {
        self.counters
            .live_underruns
            .fetch_add(count, Ordering::Relaxed);
    }

    /// A decode failed hard.
    pub fn hard_decode_failure(&self) {
        self.counters
            .hard_decode_failures
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A decode was cancelled.
    pub fn decode_cancelled(&self) {
        self.counters
            .decode_cancelled
            .fetch_add(1, Ordering::Relaxed);
    }

    /// A shared-buffer post succeeded.
    pub fn shared_post_ok(&self) {
        self.counters.shared_post_ok.fetch_add(1, Ordering::Relaxed);
    }

    /// A shared-buffer post failed (the PNG fallback took over).
    pub fn shared_post_err(&self) {
        self.counters
            .shared_post_err
            .fetch_add(1, Ordering::Relaxed);
    }

    /// The PNG fallback was used.
    pub fn png_fallback(&self) {
        self.counters.png_fallbacks.fetch_add(1, Ordering::Relaxed);
    }

    /// An ORPV frame payload was actually handed to the channel. `bytes` is
    /// the real wire length (72-byte header + RGBA), measured at the send site.
    pub fn orpv_payload(&self, bytes: u64) {
        let c = &self.counters;
        c.orpv_bytes_total.fetch_add(bytes, Ordering::Relaxed);
        c.orpv_frames.fetch_add(1, Ordering::Relaxed);
    }

    /// The audio mix was rendered.
    pub fn audio_mixed(&self, us: u64, samples: u64) {
        let c = &self.counters;
        c.audio_mixes.fetch_add(1, Ordering::Relaxed);
        c.audio_mix_us.fetch_add(us, Ordering::Relaxed);
        c.audio_buffer_samples.store(samples, Ordering::Relaxed);
    }
}

/// Monotonic ms since the diagnostics epoch. Not wall clock: a clock
/// adjustment can never reorder samples.
pub fn now_ms() -> u64 {
    static EPOCH: OnceLock<std::time::Instant> = OnceLock::new();
    EPOCH
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64
}

/// Assemble a [`FrameSample`].
///
/// One builder, used by EVERY producer (the desktop shell for the preview
/// path, the export runtime for the bake path), so the stage names and their
/// meaning cannot drift between them. Unknown stage names are ignored rather
/// than silently creating a field nobody reads.
#[derive(Debug, Clone, Default)]
pub struct FrameSampleBuilder {
    sample: FrameSample,
}

impl FrameSampleBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The identity of the request this sample belongs to.
    pub fn identity(
        mut self,
        frame_index: u64,
        transport_sequence: u64,
        generation: u64,
        revision: u64,
        time_us: i64,
    ) -> Self {
        self.sample.frame_index = frame_index;
        self.sample.transport_sequence = transport_sequence;
        self.sample.generation = generation;
        self.sample.revision = revision;
        self.sample.time_us = time_us;
        self
    }

    /// The raster the frame was rendered at and the size it was presented at.
    pub fn sizes(mut self, raster_w: u32, raster_h: u32, out_w: u32, out_h: u32) -> Self {
        self.sample.raster_width = raster_w;
        self.sample.raster_height = raster_h;
        self.sample.out_width = out_w;
        self.sample.out_height = out_h;
        self
    }

    /// Time one named stage. Unknown names are ignored.
    pub fn stage(mut self, stage: &str, us: u64) -> Self {
        match stage {
            "snapshot" => self.sample.snapshot_us = us,
            "evaluation" => self.sample.evaluation_us = us,
            "decode" => self.sample.decode_us = us,
            "effect" => self.sample.effect_us = us,
            "transition" => self.sample.transition_us = us,
            "composite" => self.sample.composite_us = us,
            "grade" => self.sample.grade_us = us,
            "readback" => self.sample.readback_us = us,
            "scale" => self.sample.scale_us = us,
            "png" => self.sample.png_us = us,
            "gpu_execute" => self.sample.gpu_execute_us = us,
            "delivery" => self.sample.delivery_us = us,
            _ => {}
        }
        self
    }

    /// The whole-frame and queue-wait times.
    pub fn timing(mut self, total_us: u64, queue_us: u64) -> Self {
        self.sample.total_us = total_us;
        self.sample.queue_us = queue_us;
        self
    }

    /// What the frame was made of.
    pub fn counts(
        mut self,
        visible_clips: u32,
        media_nodes: u32,
        effect_nodes: u32,
        pipeline_builds: u32,
        underruns: u32,
    ) -> Self {
        self.sample.visible_clips = visible_clips;
        self.sample.media_nodes = media_nodes;
        self.sample.effect_nodes = effect_nodes;
        self.sample.pipeline_builds = pipeline_builds;
        self.sample.underruns = underruns;
        self
    }

    /// The outcome flags.
    pub fn flags(
        mut self,
        cache_hit: bool,
        deadline_miss: bool,
        presented: bool,
        superseded: bool,
    ) -> Self {
        self.sample.cache_hit = cache_hit;
        self.sample.deadline_miss = deadline_miss;
        self.sample.presented = presented;
        self.sample.superseded = superseded;
        self
    }

    /// The transition this frame rendered through.
    pub fn transition(
        mut self,
        active: bool,
        progress_milli: u32,
        out_local_ms: f64,
        in_local_ms: f64,
    ) -> Self {
        self.sample.transition_active = active;
        self.sample.transition_progress_milli = progress_milli;
        self.sample.transition_out_local_ms = out_local_ms;
        self.sample.transition_in_local_ms = in_local_ms;
        self
    }

    /// The resource state at the time of the frame.
    pub fn resources(mut self, decoders_live: u32, decoder_restarts: u64, bytes_out: u64) -> Self {
        self.sample.decoders_live = decoders_live;
        self.sample.decoder_restarts = decoder_restarts;
        self.sample.bytes_out = bytes_out;
        self
    }

    pub fn build(self) -> FrameSample {
        self.sample
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(total: u64, decode: u64) -> FrameSample {
        FrameSample {
            total_us: total,
            decode_us: decode,
            ..Default::default()
        }
    }

    #[test]
    fn nearest_rank_is_deterministic_and_interpolation_free() {
        let values: Vec<u64> = (1..=100).collect();
        // Nearest rank: ceil(p/100 * n) - 1.
        assert_eq!(nearest_rank(&values, 50.0), 50);
        assert_eq!(nearest_rank(&values, 90.0), 90);
        assert_eq!(nearest_rank(&values, 95.0), 95);
        assert_eq!(nearest_rank(&values, 100.0), 100);
        // The same input always gives the same output.
        assert_eq!(nearest_rank(&values, 90.0), nearest_rank(&values, 90.0));
    }

    #[test]
    fn nearest_rank_handles_degenerate_inputs() {
        assert_eq!(nearest_rank(&[], 50.0), 0);
        assert_eq!(nearest_rank(&[7], 99.0), 7);
    }

    #[test]
    fn the_ring_is_bounded_and_keeps_the_newest() {
        let mut ring = PerfRing::new();
        for i in 0..(PERF_RING_CAPACITY as u64 + 10) {
            ring.push(FrameSample {
                frame_index: i,
                ..Default::default()
            });
        }
        assert_eq!(ring.retained(), PERF_RING_CAPACITY);
        let kept = ring.snapshot();
        assert_eq!(kept.len(), PERF_RING_CAPACITY);
        // The oldest retained sample is the first one that was not overwritten.
        assert_eq!(kept[0].frame_index, 10);
        assert_eq!(
            kept[kept.len() - 1].frame_index,
            PERF_RING_CAPACITY as u64 + 9
        );
    }

    #[test]
    fn the_report_percentiles_are_computed_from_the_samples() {
        let samples: Vec<FrameSample> = (1..=100).map(|i| sample(i * 100, i * 10)).collect();
        // A 5 ms budget: the frames above 50 x 100 us miss it.
        let report = PerfReport::build(
            "s",
            0,
            5_000,
            &samples,
            ResourceSnapshot::default(),
            100,
            vec![],
            ImportCounterSnapshot::default(),
            vec![],
            DecodeCounterSnapshot::default(),
        );
        let decode = report.stages.get("decode").unwrap();
        assert_eq!(decode.median_us, 500);
        assert_eq!(decode.p90_us, 900);
        assert_eq!(decode.max_us, 1000);
        assert_eq!(decode.count, 100);
        assert_eq!(report.deadline_misses, 50);
        assert_eq!(report.deadline_miss_rate_milli, 500);
        // The median decode is 500 us of a 5000 us budget = 10%.
        assert_eq!(decode.share_of_budget_milli, 100);
    }

    #[test]
    fn the_verdict_names_the_dominant_subsystem() {
        let samples: Vec<FrameSample> = (0..10).map(|_| sample(50_000, 40_000)).collect();
        let report = PerfReport::build(
            "s",
            0,
            DEFAULT_BUDGET_US,
            &samples,
            ResourceSnapshot::default(),
            10,
            vec![],
            ImportCounterSnapshot::default(),
            vec![],
            DecodeCounterSnapshot::default(),
        );
        assert_eq!(report.dominant_stage, "decode");
        assert_eq!(report.verdict, "decode-bound");
    }

    #[test]
    fn an_empty_report_says_so_instead_of_guessing() {
        let report = PerfReport::build(
            "s",
            0,
            DEFAULT_BUDGET_US,
            &[],
            ResourceSnapshot::default(),
            0,
            vec![],
            ImportCounterSnapshot::default(),
            vec![],
            DecodeCounterSnapshot::default(),
        );
        assert_eq!(report.verdict, "no frames");
        assert_eq!(report.dominant_stage, "");
        assert_eq!(report.frame_count, 0);
    }

    #[test]
    fn phase1_open_kind_counters_are_distinct_and_initial_is_not_a_restart() {
        let perf = Perf::default();
        perf.note_decoder_open_kind(DecoderOpenKind::Initial);
        perf.note_decoder_open_kind(DecoderOpenKind::Respawn(
            RespawnCause::RequestedSeek {
                from: StillSourceRef::default(),
                to: StillSourceRef::from_source_ms(8_000.0),
                generation: 7,
            },
        ));
        perf.note_decoder_open_kind(DecoderOpenKind::Respawn(
            RespawnCause::BufferStarved {
                silent_us: 752_000,
                underruns: 34,
                coverage_us: 320_000,
            },
        ));
        perf.note_decoder_open_kind(DecoderOpenKind::Respawn(
            RespawnCause::StaleWindow {
                coverage_us: 0,
                to: StillSourceRef::default(),
                discarded_frames: 2,
            },
        ));
        perf.note_decoder_open_kind(DecoderOpenKind::Respawn(
            RespawnCause::DeadProcess { exit_code: None },
        ));
        let snap = perf.decode_counters();
        assert_eq!(snap.open_initial, 1);
        assert_eq!(snap.respawn_requested_seek, 1);
        assert_eq!(snap.respawn_buffer_starved, 1);
        assert_eq!(snap.respawn_stale_window, 1);
        assert_eq!(snap.respawn_dead_process, 1);
        // Existing counters are untouched: initial did NOT become a restart.
        assert_eq!(snap.spawns, 0);
    }
}
