use crate::*;
use std::sync::atomic::Ordering;
use super::perf::*;

/// Delivery-side congestion gate (Stage 1V/1W evidence): shed frame
/// sends well before the 64 MiB stream soft cap so the shared UI
/// pump is never buried under dozens of queued frame fetches ahead
/// of command invokes. At 1.08 MiB/frame this admits roughly seven
/// frames in flight; newest-wins ring coalescing covers the drops.
const DELIVERY_INFLIGHT_GATE_BYTES: usize = 4 * 1024 * 1024;
/// Absolute upper bound for a single oversized frame (64 MiB, PREV-N1).
const DELIVERY_ABSOLUTE_FRAME_BUDGET: usize = 64 * 1024 * 1024;

/// Explicit oversized-frame admission state machine (PREV-N1 / C3.6).
#[derive(Debug, Default)]
pub(crate) struct OversizedAdmissionGate {
    oversized_in_flight: bool,
}

impl OversizedAdmissionGate {
    pub fn admit(&mut self, inflight_bytes: usize, frame_len: usize) -> bool {
        if inflight_bytes == 0 {
            self.oversized_in_flight = false;
            if frame_len > DELIVERY_ABSOLUTE_FRAME_BUDGET {
                return false;
            }
            if frame_len > DELIVERY_INFLIGHT_GATE_BYTES {
                self.oversized_in_flight = true;
            }
            true
        } else {
            if self.oversized_in_flight {
                return false;
            }
            inflight_bytes.saturating_add(frame_len) <= DELIVERY_INFLIGHT_GATE_BYTES
        }
    }
}

/// Phase 5: build the composition identity for a live frame from the current
/// snapshot's required sources (every visible media dependency).
fn live_composition(state: &AppState, identity: &crate::preview_identity::FramePublishIdentity) -> crate::monitor_presentation::CompositionIdentity {
    use crate::monitor_presentation::*;
    let sources: Vec<String> = state.preview_snapshot.current()
        .map(|s| s.required_sources.clone())
        .unwrap_or_default();
    let structure: Vec<CompositionStructureEntry> = sources.iter().enumerate()
        .map(|(i, key)| CompositionStructureEntry {
            clip_id: key.clone(), provider_key: key.clone(),
            trim_from_us: 0, trim_to_us: 0, source_mapping_id: format!("{key}#{i}"),
        })
        .collect();
    let positions = structure.iter().enumerate()
        .map(|(i, _)| DependencyPosition {
            structure_index: i,
            source_media_us: identity.timestamp_us,
            frame_index: -1,
        })
        .collect();
    CompositionIdentity {
        kind: identity.kind.as_u32(), context_id: identity.context_id,
        generation: identity.generation, revision: identity.revision,
        frame_index: identity.frame_index, timestamp_us: identity.timestamp_us,
        sequence: 0, structure,
        frame_position: EvaluatedFramePosition { per_dependency: positions },
    }
}

