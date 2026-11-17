//! Transit DAW integration endpoints (Gate 2/6 vertical slice + Phase B probes).
//!
//! `octavius_transit_bounce_check` renders the current project's audio content through the
//! Transit engine into a WAV file and returns render statistics. It exists so the Octavius
//! native application can exercise the vendored Transit engine in-process on a real project,
//! without touching the legacy live-playback path or the export pipeline.
//!
//! `octavius_transit_live_devices` lists the endpoints the vendored WASAPI backend reports
//! (name, channels, format ranges) and the default — the device-selection probe Phase B wires
//! into the audio-device picker. It opens no stream.
//!
//! `octavius_transit_live_session_info` builds the same Transit session the offline bounce uses
//! (audio clips, fades, gains, solos/mutes) and returns its counts + skip reasons — the
//! pre-flight audit the live path will use at start, and the Gate-6-readiness inventory.
//!
//! These commands do NOT:
//! - expose any recording, capture or input-monitoring functionality;
//! - play audio yet — Phase B's playback wiring is deliberately not activated until the
//!   vendored Player lifecycle is proven on the target machine (see AUDIO_INTEGRATION_PLAN.md);
//! - install a second audio session or duplicate project state.

use std::path::PathBuf;

use tauri::State;

use crate::state::AppState;

/// Render the current project's audio mix through the Transit engine into `output_path`
/// (default: the system temp directory, `octavius-transit-bounce-check.wav`).
/// Returns a JSON report: clips placed/skipped, render seconds, bytes, peak/LUFS/true-peak.
#[tauri::command]
pub(crate) async fn octavius_transit_bounce_check(
    state: State<'_, AppState>,
    output_path: Option<String>,
    assets_dir: Option<String>,
) -> Result<serde_json::Value, String> {
    // Same media interpretation as every other native audio path.
    let (project, dir, _report) = super::audio::resolve_project_media(&state, assets_dir.as_deref().unwrap_or(""))?;
    let project_json = serde_json::to_value(&project).map_err(|e| format!("project serialization failed: {e}"))?;

    let out = output_path
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("octavius-transit-bounce-check.wav"));

    let report = octavius_audio_transit::render_project_mix_json(&project_json, &dir, &out)?;
    Ok(serde_json::to_value(&report).map_err(|e| format!("report serialization failed: {e}"))?)
}

/// List the output endpoints the vendored WASAPI backend reports, plus the system default.
/// Read-only; opens no stream. On non-Windows targets the adapter still answers (its COM
/// layer is compiled) but the enumeration result follows the platform — the desktop target
/// for this milestone is Windows.
#[tauri::command]
pub(crate) fn octavius_transit_live_devices() -> Result<serde_json::Value, String> {
    use transit_audio_backend::{Backend, Direction};
    let backend = transit_audio_wasapi::WasapiBackend::default();
    let endpoints = backend
        .endpoints(Direction::Output)
        .map_err(|e| format!("WASAPI output enumeration failed: {e}"))?;
    let default = backend
        .listing(Direction::Output)
        .map(|(_, default)| default)
        .unwrap_or(None);

    let mut rows = Vec::with_capacity(endpoints.len());
    for ep in &endpoints {
        let formats: Vec<serde_json::Value> = ep
            .formats
            .iter()
            .map(|f| {
                serde_json::json!({
                    "channels": f.channels,
                    "min_rate": f.min_rate,
                    "max_rate": f.max_rate,
                    "sample": format!("{:?}", f.sample),
                })
            })
            .collect();
        rows.push(serde_json::json!({
            "id": ep.id,
            "name": ep.name,
            "system": ep.system,
            "inputs": ep.inputs,
            "outputs": ep.outputs,
            "formats": formats,
        }));
    }

    Ok(serde_json::json!({
        "system": "WASAPI",
        "default": default,
        "devices": rows,
    }))
}

/// Pre-flight inventory of the Transit session the current project would build for live or
/// offline playback: counts, clip skips with reasons, warnings, the master fader in dB.
/// Resolves the same media rules as every other native audio command.
#[tauri::command]
pub(crate) fn octavius_transit_live_session_info(
    state: State<'_, AppState>,
    assets_dir: Option<String>,
) -> Result<serde_json::Value, String> {
    let (project, dir, _report) =
        super::audio::resolve_project_media(&state, assets_dir.as_deref().unwrap_or(""))?;
    let project_json =
        serde_json::to_value(&project).map_err(|e| format!("project serialization failed: {e}"))?;
    let build = octavius_audio_transit::build_session_from_project_json(&project_json, &dir)?;
    Ok(serde_json::json!({
        "sample_rate": octavius_audio_transit::SESSION_RATE,
        "tracks_created": build.tracks_created,
        "sources_loaded": build.sources_loaded,
        "clips_placed": build.clips_placed,
        "clips_skipped": build.clips_skipped,
        "warnings": build.warnings,
        "master_db": build.master_db,
    }))
}
