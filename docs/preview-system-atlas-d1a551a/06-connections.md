# 06 Connection ledger

## 28. Incoming and outgoing contracts

| Owner | Incoming | Processing and outgoing | Source |
|---|---|---|---|
| Editor transport | User play, pause, seek, step and rate | Invokes native commands, reconciles transport responses and events | [transport driver](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts), [commands](../../apps/desktop/src-tauri/src/commands/playback.rs) |
| Scrub controller | Requested time, revision, request reason and dimensions | Coalesces refreshes, invokes still render, ignores superseded results | [scrub](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts), [client](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts) |
| Surface host | Panel geometry, device scale, visibility, clipping, occlusions and guide geometry | Sends native surface commands and receives status events | [host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts), [surface component](../../apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx), [guides](../../apps/editor-ui/src/features/editor/scene/guides/native-passive-overlays.ts) |
| Project store | Project replacement and render-relevant edits | Owns project epoch and revision, invalidates snapshots and work | [snapshot](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs), [rebuild](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs) |
| Transport gate | IPC transitions and audio readiness | Updates playhead, sequence, playing state and audio session ownership | [transport state](../../apps/desktop/src-tauri/src/state/transport.rs) |
| Clock | Transport state, monotonic time, valid audio observation | Publishes desired rational frame key, updates playhead and drift state | [clock](../../apps/desktop/src-tauri/src/playback_clock.rs) |
| Snapshot | Project state, asset references, font store | Immutable evaluation state and provider handles, fenced by project epoch | [snapshot builder](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs), [slots](../../apps/desktop/src-tauri/src/media_providers/slots.rs) |
| Evaluator | Snapshot, timeline time, clip and transition state | Active clips, source times, transforms, masks and effect parameters | [source time](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs), [scene](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs) |
| Provider | Cursor identity, source time, decode geometry and cancellation where supported | Owned pixels and PTS, not-ready or error; per-window queues and epochs | [provider trait](../../rust/export/crates/decoder/src/types.rs), [GStreamer](../../rust/export/crates/decoder/src/gstreamer_provider.rs) |
| GPU executor | Evaluated graph, provider pixels, working profile | Uploads and renders intermediate targets, returns program texture and diagnostics | [executor](../../rust/export/crates/gpu/src/executor/core.rs), [media](../../rust/export/crates/gpu/src/executor/media.rs) |
| Live worker | Desired key, snapshot, GPU permit | Checks freshness and coverage, publishes frame descriptor and texture to ring | [worker](../../apps/desktop/src-tauri/src/preview_loop/render.rs), [render](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs) |
| Delivery | Ready slot, expected identity, deadlines | Drops, holds or presents after epoch check, records result and updates tap | [delivery](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs), [deadline](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs) |
| Native surface | Texture, device generation, window bounds and editor overlay geometry | Validates, blits, draws guides, presents and reconciles child visibility | [surface host](../../apps/desktop/src-tauri/src/preview_surface/mod.rs), [presenter](../../rust/export/crates/gpu/src/surface.rs), [Win32](../../apps/desktop/src-tauri/src/preview_surface/win32.rs) |
| Inspection | Last accepted program frame or private still request | Scopes and eyedropper can read back the retained texture. Export workspace renders privately | [tap](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs), [still execution](../../apps/desktop/src-tauri/src/state/render.rs) |
| Audio | Project clips, transport destination, rate and readiness | Decode/mix PCM, publish generation-owned ring data, consume in device callback, observe clock | [audio session](../../rust/engine/crates/octavius-playback/src/audio_session.rs), [audio provider](../../rust/export/crates/decoder/src/audio_provider.rs), [device clock](../../rust/engine/crates/octavius-playback/src/device_clock.rs) |

## 29. Failure and alternate paths

```mermaid
flowchart TD
 D[Provider request] --> A{Ready?}
 A -->|yes| U[Upload and render]
 A -->|live miss| H[Held texture or transparent placeholder]
 A -->|still failure| E[Return failure or held result per path]
 H --> C[Coverage check]
 C -->|incomplete| P[Hold prior program]
 C -->|usable| U
 U --> F{Current and presentable?}
 F -->|no| R[Release or report]
 F -->|yes| N[Native swapchain]
```

The exact handling varies by failure and request mode. A cached per-clip texture can be used internally while the live worker decides whether the complete frame is usable. A missing provider may create a blank texture and record a hard failure. This does not create an alternative display transport.

| Alternative | Boundary |
|---|---|
| Image media | Image provider supplies still pixels through the provider interface. |
| CPU renderer | Can produce CPU output under renderer policy. A texture-less result cannot satisfy native Program Monitor presentation. |
| Quality profile | Explicit FP16 working graph and native blit conversion, subject to device support. Fast RGBA8 is the default. |
| Legacy stream and WebView modules | [Legacy stream commands](../../apps/desktop/src-tauri/src/commands/preview_stream.rs) and frontend modules remain in source. Their presence does not establish use by native delivery. No ORPV or WebView pixel fallback is part of this atlas's Program Monitor path. |
| Pre-render cache | [Service](../../apps/desktop/src-tauri/src/preview_render/service.rs) and [resolver](../../apps/desktop/src-tauri/src/preview_render/resolver.rs) manage cached segments. Eligible still/CPU requests may use them. |
| Export | [Private inspection](../../apps/desktop/src-tauri/src/commands/preview.rs#L560) and export share components with Preview, with separate ownership and output requirements. |

## 30. Preview and export

```mermaid
flowchart LR
 P[Project and source media] --> E[Shared evaluation and rendering]
 E --> V[Preview policy]
 E --> X[Export policy]
 V --> R[Latest useful frame]
 R --> N[Native monitor]
 X --> C[Every requested frame]
 C --> B[Readback and encode]
 B --> M[Muxed output]
```

The [renderer](../../rust/export/crates/renderer/src/pipeline.rs) and [GPU executor](../../rust/export/crates/gpu/src/executor/core.rs) are shared infrastructure. Preview may drop, hold or scale a frame to stay responsive. Export requires ordered complete output and may read back pixels for encoding. Export inspection uses a private context and must not overwrite the Program Monitor. Fixed-frame comparison is needed to establish parity across profiles, scaling and color conversion.

## 31. Diagnostics and observation boundaries

```mermaid
flowchart LR
 D[Decode trace] --> R[Render timing and identity]
 R --> G[GPU submission and optional timestamps]
 G --> P[Native present result]
 P --> W[Window visibility and region]
 W --> S[Physical observation]
 A[Audio trace] --> R
```

[Production diagnostics](../../apps/desktop/src-tauri/src/preview_production_diag.rs) use a bounded event channel. [Qualification readback](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs) can inspect a limited number of frames. [Ownership trace](../../apps/desktop/src-tauri/src/preview_surface/ownership_trace.rs) records window transitions. They can add overhead. Only the final observation establishes what was physically visible.
