//! Audio hardware selection.
//!
//! A professional NLE must let the operator choose the monitoring device, not
//! silently follow the Windows default. The engine keeps the preference
//! process-wide; this command boundary lists devices, validates a selection,
//! and hot-swaps the live session's hardware stream without rebuilding the mix.

use octavius_playback::audio_session::output_devices;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::state::core::AppState;

const PREFERENCE_FILE: &str = "audio-output.txt";

fn preference_path<R: tauri::Runtime>(app: &AppHandle<R>) -> Option<std::path::PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join(PREFERENCE_FILE))
}

/// Restore the monitoring device chosen in the previous run. Missing or
/// unreadable files mean "system default", never a failed launch.
pub(crate) fn load_preference<R: tauri::Runtime>(app: &AppHandle<R>) {
    let Some(path) = preference_path(app) else {
        return;
    };
    let Ok(name) = std::fs::read_to_string(path) else {
        return;
    };
    let name = name.trim();
    if !name.is_empty() {
        output_devices::set_preferred_name(Some(name.to_string()));
    }
}

fn persist_preference<R: tauri::Runtime>(app: &AppHandle<R>, name: Option<&str>) {
    let Some(path) = preference_path(app) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    match name {
        Some(name) => {
            let _ = std::fs::write(path, name);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioOutputDeviceView {
    pub name: String,
    pub is_default: bool,
    pub selected: bool,
}

/// Enumerate render-capable output devices and mark the active preference.
#[tauri::command]
pub(crate) async fn octavius_audio_output_devices() -> Result<Vec<AudioOutputDeviceView>, String> {
    let selected = output_devices::preferred_name();
    let devices = output_devices::list().map_err(|e| format!("{e:#}"))?;
    Ok(devices
        .into_iter()
        .map(|device| AudioOutputDeviceView {
            selected: selected.as_deref() == Some(device.name.as_str()),
            name: device.name,
            is_default: device.is_default,
        })
        .collect())
}

/// Choose an output device. An empty name returns to the system default.
/// The running transport switches immediately; preparation and timeline state
/// remain intact.
#[tauri::command]
pub(crate) async fn octavius_audio_output_set<R: tauri::Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    name: Option<String>,
) -> Result<Vec<AudioOutputDeviceView>, String> {
    let wanted = name.filter(|n| !n.trim().is_empty());
    let available = output_devices::list().map_err(|e| format!("{e:#}"))?;
    if let Some(ref wanted) = wanted {
        if !available.iter().any(|device| device.name == *wanted) {
            return Err(format!("audio output device is not available: {wanted}"));
        }
    }
    let previous = output_devices::preferred_name();
    let persisted = wanted.clone();
    output_devices::set_preferred_name(wanted);
    if let Some(session) = state.audio_session.lock().as_mut() {
        if let Err(error) = session.restart_audio_output() {
            // Leave the user's previous working selection in force if the
            // new stream cannot be created.
            output_devices::set_preferred_name(previous);
            let _ = session.restart_audio_output();
            return Err(format!("switch audio output: {error:#}"));
        }
    }
    persist_preference(&app, persisted.as_deref());
    let selected = output_devices::preferred_name();
    Ok(available
        .into_iter()
        .map(|device| AudioOutputDeviceView {
            selected: selected.as_deref() == Some(device.name.as_str()),
            name: device.name,
            is_default: device.is_default,
        })
        .collect())
}
