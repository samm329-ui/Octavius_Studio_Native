//! `FrameProvider` adapter that routes still acquisition through the bounded
//! executor while keeping the shared lookup strictly non-blocking (v13 P4).
//!
//! WP1 delegation policy (all 22 `FrameProvider` methods classified):
//! - Delegate directly (pure metadata / non-blocking reads of the shared
//!   provider): dimensions, decode_config, duration, fps,
//!   canonical_source_bits, decoded_color, stall_summary,
//!   stream_diagnostics, frame_context, note_live_tick, note_frame_index,
//!   try_get_frame_for (non-blocking peek), prime_for[_consumer],
//!   set_still_decode_config (still-scoped field only).
//! - Through bounded still acquisition (blocking work): get_frame,
//!   get_canonical_frame (canonical outcome, executor-owned).
//! - Intentionally wrapper-specific: set_cancel_flag (no-op: request
//!   cancellation must never be installed into the shared live provider;
//!   it flows via the executor request flag + scheduler job token instead),
//!   set_loop_range / set_sequential_fetch (no-op: both hints target the
//!   live/export cursors; a still is random-access by definition),
//!   set_decode_config (delegates, for contract completeness — the still
//!   path itself uses set_still_decode_config and never calls this).
//!
//! A completeness test (still_acquisition_tests) pins this table against a
//! sentinel provider so a future trait method cannot silently default.

use super::still_acquisition::StillExecutor;
use super::still_acquisition_types::{
    validate_canonical_precision, StillError, StillRequest, STILL_RENDER_BUDGET,
};
use crate::preview_loop::StillQuality;
use crate::preview_diag::Correlation;
use anyhow::{anyhow, Result};
use ner_decoder::{DecodeTimeline, FrameProvider, VideoFrame};
use ner_protocol::perf::StillSourceRef;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Wraps one cached shared provider for the duration of one still render.
///
/// `try_get_frame_for` stays a pure non-blocking peek on the shared cursor.
/// Only `get_frame` / `get_canonical_frame` (the still/blocking paths) may
/// submit to the executor. Cancellation reaches the private decode through
/// the request flag and the scheduler job token polled by the ticket wait;
/// it is NEVER installed on `shared`.
#[derive(Clone)]
pub struct StillAcquiringProvider {
    shared: Arc<dyn FrameProvider>,
    executor: Arc<StillExecutor>,
    provider_key: String,
    generation: u64,
    revision: u64,
    request_id: u64,
    parent_render_request_id: Option<u64>,
    quality: StillQuality,
    cancel: Arc<AtomicBool>,
    /// Still-scoped decode geometry (WP2.2), forwarded only to the shared
    /// provider's still-scoped field via `set_still_decode_config`.
    #[allow(dead_code)]
    still_config: ner_decoder::PreviewDecodeConfig,
    /// Absolute deadline for the whole render (WP4.2): every dependency's
    /// ticket wait is clamped to the remaining slice, never multiplied.
    render_deadline: Option<Instant>,
    /// Render-scheduler job token (WP4.1): supersession wakes a blocked
    /// ticket wait promptly instead of riding out the epoch flag.
    job_cancel: Option<Arc<AtomicBool>>,
}

