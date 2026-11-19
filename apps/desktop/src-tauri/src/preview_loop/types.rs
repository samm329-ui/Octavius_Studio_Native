use crate::*;

/// The transport/render line, printed at most once a second.
///
/// WHY THIS EXISTS
/// ---------------
/// "Is the preview frozen because frames are not produced, or because
/// produced frames are not presented?" is answerable only if ONE line says
/// what the transport asked for, what the render did, and what happened to
/// the result — with the same frame index the decoder's lines carry.
///
/// The line is THROTTLED to one per second on purpose: the N14 finding was
/// that a per-frame `console.log` flood saturated the WebView2 UI thread,
/// which is the same thread that must acknowledge the shared-buffer
/// presentation post. The trace became the stutter it was meant to diagnose.
/// A diagnostic that changes the behaviour it measures is worse than none.
pub(crate) struct TickLineState {
    last_printed: Option<std::time::Instant>,
    last_tick: Option<std::time::Instant>,
}

impl TickLineState {
    pub(crate) fn new() -> Self {
        Self {
            last_printed: None,
            last_tick: None,
        }
    }
}

/// Print the transport/render line for one iteration, at most once a second.
#[allow(clippy::too_many_arguments)]
pub(crate) fn report_tick_line(
    state: &mut TickLineState,
    transport_sequence: u64,
    frame_index: u64,
    time_ms: f64,
    playing: bool,
    tick_start: std::time::Instant,
    render_us: u64,
    outcome: &'static str,
) {
    let now = std::time::Instant::now();
    let interval_ms = state
        .last_tick
        .replace(now)
        .map(|last| now.duration_since(last).as_millis() as u64)
        .unwrap_or(0);
    let due = state
        .last_printed
        .map(|last| now.duration_since(last).as_millis() >= 1000)
        .unwrap_or(true);
    if !due {
        return;
    }
    state.last_printed = Some(now);
    tracing::info!(
        target: "native_preview",
        transport_seq = transport_sequence,
        frame = frame_index,
        playhead_ms = time_ms,
        playing = playing,
        tick_interval_ms = interval_ms,
        render_us = render_us,
        outcome = outcome,
        "[NATIVE-PREVIEW][TICK] transport -> render -> publish",
    );
    let _ = tick_start;
}

/// Still-raster quality, explicit and typed (v13 Phase 2).
///
/// `Delivered` rasters at the contained delivered geometry — the normal
/// paused preview. `InspectRaster` rasters at the full canvas over the
/// existing capped decode edge; it is deliberately labelled as an upscaled
/// compositor raster, NOT full source fidelity (that would be `InspectSource`,
/// which needs a new stream and is not part of this change).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StillQuality {
    Delivered,
    InspectRaster,
}

impl StillQuality {
    /// IPC boundary: `"inspect"` requests the full-canvas compositor raster;
    /// every other value (including absent) is the normal Delivered policy.
    pub(crate) fn from_ipc(value: Option<&str>) -> Self {
        match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            Some("inspect") | Some("inspectraster") => Self::InspectRaster,
            _ => Self::Delivered,
        }
    }
}

/// Retained for the governor documentation only. v13 Phase 2 removed it from
/// all executable still-raster paths: it was a stale 0.4 floor on one branch,
/// not a global quality floor.
#[allow(dead_code)]
pub(crate) const MIN_RASTER_SCALE: f64 = 0.4;
/// Floor for gesture-intermediate (`reason="drag"`) still rasters. Lower
/// than the streaming governor floor on purpose: the drag raster follows the
/// display need down to this, so a small monitor never pays for pixels it
/// downscales away on every slider tick. The trailing revision refresh
/// restores Full sharpness after release.
pub(crate) const DRAG_MIN_RASTER_SCALE: f64 = 0.25;
/// Scheduling/ring slack on top of measured render + sink latency before
/// pixels can paint, in microseconds (~half a frame at 30 fps).
pub(crate) const PRESENT_SLACK_US: f64 = 16_000.0;
/// Latency-lead cap, in frames: at most ~133 ms ahead at 30 fps ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â beyond
/// that the monitor shows the future for no A/V sync gain (and the
/// timeline tail clamp above still wins near the end).
pub(crate) const MAX_LEAD_FRAMES: u64 = 4;

/// Compute the playhead time that corresponds to a given quantized frame
/// index at `fps`. Retained for test compatibility; see
/// [`compute_time_for_frame_rate`] for the authoritative path.
pub(crate) fn compute_time_for_frame(frame_index: u64, fps: f64) -> f64 {
    (frame_index as f64) * 1000.0 / fps
}

/// Compute the playhead time of a frame index from the EXACT rational rate —
/// the authoritative mapping used by the render/scheduler path.
pub(crate) fn compute_time_for_frame_rate(
    frame_index: u64,
    rate: octavius_core::time::FrameRate,
) -> f64 {
    rate.time_ms_of_frame(frame_index)
}


/// FNV-1a 64-bit hash of PNG bytes for Phase 0 frame-identity tracing.
///
/// Diagnostic only: lets the `native_preview` trace distinguish successive
/// deliveries without logging image bytes. Never crosses the IPC boundary.
pub(crate) fn png_identity_hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, b| {
        (hash ^ u64::from(*b)).wrapping_mul(0x100000001b3)
    })
}


/// Helper: read fps from the store without holding the lock across any
/// external call. The delivery worker needs fps only to compute the
/// `FrameKey` for the cache lookup; an approximate value (the project's
/// root fps) is fine because the cache key is derived from the same
/// quantized `PreviewFrameKey`.
pub(crate) fn select_fps_for_frame(state: &AppState, _frame_index: u64) -> f64 {
    let s = state.store.lock();
    select_fps(&s.project).clamp(1.0, 120.0)
}

