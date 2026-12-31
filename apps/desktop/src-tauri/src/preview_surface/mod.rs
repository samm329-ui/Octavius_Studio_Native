//! Native program monitor presentation on a Win32 child swapchain.
//! Rust owns activation and reports failures through the surface status.
//! Failed presentations never select another frame-delivery path.

use crate::browser::region::CssRect;
use crate::AppState;
use ner_gpu::{
    GpuCanonicalFrame, PresentResult, SurfacePresentError, SurfacePresenter, GPU_F16_FORMAT,
};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

mod commands;
mod ownership_trace;
mod win32;
mod interaction;
mod qualification;

pub(crate) use commands::*;
pub(crate) use qualification::{source_fingerprint, trace_decode, trace_frame};

pub(crate) const SURFACE_ENV: &str = "OCTAVIUS_NATIVE_PREVIEW_SURFACE";
pub(crate) const STATE_EVENT: &str = "octavius://preview-surface-state";

#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub(crate) struct OcclusionRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
/// One retry per second after a recoverable presenter loss. This is slow
/// enough not to spin while the GPU device is rebuilding, and fast enough that
/// the direct surface resumes without a restart once a new device exists.
const RECOVERY_DELAY: Duration = Duration::from_secs(1);

static ACTIVE: AtomicBool = AtomicBool::new(false);

fn diagnostic_pattern_enabled() -> bool {
    std::env::var_os("OCTAVIUS_PREVIEW_TEST_PATTERN").as_deref() == Some(std::ffi::OsStr::new("1"))
}

fn present_diagnostic_pattern(state: &AppState) {
    if !diagnostic_pattern_enabled() { return; }
    let result = {
        let mut guard = state.preview_surface.lock();
        let Some(presenter) = guard.presenter.as_mut() else { return };
        let size = presenter.size();
        let result = presenter.present_diagnostic_bars();
        ownership_trace::record("native_test_pattern", serde_json::json!({
            "identity": "eight_vertical_bars_v1", "width": size.0, "height": size.1,
            "format": "Rgba8UnormSrgb", "outcome": format!("{result:?}")
        }));
        if matches!(result, Ok(PresentResult::Presented)) {
            guard.has_presented = true;
            guard.presenting = true;
        }
        result
    };
    if matches!(result, Ok(PresentResult::Presented)) { sync_child_visibility(state); }
}

fn enabled_for(value: Option<&std::ffi::OsStr>) -> bool {
    !matches!(
        value
            .and_then(std::ffi::OsStr::to_str)
            .map(|value| value.trim().to_ascii_lowercase())
            .as_deref(),
        Some("0" | "false" | "off" | "no")
    )
}

/// Native presentation is the default. Only an explicit disabled value opts
/// out; an unset variable and unrecognized values stay on the native path so
/// an operator cannot silently lose the presentation architecture through a
/// typo. Read on every call so the process that owns the presenter stays
/// authoritative.
pub(crate) fn opted_in() -> bool {
    enabled_for(std::env::var_os(SURFACE_ENV).as_deref())
}

/// True only while a configured presenter is live. `Acquire` pairs with the
/// `Release` store in `set_active` (conc-atomic-ordering).
pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

/// Per-state activation authority for the presentation path.
///
/// The global flag is a cheap fast path, but the per-state `failed`,
/// `presenter` and `hwnd` fields are the authority: a sticky presentation
/// failure must win over a stale global read (e.g. a `set_bounds` completion
/// racing a failed `present`). A false result means native presentation is
/// unavailable or suspended.
pub(crate) fn active_for(state: &AppState) -> bool {
    if !active() {
        return false;
    }
    let guard = state.preview_surface.lock();
    !guard.failed
        && guard.want_visible
        && guard.bounds_visible
        && guard.presenter.is_some()
        && guard.hwnd.is_some()
}

fn set_active(value: bool) {
    ACTIVE.store(value, Ordering::Release);
}

pub(crate) fn deactivate() {
    set_active(false);
}

