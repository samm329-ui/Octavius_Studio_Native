//! OCTAVIUS MDS terminal/backend control surface.
//!
//! These commands start, steer and stop a Master Diagnostic Session from the
//! existing command architecture. They add no visible editor UI; the frontend
//! MDS client only calls the recording endpoints while a session is active.
//! Terminal/script callers can use `octavius_mds_*` through the standard IPC
//! bridge (or the `mds` helpers in Rust tests).

use crate::*;
use octavius_mds::activity::InteractionKind;
use octavius_mds::schema::EventKind;
use octavius_mds::session::SessionConfig;
use octavius_mds::visual::VisualStateRecord;

fn default_output_root() -> std::path::PathBuf {
    match std::env::var("OCTAVIUS_MDS_OUTPUT_ROOT") {
        Ok(v) if !v.trim().is_empty() => std::path::PathBuf::from(v),
        _ => SessionConfig::default().output_root,
    }
}

/// Start a Master Diagnostic Session. Refuses when one is already active.
#[tauri::command]
pub(crate) fn octavius_mds_start(
    app: tauri::AppHandle,
    output_root: Option<String>,
    profile: Option<String>,
    scenario_id: Option<String>,
    auto_idle_throttle: Option<bool>,
    deep_window_ms: Option<u64>,
    event_buffer_capacity: Option<usize>,
    capture_visual_state: Option<bool>,
) -> Result<serde_json::Value, String> {
    let profile_raw = profile.or_else(|| std::env::var("OCTAVIUS_MDS_PROFILE").ok());
    let parsed_profile = mds::parse_profile(profile_raw.as_deref())?;
    let mut config = SessionConfig::default();
    config.output_root = output_root
        .map(std::path::PathBuf::from)
        .unwrap_or_else(default_output_root);
    config.profile = parsed_profile;
    config.scenario_id = scenario_id;
    if let Some(v) = auto_idle_throttle {
        config.auto_idle_throttle = v;
    }
    if let Some(v) = deep_window_ms {
        config.deep_window_ms = v.max(1_000);
    }
    if let Some(v) = event_buffer_capacity {
        config.event_buffer_capacity = v.clamp(256, 1_048_576);
    }
    if let Some(v) = capture_visual_state {
        config.capture_visual_state = v;
    }
    let status = mds::start_session(config, Some(app.clone()))?;
    mds::emit_state(&app, &status);
    Ok(status)
}

/// Stop the active session, finalize artifacts and run automated analysis.
#[tauri::command]
pub(crate) fn octavius_mds_stop(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let outcome = mds::stop_session()?;
    mds::emit_state(
        &app,
        &serde_json::json!({ "phase": "stopped", "active": false }),
    );
    Ok(outcome)
}

/// Pause detailed collection (collector stays alive; sampling stops).
#[tauri::command]
pub(crate) fn octavius_mds_pause(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let status = mds::pause_session()?;
    mds::emit_state(&app, &status);
    Ok(status)
}

/// Resume a paused session.
#[tauri::command]
pub(crate) fn octavius_mds_resume(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let status = mds::resume_session()?;
    mds::emit_state(&app, &status);
    Ok(status)
}

/// Force a drain/flush of queued MDS events to disk without stopping the
/// session (bounded wait; terminal control).
#[tauri::command]
pub(crate) fn octavius_mds_flush(timeout_ms: Option<u64>) -> Result<serde_json::Value, String> {
    let recorder = mds::current_session().ok_or_else(|| "no active MDS session".to_string())?;
    recorder.flush(timeout_ms.unwrap_or(1_000))
}

/// Clock anchor for converting `performance.now()` into the MDS monotonic
/// nanosecond domain (used by the frontend event client).
#[tauri::command]
pub(crate) fn octavius_mds_clock_sync() -> serde_json::Value {
    serde_json::json!({
        "mds_mono_ns": octavius_mds::clock::mono_ns(),
        "wall_ms": octavius_mds::clock::wall_ms(),
        "active": mds::fast_active(),
    })
}

/// Mark an important moment (never filtered out under Baseline).
#[tauri::command]
pub(crate) fn octavius_mds_mark(
    label: String,
    detail: Option<String>,
) -> Result<bool, String> {
    let recorder = mds::current_session().ok_or_else(|| "no active MDS session".to_string())?;
    Ok(recorder.mark(&label, detail.as_deref()))
}

/// Attach a manual annotation to the session trace.
#[tauri::command]
pub(crate) fn octavius_mds_annotate(
    label: String,
    detail: Option<String>,
) -> Result<bool, String> {
    let recorder = mds::current_session().ok_or_else(|| "no active MDS session".to_string())?;
    Ok(recorder.annotate(&label, detail.as_deref()))
}

/// Take a synchronous diagnostic snapshot (manifest counters, activity,
/// probe sample, buffer stats) and write it under `visual/state_snapshots/`.
#[tauri::command]
pub(crate) fn octavius_mds_snapshot(reason: Option<String>) -> Result<serde_json::Value, String> {
    let recorder = mds::current_session().ok_or_else(|| "no active MDS session".to_string())?;
    recorder.snapshot(reason.as_deref().unwrap_or("manual"))
}

