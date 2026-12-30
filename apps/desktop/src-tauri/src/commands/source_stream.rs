//! Source Monitor frame-stream surface: status + attach/detach/ack/fetched.
//!
//! Mirrors `commands/preview_stream.rs` on the independent source
//! `FrameStream` (`PreviewContextKind::SourceLive`): distinct stream,
//! distinct context ids from the shared counter, generation seeded from
//! the source session state. Program attach/detach/ack are untouched.

use tauri::{command, AppHandle, Manager, Webview};

use crate::commands::source_audio::snapshot_of;
use crate::preview_identity::{PreviewContextKind, PreviewStreamBinding, FRAME_VERSION};
use crate::AppState;

#[command]
pub fn octavius_source_status(
    app: AppHandle,
    session_id: Option<String>,
) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    let guard = state.source_monitor.lock();
    let mut current = match (&guard.current, &session_id) {
        (Some(handle), Some(id)) if &handle.session_id == id => {
            Some(snapshot_of(id, &handle.core))
        }
        (Some(handle), None) => Some(snapshot_of(&handle.session_id, &handle.core)),
        _ => None,
    };
    let frame_request = match (&guard.current, &session_id) {
        (Some(handle), Some(id)) if &handle.session_id == id => handle.core.request_status(),
        (Some(handle), None) => handle.core.request_status(),
        _ => None,
    };
    // Phase 1b: audio-only sessions have no video core — synthesize the
    // snapshot from the source audio session's clock.
    if current.is_none() {
        let audio_id = guard.audio_session_id.clone();
        let matches = match (&audio_id, &session_id) {
            (Some(aid), Some(id)) => aid == id,
            (Some(_), None) => true,
            _ => false,
        };
        if matches {
            if let Some(id) = audio_id {
                current = Some(crate::commands::source_monitor_dto::SourceClockSnapshot {
                    session_id: id,
                    position_ms: crate::commands::source_audio::source_audio_playhead(&state)
                        .unwrap_or(0.0),
                    rate: crate::commands::source_audio::source_audio_rate(&state),
                    playing: crate::commands::source_audio::source_audio_is_playing(&state),
                    duration_ms: guard.audio_duration_ms,
                });
            }
        }
    }
    Ok(serde_json::json!({
        "attached": state.source_frame_stream.is_attached(),
        "generation": guard.generation(),
        "audio": {
            "present": crate::commands::source_audio::source_audio_present(&state),
            "playing": crate::commands::source_audio::source_audio_is_playing(&state),
        },
        "current": current,
        "frameRequest": frame_request,
    }))
}

/// Attach the Source Monitor canvas to the source stream. Independent of
/// the Program attach: distinct stream, distinct context, kind SourceLive.
#[command]
pub async fn octavius_source_attach_stream(
    app: AppHandle,
    webview: Webview,
    channel: tauri::ipc::JavaScriptChannelId,
) -> Result<PreviewStreamBinding, String> {
    let state = app.state::<AppState>();
    let context_id = state.source_frame_stream.attach(webview, channel);
    let (generation, fps) = {
        let guard = state.source_monitor.lock();
        let fps = guard
            .current
            .as_ref()
            .map(|h| h.core.fps)
            .unwrap_or(25.0);
        (guard.generation(), fps)
    };
    let (num, den) = if fps > 0.0 {
        (((fps * 1000.0).round() as u32).clamp(1, u32::MAX), 1000)
    } else {
        (25, 1)
    };
    Ok(PreviewStreamBinding {
        version: FRAME_VERSION,
        context_kind: PreviewContextKind::SourceLive.as_u32(),
        context_id,
        generation,
        revision: 0,
        timebase_num: num,
        timebase_den: den,
    })
}

#[command]
pub fn octavius_source_detach_stream(
    app: AppHandle,
    context_id: Option<u64>,
) -> Result<(), String> {
    let stream = &app.state::<AppState>().source_frame_stream;
    match context_id {
        Some(id) => {
            stream.detach_if_context(id);
        }
        None => stream.detach(),
    }
    Ok(())
}

#[command]
pub fn octavius_source_fetched(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<(), String> {
    app.state::<AppState>()
        .source_frame_stream
        .note_ack_fetched(context_id, sequence);
    Ok(())
}

#[command]
pub fn octavius_source_ack(
    app: AppHandle,
    context_id: u64,
    sequence: u64,
) -> Result<serde_json::Value, String> {
    let state = app.state::<AppState>();
    state.source_frame_stream.note_ack(context_id, sequence);
    if let Some(handle) = state.source_monitor.lock().current.as_ref() {
        handle.core.note_presentation_ack(context_id, sequence);
    }
    Ok(serde_json::json!({ "ok": true }))
}
