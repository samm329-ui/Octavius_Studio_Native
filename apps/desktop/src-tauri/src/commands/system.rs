//! Domain module: system.rs

use crate::*;

// ---------------------------------------------------------------------------

/// Liveness check. No engine involvement. Also marks the startup probe's
/// `IpcReady` stage: a answered ping proves process ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ window ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ WebView ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ IPC.
#[tauri::command]
pub(crate) fn octavius_ping() -> String {
    startup_probe::mark_global(startup_probe::Stage::IpcReady);
    "octavius-ok".to_string()
}

/// Monotonic↔wall-clock anchor for correlating Rust telemetry with
/// `performance.now()` samples collected in the WebView.
#[tauri::command]
pub(crate) fn octavius_clock_anchor() -> serde_json::Value {
    serde_json::to_value(ner_protocol::resource_pressure::clock_anchor())
        .unwrap_or_else(|_| serde_json::json!({ "monotonic_ms": 0, "wall_clock_ms": 0 }))
}

/// Versions so the manual test can confirm which engine is wired.
#[tauri::command]
pub(crate) fn octavius_versions() -> Versions {
    Versions {
        shell: env!("CARGO_PKG_VERSION").to_string(),
        protocol: ner_protocol::PROTOCOL_VERSION.to_string(),
        profile: native_build_profile(),
    }
}

/// Runtime status shaped like `use-native-runtime.ts` `RuntimeState` so a
/// future one-line UI opt-in can reuse it. Currently informational: connected +
/// protocol "1.0" (same compat rule as the web detector).
#[tauri::command]
pub(crate) fn octavius_runtime_status() -> RuntimeStatus {
    RuntimeStatus {
        connection: "connected".to_string(),
        compatibility: if ner_protocol::PROTOCOL_VERSION == "1.0" {
            "compatible".to_string()
        } else {
            "incompatible".to_string()
        },
        runtime_version: env!("CARGO_PKG_VERSION").to_string(),
        protocol_version: ner_protocol::PROTOCOL_VERSION.to_string(),
    }
}

/// The WHOLE-SYSTEM telemetry, kept separate from the application report.
///
/// Application counters cannot see the rest of the machine. "Is VS Code
/// stealing the CPU?" is a system question, so it gets system telemetry:
/// total/available RAM, commit, this process's own usage, the heaviest
/// processes by working set, and the GPU's VRAM.
#[tauri::command]
pub(crate) async fn octavius_system_telemetry() -> Result<serde_json::Value, String> {
    serde_json::to_value(preview_perf::capture_system_telemetry())
        .map_err(|e| format!("cannot serialise the system telemetry: {e}"))
}

/// Start the bounded system-resource sampler (Phase 0 telemetry).
#[tauri::command]
pub(crate) fn octavius_resource_telemetry_start() -> serde_json::Value {
    resource_telemetry::start_sampler();
    serde_json::json!({
        "started": true,
        "interval_ms": resource_telemetry::SAMPLE_INTERVAL_MS,
        "ring_capacity": resource_telemetry::RING_CAPACITY,
    })
}

/// Stop recording new samples; retained samples remain exportable.
#[tauri::command]
pub(crate) fn octavius_resource_telemetry_stop() -> serde_json::Value {
    resource_telemetry::stop_sampler();
    serde_json::json!({ "started": false })
}

/// Aggregate statistics from the retained resource samples.
#[tauri::command]
pub(crate) fn octavius_resource_telemetry_summary(
    state: tauri::State<'_, crate::state::AppState>,
) -> Result<serde_json::Value, String> {
    let mut val = serde_json::to_value(resource_telemetry::summary())
        .map_err(|e| format!("cannot serialise the resource summary: {e}"))?;
    if let Some(obj) = val.as_object_mut() {
        obj.insert("snapshot_live_published".to_string(),
            serde_json::json!(state.preview_snapshot.live_published_count()));
        obj.insert("work_reservations".to_string(), serde_json::json!({
            "all_bytes": ner_protocol::resource_pressure::work_reserved_bytes(),
            "background_subset_bytes": ner_protocol::resource_pressure::background_reserved_bytes(),
        }));
        obj.insert("workloads".to_string(), serde_json::json!(ner_protocol::resource_pressure::workload_usage()));
        obj.insert("export_payload".to_string(), serde_json::json!(crate::export_payload::usage()));
        obj.insert(
            "render_scheduler".to_string(),
            serde_json::to_value(state.render_scheduler.metrics())
                .map_err(|e| format!("cannot serialise render scheduler metrics: {e}"))?,
        );
        obj.insert(
            "global_resources".to_string(),
            serde_json::to_value(ner_protocol::resource_pressure::global_resource_snapshot())
                .map_err(|e| format!("cannot serialise global resources: {e}"))?,
        );
    }
    Ok(val)
}