/// State owned by `AppState`. `presenter` is declared first so its `Drop` runs
/// before any implicit cleanup of the HWND field (review P0-6).
pub(crate) struct PreviewSurfaceState {
    pub(crate) presenter: Option<SurfacePresenter>,
    pub(crate) overlay: Option<ner_gpu::surface::SurfaceOverlay>,
    pub(crate) hwnd: Option<isize>,
    /// Handle stored at attach so failure paths that receive no `AppHandle`
    /// (notably `present`) can still dispatch the HWND hide on the UI thread.
    pub(crate) app_handle: Option<tauri::AppHandle>,
    /// Mirror of the child HWND's physical visibility. Starts false: the
    /// child is created hidden and must never be exposed before its first
    /// successful native presentation (see `effective_visible`).
    pub(crate) visible: bool,
    /// Whether the most recent layout has a nonempty visible rectangle.
    pub(crate) bounds_visible: bool,
    /// Frontend/UI intent (React `set_visible` requests). Intent alone can
    /// never show the HWND — see `effective_visible`.
    pub(crate) want_visible: bool,
    /// Latched at the first successful native presentation; reset on detach.
    pub(crate) has_presented: bool,
    /// Whether the most recent native outcome was an actual presentation.
    /// Any fallthrough outcome (texture-less skip, swapchain timeout)
    /// clears it, hiding the child until the next successful present.
    pub(crate) presenting: bool,
    pub(crate) last_error: Option<String>,
    /// Failure latch. A fatal failure requires an explicit detach/reload;
    /// a recoverable device/surface loss carries a
    /// retry deadline and reattaches when a live GPU device is available.
    pub(crate) failed: bool,
    /// When the next recovery attempt may run. `None` means the failure is
    /// considered fatal and must not be retried automatically.
    pub(crate) recovery_after: Option<Instant>,
    /// Count of automatic recovery attempts since the last successful attach.
    pub(crate) recovery_attempts: u32,
    /// Last physical child size, retained so a new presenter can be built
    /// after device loss without waiting for a frontend layout change.
    pub(crate) last_bounds: Option<(u32, u32)>,
}

impl Default for PreviewSurfaceState {
    fn default() -> Self {
        Self {
            presenter: None,
            overlay: None,
            hwnd: None,
            app_handle: None,
            visible: false,
            bounds_visible: false,
            want_visible: true,
            has_presented: false,
            presenting: false,
            last_error: None,
            failed: false,
            recovery_after: None,
            recovery_attempts: 0,
            last_bounds: None,
        }
    }
}

impl Drop for PreviewSurfaceState {
    fn drop(&mut self) {
        // Drop the wgpu surface (which borrows the HWND) before anything else.
        // The HWND itself is destroyed explicitly by `detach`, on the UI thread.
        drop(self.presenter.take());
    }
}

/// The single activation/status contract shared by Rust and React.
///
/// `active` means the child is actually allowed to own the monitor pixels NOW:
/// it has presented a frame into the current swapchain and the DOM gate has not
/// hidden it. Being armed (presenter exists, visibility wanted) is internal and
/// deliberately not reported as active. React uses this to decide whether to
/// mount the WebView canvas, so it must stay true through pause but become
/// false the instant an editor overlay or fresh native handoff needs pixels.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSurfaceStatus {
    pub opted_in: bool,
    pub active: bool,
    pub detail: Option<String>,
}

pub(crate) fn status(state: &AppState) -> PreviewSurfaceStatus {
    let guard = state.preview_surface.lock();
    PreviewSurfaceStatus {
        opted_in: opted_in(),
        // Keep this identical to the physical-show predicate plus the armed
        // global. After a resume, `presenting` is cleared until a new native
        // present succeeds, so the WebView cannot be unmounted onto a stale
        // swapchain image or an empty surface.
        active: active()
            && effective_visible(&guard)
            && guard.presenter.is_some()
            && guard.hwnd.is_some(),
        detail: guard.last_error.clone(),
    }
}

fn emit_status(app: &tauri::AppHandle, state: &AppState) {
    let status = status(state);
    tracing::info!(
        target: "native_preview",
        opted_in = status.opted_in,
        active = status.active,
        detail = status.detail.as_deref().unwrap_or("none"),
        "[NATIVE-PREVIEW][SURFACE] state"
    );
    if let Err(error) = app.emit(STATE_EVENT, status) {
        tracing::warn!(target: "native_preview", %error, "preview surface state emit failed");
    }
}

/// Create the child window. The presenter is created lazily by `set_bounds`,
/// when the first real physical extent is known.
pub(crate) fn attach(app: &tauri::AppHandle, state: &AppState) -> Result<PreviewSurfaceStatus, String> {
    if !opted_in() || state.preview_surface.lock().failed {
        return Ok(status(state));
    }
    if state.preview_surface.lock().hwnd.is_some() {
        return Ok(status(state));
    }
    let parent = crate::browser::chromium_host::win32_window::hwnd_of(app)
        .ok_or_else(|| "preview surface: main window HWND unavailable".to_string())? as isize;
    let hwnd = win32::create(app, parent)?;
    {
        let mut guard = state.preview_surface.lock();
        guard.hwnd = Some(hwnd);
        guard.app_handle = Some(app.clone());
        guard.last_error = None;
    }
    emit_status(app, state);
    Ok(status(state))
}

