# Octavius Native Preview architecture audit

## Scope and evidence

Source-first audit of the working tree on 2026-12-29, branch `production-readiness`, HEAD `7bfcc5b44ddff08bbb581ae7631ad2061f7e6862`. The initial tracked modifications were `apps/desktop/src-tauri/src/state/transport.rs` and `apps/desktop/src-tauri/src/tests/transport_tests.rs`. The staged diff was empty. Existing untracked files were left in place. The audit includes the working-tree version of transport.

No source, checkpoint, settings or history were changed. No build, test, desktop run or browser automation was performed for this audit. Source references below describe reachable code, not proof that a particular branch ran on the user's machine. Prior runtime observations are identified separately. No current physical scanout or power measurement is claimed.

Read the [frame walkthrough](frame-walkthrough.md), [diagrams and lifecycle](diagrams.md), [component contracts](contracts.md), [scheduling, resource costs and formats](scheduling.md), and [qualification and recommendations](qualification.md). The [Rust signature index](api-index.md), [Rust type index](types.md) and [frontend API index](frontend-api.md) provide source navigation. Links use repository-relative paths and line anchors.

## What actually happens

1. Editor transport and scrub controllers invoke Tauri commands. The WebView owns input and layout. It supplies geometry and overlay intent to the native surface host. It does not supply the Program Monitor's video pixels.
2. Native transport updates the clock and preview generation. The clock publishes a desired frame key. A separate render worker wakes, obtains a project-lifetime-scoped snapshot and evaluates the scene. An on-demand still follows its own scheduled command and cancellation epoch.
3. Snapshot construction resolves project-owned assets and opens provider slots. For video, the Program Monitor's provider factory selects GStreamer. Images use ImageProvider. FFmpeg is used for probing and other media/export operations; there is no FFmpeg video fallback in this factory.
4. Scene evaluation maps timeline time into each clip's source time. The provider supplies a decoded frame or reports a miss/failure. GStreamer owns demux/decode, conversion and bounded delivery queues. The renderer evaluates transforms, effects, masks and transitions and composes a GPU texture when its GPU path is available.
5. Live frames pass generation/revision checks and a bounded newest-wins ring. Delivery decides whether the candidate is still valid and timely. Native presentation validates texture/device identity, blits into a Win32 swapchain, draws editor-only overlays on that destination and calls present. A successful return updates the monitor state and inspection tap. It does not establish physical scanout.
6. Audio is a separate session with its own preparation, PCM ring and device callback. The playback clock can reconcile to a valid audio clock. Preview does not decode the audible stream through the GStreamer video sink.

## Boundaries that matter

The live and still paths share scene/provider infrastructure but have different scheduling and ownership. The still command can return metadata after presenting natively. Export workspace inspection uses a private epoch and does not present into the Program Monitor. The preview-render cache service is a separate pre-render/cache subsystem and must not be confused with the live ring or the native surface. Inspect its resolver before asserting a cache hit affects a given live frame.

The source contains CPU rendering and precision conversion paths, legacy shared-buffer commands and WebView preview code. These are not an authorized native Program Monitor fallback. The live worker explicitly disables its CPU-only fast presentation path at [render.rs](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L823). A texture-less frame is skipped at [surface](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L615). The frontend's legacy modules and command registration alone do not establish a live fallback.

## Source navigation

| Area | Entry points |
|---|---|
| UI transport and scrub | [native-transport-driver](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts), [native-preview-scrub](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts), [surface host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts) |
| IPC | [playback commands](../../apps/desktop/src-tauri/src/commands/playback.rs), [preview commands](../../apps/desktop/src-tauri/src/commands/preview.rs), [surface commands](../../apps/desktop/src-tauri/src/preview_surface/commands.rs) |
| Clock and state | [playback clock](../../apps/desktop/src-tauri/src/playback_clock.rs), [transport](../../apps/desktop/src-tauri/src/state/transport.rs), [still execution](../../apps/desktop/src-tauri/src/state/render.rs) |
| Snapshot and sources | [snapshot](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs), [builder](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs), [provider factory](../../apps/desktop/src-tauri/src/media_providers/slots.rs), [cache](../../apps/desktop/src-tauri/src/media_providers/cache.rs) |
| Decode and evaluation | [GStreamer](../../rust/export/crates/decoder/src/gstreamer_provider.rs), [provider contract](../../rust/export/crates/decoder/src/types.rs), [source time](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs), [scene](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs) |
| Rendering | [preview render](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs), [render context](../../rust/engine/crates/octavius-playback/src/scene/context.rs), [renderer](../../rust/export/crates/renderer/src/pipeline.rs), [GPU executor](../../rust/export/crates/gpu/src/executor/core.rs) |
| Delivery | [scheduler](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs), [ring](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs), [delivery worker](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs), [surface](../../apps/desktop/src-tauri/src/preview_surface/mod.rs), [swapchain](../../rust/export/crates/gpu/src/surface.rs) |
