//! Console-visibility helper for external ffmpeg/ffprobe children.
//!
//! A GUI-subsystem parent (the desktop shell) that spawns a
//! console-subsystem child would otherwise pop a black console window for
//! every single child process — probe, thumbnail, decode, version check.
//! This module marks those children as `CREATE_NO_WINDOW` so they run
//! silently. It changes visibility only; process semantics are untouched.

use std::process::Command;

/// `CREATE_NO_WINDOW` (Win32): the child receives no console.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Mark `cmd` to spawn its child with no console window.
#[cfg(windows)]
pub(crate) fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// No-op off Windows (children never allocate a console there).
#[cfg(not(windows))]
pub(crate) fn no_window(_cmd: &mut Command) {}
