# Native Program Monitor composition investigation

## Scope and baseline

This workstream covers the Program Monitor and its native presentation, analysis, audio ownership and project invalidation boundaries. Timeline editing repairs remain separate. No ORPV, WebView pixel fallback, alternative frame transport, browser automation, remote debugging, injected JavaScript or DOM inspection is part of the proposed correction.

The baseline is `production-readiness` at `eae75f6bd` with an extensively modified working tree. Existing changes were preserved. The accompanying `BASELINE_STATUS.txt` records the initial working-tree paths. Source findings below describe the working tree, including its uncommitted changes.

## Root cause

The editor explicitly suppresses native presentation whenever `editorOwnsMonitor` is true. The predicate in [scene.tsx](../../apps/editor-ui/src/features/editor/scene/scene.tsx#L119) includes a non-`none` grid, enabled visible composition/aspect/safe-zone/custom guides, a non-select tool, drawing mode, object-selection mode, active HSL eyedropper, and a nonempty selection while paused. Selection alone during playback does not suppress it.

The scene passes the inverse to `NativePreviewSurface`. The [surface host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L220) sends `octavius_preview_surface_set_visible`. The [native handler](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L323) records `want_visible`, clears `presenting` on hide, reconciles the HWND, and disarms the active flag. The [delivery worker](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L352) only presents when `active_for` is true. The result is deliberate suppression of the only program pixel sink. This does not establish a GPU render or readback failure.

The window is a separate `WS_CHILD` HWND created by [win32.rs](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L75). Its swapchain is presented by [SurfacePresenter](../../rust/export/crates/gpu/src/surface.rs#L196). WebView content cannot be layered over this child merely by changing React stacking order. The scene currently mounts editor overlays only when native ownership is inactive. Hiding the HWND used to permit a pixel fallback; that fallback is now closed. The ownership contract therefore cannot display both the image and those overlays.

## Connection matrix

| Producer | Consumer | Contract and role |
| --- | --- | --- |
| Scene editor state | Native surface host | `presenting={!editorOwnsMonitor}` expresses the current visibility decision. |
| Surface host | Tauri surface commands | Attach, bounds, visibility, status and detach control the child window. Geometry is measured by existing application code. |
| Native surface state | Win32 child | `want_visible`, `has_presented`, `presenting` and `failed` determine physical visibility. |
| Render worker | Native swapchain | Current GPU texture passes through `present_canonical`; a GPU blit submits and presents it. A miss does not select another sink. |
| Native presentation | Frame tap | Accepted presentations get a native sequence and context. The tap retains the output for analysis, with generation/revision checks. |
| Readback and scopes | Frame tap | Bounded analysis admission and optional expected sequence reject stale requests. These are inspection paths. |
| Audio parameter RPCs | Installed audio session | Session token and project ownership are checked under the transport gate. Timeline-specific response correctness remains separate. |
| Export inspection | Private render context | Latest-request cancellation and bounded work keep inspection separate from program presentation. |
| Project replacement | Preview and audio | Retires prior transport/audio, cancels inspection and invalidates the program tap and visible image. |

## Evidence and reproduction status

The suppression chain is established by source inspection and a partial native desktop reproduction. The current shell built successfully. The isolated frontend used the current worktree on port 3002. The default webpack development server exhausted its Node heap, so the reproduction used the repository's Turbopack development option.

During the desktop session with a local 1080p test clip, the native trace recorded a successful `presented` outcome and Win32 visibility `true`. Selecting the clip while paused produced a visibility request of `false` and Win32 visibility `false`. Clearing selection restored visibility. Choosing Rule of Thirds in the guide controls produced another `false` request and Win32 visibility `false`. The [native trace](NATIVE_OWNERSHIP_TRACE.jsonl) contains the recorded transitions. The probe records changes in presentation outcome, so its first successful frame is not proof that a particular clip frame was displayed.

The desktop capture showed a black monitor even during the reported native-visible state. It could not establish whether the capture omitted the child swapchain or the displayed image was itself black. Physical image correctness and overlay alignment remain unverified. An audio-session stale/unavailable notification appeared after clip insertion. Its cause and recovery require separate investigation. The desktop session and development server also became unstable under memory pressure. Other tools, guides, GPU loss, audio hardware and export parity remain unqualified.

The opt-in native probe is in `preview_surface/ownership_trace.rs`. Create `%TEMP%/octavius-preview-ownership-trace.enable` before launching the app to write per-process JSONL traces in the temporary directory. Remove the marker after testing. The probe records visibility requests, transitions, Win32 visibility and changes in native presentation outcome without recording media paths or pixels.

For the remaining desktop reproduction, use a known project and capture native logs and visible results in this order: plain paused frame, playback, grid, each guide type, drawing and object selection, eyedropper, paused clip selection, then return to plain playback. Record requested visibility, effective visibility, native presentation outcome and frame identity for each transition. Confirm the image and interactive controls visually. No browser inspection is needed.

## Proposed minimal correction for agreement

Keep the existing native swapchain and GPU device as the sole program image path. Stop treating editor overlays as a reason to hide that surface. Introduce a native overlay pass within the existing presentation pipeline, using the editor's existing semantic guide and tool geometry as inputs. This carries overlay geometry only. It does not transfer program pixels through the WebView.

Start with passive grid and guide primitives to prove alignment, zoom, DPI and frame continuity. Then support selection handles, mask paths, drawing and eyedropper interaction using native pointer events routed to the existing editor operations. Define hit testing, capture/release and coordinate conversion explicitly. Verify that events reach the correct tool and frame. The HWND currently receives input independently of the WebView, so simply keeping it visible would leave the interactive workflows incomplete.

Keep analysis tied to the program image before editor overlay composition. Preserve the existing native frame identity and private export paths. Avoid replacing the window host or introducing another delivery mechanism. If native input routing or overlay fidelity cannot be achieved with this approach, report the evidence and seek agreement before changing the hosting architecture.

## Qualification gates

The focused native contract tests passed (9 passed, 0 failed, 1,431 filtered out) with `cargo test --lib preview_surface::tests -j 1 -- --test-threads=1`. The native shell build also passed. These results do not establish visible desktop composition or hardware qualification.

1. Demonstrate visible native image and correctly aligned guides at multiple zoom and DPI settings.
2. Verify each interactive tool, pointer capture, cancellation and selection while paused and playing.
3. Check frame identity across seeks, project replacement, scopes and eyedropper sampling.
4. Exercise device loss/recovery, audio devices and fixed-frame preview/export parity on desktop hardware.
5. Record failures, hardware and exact steps. Compilation and contract tests alone do not qualify the desktop path.
