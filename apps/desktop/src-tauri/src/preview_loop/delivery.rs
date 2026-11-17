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

        // Phase 1: tap a copy for analysis consumers BEFORE the stream
        // consumes the frame. The tap is non-destructive (one memcpy) and
        // carries the same identity the monitor presents, so scopes/AI/vision
        // provably analyse the delivered frame — never a re-render.
        state.preview_tap.tap(&frame, &descriptor);
        // The sink consumes the frame; the slot is released only after it
        // accepts or copies the pixels, so the renderer can never overwrite
        // a frame presentation is still reading.
        //
        // Phase 0: `delivery.stream` is the transport half of the frame
        // budget. `render.frame.total` says how long the CPU spent producing
        // pixels; without this number the gap between "Rust rendered in X ms"
        // and "the WebGPU canvas received it" is invisible.
        let _sink_t0 = std::time::Instant::now();
        let outcome = state.frame_stream.send_frame(&frame);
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

