# Preview integration corrections

## Scope

This pass preserves the existing Tauri, GStreamer, wgpu, scheduler, native surface and ORPV architecture. Caption generation, text rendering, typography and subtitle placement were left untouched. The working tree already contained unrelated changes, which were retained.

## Implemented contracts

| Connection | Change |
|---|---|
| GPU output to analysis | The delivery tap retains the latest presented GPU texture when CPU pixels are absent. Explicit readback materializes it on its originating device, validates dimensions and caches the result for that frame. GPU presentation can continue without CPU readback. The GPU executor's pool checks external Arc ownership before recycling textures. |
| Native to WebView | A skipped or failed native presentation materializes the same GPU output before ORPV delivery. Readback failure drops the frame with a diagnostic. A tap update follows successful native presentation or stream send. |
| Program readback | Reject malformed dimensions, stride, format and incomplete bytes. Validate the native context, generation and revision before and after readback. The frontend checks the program binding and transition fence, retires cached and in-flight reads on content changes, and no longer samples arbitrary DOM elements in the native shell. Paused program frames sent over ORPV also update the tap. |
| Native scopes | Cache by context, generation, revision and sequence. Return an error for a missing or superseded frame. A black frame is valid scope input. |
| Export workspace | The export reason requests a PNG and bypasses the program stream. Export stills use a private epoch without advancing the program generation. Empty PNG responses fail. The workspace clears obsolete paused previews and samples playback time with one still request in flight. |
| Audio parameters | After a successful project command or committed batch, clip volume and pan details use the existing coalesced session update controller. The effect-controls duplicate volume update was removed. Session failures are reported and the session is marked stale for recovery. A missing session before playback is expected; reconstruction uses project values. |
| Project replacement | Stop and fence outgoing transport and retire program/source audio before replacing the project. Loaded projects start paused and the native clock is aligned to the saved playhead and rate. Existing cache and matte invalidation remains in place. |

## Files and entry points

- [preview_pipeline.rs](../../apps/desktop/src-tauri/src/preview_pipeline.rs) — `read_gpu_preview_rgba`.
- [tap.rs](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs) — `TappedFrame::pixels`, `LastFrameTap::tap_with_context`, `tap_still`, `sync_accounting`.
- [delivery.rs](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs) — delivery worker native presentation and ORPV fallback.
- [preview.rs](../../apps/desktop/src-tauri/src/commands/preview.rs) — private export still admission, `preview_readback_view`, asynchronous readback command.
- [scopes.rs](../../apps/desktop/src-tauri/src/commands/scopes.rs) — `compute_current_scopes` and asynchronous command.
- [render.rs](../../apps/desktop/src-tauri/src/state/render.rs) — `render_frame_with_cancel`, still response and program tap.
- [project.rs](../../apps/desktop/src-tauri/src/commands/project.rs) — `retire_project_preview`, new/load/hydrate.
- [preview-context.ts](../../apps/editor-ui/src/features/editor/player/preview-context.ts) — `acceptsProgramReadback`.
- [preview-readback.ts](../../apps/editor-ui/src/features/editor/preview-readback/preview-readback.ts) — strict decoding, identity checks, epoch invalidation.
- [native-preview-revision.ts](../../apps/editor-ui/src/features/editor/player/native-preview-revision.ts) — invalidate analysis on render-relevant edits.
- [compute-scopes.ts](../../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts), [snapshot-capture.ts](../../apps/editor-ui/src/features/editor/snapshot-capture.ts), [hsl-eyedropper-overlay.tsx](../../apps/editor-ui/src/features/editor/player/components/hsl-eyedropper-overlay.tsx) — isolate native program readback from browser fallback.
- [dispatch-facade.ts](../../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts), [audio-param-sync.ts](../../apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts), [effect-controls-inner.tsx](../../apps/editor-ui/src/features/editor/panels/effect-controls/effect-controls-inner.tsx) — committed audio parameter routing and failure reporting.
- [export-client.ts](../../apps/editor-ui/src/features/editor/export-workspace/export-client.ts), [use-export-workspace.ts](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts) — still response and workspace lifecycle.
- [native-readback-contract.test.ts](../../apps/editor-ui/tests/native-readback-contract.test.ts), [export-workspace-contract.test.ts](../../apps/editor-ui/tests/export-workspace-contract.test.ts) — complete pixel fixtures and rejection cases.

## Verification

- `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --lib -j 2` passed with existing warnings.
- TypeScript `tsc --noEmit --incremental false` passed after the frontend lifecycle changes.
- Focused readback, export workspace and audio parameter tests passed, 37 tests.
- No packaged desktop session, hardware GPU readback, device-loss injection, audible playback, or cinema-format parity run was performed.

## Remaining validation

Run the desktop app with native presentation enabled and scopes, eyedropper and capture active. Force surface failure and check that the same frame reaches the canvas. Exercise rapid seek, project replacement during playback, audio changes and session recovery, and export preview with the program stream attached and detached. Compare fixed-frame preview and export across transitions, effects, masks and profiles. Verify source monitor isolation, matte staging, cache invalidation and long-session resource usage on hardware.

The private export still uses the existing paused render context and can be superseded by a program generation change. A subsequent playback tick retries it. The readback tap confirms native presentation or stream send, which does not prove a WebView frame was physically displayed. Audio failures are surfaced through the existing asynchronous controller; project commit and session application remain separate operations.

The audio parameter RPC does not carry a project ownership token. Frontend queue resets retire callbacks, but a request already in native transit could still race a project replacement. Verify this scenario on desktop and add native ownership fencing if the race reproduces.

This work does not establish production qualification for every effect, decoder, transition or hardware device. Those paths retain their existing ownership and scheduling until integrated runtime evidence identifies further defects.