/// Arm (or clear with 0) a bounded Deep-profile window.
#[tauri::command]
pub(crate) fn octavius_mds_request_deep(duration_ms: Option<u64>) -> Result<serde_json::Value, String> {
    let recorder = mds::current_session().ok_or_else(|| "no active MDS session".to_string())?;
    let ms = duration_ms.unwrap_or(octavius_mds::session::DEFAULT_DEEP_WINDOW_MS);
    let until = recorder.request_deep(ms)?;
    Ok(serde_json::json!({ "deep_active_until_ms": until, "requested_ms": ms }))
}

/// Current session status, or `{ active: false }` when none exists.
#[tauri::command]
pub(crate) fn octavius_mds_status() -> serde_json::Value {
    match mds::current_session() {
        Some(recorder) => recorder.status(),
        None => serde_json::json!({
            "schema": "octavius.mds.status/1",
            "phase": "none",
            "active": false,
        }),
    }
}

/// Allocate trace/span ids from the active session's single allocator.
#[tauri::command]
pub(crate) fn octavius_mds_alloc_ids() -> serde_json::Value {
    match mds::alloc_ids() {
        Some(v) => v,
        None => serde_json::json!({ "active": false }),
    }
}

/// Allocate a single child span id.
#[tauri::command]
pub(crate) fn octavius_mds_alloc_span() -> serde_json::Value {
    match mds::alloc_span_id() {
        Some(span_id) => serde_json::json!({ "span_id": span_id }),
        None => serde_json::json!({ "active": false }),
    }
}

/// Record a batch of typed frontend events (compact JSON, bounded on the
/// frontend side). No-op with `reason: no_active_session` when inactive.
#[tauri::command]
pub(crate) fn octavius_mds_record_events(
    events: Vec<serde_json::Value>,
) -> serde_json::Value {
    mds::record_frontend_events(events)
}

/// Record a user interaction. `pointer_move` only updates the pointer-move
/// stamp (never extends meaningful activity). When `event` is supplied it is
/// recorded as a `user_interaction` event — including the first interaction
/// that exits idle.
#[tauri::command]
pub(crate) fn octavius_mds_record_interaction(
    kind: String,
    event: Option<serde_json::Value>,
) -> serde_json::Value {
    let interaction = InteractionKind::parse(&kind);
    if interaction == InteractionKind::PointerMove {
        mds::note_pointer_move();
    } else {
        mds::note_interaction(interaction);
    }
    let mut accepted = false;
    if let Some(value) = event {
        if let Some(recorder) = mds::current_session() {
            if let Ok(mut ev) = serde_json::from_value::<octavius_mds::schema::MdsEvent>(value) {
                ev.kind = EventKind::UserInteraction;
                accepted = recorder.record_event(ev);
            }
        }
    }
    let activity = match mds::current_session() {
        Some(recorder) => recorder.status()["activity"].clone(),
        None => serde_json::json!({ "measurement_state": "inactive" }),
    };
    serde_json::json!({
        "meaningful": interaction.is_meaningful(),
        "accepted": accepted,
        "activity": activity,
    })
}

/// Note runtime work activity from the frontend (animation/transition work)
/// without a full event; keeps runtime `Busy` while the work is happening.
#[tauri::command]
pub(crate) fn octavius_mds_note_runtime_activity() -> bool {
    if mds::current_session().is_none() {
        return false;
    }
    mds::note_runtime_activity();
    true
}

/// Record a visual-state record (geometry/style/text/render metadata plus
/// optional pixel evidence). Evaluated against `expected` before queueing;
/// differences and mismatches are returned for the caller.
#[tauri::command]
pub(crate) fn octavius_mds_record_visual_state(
    record: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let record: VisualStateRecord =
        serde_json::from_value(record).map_err(|e| format!("invalid visual state record: {e}"))?;
    mds::record_visual_state(record)
}

/// Re-run automated analysis on a session directory (works on unfinalized
/// sessions after a crash, and on sessions copied out of temp storage).
#[tauri::command]
pub(crate) fn octavius_mds_analyze(dir: String) -> Result<serde_json::Value, String> {
    let report = octavius_mds::analyze_session_dir(std::path::Path::new(&dir))?;
    serde_json::to_value(report).map_err(|e| format!("serialize MDS analysis: {e}"))
}

/// Subsystem registry, coverage counts and baseline media capability registry
/// (documentation/terminal helpers; no session required).
#[tauri::command]
pub(crate) fn octavius_mds_registry() -> serde_json::Value {
    let registry = octavius_mds::registry::subsystem_registry();
    let coverage = octavius_mds::registry::coverage_counts(&registry);
    let media = octavius_mds::registry::baseline_media_capability_registry();
    serde_json::json!({
        "schema_version": octavius_mds::ARTIFACT_SCHEMA_VERSION,
        "event_schema_version": octavius_mds::EVENT_SCHEMA_VERSION,
        "subsystems": registry,
        "coverage_counts": coverage,
        "media_capabilities": media,
    })
}

/// Run the controlled synthetic self-check session into `output_root`
/// (default temp dir). Used by smoke tests and installation verification.
#[tauri::command]
pub(crate) fn octavius_mds_self_check(
    output_root: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = output_root
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("octavius-mds-self-check"));
    let outcome = octavius_mds::session::run_synthetic_self_check(&root)?;
    serde_json::to_value(outcome).map_err(|e| format!("serialize self-check outcome: {e}"))
}