/// P0: compute the live-frame presentation decision from REAL timing, BEFORE
/// the frame reaches any sink, so `Drop`/`HoldPrevious` genuinely gate
/// delivery instead of only updating telemetry counters.
///
/// The candidate is the exact composition this frame registers in the sidecar
/// on send, so the two-layer identity predicate is the same one the old
/// post-send gate applied (the sidecar copy differs only in `sequence`, which
/// the predicate does not compare). No sidecar lookup is possible yet — the
/// sequence is assigned by `send_frame_with_composition` — but the predicate
/// result is identical, and the sidecar registration still happens on send.
///
/// All timing inputs are measured, not invented:
///   * `age_us`      — this frame's monotonic receipt→decision age, carried by
///                     its own descriptor (`FrameDescriptor::received_at`).
///   * deadline/grace — the exact rational frame duration from the project's
///                     frame rate, with a bounded four-cell grace window.
///   * audio master/drift — atomics refreshed by the 8 ms playback clock from
///                     a real `AudioSession::clock_playhead_ms()` sample.
///   * newer_available — whether a newer frame has entered the ring since
///                     this frame was taken (real ring queue depth).
///   * coverage — the unspent part of this frame's display interval.
fn live_presentation_decision(
    state: &AppState,
    composition: &crate::monitor_presentation::CompositionIdentity,
    age_us: i64,
    newer_available: bool,
    deadline_us: i64,
    grace_us: i64,
) -> (crate::monitor_presentation::PresentationDecision, bool) {
    use crate::monitor_presentation::*;
    let req = CompositionRequestIdentity {
        kind: composition.kind, context_id: composition.context_id,
        generation: composition.generation, revision: composition.revision,
        structure: composition.structure.clone(),
        requested_positions: composition.frame_position.clone(),
        requested_project_timeline_us: composition.timestamp_us,
        sequence_at_decision: composition.sequence,
    };
    let matches = composition_matches(&req, composition, source_position_tolerance_us(25.0, 0));
    let audio_master = state.audio_clock_master.load(Ordering::Relaxed);
    let drift_us = state.av_drift_us.load(Ordering::Relaxed);
    // Coverage is the remaining share of this frame's presentation interval.
    // A frame already past its deadline has zero coverage, which makes
    // PresentLate preferable to a black gap while still inside grace.
    let coverage_us = deadline_us.saturating_sub(age_us);
    let decision = decide(
        &state.monitor_state.snapshot(), Some(&req), composition,
        age_us, deadline_us, grace_us,
        audio_master, drift_us, newer_available, coverage_us, matches,
    );
    (decision, matches)
}

/// Delivery worker ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â owns presentation selection.
///
/// Takes the newest ready frame from the preview ring and hands it to the
/// configured sink: WebView2 shared buffers on Windows, PNG/base64 only as
/// the compatibility fallback. Decoupling this from the renderer is what
/// stops a busy React main thread from backpressuring the render worker.
pub(crate) fn spawn_delivery_worker(app: tauri::AppHandle) {
    let supervisor = app.state::<AppState>().supervisor.clone();
    let registered = supervisor.spawn_thread("preview-delivery-worker", move |stop| {
        // Same diagnostic-only guard as the render worker: records an
        // unwinding panic, then re-raises it.
        preview_diag::run_guarded(move || {
            delivery_worker_main(app, stop);
            Ok(())
        });
    });
    match registered {
        Ok(_) => preview_diag::diag().event(
            "worker",
            "delivery-spawned",
            preview_diag::Correlation::default(),
            0,
            Some("preview-delivery-worker".into()),
        ),
        Err(error) => tracing::error!(
            target: "lifecycle",
            "[SUPERVISOR] preview-delivery-worker registration failed: {error}"
        ),
    }
}