/// Place the child from a React-measured rectangle and create/resize the
/// presenter's swapchain to match.
pub(crate) fn set_bounds(
    app: &tauri::AppHandle,
    state: &AppState,
    rect: CssRect,
    occlusions: Vec<OcclusionRect>,
    clip: Option<OcclusionRect>,
) -> Result<PreviewSurfaceStatus, String> {
    if !opted_in() || state.preview_surface.lock().failed {
        return Ok(status(state));
    }
    if state.preview_surface.lock().hwnd.is_none() {
        attach(app, state)?;
    }
    let parent = crate::browser::chromium_host::win32_window::hwnd_of(app)
        .ok_or_else(|| "preview surface: main window HWND unavailable".to_string())? as isize;
    let scale = app
        .get_webview_window("main")
        .and_then(|window| window.scale_factor().ok())
        .unwrap_or(1.0);
    let hwnd = {
        let guard = state.preview_surface.lock();
        guard.hwnd.ok_or_else(|| "preview surface: not attached".to_string())?
    };
    let plan = win32::set_bounds(app, parent, hwnd, rect, scale, occlusions, clip)?;
    {
        let mut guard = state.preview_surface.lock();
        guard.bounds_visible = plan.visible;
    }
    let width = plan.bounds.width.max(1);
    let height = plan.bounds.height.max(1);
    let size_changed = {
        let mut guard = state.preview_surface.lock();
        let changed = guard.last_bounds != Some((width, height));
        guard.last_bounds = Some((width, height));
        changed
    };

    let needs_create = state.preview_surface.lock().presenter.is_none();
    if needs_create {
        let device = state.shared_gpu_device.get_or_init_blocking(|| {
            ner_renderer::RenderPipeline::with_backend_blocking(640, 360, None).gpu_device()
        });
        let device = match device {
            Some(device) => device,
            None => {
                let error = "preview surface: no GPU adapter available".to_string();
                fail_surface(state, &error, true);
                emit_status(app, state);
                return Err(error);
            }
        };
        // SAFETY: `hwnd` was created on the UI thread by `attach` and is still
        // alive; the presenter is dropped before the HWND in `detach`.
        let presenter = unsafe { SurfacePresenter::new(hwnd, device, width, height) };
        match presenter {
            Ok(mut presenter) => {
                let mut guard = state.preview_surface.lock();
                presenter.set_overlay(guard.overlay.clone());
                guard.presenter = Some(presenter);
                guard.last_error = None;
            }
            Err(error) => {
                {
                    let mut guard = state.preview_surface.lock();
                    guard.last_error = Some(error.to_string());
                    guard.failed = true;
                }
                deactivate();
                let _ = detach(app, state);
                emit_status(app, state);
                return Err(format!("preview surface: {error}"));
            }
        }
    } else if size_changed {
        let result = {
            let mut guard = state.preview_surface.lock();
            match guard.presenter.as_mut() {
                Some(presenter) => presenter.resize(width, height),
                None => Ok(()),
            }
        };
        if let Err(error) = result {
            fail_surface(state, &error.to_string(), error.is_recoverable());
            emit_status(app, state);
            return Err(error.to_string());
        }
    }
    // Fail-closed completion: a presentation failure recorded while this
    // bounds update was in flight must NOT be re-enabled by a stale
    // `plan.visible`. Re-activating a surface that just proved it cannot
    // present would incorrectly report the native path as active.
    let final_active = {
        let guard = state.preview_surface.lock();
        plan.visible
            && guard.want_visible
            && !guard.failed
            && guard.presenter.is_some()
            && guard.hwnd.is_some()
    };
    set_active(final_active);
    sync_child_visibility(state);
    present_diagnostic_pattern(state);
    emit_status(app, state);
    Ok(status(state))
}

/// Record frontend show/hide intent without changing the swapchain extent.
/// Physical visibility is reconciled by `sync_child_visibility`: a show
/// request before the first successful native presentation records intent
/// only and exposes nothing.
pub(crate) fn set_visible(
    app: &tauri::AppHandle,
    state: &AppState,
    visible: bool,
) -> Result<PreviewSurfaceStatus, String> {
    let hwnd = state.preview_surface.lock().hwnd;
    ownership_trace::record("visibility_request", serde_json::json!({
        "visible": visible, "attached": hwnd.is_some()
    }));
    let changed = {
        let mut guard = state.preview_surface.lock();
        let changed = guard.want_visible != visible;
        guard.want_visible = visible;
        if changed && !visible {
            // Hiding invalidates the old swapchain image as presentation
            // evidence. Otherwise showing again while paused could expose a
            // stale frame before any new native present.
            guard.presenting = false;
        }
        changed
    };
    if hwnd.is_some() {
        if changed {
            sync_child_visibility(state);
        }
        let guard = state.preview_surface.lock();
        // Armed for native rendering; React's `active` still waits for a
        // fresh present because `presenting` is false until then.
        set_active(visible && guard.presenter.is_some() && !guard.failed);
        drop(guard);
        if visible { present_diagnostic_pattern(state); }
        emit_status(app, state);
    }
    Ok(status(state))
}

