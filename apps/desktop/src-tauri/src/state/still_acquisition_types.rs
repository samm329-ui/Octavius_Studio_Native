//! Types for the bounded still-acquisition executor (v13 Phase 4).
//! Split from `still_acquisition` to keep both modules <=320 lines.

use crate::preview_diag::Correlation;
use crate::preview_loop::StillQuality;
use anyhow::Result;
use ner_decoder::{DecodeTimeline, FrameProvider, VideoFrame};
use ner_protocol::perf::StillSourceRef;
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Bounded pending queue (precedent: PREFETCH_CAP=8).
pub const STILL_QUEUE_CAPACITY: usize = 8;
/// Cancellation-to-worker-release bound (provisional; JOIN_BUDGET=3 s precedent,
/// far below the 15 s FFMPEG_DECODE_TIMEOUT outer safety limit).
pub const CANCEL_TO_RELEASE_BOUND: Duration = Duration::from_secs(3);
/// Per-attempt still deadline (provisional; < FFMPEG_DECODE_TIMEOUT).
pub const STILL_DECODE_TIMEOUT: Duration = Duration::from_secs(5);

pub fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

/// Bounded join slice / budget for worker teardown (warmer precedent).
pub const JOIN_SLICE: Duration = Duration::from_millis(10);
pub const JOIN_BUDGET: Duration = Duration::from_secs(3);

/// Never block shutdown on an ffmpeg child that ignored cancellation: poll
/// `is_finished()` and detach after the budget. No unbounded `join()`.
pub fn bounded_join(handle: std::thread::JoinHandle<()>) {
    let deadline = std::time::Instant::now() + JOIN_BUDGET;
    loop {
        if handle.is_finished() {
            let _ = handle.join();
            return;
        }
        if std::time::Instant::now() >= deadline {
            return; // detached; cannot block process teardown
        }
        std::thread::sleep(JOIN_SLICE);
    }
}

/// One result slot for a submitted still; waited on by the caller.
pub struct StillCompletion {
    pub result: Mutex<Option<std::result::Result<StillOutcome, StillError>>>,
    /// The underlying decoder cause for a failed decode, preserved verbatim
    /// so callers never receive an opaque `DecodeFailed` (WP3.2).
    pub cause: Mutex<Option<String>>,
    pub cvar: parking_lot::Condvar,
}
impl StillCompletion {
    pub fn new() -> Self {
        Self { result: Mutex::new(None), cause: Mutex::new(None), cvar: parking_lot::Condvar::new() }
    }
    pub fn set(&self, r: std::result::Result<StillOutcome, StillError>) {
        self.set_with_cause(r, None);
    }
    pub fn set_with_cause(
        &self,
        r: std::result::Result<StillOutcome, StillError>,
        cause: Option<String>,
    ) {
        if cause.is_some() {
            *self.cause.lock() = cause;
        }
        *self.result.lock() = Some(r);
        self.cvar.notify_all();
    }
}

/// A delivered still: legacy RGBA8 transport frame, or a genuine canonical
/// (precision-carrying) frame for the FP16 path. The two are never silently
/// interconverted inside the executor.
#[derive(Clone)]
pub enum StillOutcome {
    Frame(ner_decoder::VideoFrame),
    Canonical(ner_decoder::CanonicalFrame),
}

/// Validate that a delivered canonical frame's actual format can carry the
/// provider's declared source precision. This is the anti-silent-quantization
/// gate (WP1.2): an 8-bit transport frame for a 10-bit source is an explicit
/// `InvalidCanonicalFrame` failure, never a qualified delivery.
pub fn validate_canonical_precision(
    frame: &ner_decoder::CanonicalFrame,
    declared_bits: Option<u8>,
) -> Result<(), StillError> {
    let Some(bits) = declared_bits else {
        return Err(StillError::UnsupportedPrecision);
    };
    let format = frame.format();
    // Container-bits rule: delivery must carry AT LEAST the declared
    // precision in an integer format. Delivering 16-bit samples for an
    // 8-bit source is lossless (more precision, not less); delivering
    // 8-bit samples for a 10-bit source is silent quantization and fails.
    let ok = matches!(
        format,
        ner_decoder::PixelFormat::Rgba8
            | ner_decoder::PixelFormat::Bgra8
            | ner_decoder::PixelFormat::Rgba16
    ) && format.bits_per_component() >= bits as u32;
    if ok {
        Ok(())
    } else {
        Err(StillError::InvalidCanonicalFrame)
    }
}