/// Export raw samples plus aggregate statistics as a separate report.
#[tauri::command]
pub(crate) fn octavius_resource_telemetry_export(
    app: tauri::AppHandle,
    state: tauri::State<'_, crate::state::AppState>,
    file_name: Option<String>,
) -> Result<serde_json::Value, String> {
    use tauri::Manager as _;
    let dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir())
        .join("resource-reports");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create resource report dir: {e}"))?;
    let supplied = file_name.unwrap_or_else(|| {
        format!("resource-{}", ner_protocol::perf::now_ms())
    });
    let path = dir.join(crate::commands::path_guard::safe_report_name(&supplied));
    ner_protocol::resource_pressure::enforce_pressure_policy(false);
    let payload = serde_json::json!({
        "schema": "octavius.resource-telemetry/1",
        "captured_at_ms": ner_protocol::perf::now_ms(),
        "interval_ms": resource_telemetry::SAMPLE_INTERVAL_MS,
        "summary": resource_telemetry::summary(),
        "samples": resource_telemetry::snapshot(),
        "render_scheduler": state.render_scheduler.metrics(),
        "global_resources": ner_protocol::resource_pressure::global_resource_snapshot(),
        "snapshot_live_published": state.preview_snapshot.live_published_count(),
        "work_reservations": {
            "all_bytes": ner_protocol::resource_pressure::work_reserved_bytes(),
            "background_subset_bytes": ner_protocol::resource_pressure::background_reserved_bytes(),
        },
        "workloads": ner_protocol::resource_pressure::workload_usage(),
        "export_payload": crate::export_payload::usage(),
    });
    let text = serde_json::to_string_pretty(&payload)
        .map_err(|e| format!("cannot serialise resource telemetry: {e}"))?;
    std::fs::write(&path, text).map_err(|e| format!("cannot write resource report: {e}"))?;
    serde_json::to_value(serde_json::json!({ "path": path.to_string_lossy() }))
        .map_err(|e| format!("cannot serialise export result: {e}"))
}

/// (33_333ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Âµs at 30fps).
///
/// It also carries `preview.achieved_fps_milli` (what the renderer actually
/// produced, over a rolling window) and the raster-vs-delivered pixel counts
/// (`render.raster.pixels` vs `render.output.pixels`) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the two numbers that
/// turn "the preview is only 640ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â360, why is it slow" into a measurement.
///
/// The gauges are what separate "renderer is slow" from "renderer is parked":
/// `transport.playing = 0` with `content.duration_ms = 0` means the native
/// store holds no timeline (pressing Play then insta-pauses at the boundary),
/// while `playing = 1` with a stalled `scheduler.desired_frame` means the
/// clock stopped publishing.
/// Diagnostic clock-domain calibration probe (Track B instrumentation,
/// docs/29): returns the process monotonic clock in microseconds. The JS
/// side brackets this call with performance.now() reads to estimate the
/// native↔JS clock offset with a stated uncertainty bound. Read-only;
/// no state changes.
#[tauri::command]
pub(crate) fn octavius_clock_probe() -> u64 {
    crate::frame_stream::process_clock_micros()
}