/// Record the desired physical visibility of the child HWND. Returns true
/// only when the logical state actually changed — callers dispatch to the
/// UI thread only on a real transition, so repeated skips/presents in the
/// same state cost no Win32 dispatch.
fn transition_visibility(state: &AppState, desired: bool) -> bool {
    let mut guard = state.preview_surface.lock();
    if guard.visible == desired {
        false
    } else {
        guard.visible = desired;
        true
    }
}

/// The only condition under which the child HWND may be physically
/// visible: UI intent wants it, at least one frame has been successfully
/// presented natively, the most recent native outcome presented (any
/// fallthrough outcome — texture-less skip or swapchain timeout — hides
/// it until the next success), and the surface has not failed. A frontend
/// `set_visible(true)` therefore cannot expose an uninitialised surface.
fn effective_visible(guard: &PreviewSurfaceState) -> bool {
    guard.want_visible && guard.bounds_visible && guard.has_presented && guard.presenting && !guard.failed
}

/// Reconcile the child HWND's physical visibility with
/// `effective_visible`. Dispatches via `win32::set_visible` (UI thread)
/// using the handle stored at attach, only on an actual transition; the
/// state lock is released before dispatching. No-op without HWND/handle.
fn sync_child_visibility(state: &AppState) {
    let desired = {
        let guard = state.preview_surface.lock();
        effective_visible(&guard)
    };
    if !transition_visibility(state, desired) {
        return;
    }
    ownership_trace::record("visibility_transition", serde_json::json!({ "desired": desired }));
    let (hwnd, app_handle) = {
        let guard = state.preview_surface.lock();
        (guard.hwnd, guard.app_handle.clone())
    };
    if let (Some(hwnd), Some(app)) = (hwnd, app_handle) {
        if let Err(error) = win32::set_visible(&app, hwnd, desired) {
            tracing::warn!(target: "native_preview", %error, desired,
                "preview surface: child visibility dispatch failed");
        }
        // `active` in the React contract is the physical ownership predicate.
        // A native present can flip ownership without either side issuing a
        // command, so the transition itself is the event.
        emit_status(&app, state);
    }
}

/// Fail-closed deactivation shared by every genuine presentation failure:
/// mark the sticky failure, deactivate, and physically hide the child HWND.
/// The presenter is NOT dropped here — teardown
/// ordering (presenter before HWND) stays with `detach`. Hiding goes
/// through the UI-thread dispatch in `win32::set_visible`; the lock is
/// released first. Idempotent: hiding an absent/already-hidden window (or
/// having no stored handle) is a no-op.
fn fail_surface(state: &AppState, error: &str, retryable: bool) {
    {
        let mut guard = state.preview_surface.lock();
        guard.failed = true;
        guard.last_error = Some(error.to_string());
        guard.presenting = false;
        guard.recovery_after = retryable.then(|| Instant::now() + RECOVERY_DELAY);
    }
    deactivate();
    sync_child_visibility(state);
    // A failure while the child is already hidden (for example during an
    // overlay handoff) changes `detail` but not physical visibility, so the
    // transition-only emit above would not publish it. Failures are rare and
    // idempotent; always surface this status.
    if let Some(app) = state.preview_surface.lock().app_handle.clone() {
        emit_status(&app, state);
    }
}