/// Bounded ring take so shutdown can stop delivery.
///
/// `PreviewRing` currently exposes only an unbounded condition-variable wait,
/// and `preview_pipeline/ring.rs` is outside this increment's authorised file
/// set. Polling the existing non-blocking `take_latest` at 5 ms keeps the
/// delivery thread responsive to shutdown without changing the ring's public
/// contract. A future ring-level wake API would remove this poll.
fn take_latest_or_stop(
    ring: &preview_pipeline::PreviewRing,
    stop: &tokio_util::sync::CancellationToken,
) -> Option<(preview_pipeline::RenderedFrame, preview_pipeline::FrameDescriptor, u64)> {
    loop {
        if stop.is_cancelled() {
            return None;
        }
        if let Some(taken) = ring.take_latest() {
            return Some(taken);
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Publish-time identity predicate. A frame may only reach FrameStream while
/// the generation AND content revision it was rendered from are still current.
pub(crate) fn publish_identity_is_current(
    frame_generation: u64,
    frame_revision: u64,
    current_generation: u64,
    current_revision: u64,
) -> bool {
    frame_generation == current_generation && frame_revision == current_revision
}

/// Whether a native-presentation outcome must fall through to the ORPV/
/// WebView send with the frame intact. Only an actual swapchain
/// presentation (`Presented`) completes delivery natively; `Skipped`
/// (texture-less frame, swapchain timeout, surface raced inactive) and
/// `Err` (genuine failure — `present` has already deactivated and hidden
/// the surface) both fall through so the frame is never dropped.
pub(crate) fn native_result_falls_through(
    result: &Result<ner_gpu::PresentResult, String>,
) -> bool {
    !matches!(result, Ok(ner_gpu::PresentResult::Presented))
}

pub(crate) fn delivery_worker_main(
    app: tauri::AppHandle,
    stop: tokio_util::sync::CancellationToken,
) {
    use crate::monitor_presentation::PresentationDecision;
    // The throttle stamp for the PRESENTATION line (one per second).
    let last_present_line_ms = std::sync::Mutex::new(0u64);
    let mut admission_gate = OversizedAdmissionGate::default();
    // Frames taken out of the ring are removed from PreviewRing accounting
    // immediately inside take_latest, yet remain heap/GPU-resident on this
    // stack across the delivery body. Track that window per worker with an
    // RAII reset so every `continue`/early-exit path clears the charge.
    let delivery_held_accounting = ner_protocol::resource_pressure::SubsystemAccounting::new(
        ner_protocol::resource_pressure::SubsystemMemory::DeliveryHeldFrame,
    );
    struct DeliveryHeldReset<'a>(&'a ner_protocol::resource_pressure::SubsystemAccounting);
    impl Drop for DeliveryHeldReset<'_> {
        fn drop(&mut self) {
            self.0.set(0);
        }
    }
    loop {
        if stop.is_cancelled() {
            break;
        }
        let state = app.state::<AppState>();
        let _take_t0 = std::time::Instant::now();
        // Newest-wins take with a bounded shutdown poll (see
        // `take_latest_or_stop`). A burst of publications still delivers one
        // frame.
        let Some((frame, descriptor, coalesced)) =
            take_latest_or_stop(&state.preview_delivery, &stop)
        else {
            break;
        };
        delivery_held_accounting.set(preview_pipeline::frame_retained_bytes(&frame));
        let _held_reset = DeliveryHeldReset(&delivery_held_accounting);
        if stop.is_cancelled() {
            state.preview_delivery.release(descriptor.slot());
            break;
        }
        // MEASUREMENT ONLY: carry the frame's stage stamps and mark consumption.
        let mut frame_timings = descriptor.timings;
        frame_timings.delivery_take_at = Some(std::time::Instant::now());
        state.perf.increment_by("render-loop.coalesced", coalesced);
        trace_counter(state.inner(), "render-loop.consumed");
        // Boundary 6/7 discriminator: a DELIVERY worker that stopped taking is a
        // different failure from a producer that stopped publishing. The wait
        // duration makes a wedged consumer visible (unbounded `last_wait_us`
        // alongside a flat `delivery_takes`).
        let _deliv_corr = preview_diag::Correlation {
            frame_index: descriptor.frame_index(),
            transport_sequence: descriptor.sequence(),
            generation: descriptor.generation(),
            revision: descriptor.revision(),
            time_us: descriptor.timestamp_us(),
            at_ms: preview_diag::now_ms(),
        };
        preview_diag::diag()
            .delivery_take(_take_t0.elapsed().as_micros() as u64, _deliv_corr, coalesced);
        crate::mds::on_delivery_take(&descriptor, coalesced);
        let delivered_frame_index = frame.key.frame_index;
        let delivered_time_ms = frame.time_ms;
        tracing::debug!(
            target: "native_preview",
            frame = delivered_frame_index,
            slot = descriptor.slot(),
            ring_sequence = descriptor.ring_sequence(),
            coalesced = coalesced,
            "[NATIVE-PREVIEW][CONSUMER] ring slot taken",
        );
        tracing::debug!(
            target: "native_preview",
            delivered_frame = delivered_frame_index,
            delivered_time_ms = delivered_time_ms,
            control_sequence = descriptor.sequence(),
            ring_sequence = descriptor.ring_sequence(),
            descriptor_timestamp_us = descriptor.timestamp_us(),
            descriptor_width = descriptor.width(),
            descriptor_height = descriptor.height(),
            descriptor_stride = descriptor.stride(),
            descriptor_generation = descriptor.generation(),
            descriptor_revision = descriptor.revision(),
            descriptor_pixel_source = ?descriptor.pixel_source(),
            descriptor_slot = descriptor.slot(),
            has_encoded_png = frame.encoded_png.is_some(),
            "delivery.take",
        );

        // The sink consumes the frame; the slot is released only after it
        // accepts or copies the pixels, so the renderer can never overwrite
        // a frame presentation is still reading.
        //
        // Phase 0: `delivery.stream` is the transport half of the frame
        // budget. `render.frame.total` says how long the CPU spent producing
        // pixels; without this number the gap between "Rust rendered in X ms"
        // and "the WebGPU canvas received it" is invisible.
        let _sink_t0 = std::time::Instant::now();
        // Publish-time revalidation. Hold the gate ONLY for the identity
        // snapshot/decision, then release it BEFORE `send_frame`. Holding it
        // across the IPC send stalled every edit/recovery command behind a
        // slow WebView2 channel (60 s timeouts with 4K media). A second lock
        // free check immediately below narrows the window, and the frontend
        // ORPV v2 admission gate is the final defence against a frame from a
        // superseded era.
        let (current_generation, current_revision) = {
            let _publish_gate = state.publish_gate.lock();
            (
                state.preview_generation.load(std::sync::atomic::Ordering::Acquire),
                state.preview_snapshot.revision(),
            )
        };
        if !publish_identity_is_current(
            descriptor.generation(),
            descriptor.revision(),
            current_generation,
            current_revision,
        ) {
            state.perf.increment("render-loop.stale-at-delivery");
            state.render_scheduler.record_obsolete_discard();
            tracing::debug!(
                target: "native_preview",
                frame = frame.key.frame_index,
                frame_generation = descriptor.generation(),
                current_generation,
                frame_revision = descriptor.revision(),
                current_revision,
                "[NATIVE-PREVIEW][CONSUMER] stale frame dropped at publish"
            );
            state.preview_delivery.release(descriptor.slot());
            continue;
        }
        // Re-check without the gate, immediately before the send.
        if !publish_identity_is_current(
            descriptor.generation(),
            descriptor.revision(),
            state.preview_generation.load(std::sync::atomic::Ordering::Acquire),
            state.preview_snapshot.revision(),
        ) {
            state.perf.increment("render-loop.stale-at-delivery");
            state.render_scheduler.record_obsolete_discard();
            state.preview_delivery.release(descriptor.slot());
            continue;
        }
        // Publication age = ring production timestamp -> this presentation.
        // This is independent of request-to-completion latency. The same
        // monotonic value drives the deadline decision below, so telemetry
        // and policy cannot disagree about how old this frame is.
        let age_us = descriptor.received_at().elapsed().as_micros() as i64;
        state.render_scheduler.record_publication_age_us(age_us as u64);
        let identity = crate::preview_identity::FramePublishIdentity {
            kind: crate::preview_identity::PreviewContextKind::Live,
            context_id: state.frame_stream.context_id(),
            generation: descriptor.generation(),
            revision: descriptor.revision(),
            frame_index: frame.key.frame_index,
            timestamp_us: descriptor.timestamp_us(),
        };
        let composition = live_composition(&*state, &identity);
        // P0: REAL deadline decision, taken BEFORE any sink sees this frame.
        // The deadline is the exact rational frame duration from the project
        // timebase; grace is bounded to four frame cells. `newer_available`
        // is the real ring queue depth: a frame published after this one was
        // taken is the only legitimate reason to drop instead of present.
        let rate = crate::commands::content_frame_rate(state.inner());
        let frame_deadline_us = preview_pipeline::frame_deadline_rate(rate).as_micros() as i64;
        let grace_us = frame_deadline_us.saturating_mul(4);
        let newer_available = state.preview_delivery.ready_len() > 0;
        let (decision, matches) = live_presentation_decision(
            &*state, &composition, age_us, newer_available, frame_deadline_us, grace_us,
        );
        let first = state.monitor_state.counters().first_frame_accepted == 0;
        let decision_key: &'static str = match decision {
            PresentationDecision::Present => "Present",
            PresentationDecision::PresentLate => "PresentLate",
            PresentationDecision::Drop => "Drop",
            PresentationDecision::HoldPrevious => "HoldPrevious",
            PresentationDecision::ReportFailure => "ReportFailure",
        };
        if !matches!(decision, PresentationDecision::Present | PresentationDecision::PresentLate) {
            // Drop/HoldPrevious is a PRESENTATION decision only. The retained
            // image stays on screen, audio keeps playing, and the 8 ms clock
            // keeps publishing desired frames — nothing here touches either
            // transport. Newest-wins is preserved: the ring already coalesced
            // older frames and the generation/revision fences above already
            // rejected obsolete ones before this point.
            state.note_presentation_decision(decision, first);
            state.monitor_state.on_buffering(descriptor.sequence());
            state.perf.increment(if decision == PresentationDecision::Drop {
                "render-loop.presentation-dropped"
            } else {
                "render-loop.presentation-held"
            });
            state.perf.frame_latency.record_frame(frame_timings, decision_key, age_us);
            tracing::debug!(
                target: "native_preview",
                frame = delivered_frame_index,
                age_us,
                deadline_us = frame_deadline_us,
                ?decision,
                "[NATIVE-PREVIEW][PRESENT] frame withheld by deadline decision",
            );
            state.preview_delivery.release(descriptor.slot());
            continue;
        }
        // In-flight bound: when sent-but-unacked ORPV bytes pass the
        // delivery gate, the consumer is behind — release the slot
        // without paying tap/send copies and let newest-wins
        // coalescing move on. The gate sits far below the stream
        // soft cap so frame work queued on the shared UI pump stays
        // shallow and Play/Pause/Seek invokes are never queued
        // behind dozens of frame fetches.
        let inflight = state.frame_stream.inflight_bytes();
        let frame_len = frame.rgba.len();
        if !admission_gate.admit(inflight, frame_len) {
            state.perf.increment("render-loop.stream-backpressured");
            preview_diag::diag().sink_outcome("stream-backpressured", _deliv_corr, 0, None);
            state.preview_delivery.release(descriptor.slot());
            std::thread::sleep(std::time::Duration::from_millis(2));
            continue;
        }
        // Only a frame the decision admitted may reach the analysis tap;
        // scopes must never analyse a frame the monitor withheld.
        // MEASUREMENT ONLY: tap copy cost split out of delivery.sink.
        let tap_t0 = std::time::Instant::now();
        state.preview_tap.tap_with_context(
            &frame,
            &descriptor,
            state.frame_stream.context_id(),
            crate::preview_identity::PreviewContextKind::Live.as_u32(),
        );
        trace_perf(state.inner(), "delivery.tap", tap_t0);
        // Native presentation branch. Fail-closed: any genuine error
        // deactivates (and hides) the surface inside `present`. Only an
        // actual swapchain presentation completes delivery here; every
        // other outcome — texture-less skip, swapchain timeout, or error —
        // falls through to the ORPV/WebView send below with the frame
        // intact, so a native miss never drops the frame. The identity
        // gate above is shared.
        if crate::preview_surface::active_for(&*state) {
            let sink_started = std::time::Instant::now();
            let result = crate::preview_surface::present(&state, &frame);
            if let Err(error) = &result {
                state.perf.increment("render-loop.native-present-failed");
                tracing::warn!(target: "native_preview", error = %error,
                    "[NATIVE-PREVIEW][SINK] native presentation failed");
            }
            let presented = !native_result_falls_through(&result);
            if presented {
                state.perf.increment("render-loop.native-presented");
                let sink_us = sink_started.elapsed().as_micros() as u64;
                let previous = state.preview_sink_us_ema.load(Ordering::Relaxed);
                let next = if previous == 0 {
                    sink_us
                } else {
                    (previous.saturating_mul(7).saturating_add(sink_us)) / 8
                };
                state.preview_sink_us_ema.store(next, Ordering::Relaxed);
                // The decision admitted this frame and the GPU→GPU blit
                // succeeded: record the same accepted-presentation state the
                // WebView leg records below.
                state.note_composition_accepted(composition.clone(), matches);
                state.note_presentation_decision(decision, first);
                preview_diag::diag().sink_outcome("native-present-ok", _deliv_corr, 0, None);
                let mut last_line = last_present_line_ms
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let now_ms = preview_diag::now_ms();
                if now_ms.saturating_sub(*last_line) >= 1000 {
                    *last_line = now_ms;
                    // `sink_us` above is CPU submit time for a GPU→GPU blit,
                    // NOT a readback or a GPU execution time. Label it honestly
                    // so the A/B comparison is not mistaken for a copy cost.
                    tracing::info!(
                        target: "native_preview",
                        frame = delivered_frame_index,
                        stage = "gpu-blit-submit",
                        "[NATIVE-PREVIEW][PRESENT] frame presented to native swapchain",
                    );
                }
                // MEASUREMENT ONLY: no IPC on the native surface path.
                state
                    .perf
                    .frame_latency
                    .record_frame(frame_timings, decision_key, age_us);
                // Same slot contract as the channel path (L248): a dropped
                // frame must never wedge its slot in CONSUMED.
                state.preview_delivery.release(descriptor.slot());
                continue;
            }
            // Fall through: the ORPV send below delivers this frame and
            // releases the slot exactly once (its own completion path).
        }
        // MEASUREMENT ONLY: the IPC send boundary for this frame.
        frame_timings.ipc_send_at = Some(std::time::Instant::now());
        let (outcome, _sequence) = state.frame_stream.send_frame_with_composition(
            &frame, &identity, &state.presentation_sidecar, composition.clone(),
        );
        if matches!(outcome, crate::frame_stream::StreamSend::Sent) {
            // The decision above gated this send; only a frame that reached
            // the canvas becomes the accepted current presentation.
            state.note_composition_accepted(composition, matches);
            state.note_presentation_decision(decision, first);
        } else {
            state.presentation_sidecar.note_frame_rejected();
        }
        trace_perf(state.inner(), "delivery.sink", _sink_t0);
        // Delivery latency EMA â€” the sink half of the latency lead. Only a
        // frame that actually reached the frontend (Sent) may move it: it is
        // the only outcome where pixels experienced this pipeline.
        if matches!(outcome, crate::frame_stream::StreamSend::Sent) {
            let sink_us = _sink_t0.elapsed().as_micros() as u64;
            let prev = state.preview_sink_us_ema.load(Ordering::Relaxed);
            let next = if prev == 0 {
                sink_us
            } else {
                (prev.saturating_mul(7).saturating_add(sink_us)) / 8
            };
            state.preview_sink_us_ema.store(next, Ordering::Relaxed);
        }
        // MEASUREMENT ONLY: record the completed frame regardless of sink outcome.
        state
            .perf
            .frame_latency
            .record_frame(frame_timings, decision_key, age_us);
        // Release even on failure: a dropped frame is recoverable and must
        // never wedge its slot in CONSUMED.
        state.preview_delivery.release(descriptor.slot());
        match outcome {
            crate::frame_stream::StreamSend::Sent => {
                state.perf.increment("render-loop.stream-sent");
                preview_diag::diag().sink_outcome("stream-ok", _deliv_corr, 0, None);
                // Stage B: first ORPV frame carrying this content revision was
                // actually sent to the canvas. Emits once per revision.
                crate::preview_edit_trace::trace_first_frame_sent(
                    crate::preview_diag::diag(),
                    _deliv_corr.revision,
                    _deliv_corr.generation,
                    _deliv_corr.frame_index,
                    _deliv_corr.transport_sequence,
                    _deliv_corr.time_us,
                );
                {
                    let now_ms = preview_diag::now_ms();
                    let present_interval_ms = now_ms.saturating_sub(
                        *last_present_line_ms
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()),
                    );
                    let due = present_interval_ms >= 1000;
                    if due {
                        *last_present_line_ms
                            .lock()
                            .unwrap_or_else(|poisoned| poisoned.into_inner()) = now_ms;
                        tracing::info!(
                            target: "native_preview",
                            frame = delivered_frame_index,
                            transport_seq = descriptor.sequence(),
                            present_interval_ms = present_interval_ms,
                            coalesced = coalesced,
                            "[NATIVE-PREVIEW][PRESENT] frame delivered to the webview WebGPU canvas",
                        );
                    }
                }
            }
            crate::frame_stream::StreamSend::NotAttached => {
                // The frontend canvas is not attached yet (boot) or the stream
                // was torn down: the frame does not travel. No second pipeline
                // is substituted for the authoritative one.
                state.perf.increment("render-loop.stream-not-attached-dropped");
                preview_diag::diag().sink_outcome("stream-unattached", _deliv_corr, 0, None);
            }
            crate::frame_stream::StreamSend::Dead => {
                // Channel is gone: the FrameStream already detached itself, so
                // a later attach starts clean. The frame dropped here is the
                // correct outcome â€” one pipeline, one consumer.
                state.perf.increment("render-loop.stream-dead-dropped");
                preview_diag::diag().sink_outcome("stream-dead", _deliv_corr, 0, None);
                tracing::warn!(
                    target: "native_preview",
                    frame = delivered_frame_index,
                    "[NATIVE-PREVIEW][SINK] stream channel dead â€” frame dropped, stream detached",
                );
            }
            crate::frame_stream::StreamSend::Backpressured => {
                // In-flight budget exhausted at send time (race with the
                // pre-tap check): drop this preview frame, park briefly so
                // the JS consumer drains its fetch backlog. Slot already
                // released above; loop takes the newest next frame.
                state.perf.increment("render-loop.stream-backpressured");
                preview_diag::diag().sink_outcome("stream-backpressured", _deliv_corr, 0, None);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prev_n1_oversized_admission_gate_enforces_4mib_and_64mib_contracts() {
        let mut gate = OversizedAdmissionGate::default();
        let frame_1080p = 1920 * 1080 * 4; // ~7.91 MiB (> 4 MiB, < 64 MiB)

        // 1. 1080p frame admitted when idle
        assert!(gate.admit(0, frame_1080p));
        // 2. Second oversized frame rejected while first is in flight
        assert!(!gate.admit(frame_1080p, frame_1080p));
        // 3. Even a small frame is rejected while oversized frame is in flight
        assert!(!gate.admit(frame_1080p, 1024));
        // 4. Once in-flight drops to zero, oversized state clears and admits again
        assert!(gate.admit(0, frame_1080p));
        // 5. Frame above 64 MiB absolute budget is rejected even when idle
        assert!(!gate.admit(0, DELIVERY_ABSOLUTE_FRAME_BUDGET + 1));
        // 6. Normal frames <= 4 MiB aggregate budget
        assert!(gate.admit(0, 2 * 1024 * 1024));
        assert!(gate.admit(2 * 1024 * 1024, 2 * 1024 * 1024));
        assert!(!gate.admit(3 * 1024 * 1024, 2 * 1024 * 1024));
    }

    #[test]
    fn ring_take_exits_on_shutdown_without_a_ready_frame() {
        let ring = preview_pipeline::PreviewRing::new();
        let stop = tokio_util::sync::CancellationToken::new();
        let worker_stop = stop.clone();
        let handle = std::thread::spawn(move || take_latest_or_stop(&ring, &worker_stop));
        stop.cancel();
        let taken = handle.join().expect("delivery wait must not panic");
        assert!(taken.is_none(), "shutdown must win over an empty ring");
    }
}