/// Identity used by the Layer-4 publication gate. Strict equality on all
/// fields: a newer revision or a different media asset can never be matched by
/// an older completed result. `sequence` is deliberately absent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StillIdentity {
    pub request_id: u64,
    pub generation: u64,
    pub revision: u64,
    pub provider_key: String,
    pub source_ref: StillSourceRef,
}

#[derive(Clone)]
pub struct StillRequest {
    pub diagnostic_id: u64,
    /// Outer IPC render ID, when supplied. The executor's request_id is a
    /// separate still-render sequence used for ownership and fencing.
    pub parent_render_request_id: Option<u64>,
    pub request_id: u64,
    pub generation: u64,
    pub revision: u64,
    pub provider_key: String,
    pub source_ref: StillSourceRef,
    pub source_ms: f64,
    pub quality: StillQuality,
    /// True when the caller needs a genuine canonical (precision-carrying)
    /// frame; the worker then runs `decode_canonical` instead of the RGBA8
    /// transport decode. Set only by the wrapper's canonical entry point.
    pub canonical: bool,
    /// Installed ONLY on the private fallback child.
    pub cancel: Arc<AtomicBool>,
    pub correlation: Correlation,
    /// The cached shared provider; used for the non-blocking peek and as the
    /// source of the private provider's metadata.
    pub provider: Arc<dyn FrameProvider>,
}