/// Retry a recoverable presenter loss once a live device is available.
///
/// This is called from the long-lived preview worker. It never opens a second
/// GPU device: it waits for the shared slot to be repopulated after the
/// renderer's own device-loss recovery, then rebuilds only the swapchain
/// presenter. Until that succeeds, `active_for` is false and the WebView path
/// remains authoritative.
pub(crate) fn recover_if_due(state: &AppState) {
    let (hwnd, width, height) = {
        let mut guard = state.preview_surface.lock();
        if !guard.failed {
            return;
        }
        let Some(deadline) = guard.recovery_after else {
            return;
        };
        if Instant::now() < deadline {
            return;
        }
        let Some(hwnd) = guard.hwnd else {
            guard.recovery_after = None;
            return;
        };
        let Some((width, height)) = guard.last_bounds else {
            return;
        };
        // Back off before doing any device work, so a slow rebuild cannot
        // make every render tick re-enter this function.
        guard.recovery_after = Some(Instant::now() + RECOVERY_DELAY);
        (hwnd, width, height)
    };

    let Some(device) = state
        .shared_gpu_device
        .get()
        .filter(|device| !device.is_lost())
    else {
        // The renderer's recovery boundary has not published a replacement
        // device yet. Stay on the fallback and try again later.
        return;
    };

    // Drop the old surface before constructing its replacement: a wgpu
    // surface borrows the HWND, and the old presenter still owns the lost
    // device. The child HWND itself stays alive across this swap.
    {
        let mut guard = state.preview_surface.lock();
        if !guard.failed || guard.hwnd != Some(hwnd) {
            return;
        }
        drop(guard.presenter.take());
    }

    // SAFETY: `hwnd` is the live child created by `attach`; it is destroyed
    // only by `detach`, which also serialises through the same state lock.
    let presenter = unsafe { SurfacePresenter::new(hwnd, device, width, height) };
    let accepted = match presenter {
        Ok(mut presenter) => {
            let mut guard = state.preview_surface.lock();
            if !guard.failed || guard.hwnd != Some(hwnd) {
                false
            } else {
                presenter.set_overlay(guard.overlay.clone());
                guard.presenter = Some(presenter);
                guard.failed = false;
                guard.last_error = None;
                guard.recovery_after = None;
                guard.recovery_attempts = guard.recovery_attempts.saturating_add(1);
                guard.has_presented = false;
                guard.presenting = false;
                true
            }
        }
        Err(error) => {
            let retryable = error.is_recoverable();
            let mut guard = state.preview_surface.lock();
            guard.recovery_attempts = guard.recovery_attempts.saturating_add(1);
            guard.last_error = Some(error.to_string());
            guard.recovery_after =
                retryable.then(|| Instant::now() + RECOVERY_DELAY);
            tracing::warn!(
                target: "native_preview",
                attempt = guard.recovery_attempts,
                %error,
                "preview surface: recovery attempt failed"
            );
            false
        }
    };

    if accepted {
        // A recovered presenter must still respect the DOM-compositing gate.
        // The swapchain can be rebuilt while an editor overlay owns the
        // WebView, but it must not start capturing frames until the frontend
        // asks for native presentation again.
        let visible = state.preview_surface.lock().want_visible;
        set_active(visible);
        tracing::info!(
            target: "native_preview",
            width,
            height,
            "preview surface: presenter recovered after device loss"
        );
    }

    if let Some(app) = state.preview_surface.lock().app_handle.clone() {
        emit_status(&app, state);
    }
}

/// Hide the previous project's swapchain image until a new frame is presented.
pub(crate) fn invalidate_presented(state: &AppState) {
    state.preview_surface.lock().presenting = false;
    sync_child_visibility(state);
}

/// Present a GPU frame to the native swapchain. Skips and failures do not
/// publish pixels through another transport.
pub(crate) fn present(
    state: &AppState,
    frame: &crate::preview_pipeline::RenderedFrame,
) -> Result<PresentResult, String> {
    present_with_trace(state, frame, None)
}

fn record_gpu_present(event: ner_gpu::surface::GpuPresentTraceEvent) {
    crate::preview_production_diag::event("native_gpu_sample", || serde_json::json!({
        "context_id": event.trace.context_id, "generation": event.trace.generation,
        "revision": event.trace.revision, "frame_index": event.trace.frame_index,
        "timestamp_us": event.trace.timestamp_us, "device_generation": event.device_generation,
        "stage": event.stage, "elapsed_us": event.elapsed_us, "gpu_ns": event.gpu_ns,
        "calibrated": false, "pending_upload_gpu_timed": false
    }));
}

