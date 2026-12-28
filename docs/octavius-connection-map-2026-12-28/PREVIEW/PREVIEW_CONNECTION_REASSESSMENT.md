# Octavius Studio preview connection reassessment

For the expanded panel-by-panel investigation, see [Preview panel integration audit](PREVIEW_PANEL_INTEGRATION_AUDIT.md) and its [operation matrix](PREVIEW_PANEL_CONNECTION_MATRIX.md). The expanded review distinguishes soft content invalidation from generation changes and documents the active scopes and export-preview paths.

## Scope and evidence

This traces the desktop program preview and the adjacent source monitor, from UI intent through native rendering to presentation and analysis. It uses the connection assessment and implementation source. No build, running-session trace, GPU capture or benchmark was performed. Registered commands and source-level routes do not prove that a particular installed build exercises them successfully.

## Connection count

Section 2.1 of the assessment groups the subsystem into **11 connection families**. These are logical families, each potentially containing several commands, callbacks and internal handoffs.

For a separate, reproducible count, the desktop command registration in [app.rs](../../apps/desktop/src-tauri/src/app.rs) contains **43 selected preview-related commands** under the following scope. This count excludes diagnostic/performance commands, editing commands that indirectly invalidate preview, and other subsystems' commands. It counts registered endpoints, not simultaneous connections or calls per frame.

| Group | Count | Command suffixes after `octavius_` |
|---|---:|---|
| Program stream | 5 | `preview_attach_stream`, `preview_detach_stream`, `preview_stream_status`, `preview_fetched`, `preview_ack` |
| Source monitor and stream | 11 | `source_open`, `source_close`, `source_play`, `source_pause`, `source_seek`, `source_step_frame`, `source_status`, `source_attach_stream`, `source_detach_stream`, `source_fetched`, `source_ack` |
| Program transport | 10 | `playback_play`, `playback_pause`, `playback_stop`, `playback_seek`, `playback_step_frame`, `playback_set_rate`, `playback_set_loop`, `playback_get_transport`, `playback_tick`, `playback_sync_from_store` |
| Stills, analysis and configuration | 5 | `render_frame`, `preview_readback`, `compute_scopes`, `preview_config`, `preview_get_config` |
| Native surface | 7 | `preview_presentation_status`, `preview_surface_status`, `preview_surface_attach`, `preview_surface_set_bounds`, `preview_surface_set_visible`, `preview_surface_detach`, `preview_surface_geometry_proof` |
| Preview render jobs | 5 | `preview_render_set_enabled`, `preview_render_generate`, `preview_render_cancel`, `preview_render_status`, `preview_render_clear` |

The last table totals 43. Some entries are support or inspection endpoints and need not run during normal playback. The internal Rust and frontend connections below are additional handoffs, not extra Tauri endpoints.

## Overall flow

```text
Editor interaction -> local state / native command mailbox -> Rust project state
  -> revision + snapshot invalidation -> snapshot builder -> render worker
Transport controls -> native transport / audio clock -> requested frame
  -> snapshot + source decoder -> fast path or scene evaluation / GPU graph
  -> bounded frame ring -> delivery / identity gate
       -> native GPU surface + child window, when available
       -> ORPV raw channel -> JS validation -> latest-frame mailbox -> GPU canvas
       -> analysis tap -> readback / scopes
Explicit still request -> render scheduler -> reuse or render -> stream or PNG
Source monitor -> separate source transport + stream context -> canvas
```

## 1. Project edits and render authority

The [dispatch facade](../../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts) applies eligible edits locally for immediate feedback. The [native content driver](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts) routes native edits through the [command mailbox](../../apps/editor-ui/src/features/editor/bridge/command-mailbox.ts) and [native invocation](../../apps/editor-ui/src/features/editor/bridge/native-invoke.ts). Fenced dispatch carries transaction and expected state information. Rust validates and mutates through [dispatch.rs](../../apps/desktop/src-tauri/src/commands/dispatch.rs); project-change notifications and the revision mirror reconcile the UI.

The [native preview scrub integration](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts) watches render-relevant project slices, including clips, tracks, sequences, transitions, effects, keyframes, fonts, media assets, background and global grading. UI-only changes do not necessarily require a new scene. [State invalidation](../../apps/desktop/src-tauri/src/state/core.rs) advances render authority and invalidates obsolete work. Project switching has its own ordering barriers.

[Snapshot construction](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs) and [scene projection](../../rust/engine/crates/octavius-playback/src/scene/projection.rs) produce a reusable render view with provider and font access. [Background rebuilding and warming](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs) can overlap with rendering. The code bounds snapshot work and can reuse prior state while rebuilding; freshness checks and skipped-source reporting matter. A snapshot existing does not establish that every source is ready.

## 2. Play, seek and audio

