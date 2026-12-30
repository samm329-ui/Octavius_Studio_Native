# Octavius Studio desktop UI functional audit

## Result

The desktop session exposed reproducible native-surface occlusion of editor UI and a stale effect error after a successful retry. An effect command was also rejected with `stateDiverged`. Preview showed a black frame during playback and a smaller image after pausing in the observed run. The cause of those playback observations remains unproven.

This is a targeted interactive audit, **not exhaustive certification of every button, effect, or editing operation**. The source findings below distinguish observed failures from hypotheses. No application code was changed.

## Environment and evidence

- Repository `D:\Octavius_Studio_Native`, branch `production-readiness`, HEAD `070b8fea9482ae0957c8e91c86cee7b286a654f5`.
- The working tree contained numerous untracked audit artifacts and fixtures. This report directory is also untracked. No tracked modifications were shown by the final status check.
- Tested the Octavius desktop debug shell with an already-running development frontend and an untitled project containing fixture clips. The shell binary was pre-existing. Its exact build provenance was not independently established, so source-to-binary correspondence is not guaranteed.
- Screenshots are direct desktop-window observations captured through the computer-use tool. They establish visible behavior at capture time, not internal GPU or decoder state.
- Temporary edits included two Position X keyframes and an effect application attempt. The successfully applied effect was undone. Native rejection/resynchronization made keyframe persistence uncertain. The project was not saved. Source marks were cleared after testing. Timeline zoom/scroll, selection and panel state were changed during inspection.

## Findings

### UI-01 — Native preview covers the clip context menu

**High impact, observed.** Right-click a timeline clip while the Program Monitor displays an image. Part of the menu appears behind the native video surface, making options hard to read or reach. The expected behavior is that the whole menu remains visible above the image.

![Context menu covered by native video](screenshots/02-context-menu-occluded.png)