pub(crate) fn present_with_trace(
    state: &AppState,
    frame: &crate::preview_pipeline::RenderedFrame,
    identity: Option<&crate::preview_identity::FramePublishIdentity>,
) -> Result<PresentResult, String> {
    // Sample at a fixed rate. The diagnostic writer is bounded and never waits.
    static PRESENT_SAMPLES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let trace = if crate::preview_production_diag::enabled() {
        identity.and_then(|id| {
            let n = PRESENT_SAMPLES.fetch_add(1, Ordering::Relaxed);
            (n % 30 == 0).then_some(ner_gpu::surface::GpuPresentTrace {
                context_id: id.context_id, generation: id.generation, revision: id.revision,
                frame_index: id.frame_index, timestamp_us: id.timestamp_us, emit: record_gpu_present,
            })
        })
    } else { None };
    // Qualification mode holds the known pattern on the same native surface.
    if diagnostic_pattern_enabled() { return Ok(PresentResult::Skipped); }
    if !active() {
        trace_early_skip(1, frame);
        return Ok(PresentResult::Skipped);
    }
    // A texture-less frame cannot be presented by the native surface.
    if frame.texture.is_none() {
        trace_early_skip(2, frame);
        {
            let mut guard = state.preview_surface.lock();
            guard.presenting = false;
        }
        sync_child_visibility(state);
        return Ok(PresentResult::Skipped);
    }
    let result = (|| -> Result<PresentResult, SurfacePresentError> {
        let mut guard = state.preview_surface.lock();
        match guard.presenter.as_mut() {
            Some(presenter) => {
                if presenter.is_lost() {
                    Err(SurfacePresentError::DeviceLost)
                } else {
                    let texture = frame
                        .texture
                        .as_ref()
                        .ok_or(SurfacePresentError::NoTexture)?;
                    let surface_texture = Arc::clone(texture);
                    // Explicit representation boundary: a quality-profile
                    // texture stays FP16 until the presenter's blit converts
                    // it for the display. RGBA8 frames keep the existing
                    // preview contract. A mislabelled texture fails loudly.
                    let canonical = if surface_texture.format() == GPU_F16_FORMAT {
                        GpuCanonicalFrame::for_working(
                            surface_texture,
                            frame.device_generation,
                            frame.time_ms,
                            frame.key.frame_index,
                        )
                    } else {
                        GpuCanonicalFrame::for_preview(
                            surface_texture,
                            frame.device_generation,
                            frame.time_ms,
                            frame.key.frame_index,
                        )
                    }
                    .map_err(|error| SurfacePresentError::Gpu(error.to_string()))?;
                    if canonical.descriptor.width != frame.width
                        || canonical.descriptor.height != frame.height
                    {
                        Err(SurfacePresentError::Gpu(
                            "frame dimensions disagree with GPU texture".to_string(),
                        ))
                    } else {
                        presenter.present_canonical_with_trace(&canonical, trace)
                    }
                }
            }
            None => Err(SurfacePresentError::Gpu(
                "preview surface presenter missing".to_string(),
            )),
        }
    })();
    // Record outcome changes only, keeping the per-frame trace bounded during playback.
    static LAST_OUTCOME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    let outcome = match &result {
        Ok(PresentResult::Presented) => 1,
        Ok(PresentResult::Skipped) => 2,
        Err(_) => 3,
    };
    if LAST_OUTCOME.swap(outcome, Ordering::Relaxed) != outcome {
        ownership_trace::record("present_outcome", serde_json::json!({
            "outcome": match outcome { 1 => "presented", 2 => "skipped", _ => "error" },
            "frame_index": frame.key.frame_index, "device_generation": frame.device_generation,
            "width": frame.width, "height": frame.height,
            "error": result.as_ref().err().map(ToString::to_string)
        }));
    }
    if let Err(error) = &result {
        fail_surface(state, &error.to_string(), error.is_recoverable());
        tracing::warn!(target: "native_preview", error = %error,
            "[NATIVE-PREVIEW][SURFACE] native presentation failed");
    } else {
        // Record the outcome before reconciling visibility: a swapchain
        // `Timeout` skip must hide the child just like a texture-less frame
        // so an older native image cannot be mistaken for a new frame. A successful
        // presentation latches `has_presented` and re-shows the child —
        // the blit has already put this frame in the swapchain, so the
        // show can only expose the current frame.
        {
            let mut guard = state.preview_surface.lock();
            match &result {
                Ok(PresentResult::Presented) => {
                    guard.has_presented = true;
                    guard.presenting = true;
                }
                _ => guard.presenting = false,
            }
        }
        sync_child_visibility(state);
    }
    result.map_err(|error| error.to_string())
}

/// Hide the previous image after a current request fails. Keep visibility
/// intent and the presenter alive so the next successful frame can show it.
pub(crate) fn clear_unavailable(state: &AppState) {
    {
        let mut guard = state.preview_surface.lock();
        guard.presenting = false;
    }
    sync_child_visibility(state);
}

fn trace_early_skip(reason: u8, frame: &crate::preview_pipeline::RenderedFrame) {
    static LAST_REASON: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
    if LAST_REASON.swap(reason, Ordering::Relaxed) != reason {
        ownership_trace::record("present_early_skip", serde_json::json!({
            "reason": if reason == 1 { "inactive" } else { "missing_gpu_texture" },
            "frame_index": frame.key.frame_index,
            "has_cpu_pixels": !frame.rgba.is_empty(),
        }));
    }
}