impl StillAcquiringProvider {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        shared: Arc<dyn FrameProvider>,
        executor: Arc<StillExecutor>,
        provider_key: String,
        generation: u64,
        revision: u64,
        request_id: u64,
        quality: StillQuality,
        cancel: Arc<AtomicBool>,
        still_config: ner_decoder::PreviewDecodeConfig,
        render_deadline: Option<Instant>,
        job_cancel: Option<Arc<AtomicBool>>,
    ) -> Self {
        // Install still-scoped geometry on the shared provider's dedicated
        // still field at wrap time. This never touches the live decode
        // configuration the streaming windows negotiated under.
        shared.set_still_decode_config(still_config);
        Self {
            shared,
            executor,
            provider_key,
            generation,
            revision,
            request_id,
            parent_render_request_id: None,
            quality,
            cancel,
            still_config,
            render_deadline,
            job_cancel,
        }
    }

    pub fn with_parent_render_request_id(mut self, id: Option<u64>) -> Self {
        self.parent_render_request_id = id;
        self
    }

    /// Effective ticket deadline: the render's absolute budget clamped by
    /// the per-attempt bound (one decode attempt + cancel-to-release).
    fn ticket_deadline(&self) -> Instant {
        let attempt = Instant::now()
            + Duration::from_millis(
                super::still_acquisition_types::STILL_DECODE_TIMEOUT.as_millis() as u64
                    + super::still_acquisition_types::CANCEL_TO_RELEASE_BOUND.as_millis() as u64,
            );
        match self.render_deadline {
            Some(render_deadline) => attempt.min(render_deadline),
            None => attempt,
        }
    }

    /// Default render deadline for callers that do not thread one (tests,
    /// legacy synchronous path): one unified budget from now.
    pub fn default_render_deadline() -> Instant {
        Instant::now() + STILL_RENDER_BUDGET
    }

    fn build_request(&self, time_ms: f64, canonical: bool, diagnostic_id: u64) -> StillRequest {
        StillRequest {
            diagnostic_id,
            parent_render_request_id: self.parent_render_request_id,
            request_id: self.request_id,
            generation: self.generation,
            revision: self.revision,
            provider_key: self.provider_key.clone(),
            source_ref: StillSourceRef::from_source_ms(time_ms),
            source_ms: time_ms,
            quality: self.quality,
            canonical,
            cancel: Arc::clone(&self.cancel),
            correlation: Correlation::new(self.request_id, 0, self.generation, self.revision, time_ms),
            provider: self.shared.clone(),
        }
    }
}

impl FrameProvider for StillAcquiringProvider {
    fn dimensions(&self) -> (u32, u32) { self.shared.dimensions() }
    fn set_decode_config(&self, c: ner_decoder::PreviewDecodeConfig) { self.shared.set_decode_config(c); }
    fn decode_config(&self) -> ner_decoder::PreviewDecodeConfig { self.shared.decode_config() }
    fn set_still_decode_config(&self, c: ner_decoder::PreviewDecodeConfig) {
        self.shared.set_still_decode_config(c);
    }
    fn duration_ms(&self) -> f64 { self.shared.duration_ms() }
    fn fps(&self) -> f64 { self.shared.fps() }
    /// Precision metadata describes the SOURCE the shared provider serves; the
    /// wrapper only re-routes acquisition and never changes sample precision.
    /// Without this forward the FP16 executor sees the trait default (`None`)
    /// and rejects every still, even for an 8-bit source whose decoder is
    /// qualified.
    fn canonical_source_bits(&self) -> Option<u8> { self.shared.canonical_source_bits() }
    /// Colour metadata is the shared provider's probed record — the wrapper
    /// must expose it verbatim or canonical conversion silently assumes
    /// sRGB for every still (WP1.1).
    fn decoded_color(&self) -> ner_decoder::DecodedColorMetadata { self.shared.decoded_color() }
    fn stall_summary(&self) -> Option<ner_decoder::DecodeStallSummary> { self.shared.stall_summary() }
    fn stream_diagnostics(&self) -> Option<ner_decoder::StreamDiagnostics> { self.shared.stream_diagnostics() }
    fn note_live_tick(&self, tick: u64) { self.shared.note_live_tick(tick); }
    fn frame_context(&self) -> Option<u64> { self.shared.frame_context() }
    fn note_frame_index(&self, i: u64) { self.shared.note_frame_index(i); }

    /// Intentional no-op (WP1.1): installing request cancellation into the
    /// shared live provider would abort unrelated live decode waits.
    /// Cancellation flows through the executor request flag and the
    /// scheduler job token polled in the ticket wait instead.
    fn set_cancel_flag(&self, _cancel: Option<Arc<AtomicBool>>) {}

    /// Intentional no-op for stills: loop retention is a live-playback hint
    /// applied to the unwrapped providers by the live path. A still is
    /// random-access; retaining loop frames through this wrapper would
    /// mutate live memo state.
    fn set_loop_range(&self, _range: Option<(f64, f64)>) {}