The [clip context menu](../../apps/editor-ui/src/features/editor/timeline/clip-context-menu.tsx#L348) renders a portal with a CSS z-index and no preview-occlusion registration on its element.

```tsx
return createPortal(
  <div
    ref={menuRef}
    onMouseDown={(e) => e.stopPropagation()}
    className={cn(
      "fixed z-[10001] min-w-[220px] max-h-[70vh] bg-sidebar border border-border rounded-md shadow-xl",
```

[The registry](../../apps/editor-ui/src/features/editor/player/native-preview-occlusion.ts#L10) only collects explicitly registered surfaces. [The native host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L142) sends the rectangles to the native surface, and [Win32](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L187) subtracts those regions from the HWND. A CSS z-index cannot by itself create a native window-region hole. This matches the observed overlap.

### UI-02 — Some modal dialogs are obscured

**High impact, observed.** File → New → Project and Clip → Speed/Duration showed portions of their dialogs behind the native image. Cancel was used without confirming the operations. Sequence → Sequence Settings displayed correctly in the same session, providing a useful comparison.

![New project dialog](screenshots/03-new-project-dialog-obscured.png)

![Speed duration dialog](screenshots/12-speed-dialog-occluded.png)

![Sequence settings comparison](screenshots/13-sequence-settings-visible.png)

[DialogShell](../../apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx#L21) has no preview registration. Speed/Duration uses it at [line 164](../../apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx#L164).

```tsx
export function DialogShell({ title, subtitle, onClose, children, footer, width = 380 }: ShellProps) {
  return (
    <div className="fixed inset-0 z-[10080] flex items-center justify-center bg-black/60" onClick={onClose}>
      <div
        className="bg-card border border-border rounded-md shadow-2xl flex flex-col gap-3 p-4"
```

The [shared dialog](../../apps/editor-ui/src/components/ui/dialog.tsx#L58) explicitly registers its content, consistent with the successful comparison. This does not establish that every dialog uses either implementation.

### UI-03 — Floating Video Scopes overlaps native presentation incorrectly

**High impact, observed.** Window → Video Scopes opened a floating panel. Its portion under the Program Monitor was covered by the native image. The panel was closed after inspection. This is a composition defect, independent of whether the scope measurements are accurate.

![Scopes obscured by native image](screenshots/16-scopes-native-occlusion.png)

The [scope panel](../../apps/editor-ui/src/features/editor/panels/video-scopes-panel/part_01.tsx#L373) attaches `panelRef` and a CSS z-index. The file has no `usePreviewOcclusion` registration.

```tsx
<div
  ref={panelRef}
  className={cn(
    "fixed z-[100] flex flex-col rounded-lg border border-border shadow-2xl overflow-hidden",
```

UI-01 through UI-03 share the native occlusion contract. Verify any correction with overlapping menus, dialogs, dragging, resizing and DPI changes.

### UI-04 — Effect failure banner persists after a successful retry

**Medium impact, observed.** Select a video clip and apply Gaussian Blur [Rust]. The first attempt reported `native rejected APPLY_EFFECT: stateDiverged`. Retrying applied an effect and the Effect Controls panel showed one applied effect, while the Effects panel still displayed “Could not apply effect.” Undo removed the test effect.

![Rejected effect](screenshots/10-effect-native-rejection.png)

![Effect applied while error remains](screenshots/11-effect-applied-error-still-visible.png)

[Effects panel](../../apps/editor-ui/src/features/editor/panels/effects-tab/part_02.tsx#L92) stores the error on rejection. The successful dispatch path does not clear it. A source search found only the setter in the error callback in this component.

```tsx
const [applyError, setApplyError] = useState<string | null>(null);
const reportApplyError = useCallback((error: unknown) => {
  setApplyError(error instanceof Error ? error.message : String(error));
}, []);
```

The [render branch](../../apps/editor-ui/src/features/editor/panels/effects-tab/part_02.tsx#L189) remains active while that string is set. The audio-effects section has a similar state variable at line 341, but its runtime behavior was not tested.

### UI-05 — Native effect command rejected after editing

**Observed failure, underlying cause unresolved.** The first effect attempt after keyframe interaction produced `stateDiverged`; retry succeeded. This is a genuine rejected command and may require an extra user action. The session did not capture the expected and actual revision fences, so the source of the mismatch is not established.

The [native content driver](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L566) resynchronizes and returns a rejection for this code.

```ts
if (code === "stateDiverged" || code === "idReused" || code === "batchPoisoned") {
  await resyncEnvelope();
  return {
    status: "rejected",
    reason: code,
    resynced: true,
  };
}
```

The engine’s [fenced batch check](../../rust/engine/crates/octavius-app/src/dispatch_fenced.rs#L182) illustrates the revision guard. Capturing command type and both fences on the failing request is needed to isolate the exact mismatch. Do not infer that the guard itself is defective.

```rust
let actual = self.fence();
if expected != actual {
    return Err(StoreError::StateDiverged { expected, actual });
}
```

### UI-06 — Development error overlay conflicts with native video

**Observed in the development shell.** A native scrub error opened a Next.js development error overlay, partially covered by the video surface. The accessibility view identified `preview snapshot unavailable: no render state has been built yet`. This is a separate error from expected missing-frame cases.

![Development error behind native surface](screenshots/07-dev-error-behind-native-surface.png)

The [scrub error handler](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L575) warns for two recognized frame-unavailable strings and logs other errors as errors.

```ts
if (frameUnavailable) {
  // A missing frame must not open the development error overlay
  // over the native monitor during a scrub.
  console.warn("[octavius] native preview frame was unavailable", err);
} else {
  console.error("[octavius] native preview scrub failed", err);
}
```

The [native snapshot path](../../apps/desktop/src-tauri/src/state/render.rs#L400) can emit the observed string. Its underlying timing and whether the same failure occurs in a packaged release remain unverified.

### UI-07 — Playback black frame and apparent sizing change

**Observed transient, cause unconfirmed.** Starting Program Monitor playback produced a black image in one capture with guides still visible. After pausing, the image appeared in the upper-left portion of the monitor with black space to its right and below. A subsequent scrub restored the full monitor image. The sequence contains gaps, so the black image may reflect timeline content. No timing, decoder, viewport or GPU trace was captured to establish the cause.

![Black during playback](screenshots/14-playback-progression.png)

![Image after pause](screenshots/15-after-pause.png)

Treat this as a reproduction lead. Repeat on a continuous known clip and compare the requested time, returned frame identity, viewport bounds and presentation status before assigning a code-level root cause.

## Coverage and results

| Surface | Exercised | Result and limits |
|---|---|---|
| File / Clip / Sequence menus | Opened New Project, Speed/Duration and Sequence Settings | First two dialogs obscured, third visible. No destructive confirmation. |
| Edit menu | Undo after test effect | Effect removed from visible controls. Redo and other commands untested. |
| Navbar / Window | Opened Graphics & Titles and Window, toggled Video Scopes | Scopes overlap defective. Other menu entries were not all executed. |
| Timeline | Selected clips, sought using ruler, opened clip context menu, changed zoom/scroll | Context menu overlap confirmed. No exhaustive trim, ripple, overwrite, track or multi-selection tests. |
| Program Monitor | Clicked ruler, played, paused, opened View, switched Fit → Fill → Fit | Seek and display mode responded. Black/sizing observation requires controlled reproduction. Audio and sustained frame rate unmeasured. |
| Source Monitor | Opened an existing asset, played, sought, set in/out and cleared marks | Time and in/out indicators updated. Insert/Overwrite not exercised to avoid additional timeline edits. |
| Keyframes / Curve | Added two Position X keyframes, selected the property and inspected Curve | Plot displayed two keys. Native persistence and interpolation accuracy unverified after subsequent rejection. |
| Effects / Effect Controls | Searched blur, applied Gaussian Blur, retried, inspected applied count and undid | First command rejected, retry applied, stale error persisted. No output-pixel comparison or exhaustive effects test. |
| Transitions | Opened panel and focused search | List visible. Application, duration and rendered transition untested. |
| Video Scopes | Opened and closed floating panel | Native overlap confirmed. Measurement accuracy untested. |
| Text / captions / graphics | Opened Graphics & Titles menu | No content creation or protected subsystem changes. Editing and rendering untested. |
| Other areas | No full execution | Export, audio mixing, masks, drawing, rotoscoping, remaining menus, keyboard shortcuts and all individual effects require separate tests. |

## Positive visual controls

![Source loaded](screenshots/04-source-loaded.png)

![Program seek](screenshots/05-program-seek.png)

![Keyframe property](screenshots/06-keyframe-property.png)

![Two keyframes in curve panel](screenshots/08-curve-two-keyframes.png)

![Effects search](screenshots/09-effects-search.png)

## Recommended verification order

1. Register or otherwise coordinate the obscuring UI surfaces with native presentation. Repeat UI-01 through UI-03 and the working Sequence Settings comparison.
2. Clear stale effect errors on confirmed success and reproduce the rejected command with both revision fences recorded. Add tests for rejection followed by success and rapid sequential edits.
3. Reproduce playback on a continuous fixture with known time ranges. Record frame identity, viewport geometry and presentation outcomes alongside visible evidence.
4. Test production and development builds separately for the snapshot error and development overlay. Expand remaining UI coverage in a disposable project.

## Release assessment

The observed overlap defects and stale error require correction and retesting. The native rejection and playback observations need further instrumentation. This audit does not qualify the entire editor or establish export parity, audio correctness, or release readiness.