[Transport driver](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts) and [transport client](../../apps/editor-ui/src/features/editor/player/native-transport.ts) send play, pause, seek, step, rate and loop controls to [playback commands](../../apps/desktop/src-tauri/src/commands/playback.rs). [Native transport](../../apps/desktop/src-tauri/src/state/transport.rs) owns the transport state and coordinates audio sessions.

A seek remembers whether playback was running. It lands at the new position, resumes the clock if it was playing, otherwise stays paused, and bumps preview generation so pre-seek frames lose authority. If audio for the destination is not ready, the session can wait for PCM readiness. The [playback clock](../../apps/desktop/src-tauri/src/playback_clock.rs) follows native audio timing when available at normal rate, handles drift and emits transport notifications. The render worker consumes requested frames at its own cadence; a clock tick does not imply one rendered frame.

Continuous audio stays native. The [audio driver](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts) avoids duplicate transport ownership where native playback controls audio. A successful control response alone does not establish audible output when no session exists.

## 3. Rendering and source access

The [render worker](../../apps/desktop/src-tauri/src/preview_loop/render.rs) wakes on preview state changes and selects snapshot, target raster and quality. It can reuse cached frames. The [preview pipeline](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs) first attempts a simple video fast path when eligible. [Fast-plan rules](../../rust/engine/crates/octavius-playback/src/fast_path.rs) reject cases such as transitions, grading, effects, nonidentity transforms, unsupported layering or reverse playback. Timeline time maps through clip trim to source time. Nonblocking frame lookup can hold a previous image while decode catches up; repeated misses can move to the general path.

The [scene context](../../rust/engine/crates/octavius-playback/src/scene/context.rs) evaluates the indexed timeline, visible layers, time mappings and effects. The [renderer pipeline](../../rust/export/crates/renderer/src/pipeline.rs) builds a render graph and calls the [GPU executor](../../rust/export/crates/gpu/src/executor/core.rs) for texture processing, effects, transitions and compositing. Text, grading and masks participate through their respective native providers. CPU fallback depends on the requested quality and supported operations. The WebView normally displays the resulting pixels; it does not reconstruct the timeline composition.

[Media provider slots](../../apps/desktop/src-tauri/src/media_providers/slots.rs) connect video to the [GStreamer decoder provider](../../rust/export/crates/decoder/src/gstreamer_provider.rs), including decodebin/appsink. Stills use image providers. Warm requests prepare nearby source frames asynchronously. Decoder caches, render caches, the delivery ring and GPU textures have different lifetimes.

The render worker publishes frames with identity metadata into the bounded [frame ring](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs). [Delivery](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs) rejects obsolete identities and uses timing and presentation decisions to hold, drop or deliver. It does not promise to display every rendered frame.

## 4. Two presentation routes

### Native surface

The [surface host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts) sends attachment, geometry and visibility information. [Native surface code](../../apps/desktop/src-tauri/src/preview_surface/mod.rs) manages the child HWND and presenter. The environment setting `OCTAVIUS_NATIVE_PREVIEW_SURFACE` defaults to enabled unless explicitly disabled. Actual use requires a valid active presenter and visibility state.

When active, the render worker can disable GPU-to-CPU readback. A GPU texture is passed to the native presenter for a GPU blit into the swapchain. On success the WebView pixel transfer is bypassed. A textureless fast-path/CPU frame hides the child surface and falls through to the channel route. A failed native presentation also falls through, and recovery depends on the failure and later state. Swapchain submission is not a measurement of physical display latency.

### WebView channel

The [preview canvas](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx) registers a JS callback and attaches its channel ID through [program stream commands](../../apps/desktop/src-tauri/src/commands/preview_stream.rs). Rust returns the context, generation, revision and timebase and can request a still. [FrameStream](../../apps/desktop/src-tauri/src/frame_stream.rs) sends raw ORPV messages through Tauri. Version 2 has a 72-byte header containing dimensions, flags, context kind and ID, generation, revision, sequence, timestamp and frame index, followed by RGBA pixels.

The JS parser checks header and dimensions. Version 1 is diagnostic only in the shown handler. The frontend sends `*_fetched` after parsing, before deciding whether to display. This releases native in-flight accounting through the sequence for the matching context; invocation errors are suppressed. The [context validator](../../apps/editor-ui/src/features/editor/player/preview-context.ts) checks context kind/ID, revision, generation and increasing sequence. A seek/pause fence rejects generations at or below the armed fence.

The [frame mailbox](../../apps/editor-ui/src/features/editor/player/preview-frame-mailbox.ts) keeps the latest pending frame and rechecks authority at delivery. [Blit renderers](../../apps/editor-ui/src/features/editor/player/preview-blit-renderers.ts) upload with WebGPU or WebGL2. After upload submission, the canvas advances observed identity and sends `*_ack`. Program acknowledgement checks native presentation-domain/sidecar validity. Upload acknowledgement is distinct from fetched acknowledgement and from physical display. Detach clears callbacks, mailbox and renderer; context-aware detach protects a newer mount from an older unmount.

