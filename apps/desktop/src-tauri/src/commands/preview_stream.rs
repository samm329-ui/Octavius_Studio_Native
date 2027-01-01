//! The frontend WebGPU canvas's frame stream — the one authoritative
//! frame-delivery interface on the desktop.
//!
//! ```text
//! Timeline → Timeline Evaluation → Media Decode → GPU Composition
//!   → FrameStream (this module's companion) → <canvas> WebGPU (frontend)
//! ```
//!
//! Exactly one pipeline exists: the frontend registers a Tauri channel
//! (`"__CHANNEL__:N"`, wired through `transformCallback`), Rust hands each
//! decoded/rendered frame to it as raw RGBA8 bytes with a compact header,
//! and the React monitor paints it through `navigator.gpu`. No native
//! child window or swapchain is created anywhere in this path.

use std::sync::atomic::Ordering;
use tauri::{command, AppHandle, Manager, Webview};

use crate::preview_identity::{PreviewContextKind, PreviewStreamBinding, FRAME_VERSION};
use crate::AppState;

/// Attach the frontend frame stream.
///
/// `channel` is the `"__CHANNEL__:N"` wire id of the callback the frontend
/// registered. Attaching replaces any previous channel: exactly one stream
/// is ever live, and the newest attach wins. On success the monitor gets an
/// immediate still of the current transport position, so the first frame
/// does not wait for the next playback tick.
#[command]
pub async fn octavius_preview_attach_stream(
    app: AppHandle,
    webview: Webview,
    channel: tauri::ipc::JavaScriptChannelId,
) -> Result<PreviewStreamBinding, String> {
    let state = app.state::<AppState>();
    // The attach contract is the ONLY active authority channel for the canvas.
    // It returns the immutable timebase and the current epochs so the frontend
    // can fence every arriving frame before it paints.
    let _publish_gate = state.publish_gate.lock();
    let context_id = state.frame_stream.attach(webview, channel);
    state.fence_presentation_domain_locked();
    let generation = state.preview_generation.load(Ordering::Acquire);
    let revision = state.preview_snapshot.revision();
    // Only the scalar frame rate is needed for the stream binding. Avoid
    // cloning the complete project while holding the Store lock.
    let rate = {
        let store = state.store.lock();
        octavius_core::selectors::select_frame_rate(&store.project)
    };
    let binding = PreviewStreamBinding {
        version: FRAME_VERSION,
        context_kind: PreviewContextKind::Live.as_u32(),
        context_id,
        generation,
        revision,
        timebase_num: rate.num.clamp(1, u32::MAX as i64) as u32,
        timebase_den: rate.den.clamp(1, u32::MAX as i64) as u32,
    };
    drop(_publish_gate);
    // Kick one still render so the monitor does not wait for a transport
    // event before showing the current frame. Best effort: an empty
    // project has nothing to render.
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let app_state = app_handle.state::<AppState>();
        let time_ms = app_state.playback.lock().transport.playhead_ms;
        // Narrow allocation probe: the last log line before the observed
        // STATUS_STACK_BUFFER_OVERRUN was this post-attach still. Bracket it so
        // the next reproduction records commit/working-set on both sides.
        crate::resource_telemetry::log_memory_boundary("post_attach_still:before");
        match app_state.render_frame_with_app(
            Some(&app_handle),
            time_ms,
            0,
            0,
            None,
            Some("attach"),
            None,
        ) {
            Ok(_) => {
                crate::resource_telemetry::log_memory_boundary("post_attach_still:after");
                tracing::info!(
                    target: "native_preview",
                    "[FRAME-STREAM] post-attach still presented (timeMs={time_ms})"
                );
                // Keep this as the LAST structural log before the task returns:
                // the crash tail previously landed immediately after this line.
                crate::resource_telemetry::log_memory_boundary("post_attach_still:presented");
            }
            Err(e) => tracing::warn!(
                target: "native_preview",
                "[FRAME-STREAM] post-attach still FAILED: {e}"
            ),
        }
    });
    Ok(binding)
}

/// Detach the frontend frame stream. After this call no frame reaches the
/// monitor until a new attach.
///
/// R12: when `context_id` is supplied, only that attachment is torn down, so
/// one canvas unmounting cannot detach another canvas's live stream.
#[command]
pub fn octavius_preview_detach_stream(
    app: AppHandle,
    context_id: Option<u64>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let _publish_gate = state.publish_gate.lock();
    let stream = &state.frame_stream;
    let detached = match context_id {
        Some(id) => {
            stream.detach_if_context(id)
        }
        None => { stream.detach(); true },
    };
    if detached {
        state.presentation_sidecar.detach();
        state.monitor_state.on_domain_changed();
    }
    Ok(())
}

/// Whether a frontend stream is currently attached (diagnostics).
#[command]
pub fn octavius_preview_stream_status(app: AppHandle) -> Result<bool, String> {
    Ok(app.state::<AppState>().frame_stream.is_attached())
}

