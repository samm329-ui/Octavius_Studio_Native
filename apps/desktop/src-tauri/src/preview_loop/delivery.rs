use crate::*;
use std::sync::atomic::Ordering;
use super::perf::*;

/// Delivery worker ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â owns presentation selection.
///
/// Takes the newest ready frame from the preview ring and hands it to the
/// configured sink: WebView2 shared buffers on Windows, PNG/base64 only as
/// the compatibility fallback. Decoupling this from the renderer is what
/// stops a busy React main thread from backpressuring the render worker.
pub(crate) fn spawn_delivery_worker(app: tauri::AppHandle) {
    preview_diag::diag().event(
        "worker",
        "delivery-spawned",
        preview_diag::Correlation::default(),
        0,
        Some("preview-delivery-worker".into()),
    );
    std::thread::Builder::new()
        .name("preview-delivery-worker".into())
        .spawn(move || {
            // Same diagnostic-only guard as the render worker: records an
            // unwinding panic, then re-raises it.
            preview_diag::run_guarded(move || {
                delivery_worker_main(app);
                Ok(())
            });
        })
        .expect("delivery worker thread spawn must succeed");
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

pub(crate) fn delivery_worker_main(app: tauri::AppHandle) {
    // The throttle stamp for the PRESENTATION line (one per second).
    let last_present_line_ms = std::sync::Mutex::new(0u64);
    loop {
        let state = app.state::<AppState>();
        let _take_t0 = std::time::Instant::now();
        // Block until the render worker publishes. Zero wakeups while idle:
        // `PreviewRing::publish` wakes exactly one parked taker, and the
        // newest-wins ring means a burst of publications still delivers one
        // frame.
        let (frame, descriptor, coalesced) = state.preview_delivery.take_latest_blocking();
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
            state.preview_delivery.release(descriptor.slot());
            continue;
        }
        // Only a frame that is actually about to be presented may reach the
        // analysis tap; scopes must never analyse a frame the monitor dropped.
        state.preview_tap.tap_with_context(
            &frame,
            &descriptor,
            state.frame_stream.context_id(),
            crate::preview_identity::PreviewContextKind::Live.as_u32(),
        );
        let identity = crate::preview_identity::FramePublishIdentity {
            kind: crate::preview_identity::PreviewContextKind::Live,
            context_id: state.frame_stream.context_id(),
            generation: descriptor.generation(),
            revision: descriptor.revision(),
            frame_index: frame.key.frame_index,
            timestamp_us: descriptor.timestamp_us(),
        };
        let outcome = state.frame_stream.send_frame(&frame, &identity);
        trace_perf(state.inner(), "delivery.sink", _sink_t0);
        // Delivery latency EMA — the sink half of the latency lead. Only a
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
                // correct outcome — one pipeline, one consumer.
                state.perf.increment("render-loop.stream-dead-dropped");
                preview_diag::diag().sink_outcome("stream-dead", _deliv_corr, 0, None);
                tracing::warn!(
                    target: "native_preview",
                    frame = delivered_frame_index,
                    "[NATIVE-PREVIEW][SINK] stream channel dead — frame dropped, stream detached",
                );
            }
        }
    }
}

