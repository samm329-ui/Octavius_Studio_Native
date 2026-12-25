//! Domain module: playback.rs

use crate::*;

/// While a historical VCS preview is live, every transport command is a
/// no-op on the authoritative clock. The historical context owns its own
/// transport on the frontend; this is the native fail-closed backstop.
pub(crate) fn live_transport_during_preview(state: &AppState) -> Option<PlaybackTransport> {
    if state.historical_preview.lock().is_some() {
        Some(PlaybackTransport::from(state.playback.lock().transport))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Native playback ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â Phase 6.
//
// Wires the EXISTING `octavius_playback::PlaybackEngine` into the stateful
// host. The engine is the per-frame transport clock; every command mirrors the
// resulting transport into the authoritative `Store` via the existing
// `SET_PLAYHEAD` / `SET_PLAYING` / `SET_PLAYBACK_RATE` commands (history-
// excluded), so the editor state stays in exactly one place. The web UI is not
// touched ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â this is capability wired underneath it (plan ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§N6).
//
// Locking: `playback` and `store` are independent `parking_lot::Mutex`s. No
// command or the clock thread ever holds both at once (acquire ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ compute ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢
// release), so there is no deadlock path.
// ---------------------------------------------------------------------------

/// Content duration (ms) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the playback upper bound.
/// Pure gate for [`AppState::kick_gpu_warm`]: warm only when the shared slot
/// is empty AND the backend policy allows GPU. Split out so the gating is
/// unit-testable without touching a device (tests flip the slot, not env).
pub(crate) fn gpu_warm_wanted(shared: &ner_renderer::SharedGpuDevice) -> bool {
    use octavius_playback::scene::GpuBackendPolicy;
    let policy = GpuBackendPolicy::from_env(GpuBackendPolicy::Auto);
    // A poisoned slot reads as filled (conservative): do not pile a
    // speculative warm on top of a device disagreement.
    let slot_filled = shared.is_warm();
    gpu_warm_plan(slot_filled, policy)
}

/// The gating truth table, pure: only a `cpu`/`off` kill-switch (`Disabled`)
/// vetoes the warm. `Shared` explicitly benefits — the warm worker is the
/// designated device initializer that shared-only contexts reuse — and a
/// filled slot never rebuilds, so concurrent kicks cannot mint a second
/// device (publication is set-if-empty regardless).
pub(crate) fn gpu_warm_plan(
    slot_filled: bool,
    policy: octavius_playback::scene::GpuBackendPolicy,
) -> bool {
    use octavius_playback::scene::GpuBackendPolicy;
    !slot_filled && policy != GpuBackendPolicy::Disabled
}

/// Warm worker entry: claims the single-flight build, or returns immediately
/// when another build owns it (or the slot is already warm). Kept as the
/// claim-owning entry so direct calls (tests, future triggers) share the
/// kick path's exactly-once contract instead of re-checking a gate that a
/// concurrent caller already passed.
#[allow(dead_code)]
pub(crate) fn warm_shared_gpu_device(shared: &ner_renderer::SharedGpuDevice) {
    if !shared.try_claim_warm() {
        return;
    }
    warm_shared_gpu_device_claimed(shared);
}

/// Warm worker body (runs on the `octavius-gpu-warm` thread with the claim
/// held): build one pipeline at a thumbnail raster, precompile the base GPU
/// pipelines with a background-only frame, and publish the device
/// set-if-empty. Device readiness and shader precompile are timed SEPARATELY
/// so the next field log shows which half any residual first-play cost
/// belongs to. Always releases the claim at the end (success or failure) so
/// waiters wake and a failed warm never parks the next first-frame.
pub(crate) fn warm_shared_gpu_device_claimed(shared: &ner_renderer::SharedGpuDevice) {
    // Re-check policy under the claim: the first Play (or a concurrent warm)
    // may have filled the slot between the kick and this thread's start, or
    // the operator may have flipped the `cpu` kill-switch meanwhile.
    if !gpu_warm_wanted(shared) {
        shared.finish_warm();
        return;
    }
    tracing::info!(
        target: "native_preview",
        "[NATIVE-PREVIEW][GPU] warm start (async project-prepare, off the Play path)",
    );
    let dev_t0 = std::time::Instant::now();
    let mut pipeline = ner_renderer::RenderPipeline::with_backend_blocking(64, 36, None);
    let device_us = dev_t0.elapsed().as_micros() as u64;
    if !pipeline.has_gpu() {
        tracing::info!(
            target: "native_preview",
            device_us = device_us,
            "[NATIVE-PREVIEW][GPU] warm found no adapter; staying on CPU",
        );
        shared.finish_warm();
        return;
    }
    let precompile_us = pipeline
        .warm_pipelines()
        .map(|d| d.as_micros() as u64);
    let published = match pipeline.gpu_device() {
        Some(device) => shared.publish(device),
        None => false,
    };
    shared.finish_warm();
    tracing::info!(
        target: "native_preview",
        device_us = device_us,
        precompile_us = precompile_us,
        published = published,
        "[NATIVE-PREVIEW][GPU] warm done (device ready, base pipelines precompiled)",
    );
}

pub(crate) fn content_upper_ms(state: &AppState) -> f64 {
    // Playable content extent, not the stored/visible sequence duration:
    // an empty timeline has zero content even though the UI keeps its
    // 10 s working viewport (`select_duration`). Transport refusal and the
    // preview diagnostics both key off this value.
    octavius_core::selectors::content_end_ms(&state.store.lock().project)
}

/// Root sequence fps — the frame-step denominator (derived from the exact rational rate).
#[allow(dead_code)]
pub(crate) fn content_fps(state: &AppState) -> f64 {
    content_frame_rate(state).as_f64()
}

/// The root sequence's exact rational frame rate — the timebase every frame
/// computation in the native preview path resolves against.
pub(crate) fn content_frame_rate(state: &AppState) -> octavius_core::time::FrameRate {
    octavius_core::selectors::select_frame_rate(&state.store.lock().project)
}

/// Play. Restarts from 0 when parked at/past the end (TS play-after-end).
///
/// PRA-06-FU1/FU1.1: a refused play (empty timeline) is an explicit IPC
/// error, not a paused snapshot. The TS driver latches
/// `nativePlayPending` on every accepted play (preroll-armed plays also
/// return `playing=false`), so refusal must be distinguishable on the
/// wire — otherwise the latch stuck until an unrelated press. The
/// refusal is decided INSIDE `transport_play_checked` under
/// `transport_gate` (no command-boundary pre-check, hence no
/// check-then-act race with concurrent media changes). Accepted plays
/// (playing now, or preroll armed) keep the historical snapshot response.
#[tauri::command]
pub(crate) fn octavius_playback_play(state: State<'_, AppState>) -> Result<PlaybackTransport, String> {
    if let Some(t) = live_transport_during_preview(&state) { return Ok(t); }
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Command,
        octavius_mds::schema::Subsystem::PbEngine,
        "playback_play",
        None,
        None,
    );
    match state.transport_play_checked() {
        Ok(t) => {
            if let Some(s) = mds_span {
                s.with_detail(format!("playhead_ms={:.2} playing={}", t.playhead_ms, t.playing))
                    .finish_ok();
            }
            Ok(PlaybackTransport::from(t))
        }
        Err(reason) => {
            if let Some(s) = mds_span {
                s.finish(
                    octavius_mds::schema::Outcome::Rejected,
                    octavius_mds::schema::ErrorClass::UserInput,
                );
            }
            Err(reason.to_string())
        }
    }
}

/// Pause (transport truth).
#[tauri::command]
pub(crate) fn octavius_playback_pause(state: State<'_, AppState>) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    crate::mds::record_point(
        octavius_mds::schema::EventKind::Command,
        octavius_mds::schema::Subsystem::PbEngine,
        "playback_pause",
        None,
    );
    PlaybackTransport::from(state.transport_pause())
}