The stream uses 64 MiB soft and 256 MiB hard in-flight accounting thresholds, a 64 MiB cumulative forgiveness allowance and a 500 ms age threshold. Delivery has an additional 4 MiB admission gate, allowing a single oversized frame up to 64 MiB when empty. These are accounting and admission rules, not total process or GPU memory caps. A 1080p RGBA8 frame is about 8.29 MB, or 249 MB/s at 30 frames/s if every frame takes this route, before overhead. These are calculated quantities.

## 5. Analysis, stills and cache jobs

The [preview tap](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs) copies CPU RGBA into an owned snapshot before the presentation sink. It recycles spare buffers when no consumer still holds the old snapshot and drops an update if allocation fails. [Readback](../../apps/desktop/src-tauri/src/commands/preview.rs) returns base64 RGBA and metadata for consumers such as the eyedropper or vision tools. The [readback client](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts) consumes this wire representation.

[Scopes](../../apps/desktop/src-tauri/src/commands/scopes.rs) compute waveform, RGB parade, histogram and vectorscope in Rust. Results are cached by sequence; a blank result can retain the previous cached scope. The tap is positioned after delivery admission but before the native or WebView sink. It is not proof of what the user physically saw. When a GPU-only frame has no RGBA readback, the tap can receive an empty buffer. The code permits a cached scope to remain in this case. This is a conditional source-level risk requiring runtime verification.

An explicit `octavius_render_frame` request carries time, dimensions, optional request ID, reason and still quality. [The handler](../../apps/desktop/src-tauri/src/commands/preview.rs#L545) establishes a generation/revision, submits to the [render scheduler](../../apps/desktop/src-tauri/src/state/render_scheduler.rs), and applies a 45-second outer IPC deadline with cooperative cancellation. [State render logic](../../apps/desktop/src-tauri/src/state/render.rs) can reuse a matching paused tap or valid cached segment, or render again. An attached stream can carry pixels with metadata returned to the caller; otherwise PNG/base64 can be returned. A returned response may therefore have an empty PNG when the frame was streamed.

Preview render jobs have separate enable/generate/cancel/status/clear controls in [preview render commands](../../apps/desktop/src-tauri/src/preview_render/commands.rs). They generate reusable range/tier cache material with revision checks. Job acceptance, job completion and a valid cache hit are distinct. Playback need not hit the cache.

## 6. Source monitor

[Source monitor commands](../../apps/desktop/src-tauri/src/commands/source_monitor.rs) open, close and control an individual asset. [Source monitor state](../../apps/desktop/src-tauri/src/source_monitor.rs) has its own position and transport. The [source stream commands](../../apps/desktop/src-tauri/src/commands/source_stream.rs) install a separate stream context and provide fetched/ack/detach operations. The source monitor shares decode and presentation mechanisms while keeping its identity separate from the program timeline. Source audio can coordinate with program audio to avoid simultaneous playback.

## 7. Resource and failure behavior

The [quality governor](../../apps/desktop/src-tauri/src/preview_loop/governor.rs) uses raster scales 1.0, 0.75, 0.55 and 0.4. It steps down after a qualifying three-frame over-budget streak and steps up after 45 qualifying frames when permitted. The decision function compares resolution-sensitive cost against 80% and 50% of the budget. Fixed graph/decode overhead does not shrink just because the raster shrinks. A comment mentioning 70% does not match the current 50% threshold.

The delivery gate and stream accounting bound different things. GPU texture retention, decoder caches, tap buffers, held Arc snapshots, WebView uploads and other process memory are outside those particular byte limits. A native GPU-only frame followed by a failed presentation can lack RGBA for immediate channel fallback. The render loop reevaluates readback on subsequent iterations. Textureless frames with RGBA have a different fallback behavior. These conditions warrant targeted runtime tests.

## 8. Verification priorities

1. Seek while playing, seek while paused, switch projects during rendering, and check generation/revision rejection and audio readiness.
2. Toggle native surface availability and force a presentation failure. Verify current-frame visibility, fallback and recovery, including GPU-only frames.
3. Compare native-surface and WebView paths with scopes/readback enabled. Check tap byte length, identity and stale scope results.
4. Exercise simple video, layered effects, text, grading, transitions and missing media. Compare preview and export at matching frame, dimensions and quality.
5. Measure render, decode, readback, IPC, upload and presentation separately. Track GPU allocations, decoder/tap retention and in-flight bytes over long playback and repeated seeks.

These are proposed checks. They were not executed for this assessment.