#[tauri::command]
pub(crate) fn octavius_perf_snapshot(state: State<'_, AppState>) -> std::collections::HashMap<String, u64> {
    /// Saturating float-millis ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ u64 for the gauge map (negative clamps to 0,
    /// huge values saturate instead of wrapping).
    fn millis_rounded(ms: f64) -> u64 {
        ms.max(0.0).round() as u64
    }
    let transport = state.playback.lock().transport;
    let preview = *state.preview.lock();
    // PRA-08: A/V synchronization gauges. av_drift_us is signed (audio −
    // video, µs) when the audio device clock is the published master;
    // encode sign+magnitude in two u64 gauges (the snapshot contract is
    // u64-only). audio.playhead_ms is raw consumed session frames.
    let drift_us = state.av_drift_us.load(std::sync::atomic::Ordering::Relaxed);
    let (
        audio_playhead_ms,
        audio_clock_valid,
        audio_playing,
        audio_ended,
        audio_prep_ready,
        audio_prep_pending,
        audio_prep_failed,
        audio_prep_total,
        audio_win_ready,
        audio_win_pending,
        audio_win_evicted,
        audio_win_retained_bytes,
        audio_win_budget_bytes,
        audio_win_evictions,
    ) = {
        let session = state.audio_session.lock();
        match session.as_ref() {
            Some(s) => {
                // PRA-08-FU1 Phase A: incremental preparation observability —
                // pending clips are silent by design and must be separable
                // from a dead device / stalled clock in these gauges.
                let prep = s.prep_readiness();
                (
                    millis_rounded(s.playhead_ms()),
                    u64::from(s.clock_playhead_ms().is_some()),
                    u64::from(s.is_playing()),
                    u64::from(s.is_ended()),
                    prep.ready_clips as u64,
                    prep.pending_clips as u64,
                    prep.failed_clips as u64,
                    prep.total_clips as u64,
                    prep.window_ready as u64,
                    prep.window_pending as u64,
                    prep.window_evicted as u64,
                    prep.retained_window_bytes,
                    prep.window_budget_bytes,
                    prep.window_evictions,
                )
            }
            None => (0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0),
        }
    };
    let gauges: [(&str, u64); 29] = [
        ("transport.playing", u64::from(transport.playing)),
        ("transport.sequence", transport.sequence),
        (
            "transport.playhead_ms",
            millis_rounded(transport.playhead_ms),
        ),
        (
            "transport.anchor_playhead_ms",
            millis_rounded(transport.anchor_playhead_ms),
        ),
        (
            "content.duration_ms",
            millis_rounded(content_upper_ms(state.inner())),
        ),
        ("preview.enabled", u64::from(preview.enabled)),
        ("preview.width", u64::from(preview.width)),
        ("preview.height", u64::from(preview.height)),
        (
            "scheduler.desired_frame",
            state.preview_scheduler.desired_index().unwrap_or(u64::MAX),
        ),
        // Rolling achieved rate. Read here (not derived from a monotonic
        // counter) so it reflects the window that just elapsed.
        (
            "preview.achieved_fps_milli",
            state.perf.achieved_fps_milli(),
        ),
        // The frame budget the renderer is pacing against, so a verdict needs
        // no arithmetic at the call site.
        (
            "preview.frame_budget_us",
            preview_pipeline::frame_deadline(select_fps(&state.store.lock().project)).as_micros()
                as u64,
        ),
        // PRA-08 A/V gauges (see declaration above).
        ("av.drift_abs_us", drift_us.unsigned_abs()),
        ("av.drift_negative", u64::from(drift_us < 0)),
        (
            "av.audio_master",
            u64::from(state.audio_clock_master.load(std::sync::atomic::Ordering::Relaxed)),
        ),
        (
            "av.drift_valid",
            u64::from(state.av_drift_valid.load(std::sync::atomic::Ordering::Relaxed)),
        ),
        ("audio.playhead_ms", audio_playhead_ms),
        ("audio.clock_valid", audio_clock_valid),
        ("audio.playing", audio_playing),
        ("audio.ended", audio_ended),
        // PRA-08-FU1 Phase A incremental-preparation gauges.
        ("audio.prep_ready", audio_prep_ready),
        ("audio.prep_pending", audio_prep_pending),
        ("audio.prep_failed", audio_prep_failed),
        ("audio.prep_total", audio_prep_total),
        // PRA-08-FU1 Phase A2 window lifecycle / retention gauges.
        ("audio.win_ready", audio_win_ready),
        ("audio.win_pending", audio_win_pending),
        ("audio.win_evicted", audio_win_evicted),
        ("audio.win_retained_bytes", audio_win_retained_bytes),
        ("audio.win_budget_bytes", audio_win_budget_bytes),
        ("audio.win_evictions", audio_win_evictions),
    ];
    // Snapshot device-side counters for qualification. Latency is measured
    // from Play to the first nonzero software callback when the preview
    // diagnostics probe is enabled. It excludes hardware/acoustic latency.
    let audio_device = state.audio_session.lock().as_ref().map(|s| s.stream_stats());
    let device_gauges = [
        ("audio.output_underrun_frames", audio_device.as_ref().map_or(0, |s| s.underruns)),
        ("audio.device_callbacks", audio_device.as_ref().map_or(0, |s| s.device_callback_count)),
        ("audio.device_callbacks_over_budget", audio_device.as_ref().map_or(0, |s| s.device_callback_over_budget)),
        ("audio.first_nonzero_valid", u64::from(audio_device.as_ref().and_then(|s| s.first_nonzero_latency_ns).is_some())),
        ("audio.first_nonzero_ns", audio_device.as_ref().and_then(|s| s.first_nonzero_latency_ns).unwrap_or(0)),
        ("audio.live_latency_frames", audio_device.as_ref().map_or(0, |s| s.live_latency_frames)),
    ];
    state
        .perf
        .last_us
        .lock()
        .iter()
        .map(|(k, v)| ((*k).to_string(), *v))
        .chain(device_gauges.into_iter().map(|(k, v)| (k.to_string(), v)))
        .chain(
            state
                .perf
                .counts
                .lock()
                .iter()
                .map(|(k, v)| ((*k).to_string(), *v)),
        )
        .chain(state.perf.percentile_samples())
        .chain(state.perf.frame_latency.stats())
        .chain(
            [
                (
                    "frame.ipc_copy.p50_us",
                    ner_protocol::perf::ipc_percentiles().0,
                ),
                (
                    "frame.ipc_copy.p95_us",
                    ner_protocol::perf::ipc_percentiles().1,
                ),
                (
                    "frame.ipc_send.p50_us",
                    ner_protocol::perf::ipc_percentiles().2,
                ),
                (
                    "frame.ipc_send.p95_us",
                    ner_protocol::perf::ipc_percentiles().3,
                ),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value)),
        )
        .chain(
            [
                (
                    "frame.inflight_bytes",
                    state.frame_stream.inflight_bytes() as u64,
                ),
                (
                    "frame.inflight_count",
                    state.frame_stream.inflight_count(),
                ),
                (
                    "frame.ack_fetched_age.p50_us",
                    state.frame_stream.ack_age_stats(crate::frame_stream::AckKind::Fetched).0,
                ),
                (
                    "frame.ack_fetched_age.p95_us",
                    state.frame_stream.ack_age_stats(crate::frame_stream::AckKind::Fetched).1,
                ),
                (
                    "frame.ack_fetched_age.max_us",
                    state.frame_stream.ack_age_stats(crate::frame_stream::AckKind::Fetched).2,
                ),
                (
                    "frame.ack_upload_age.p50_us",
                    state.frame_stream.ack_age_stats(crate::frame_stream::AckKind::Upload).0,
                ),
                (
                    "frame.ack_upload_age.p95_us",
                    state.frame_stream.ack_age_stats(crate::frame_stream::AckKind::Upload).1,
                ),
                (
                    "frame.ack_upload_age.max_us",
                    state.frame_stream.ack_age_stats(crate::frame_stream::AckKind::Upload).2,
                ),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value)),
        )
        .chain(decode_stall_totals(&state))
        .chain(gauges.iter().map(|(k, v)| ((*k).to_string(), *v)))
        .chain(
            [
                ("ring.published", state.preview_delivery.published_count()),
                ("ring.dropped", state.preview_delivery.dropped_count()),
                ("ring.ready", state.preview_delivery.ready_len() as u64),
            ]
            .iter()
            .map(|(k, v)| ((*k).to_string(), *v)),
        )
        // Diagnostic execution-chain counters. Numeric only, so the existing
        // `HashMap<String, u64>` IPC contract is unchanged. Non-numeric fields
        // (worker state name, last error, bounded event history) come from
        // `octavius_preview_diag`.
        .chain(
            preview_diag::diag()
                .numeric()
                .into_iter()
                .map(|(k, v)| (k, v)),
        )
        .collect()
}