/// Fetch-receipt accounting: the JS side fetched this sequence from the
/// Tauri channel queue (payload no longer retained Rust-side), whether or
/// not the frame is admitted for presentation. Releases in-flight budget
/// truthfully for stale-rejected frames that never reach the upload ack.
/// Fire-and-forget from the frame handler; duplicates are harmless.
#[command]
pub fn octavius_preview_fetched(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<(), String> {
    app.state::<AppState>()
        .frame_stream
        .note_ack_fetched(context_id, sequence);
    Ok(())
}

/// Phase 5: acknowledge that a frame was VALIDATED and SUCCESSFULLY UPLOADED
/// by the frontend. Matches the full (context_id, sequence) pair; unknown,
/// duplicate and expired acknowledgements are harmless and separately counted.
#[command]
pub fn octavius_preview_ack(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let (outcome, valid_asset, valid_request, monitor) = acknowledge_on_state(&state, context_id, sequence);
    serde_json::to_value(serde_json::json!({
        "outcome": match outcome {
            crate::monitor_presentation::AckOutcome::Removed => "removed",
            crate::monitor_presentation::AckOutcome::Duplicate => "duplicate",
            crate::monitor_presentation::AckOutcome::Unknown => "unknown",
            crate::monitor_presentation::AckOutcome::Expired => "expired",
            crate::monitor_presentation::AckOutcome::Stale => "stale",
        },
        "valid_for_current_asset": valid_asset,
        "valid_for_current_request": valid_request,
        "monitor_presentation": monitor,
        "is_awaiting_pixels": state.monitor_state.is_awaiting_pixels(),
        "presentation_label": state.monitor_state.presentation_label(),
    })).map_err(|e| e.to_string())
}

/// One atomic native verdict for the exact wire pair and current domain.
/// The sidecar resolves that pair to the server-owned composition identity.
pub(crate) fn acknowledge_on_state(
    state: &AppState,
    context_id: u64,
    sequence: u64,
) -> (crate::monitor_presentation::AckOutcome, bool, bool, &'static str) {
    use crate::monitor_presentation::AckOutcome;
    let _publish_gate = state.publish_gate.lock();
    // Release the frame's in-flight budget slot (retention bound): the JS
    // fetch+upload for this sequence is complete.
    state.frame_stream.note_ack(context_id, sequence);
    let domain = crate::monitor_presentation::PresentationDomain {
        context_id: state.frame_stream.context_id(),
        generation: state.preview_generation.load(Ordering::Acquire),
        revision: state.preview_snapshot.revision(),
    };
    let eligible = state.frame_stream.is_attached()
        && context_id == domain.context_id
        && state.presentation_sidecar.is_current(domain)
        && !matches!(state.monitor_state.snapshot(), crate::monitor_presentation::MonitorPresentation::Failed { .. });
    let outcome = if eligible {
        state.presentation_sidecar.acknowledge(context_id, sequence)
    } else {
        state.presentation_sidecar.note_stale_ack()
    };
    // Return the NATIVE verdict with the ack so the frontend never hardcodes
    // a validity claim of its own.
    let (valid_asset, valid_request, monitor) = match state.monitor_state.snapshot() {
        crate::monitor_presentation::MonitorPresentation::Displaying { image } => {
            let confirmed = outcome == AckOutcome::Removed
                && image.composition.context_id == context_id
                && image.composition.sequence == sequence
                && image.composition.generation == domain.generation
                && image.composition.revision == domain.revision;
            (confirmed && image.valid_for_current_asset, confirmed && image.valid_for_current_request, "displaying")
        }
        crate::monitor_presentation::MonitorPresentation::Obsolete { .. } => (false, false, "obsolete"),
        crate::monitor_presentation::MonitorPresentation::FirstFramePending { .. } => (false, false, "waiting"),
        crate::monitor_presentation::MonitorPresentation::NeverReceived => (false, false, "never-received"),
        crate::monitor_presentation::MonitorPresentation::Failed { .. } => (false, false, "failed"),
    };
    (outcome, valid_asset, valid_request, monitor)
}

/// Phase 5: presentation diagnostics for DevTools (state, validity, sidecar
/// and deadline counters) from the single native authority.
#[command]
pub fn octavius_preview_presentation_status(app: AppHandle) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let sidecar = state.presentation_sidecar.counters();
    let deadlines = *state.deadline_counters.lock();
    let monitor = state.monitor_state.counters();
    serde_json::to_value(serde_json::json!({
        "sidecar": {
            "registered": sidecar.registered,
            "removed_acknowledged": sidecar.removed_acknowledged,
            "removed_expired": sidecar.removed_expired,
            "evicted": sidecar.evicted,
            "missing_entry": sidecar.missing_entry,
            "ack_duplicate": sidecar.ack_duplicate,
            "ack_unknown": sidecar.ack_unknown,
            "frame_rejected": sidecar.frame_rejected,
            "depth": state.presentation_sidecar.depth(),
        },
        "deadline": {
            "present_on_time": deadlines.present_on_time,
            "present_late": deadlines.deadline_present_late,
            "dropped": deadlines.deadline_dropped,
            "held_previous": deadlines.held_previous,
            "first_frame_late_presented": deadlines.first_frame_late_presented,
            "report_failure": deadlines.report_failure,
        },
        "monitor": {
            "obsolete_image_visible": monitor.obsolete_image_visible,
            "request_invalidated": monitor.request_invalidated,
            "asset_invalidated": monitor.asset_invalidated,
            "buffering_transitions": monitor.buffering_transitions,
            "is_awaiting_pixels": state.monitor_state.is_awaiting_pixels(),
            "presentation_label": state.monitor_state.presentation_label(),
        },
        "resources": ner_protocol::resource_pressure::aggregate_memory_snapshot().total_bytes,
    })).map_err(|e| e.to_string())
}