/// Stop: pause + return playhead to 0.
#[tauri::command]
pub(crate) fn octavius_playback_stop(state: State<'_, AppState>) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    PlaybackTransport::from(state.transport_stop())
}

/// Seek to an absolute time (ms). Clamps into content and pauses (TS SEEK).
///
/// `origin` names the gesture that issued the seek (`rulerClick`, `rulerDrag`,
/// ...). Diagnostic only — every origin lands and pauses identically — and
/// optional so older callers keep working unchanged.
#[tauri::command]
pub(crate) fn octavius_playback_seek(
    state: State<'_, AppState>,
    time_ms: f64,
    origin: Option<String>,
) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Command,
        octavius_mds::schema::Subsystem::PbEngine,
        "playback_seek",
        None,
        None,
    )
    .map(|s| s.with_detail(format!("time_ms={time_ms:.2} origin={}", origin.as_deref().unwrap_or("none"))));
    let result = PlaybackTransport::from(state.transport_seek_with_origin(time_ms, origin.as_deref()));
    if let Some(s) = mds_span {
        s.with_detail(format!("landed_ms={:.2}", result.playhead_ms))
            .finish_ok();
    }
    result
}

/// Frame step: ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â±1 frame (ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â±1000/fps). A seek, so it pauses.
#[tauri::command]
pub(crate) fn octavius_playback_step_frame(state: State<'_, AppState>, direction: i32) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    PlaybackTransport::from(state.transport_step_frame(direction))
}

