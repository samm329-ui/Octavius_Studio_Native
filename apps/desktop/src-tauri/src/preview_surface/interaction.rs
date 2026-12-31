//! Pointer ownership for the native preview child. Geometry and edits remain in the editor.
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use serde::Serialize;
use tauri::Emitter;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetCapture, GetKeyState, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{WM_CANCELMODE, WM_CAPTURECHANGED,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::WindowsAndMessaging::GetParent;

struct Session {
    app: tauri::AppHandle,
    id: String,
    down: bool,
}

fn sessions() -> &'static Mutex<HashMap<isize, Session>> {
    static SESSIONS: OnceLock<Mutex<HashMap<isize, Session>>> = OnceLock::new();
    SESSIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn configure(hwnd: isize, app: tauri::AppHandle, id: Option<String>) {
    let mut entries = sessions().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(id) = id {
        entries.insert(hwnd, Session { app, id, down: false });
    } else {
        entries.remove(&hwnd);
        drop(entries);
        let _ = app.run_on_main_thread(move || unsafe {
            let window = HWND(hwnd as *mut _);
            if GetCapture() == window { let _ = ReleaseCapture(); }
        });
    }
}

/// Cancel only the named session's capture. Run on the UI thread because
/// capture belongs to the window thread and may synchronously send messages.
pub(super) fn cancel_capture(hwnd: isize, app: tauri::AppHandle, id: String) {
    let _ = app.run_on_main_thread(move || unsafe {
        let cancel = {
            let mut entries = sessions().lock().unwrap_or_else(|e| e.into_inner());
            match entries.get_mut(&hwnd) {
                Some(session) if session.id == id && session.down => {
                    session.down = false;
                    true
                }
                _ => false,
            }
        };
        let window = HWND(hwnd as *mut _);
        if cancel && GetCapture() == window { let _ = ReleaseCapture(); }
    });
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PointerEvent {
    session: String,
    phase: &'static str,
    x: f64,
    y: f64,
    alt: bool,
    shift: bool,
    ctrl: bool,
}

/// Returns true only for messages owned by an active editing session.
pub(super) unsafe fn handle(hwnd: HWND, msg: u32, _wparam: WPARAM, lparam: LPARAM) -> bool {
    let key = hwnd.0 as isize;
    if msg == WM_NCDESTROY {
        sessions().lock().unwrap_or_else(|e| e.into_inner()).remove(&key);
        return false;
    }
    let (app, event, capture, release) = {
        let mut entries = sessions().lock().unwrap_or_else(|e| e.into_inner());
        let Some(session) = entries.get_mut(&key) else { return false };
        let (phase, capture, release) = match msg {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                session.down = true;
                (if msg == WM_LBUTTONDBLCLK { "doubleDown" } else { "down" }, true, false)
            }
            WM_MOUSEMOVE => ("move", false, false),
            WM_LBUTTONUP if session.down => { session.down = false; ("up", false, true) }
            WM_CANCELMODE | WM_CAPTURECHANGED if session.down => {
                session.down = false;
                ("cancel", false, msg == WM_CANCELMODE)
            }
            _ => return false,
        };
        // Child bounds may be clipped by the viewport. Send parent-client
        // device pixels so the editor can map against its full canvas rect.
        let mut point = POINT { x: lparam.0 as u16 as i16 as i32,
            y: (lparam.0 as u32 >> 16) as u16 as i16 as i32 };
        if ClientToScreen(hwnd, &mut point).as_bool() {
            if let Ok(parent) = GetParent(hwnd) { let _ = ScreenToClient(parent, &mut point); }
        }
        let (x, y) = (f64::from(point.x), f64::from(point.y));
        let event = PointerEvent { session: session.id.clone(), phase, x, y,
            alt: GetKeyState(0x12) < 0, shift: GetKeyState(0x10) < 0, ctrl: GetKeyState(0x11) < 0 };
        (session.app.clone(), event, capture, release)
    };
    if capture { SetCapture(hwnd); }
    // Publish before ReleaseCapture, which can synchronously send WM_CAPTURECHANGED.
    let _ = app.emit_to("main", "octavius://preview-mask-pointer", event);
    if release { let _ = ReleaseCapture(); }
    true
}