    /// Intentional no-op for stills: the sequential-fetch hint suppresses
    /// memo insertion for export-ordered reads. Still acquisition is
    /// per-request random access and must not change live memo policy.
    fn set_sequential_fetch(&self, _enabled: bool) {}

    /// Non-blocking shared peek — the definitive primary rule.
    fn try_get_frame(&self, time_ms: f64) -> Option<VideoFrame> {
        self.shared.try_get_frame(time_ms)
    }
    fn try_get_frame_for(&self, consumer: &str, time_ms: f64) -> Option<VideoFrame> {
        self.shared.try_get_frame_for(consumer, time_ms)
    }

    /// Non-blocking canonical peek delegates to the shared provider: it
    /// performs no blocking work by contract, so no executor round-trip is
    /// needed (or permitted to be skipped silently — the shared provider's
    /// own NotReady/Unsupported distinction propagates unchanged).
    fn try_get_canonical_frame_for(
        &self,
        consumer: &str,
        time_ms: f64,
    ) -> Result<ner_decoder::CanonicalFetch> {
        let result = self.shared.try_get_canonical_frame_for(consumer, time_ms);
        let (status, bytes, dimensions) = match &result {
            Ok(ner_decoder::CanonicalFetch::Frame(frame)) => ("frame", Some(frame.data.as_slice()),
                Some((frame.descriptor.width, frame.descriptor.height))),
            Ok(ner_decoder::CanonicalFetch::NotReady) => ("not_ready", None, None),
            Ok(ner_decoder::CanonicalFetch::UnsupportedPrecision) => ("unsupported_precision", None, None),
            Err(_) => ("error", None, None),
        };
        crate::preview_surface::trace_decode(&self.provider_key, self.generation, self.revision,
            self.request_id, time_ms, "canonical_peek", status, bytes, dimensions, None, None);
        result
    }

