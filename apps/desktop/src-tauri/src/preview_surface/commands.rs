//! Tauri command surface for the native preview experiment.

use super::*;
use tauri::State;

/// Query the one authoritative activation/status record.
#[tauri::command]
pub(crate) fn octavius_preview_surface_status(state: State<'_, AppState>) -> PreviewSurfaceStatus {
    status(&state)
}

/// Create the child window. Idempotent.
#[tauri::command]
pub(crate) fn octavius_preview_surface_attach(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<PreviewSurfaceStatus, String> {
    attach(&app, &state)
}

/// Place the child and resize its swapchain from a React-measured rectangle.
#[tauri::command]
pub(crate) fn octavius_preview_surface_set_bounds(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    occlusions: Option<Vec<OcclusionRect>>,
    clip: Option<OcclusionRect>,
) -> Result<PreviewSurfaceStatus, String> {
    let occlusions = occlusions.unwrap_or_default();
    if occlusions.len() > 32 || occlusions.iter().chain(clip.iter()).any(|r|
        !r.x.is_finite() || !r.y.is_finite() || !r.width.is_finite()
            || !r.height.is_finite() || r.width < 0.0 || r.height < 0.0)
    {
        return Err("invalid preview occlusion geometry".into());
    }
    set_bounds(&app, &state, CssRect::new(x, y, width, height), occlusions, clip)
}

/// Show or hide the child without changing its extent.
#[tauri::command]
pub(crate) fn octavius_preview_surface_set_visible(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    visible: bool,
) -> Result<PreviewSurfaceStatus, String> {
    set_visible(&app, &state, visible)
}

/// Enable pointer ownership for one editor session. The swapchain stays visible.
#[tauri::command]
pub(crate) fn octavius_preview_surface_mask_input(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session: Option<String>,
    cancel: Option<bool>,
) -> Result<(), String> {
    if session.as_ref().is_some_and(|id| id.len() > 128 || id.is_empty()) {
        return Err("invalid mask input session".into());
    }
    let hwnd = state.preview_surface.lock().hwnd;
    if cancel == Some(true) {
        let id = session.ok_or("mask input cancellation requires a session")?;
        if let Some(hwnd) = hwnd { interaction::cancel_capture(hwnd, app, id); }
        return Ok(());
    }
    match hwnd {
        Some(hwnd) => { interaction::configure(hwnd, app, session); Ok(()) }
        None if session.is_none() => Ok(()),
        None => Err("native preview surface is not attached".into()),
    }
}

/// Set editor-only geometry for the native presentation pass.
#[tauri::command]
pub(crate) fn octavius_preview_surface_set_overlay(
    state: State<'_, AppState>,
    overlay: Option<ner_gpu::surface::SurfaceOverlay>,
) -> Result<(), String> {
    if let Some(ref value) = overlay {
        if value.shapes.len() > 2048 || value.canvas.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Err("invalid preview overlay geometry".into());
        }
    }
    let mut guard = state.preview_surface.lock();
    guard.overlay = overlay.clone();
    if let Some(presenter) = guard.presenter.as_mut() {
        presenter.set_overlay(overlay);
    }
    Ok(())
}

/// Destroy the child and drop the presenter.
#[tauri::command]
pub(crate) fn octavius_preview_surface_detach(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> Result<PreviewSurfaceStatus, String> {
    detach(&app, &state)
}

/// Geometry proof for the Win32 composition check (review P1-4).
#[tauri::command]
pub(crate) fn octavius_preview_surface_geometry_proof(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<win32::GeometryProof, String> {
    let parent = crate::browser::chromium_host::win32_window::hwnd_of(&app)
        .ok_or_else(|| "preview surface: main window HWND unavailable".to_string())? as isize;
    let hwnd = state
        .preview_surface
        .lock()
        .hwnd
        .ok_or_else(|| "preview surface: not attached".to_string())?;
    let scale = app
        .get_webview_window("main")
        .and_then(|window| window.scale_factor().ok())
        .unwrap_or(1.0);
    win32::geometry_proof(&app, parent, hwnd, CssRect::new(x, y, width, height), scale)
}