/// Set playback rate (clamped to [0.1, 4] like the SET_PLAYBACK_RATE reducer).
#[tauri::command]
pub(crate) fn octavius_playback_set_rate(state: State<'_, AppState>, rate: f64) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    PlaybackTransport::from(state.transport_set_rate(rate))
}

/// Configure mark-in/out loop. Transport-local ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â there is no Store command for
/// loop, so it is intentionally not mirrored into the project.
#[tauri::command]
pub(crate) fn octavius_playback_set_loop(
    state: State<'_, AppState>,
    enabled: bool,
    in_ms: f64,
    out_ms: f64,
) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    PlaybackTransport::from(state.transport_set_loop(enabled, in_ms, out_ms))
}

/// Read the current transport (UI hydration / polling fallback).
#[tauri::command]
pub(crate) fn octavius_playback_get_transport(state: State<'_, AppState>) -> PlaybackTransport {
    // The stored `transport.playhead_ms` is the anchor written at play/seek.
    // The clock advances from that anchor, so a polling reader must ask for the
    // CURRENT playhead; otherwise a running clock looks frozen at 0.
    let upper = content_upper_ms(&state);
    let playback = state.playback.lock();
    let mut transport = PlaybackTransport::from(playback.transport);
    transport.playhead_ms = playback.current_playhead_ms(upper);
    transport
}

/// Manual clock tick the UI can drive from its own rAF (alternative to the
/// native clock thread). Advances and pauses at content end, mirrors to store.
#[tauri::command]
pub(crate) fn octavius_playback_tick(state: State<'_, AppState>, dt_ms: f64) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    let t = state.transport_tick(dt_ms).1;
    // Runtime-busy signal only (single atomic store; no event per tick).
    if t.playing {
        crate::mds::note_runtime_activity();
    }
    PlaybackTransport::from(t)
}

/// Push an externally-asserted store truth (e.g. the UI set playhead/rate
/// directly) into the native clock so the two cannot diverge.
#[tauri::command]
pub(crate) fn octavius_playback_sync_from_store(
    state: State<'_, AppState>,
    playhead_ms: f64,
    playing: bool,
    rate: f64,
) -> PlaybackTransport {
    if let Some(t) = live_transport_during_preview(&state) { return t; }
    PlaybackTransport::from(state.transport_sync_from_store(playhead_ms, playing, rate))
}