    /// The ONLY blocking RGBA8 path: shared peek first, private executor on miss.
    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> {
        let diagnostic_id = crate::preview_production_diag::next_acquisition();
        let req = self.build_request(time_ms, false, diagnostic_id);
        req.diagnostic("peek_begin", || serde_json::Value::Null);
        if let Some(frame) = self.shared.try_get_frame_for(&self.provider_key, time_ms) {
            req.diagnostic("peek_hit", || serde_json::json!({"pts_ms":frame.pts_ms,"synthetic":frame.synthetic}));
            crate::preview_surface::trace_decode(&self.provider_key, self.generation, self.revision,
                self.request_id, time_ms, "rgba_peek", "frame", Some(&frame.data),
                Some((frame.width, frame.height)), Some(frame.pts_ms), Some(frame.synthetic));
            return Ok(frame);
        }
        req.diagnostic("peek_miss", || serde_json::Value::Null);
        let diagnostic_req = crate::preview_production_diag::enabled().then(|| req.clone());
        let ticket = self.executor.submit(req);
        let deadline = self.ticket_deadline();
        let outcome = ticket.wait_detailed(&self.executor, deadline, self.job_cancel.clone());
        if let Some(req) = diagnostic_req {
            req.diagnostic("still_wait_complete", || serde_json::json!({
                "disposition":match &outcome { (Ok(_), _) => "accepted".to_string(), (Err(e), _) => format!("{e:?}") },
                "original_error":outcome.1,
                "job_cancelled":self.job_cancel.as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire))
            }));
        }
        match outcome {
            (Ok(frame), _) => Ok(frame),
            (Err(e), cause) => Err(anyhow!("still acquisition rejected: {e:?}: {}", cause.unwrap_or_default())),
        }
    }

    /// Canonical still acquisition (WP1.2): executor-owned, colour-correct,
    /// precision-validated. ≤8-bit sources may be served from a non-blocking
    /// shared peek converted with the provider's true colour record;
    /// deeper sources always take the bounded executor canonical decode,
    /// which delivers genuine high-bit-depth samples or fails explicitly.
    fn get_canonical_frame(
        &self,
        time_ms: f64,
    ) -> Result<ner_decoder::CanonicalFrame> {
        let diagnostic_id = crate::preview_production_diag::next_acquisition();
        let req = self.build_request(time_ms, true, diagnostic_id);
        req.diagnostic("canonical_acquisition_begin", || serde_json::Value::Null);
        let declared = self.shared.canonical_source_bits();
        let Some(bits) = declared else {
            anyhow::bail!(
                "unsupported precision: provider for '{}' has no qualified canonical path",
                self.provider_key
            );
        };
        if bits <= 8 {
            if let Some(frame) = self.shared.try_get_frame_for(&self.provider_key, time_ms) {
                req.diagnostic("canonical_peek_hit", || serde_json::json!({"pts_ms":frame.pts_ms,"synthetic":frame.synthetic}));
                if frame.synthetic {
                    anyhow::bail!("synthetic decoder frame cannot enter precision-aware renderer");
                }
                let canonical = ner_decoder::video_frame_to_canonical_with_color(
                    &frame,
                    &self.shared.decoded_color(),
                )?;
                validate_canonical_precision(&canonical, declared).map_err(|e| {
                    anyhow::anyhow!("{e:?}: delivered format {:?} cannot carry declared {}-bit source", canonical.format(), bits)
                })?;
                return Ok(canonical);
            }
        }
        let diagnostic_req = crate::preview_production_diag::enabled().then(|| req.clone());
        let ticket = self.executor.submit(req);
        let deadline = self.ticket_deadline();
        let outcome = ticket.wait_canonical_detailed(&self.executor, deadline, self.job_cancel.clone());
        if let Some(req) = diagnostic_req {
            req.diagnostic("still_wait_complete", || serde_json::json!({
                "disposition":match &outcome { (Ok(_), _) => "accepted".to_string(), (Err(e), _) => format!("{e:?}") },
                "original_error":outcome.1,
                "job_cancelled":self.job_cancel.as_ref().is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire))
            }));
        }
        match outcome {
            (Ok(frame), carrier) => {
                let _ = carrier;
                validate_canonical_precision(&frame, declared).map_err(|e| {
                    anyhow::anyhow!("{e:?}: delivered format {:?} cannot carry declared {}-bit source", frame.format(), bits)
                })?;
                Ok(frame)
            }
            (Err(e), cause) => Err(anyhow!(
                "still canonical acquisition rejected: {e:?}: {}",
                cause.unwrap_or_default()
            )),
        }
    }

    /// Delegate to the shared provider's private one-shot factory. For
    /// GStreamer this now resolves to the provider-owned dedicated still
    /// session; for FFmpeg providers it stays a private one-shot decode.
    /// The shared live cursor is never touched by either.
    fn decode_still_for(
        &self,
        consumer: &str,
        source_ms: f64,
        cancel: Arc<AtomicBool>,
        timeline: Arc<DecodeTimeline>,
        timeout: Duration,
    ) -> Result<VideoFrame> {
        let result = self.shared.decode_still_for(consumer, source_ms, cancel, timeline, timeout);
        let frame = result.as_ref().ok();
        crate::preview_surface::trace_decode(&self.provider_key, self.generation, self.revision,
            self.request_id, source_ms, "private_decode", if frame.is_some() { "frame" } else { "error" },
            frame.map(|f| f.data.as_slice()), frame.map(|f| (f.width, f.height)),
            frame.map(|f| f.pts_ms), frame.map(|f| f.synthetic));
        result
    }

    fn prime_for(&self, time_ms: f64) { self.shared.prime_for(time_ms); }
    fn prime_for_consumer(&self, consumer: &str, time_ms: f64) {
        self.shared.prime_for_consumer(consumer, time_ms);
    }
}

// Compile-time guard: the adapter must be object-safe and Send+Sync like the
// trait it implements (used behind Arc<dyn FrameProvider> in snapshots).
const _: fn() = || {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<StillAcquiringProvider>();
    let _ = StillError::Cancelled;
};