/// Tear down presenter BEFORE the HWND, then clear the activation flag.
pub(crate) fn detach(app: &tauri::AppHandle, state: &AppState) -> Result<PreviewSurfaceStatus, String> {
    deactivate();
    let hwnd = {
        let mut guard = state.preview_surface.lock();
        // Order matters: the wgpu surface borrows the window handle.
        drop(guard.presenter.take());
        guard.hwnd.take()
    };
    if let Some(hwnd) = hwnd {
        win32::destroy(app, hwnd)?;
    }
    {
        let mut guard = state.preview_surface.lock();
        guard.last_error = None;
        guard.failed = false;
        guard.recovery_after = None;
        guard.recovery_attempts = 0;
        guard.last_bounds = None;
        guard.app_handle = None;
        guard.visible = false;
        guard.bounds_visible = false;
        guard.want_visible = true;
        guard.has_presented = false;
        guard.presenting = false;
        guard.overlay = None;
    }
    emit_status(app, state);
    Ok(status(state))
}

/// Called from the window-close handler; never fails the shutdown path.
pub(crate) fn detach_for_shutdown(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        if let Err(error) = detach(app, &state) {
            tracing::warn!(target: "native_preview", %error, "preview surface shutdown detach failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_surface_defaults_on_and_only_explicit_off_disables() {
        use std::ffi::OsStr;
        assert!(enabled_for(None));
        for value in ["1", "true", "on", ""] {
            assert!(enabled_for(Some(OsStr::new(value))), "{value:?} must stay on");
        }
        for value in ["0", "false", "FALSE", " off ", "no"] {
            assert!(
                !enabled_for(Some(OsStr::new(value))),
                "{value:?} must opt out"
            );
        }
    }

    #[test]
    fn recoverable_failure_schedules_a_retry_and_fatal_does_not() {
        let state = AppState::new();
        fail_surface(&state, "device lost", true);
        assert!(
            state.preview_surface.lock().recovery_after.is_some(),
            "device loss must schedule a presenter rebuild"
        );
        set_active(true);
        fail_surface(&state, "unsupported window", false);
        assert!(
            state.preview_surface.lock().recovery_after.is_none(),
            "configuration failure must stay fail-closed"
        );
        set_active(false);
    }

    #[test]
    fn surface_error_classification_matches_recovery_policy() {
        assert!(SurfacePresentError::DeviceLost.is_recoverable());
        assert!(SurfacePresentError::SurfaceLost.is_recoverable());
        assert!(SurfacePresentError::DeviceMismatch { frame: Some(1), presenter: 0 }
            .is_recoverable());
        assert!(!SurfacePresentError::UnsupportedSurface.is_recoverable());
        assert!(!SurfacePresentError::NoTexture.is_recoverable());
    }

    fn textureless_frame() -> crate::preview_pipeline::RenderedFrame {
        crate::preview_pipeline::RenderedFrame {
            width: 4,
            height: 4,
            ..Default::default()
        }
    }

    #[test]
    fn textureless_frame_skips_without_sticky_failure() {
        let state = AppState::new();
        set_active(true);
        let result = present(&state, &textureless_frame());
        let still_active = active();
        set_active(false);
        assert_eq!(result.unwrap(), PresentResult::Skipped);
        assert!(still_active, "texture-less frame must not deactivate the surface");
        let guard = state.preview_surface.lock();
        assert!(!guard.failed, "texture-less frame must not mark sticky failure");
        assert!(guard.last_error.is_none());
        assert!(!guard.visible, "texture-less fallback must hide the child HWND (logical mirror)");
    }

    #[test]
    fn repeated_textureless_frames_stay_hidden_without_failure() {
        let state = AppState::new();
        set_active(true);
        // No AppHandle stored: dispatch is a no-op, so this proves the state
        // machine (transition once, then steady) without Win32. Repeated
        // skips must not flip visibility back or mark failure.
        for _ in 0..3 {
            assert_eq!(
                present(&state, &textureless_frame()).unwrap(),
                PresentResult::Skipped
            );
        }
        let still_active = active();
        set_active(false);
        assert!(still_active);
        let guard = state.preview_surface.lock();
        assert!(!guard.failed);
        assert!(!guard.visible);
    }

    #[test]
    fn visibility_transitions_are_idempotent() {
        let state = AppState::new();
        // The child starts hidden (created without WS_VISIBLE, mirror false).
        assert!(!state.preview_surface.lock().visible);
        assert!(!transition_visibility(&state, false), "already hidden: no transition");
        assert!(transition_visibility(&state, true), "first show is a transition");
        assert!(!transition_visibility(&state, true), "second show must not re-dispatch");
        assert!(transition_visibility(&state, false), "hide after show is a transition");
        assert!(!transition_visibility(&state, false), "second hide must not re-dispatch");
    }

    #[test]
    fn initial_hidden_until_first_present_then_skip_hides_again() {
        let state = AppState::new();
        {
            let guard = state.preview_surface.lock();
            assert!(!guard.visible && !guard.has_presented && !guard.presenting);
            assert!(guard.want_visible, "frontend intent defaults to want-visible");
            assert!(!effective_visible(&guard), "intent alone must never expose the child");
        }
        // Frontend show intent is already recorded; sync must keep it hidden.
        sync_child_visibility(&state);
        assert!(!state.preview_surface.lock().visible);

        // First successful native presentation: latch + presenting -> shown.
        {
            let mut guard = state.preview_surface.lock();
            guard.has_presented = true;
            guard.presenting = true;
            guard.bounds_visible = true;
        }
        sync_child_visibility(&state);
        assert!(state.preview_surface.lock().visible, "shown only after first success");

        // Timeout / texture-less outcome: presenting cleared -> hidden again,
        // without becoming a sticky failure.
        {
            let mut guard = state.preview_surface.lock();
            guard.presenting = false;
        }
        sync_child_visibility(&state);
        {
            let guard = state.preview_surface.lock();
            assert!(!guard.visible);
            assert!(!guard.failed);
            assert!(guard.has_presented, "skip must not unlatch has_presented");
        }

        // Next successful presentation restores visibility.
        {
            let mut guard = state.preview_surface.lock();
            guard.presenting = true;
        }
        sync_child_visibility(&state);
        assert!(state.preview_surface.lock().visible);

        // Explicit frontend hide intent wins even while presenting.
        {
            let mut guard = state.preview_surface.lock();
            guard.want_visible = false;
        }
        sync_child_visibility(&state);
        assert!(!state.preview_surface.lock().visible);
    }

    #[test]
    fn collapsed_bounds_and_other_panel_ownership_hide_the_child() {
        let mut guard = PreviewSurfaceState::default();
        guard.has_presented = true;
        guard.presenting = true;
        assert!(!effective_visible(&guard));
        guard.bounds_visible = true;
        assert!(effective_visible(&guard));
        guard.want_visible = false;
        assert!(!effective_visible(&guard));
        guard.want_visible = true;
        guard.bounds_visible = false;
        assert!(!effective_visible(&guard));
    }

    #[test]
    fn fail_surface_deactivates_idempotently() {
        let state = AppState::new();
        set_active(true);
        {
            let mut guard = state.preview_surface.lock();
            // No AppHandle stored and no real window: the physical hide is a
            // no-op here; the state transition is what this test proves. The
            // Win32 hide itself is covered by runtime verification.
            guard.hwnd = Some(4242);
            guard.visible = true;
        }
        fail_surface(&state, "synthetic failure", false);
        fail_surface(&state, "synthetic failure again", false);
        let was_active = active();
        set_active(false);
        let guard = state.preview_surface.lock();
        assert!(guard.failed);
        assert!(!guard.visible, "failure must clear logical visibility");
        assert_eq!(guard.last_error.as_deref(), Some("synthetic failure again"));
        assert!(!was_active, "failure must deactivate the global flag");
    }

    #[test]
    fn genuine_presenter_error_still_fails_sticky_and_hides() {
        let state = AppState::new();
        let Some(device) = state.shared_gpu_device.get_or_init_blocking(|| {
            ner_renderer::RenderPipeline::with_backend_blocking(4, 4, None).gpu_device()
        }) else {
            return; // no GPU adapter on this host: nothing to fabricate
        };
        let texture = Arc::new(device.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("preview_surface_test_texture"),
            size: wgpu::Extent3d { width: 4, height: 4, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        }));
        set_active(true);
        // No presenter configured: a textured frame is a genuine error
        // (contrast with the texture-less skip above).
        let frame = crate::preview_pipeline::RenderedFrame {
            width: 4,
            height: 4,
            texture: Some(texture),
            device_generation: Some(device.generation()),
            ..Default::default()
        };
        let result = present(&state, &frame);
        let was_active = active();
        set_active(false);
        assert!(result.is_err(), "missing presenter must remain a genuine error: {result:?}");
        assert!(!was_active, "genuine presenter error must deactivate");
        let guard = state.preview_surface.lock();
        assert!(guard.failed, "genuine presenter error must mark sticky failure");
        assert!(!guard.visible, "genuine presenter error must hide the child");
    }
}
