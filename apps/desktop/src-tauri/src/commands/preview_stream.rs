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

use tauri::{command, AppHandle, Manager, Webview};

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
) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.frame_stream.attach(webview, channel);
    // Kick one still render so the monitor does not wait for a transport
    // event before showing the current frame. Best effort: an empty
    // project has nothing to render.
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let app_state = app_handle.state::<AppState>();
        let time_ms = app_state.playback.lock().transport.playhead_ms;
        match app_state.render_frame_with_app(
            Some(&app_handle),
            time_ms,
            0,
            0,
            None,
            Some("attach"),
        ) {
            Ok(_) => tracing::info!(
                target: "native_preview",
                "[FRAME-STREAM] post-attach still presented (timeMs={time_ms})"
            ),
            Err(e) => tracing::warn!(
                target: "native_preview",
                "[FRAME-STREAM] post-attach still FAILED: {e}"
            ),
        }
    });
    Ok(())
}

/// Detach the frontend frame stream. After this call no frame reaches the
/// monitor until a new attach.
#[command]
pub fn octavius_preview_detach_stream(app: AppHandle) -> Result<(), String> {
    app.state::<AppState>().frame_stream.detach();
    Ok(())
}

/// Whether a frontend stream is currently attached (diagnostics).
#[command]
pub fn octavius_preview_stream_status(app: AppHandle) -> Result<bool, String> {
    Ok(app.state::<AppState>().frame_stream.is_attached())
}