impl StillRequest {
    pub fn diagnostic_fields(&self, detail: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "acquisition_id": self.diagnostic_id,
            "parent_render_request_id": self.parent_render_request_id,
            "still_request_id": self.request_id, "request_id": self.request_id,
            "generation": self.generation, "revision": self.revision,
            "source_fingerprint": crate::preview_production_diag::fingerprint(&self.provider_key),
            "source_ms": self.source_ms, "canonical": self.canonical,
            "cancelled": self.cancel.load(Ordering::Acquire), "detail": detail
        })
    }
    pub fn diagnostic(&self, event: &str, extra: impl FnOnce() -> serde_json::Value) {
        crate::preview_production_diag::event(event, || self.diagnostic_fields(extra()));
    }
    pub fn identity(&self) -> StillIdentity {
        StillIdentity {
            request_id: self.request_id,
            generation: self.generation,
            revision: self.revision,
            provider_key: self.provider_key.clone(),
            source_ref: self.source_ref,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StillError {
    Cancelled,
    Stale,
    Timeout,
    Unavailable,
    DecodeFailed,
    /// The provider cannot deliver its declared precision (no qualified
    /// canonical path, or 8-bit transport over a deeper source).
    UnsupportedPrecision,
    /// A canonical frame arrived but its delivered precision/format does
    /// not match the provider's declaration — never publish it as qualified.
    InvalidCanonicalFrame,
    /// No provider exists for the requested key at acquisition time.
    ProviderUnavailable,
}

/// Unified absolute budget for one complete still render across ALL media
/// dependencies (WP4.2): the per-dependency ticket deadline is clamped to
/// the remaining slice of this budget, never multiplied per node.
pub const STILL_RENDER_BUDGET: Duration = Duration::from_secs(30);

/// Full cancellation interval table (v13 Phase 4 §2.5). Zero = not observed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CancellationTimeline {
    pub cancel_requested_us: u64,
    pub cancel_observed_us: u64,
    pub child_terminated_us: u64,
    pub child_reaped_us: u64,
    pub worker_released_us: u64,
    pub worker_quarantined_us: u64,
    pub next_request_start_us: u64,
}

impl CancellationTimeline {
    pub fn cancel_to_worker_release_us(&self) -> u64 {
        if self.cancel_requested_us == 0 || self.worker_released_us == 0 {
            return 0;
        }
        self.worker_released_us.saturating_sub(self.cancel_requested_us)
    }
}

/// Injectable blocking decoder. Production uses a private one-shot provider;
/// tests inject deterministic decoders to exercise adversarial orderings
/// without spawning ffmpeg.
pub trait StillDecode: Send + Sync {
    fn decode(&self, req: &StillRequest, timeline: Arc<DecodeTimeline>) -> Result<VideoFrame>;

    /// Canonical (precision-carrying) still decode. The default routes the
    /// RGBA8 transport decode and converts with the provider's own colour
    /// metadata, then validates delivered precision against the declaration
    /// — so a provider whose still path can only deliver 8-bit over a deeper
    /// source fails explicitly instead of being silently qualified.
    /// Production overrides for providers with a genuine high-bit-depth
    /// canonical decode.
    fn decode_canonical(
        &self,
        req: &StillRequest,
        timeline: Arc<DecodeTimeline>,
    ) -> Result<ner_decoder::CanonicalFrame> {
        let declared = req.provider.canonical_source_bits();
        if declared.is_none() {
            anyhow::bail!(
                "unsupported precision: provider for '{}' has no qualified canonical path",
                req.provider_key
            );
        }
        let frame = self.decode(req, timeline)?;
        if frame.synthetic {
            anyhow::bail!("synthetic decoder frame cannot enter precision-aware renderer");
        }
        let canonical = ner_decoder::video_frame_to_canonical_with_color(
            &frame,
            &req.provider.decoded_color(),
        )?;
        validate_canonical_precision(&canonical, declared)
            .map_err(|e| anyhow::anyhow!("{e:?}: delivered format {:?} cannot carry declared {}-bit source", canonical.format(), declared.unwrap()))?;
        Ok(canonical)
    }
}

/// Production decoder: private, cancellable one-shot via the provider trait.
pub struct ProviderStillDecode;
impl StillDecode for ProviderStillDecode {
    fn decode(&self, req: &StillRequest, timeline: Arc<DecodeTimeline>) -> Result<VideoFrame> {
        let result = req.provider.decode_still_for(
            &req.provider_key,
            req.source_ms,
            Arc::clone(&req.cancel),
            timeline,
            STILL_DECODE_TIMEOUT,
        );
        // The executor calls the shared provider directly, bypassing the
        // wrapper's decode_still_for trace. Record the actual returned PTS
        // here for opt-in, bounded production scrub qualification.
        let frame = result.as_ref().ok();
        crate::preview_surface::trace_decode(
            &req.provider_key, req.generation, req.revision, req.request_id,
            req.source_ms, "executor_decode",
            if frame.is_some() { "frame" } else { "error" },
            frame.map(|f| f.data.as_slice()),
            frame.map(|f| (f.width, f.height)),
            frame.map(|f| f.pts_ms), frame.map(|f| f.synthetic),
        );
        result
    }

    fn decode_canonical(
        &self,
        req: &StillRequest,
        timeline: Arc<DecodeTimeline>,
    ) -> Result<ner_decoder::CanonicalFrame> {
        let declared = req.provider.canonical_source_bits();
        let Some(bits) = declared else {
            anyhow::bail!(
                "unsupported precision: provider for '{}' has no qualified canonical path",
                req.provider_key
            );
        };
        if bits > 8 {
            // Genuine high-bit-depth delivery: the provider's own canonical
            // decode (16-bit samples), never the RGBA8 still transport. The
            // request's cancellation token must travel with it: a superseded
            // still has to stop, not decode to its timeout.
            let canonical = req
                .provider
                .get_canonical_frame_cancellable(req.source_ms, Arc::clone(&req.cancel))?;
            validate_canonical_precision(&canonical, declared).map_err(|e| {
                anyhow::anyhow!(
                    "{e:?}: delivered format {:?} cannot carry declared {}-bit source",
                    canonical.format(),
                    bits
                )
            })?;
            Ok(canonical)
        } else {
            // ≤8-bit: bounded still transport + conversion with the
            // provider's true colour metadata.
            let frame = self.decode(req, timeline)?;
            if frame.synthetic {
                anyhow::bail!("synthetic decoder frame cannot enter precision-aware renderer");
            }
            let canonical = ner_decoder::video_frame_to_canonical_with_color(
                &frame,
                &req.provider.decoded_color(),
            )?;
            validate_canonical_precision(&canonical, declared).map_err(|e| {
                anyhow::anyhow!(
                    "{e:?}: delivered format {:?} cannot carry declared {}-bit source",
                    canonical.format(),
                    bits
                )
            })?;
            Ok(canonical)
        }
    }
}

/// True when two requests ask the decoder for the SAME cursor and source
/// time. Such a request is REUSABLE, not OBSOLETE: the in-flight/completed
/// decode produces exactly the pixels the newer request wants, so it must not
/// be cancelled or rejected as stale.
pub fn same_decode_target(a: &StillRequest, b: &StillRequest) -> bool {
    a.provider_key == b.provider_key && a.source_ref == b.source_ref
}

pub fn is_older(a: &StillIdentity, b: &StillIdentity) -> bool {
    (a.generation, a.revision, a.request_id) < (b.generation, b.revision, b.request_id)
}
pub fn is_newer(a: &StillIdentity, b: &StillIdentity) -> bool {
    (a.generation, a.revision, a.request_id) > (b.generation, b.revision, b.request_id)
}

/// Lifetime counters (plain-value snapshot for the perf artifact).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StillSnapshot {
    pub submitted: u64,
    pub delivered: u64,
    pub cancelled_pending: u64,
    pub cancelled_inflight: u64,
    pub rejected_stale: u64,
    pub timed_out: u64,
    pub quarantined: u64,
    pub unavailable: u64,
    pub decode_failed: u64,
    pub parked_for_live: u64,
    pub peak_pending: u64,
}

