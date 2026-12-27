# Source Monitor modified shortcut ownership

**Defective in the mounted Source Monitor.** With the monitor focused,
Ctrl+I marked source In at 0 ms and prevented the keyboard event. Plain I
performed the same operation. The native source-review record received the
mark. The [trace](source-shortcut.log) records the focused target, modifier,
default prevention and native result.

The root handler in `panels/source-monitor/SourceMonitor.tsx:178-215` checks
text targets and session presence, then switches on `e.key` without checking
Ctrl, Alt or Meta. It handles and prevents the event before it reaches the
window. The shared `hooks/surface-shortcut-guard.ts` rejects modified transport
shortcuts, but the source root handler bypasses that guard.

Apply the existing modifier and repeat policy at this handler, retaining
explicitly supported Shift combinations. Check ownership for each source
shortcut and verify that application-level shortcuts and text inputs retain
their intended behavior. Test Source and Program focus with both panels open.

The test uses headless Edge key events, the mounted production component and
registered Tauri MockRuntime commands. Native desktop keyboard routing and
physical presentation remain unverified. Run from the repository root with
`OCTAVIUS_PANEL_SOURCE_SHORTCUT=1` and `OCTAVIUS_SKIP_BROWSER_VERIFY=1` using
`python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --audio-probe --serve --source-edit`.
The skip flag bypasses the missing bundled browser runtime check for this
headless test. The audio probe exposes the existing test hook required by the
current IPC audit module.