#[derive(Default)]
pub struct StillCounters {
    submitted: AtomicU64,
    delivered: AtomicU64,
    cancelled_pending: AtomicU64,
    cancelled_inflight: AtomicU64,
    rejected_stale: AtomicU64,
    timed_out: AtomicU64,
    quarantined: AtomicU64,
    unavailable: AtomicU64,
    decode_failed: AtomicU64,
    parked_for_live: AtomicU64,
    peak_pending: AtomicU64,
}
impl StillCounters {
    pub fn add(&self, counter: StillCounter) {
        let a = match counter {
            StillCounter::Submitted => &self.submitted,
            StillCounter::Delivered => &self.delivered,
            StillCounter::CancelledPending => &self.cancelled_pending,
            StillCounter::CancelledInflight => &self.cancelled_inflight,
            StillCounter::RejectedStale => &self.rejected_stale,
            StillCounter::TimedOut => &self.timed_out,
            StillCounter::Quarantined => &self.quarantined,
            StillCounter::Unavailable => &self.unavailable,
            StillCounter::DecodeFailed => &self.decode_failed,
            StillCounter::ParkedForLive => &self.parked_for_live,
            // PeakPending is a max, not an increment; handled by set_max.
            StillCounter::PeakPending => &self.peak_pending,
        };
        a.fetch_add(1, Ordering::Relaxed);
    }
    pub fn set_max(&self, counter: StillCounter, value: u64) {
        if let StillCounter::PeakPending = counter {
            self.peak_pending.fetch_max(value, Ordering::Relaxed);
        }
    }
    pub fn snapshot(&self) -> StillSnapshot {
        let g = |a: &AtomicU64| a.load(Ordering::Relaxed);
        StillSnapshot {
            submitted: g(&self.submitted), delivered: g(&self.delivered),
            cancelled_pending: g(&self.cancelled_pending), cancelled_inflight: g(&self.cancelled_inflight),
            rejected_stale: g(&self.rejected_stale), timed_out: g(&self.timed_out),
            quarantined: g(&self.quarantined), unavailable: g(&self.unavailable),
            decode_failed: g(&self.decode_failed), parked_for_live: g(&self.parked_for_live),
            peak_pending: g(&self.peak_pending),
        }
    }
}

#[derive(Clone, Copy)]
pub enum StillCounter {
    Submitted, Delivered, CancelledPending, CancelledInflight, RejectedStale,
    TimedOut, Quarantined, Unavailable, DecodeFailed, ParkedForLive, PeakPending,
}

/// Process-wide still-acquisition view for the perf artifact. Updated by the
/// executor at the same decision points as its instance counters; read by
/// `preview_perf::snapshot()` when exporting a report.
pub static STILL_LAST_CANCEL: Mutex<CancellationTimeline> = Mutex::new(CancellationTimeline {
    cancel_requested_us: 0, cancel_observed_us: 0, child_terminated_us: 0,
    child_reaped_us: 0, worker_released_us: 0, worker_quarantined_us: 0,
    next_request_start_us: 0,
});
pub static STILL_GLOBAL_DELIVERED: AtomicU64 = AtomicU64::new(0);
pub static STILL_GLOBAL_QUARANTINED: AtomicU64 = AtomicU64::new(0);
pub static STILL_GLOBAL_CANCELLED: AtomicU64 = AtomicU64::new(0);

pub fn publish_cancel_to_perf(t: CancellationTimeline) {
    *STILL_LAST_CANCEL.lock() = t;
    STILL_GLOBAL_CANCELLED.fetch_add(1, Ordering::Relaxed);
}

