# Octavius Studio connection map

For the current implementation and correction details, read the [frontend/backend connection logic report](CURRENT_FRONTEND_BACKEND_CONNECTION_LOGIC.md). The [command logic index](CURRENT_COMMAND_LOGIC_INDEX.md) and [event logic index](CURRENT_EVENT_LOGIC_INDEX.md) include source excerpts and line links.

Source-level map of the desktop editor. The diagrams show logical data flow, including return paths. They do not imply that every route runs on every frame. Browser-only and conditional routes are identified in the text.

Open [map.html](map.html) for the offline visual view. The [command index](command-index.md) lists the registered Tauri commands, Rust definitions and literal frontend references. The [event index](event-index.md) lists literal event references on both sides. The [native crate map](crate-map.md) lists direct local Cargo dependencies. Dashed arrows in the HTML diagrams indicate feedback links.

## 1. Whole system

```mermaid
flowchart TD
  UI["React editor surfaces"]
  BR["TypeScript bridge and local projection"]
  IPC["Tauri commands"]
  EV["Tauri events and channels"]
  STORE["Rust project store and history"]
  MEDIA["Media providers and caches"]
  CLOCK["Transport clock and audio session"]
  RENDER["Timeline evaluation and GPU renderer"]
  EXPORT["Export jobs and encoder"]
  AI["Captions, clipping and masks"]
  HOST["Browser and OS integration"]
  UI --> BR
  BR --> IPC
  IPC --> STORE
  IPC --> MEDIA
  IPC --> CLOCK
  IPC --> RENDER
  IPC --> EXPORT
  IPC --> AI
  IPC --> HOST
  STORE --> RENDER
  MEDIA --> RENDER
  STORE --> CLOCK
  RENDER --> EXPORT
  STORE --> EV
  CLOCK --> EV
  RENDER --> EV
  EXPORT --> EV
  AI --> EV
  HOST --> EV
  EV --> BR
  BR --> UI
```

The desktop boundary is Tauri IPC. Requests carry commands and small results. Events carry notifications. Binary channels carry preview frames. File paths and asset URLs reference media on disk. The Rust engine coordinates editing and rendering, with GStreamer, wgpu, FFmpeg and the audio libraries doing specialized work. Browser facilities remain in the frontend for selected paths.

Entry points [command registration](../../apps/desktop/src-tauri/src/app.rs), [invoke](../../apps/editor-ui/src/features/editor/bridge/native-invoke.ts), [event bridge](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts), [native state](../../apps/desktop/src-tauri/src/state/core.rs).

## 2. Editing, timeline and state

```mermaid
flowchart TD
  UI["Timeline, inspector, scene and keyboard"]
  CMD["Editor command factory"]
  F["Dispatch facade"]
  TS["Local optimistic projection"]
  Q["Native content driver and mailbox"]
  R["Rust dispatch and project store"]
  REV["Project revision event or command receipt"]
  HYD["Revision mirror and hydration"]
  UI --> CMD
  CMD --> F
  F --> TS
  F --> Q
  Q --> R
  R --> REV
  REV --> HYD
  HYD --> TS
  TS --> UI
```

Clip moves, trims, transforms, effect parameters, text, transitions and keyframes can enter through editor commands. The facade decides what goes to native dispatch. In the shell, Rust is the writer of record and the local store supplies an optimistic view. Some UI-only commands stay local. Fenced dispatch and receipts carry revision information. A rejected native mutation can trigger an explicit reread because a rejection need not emit a change event.

Project switching places a barrier around native replacement and frontend hydration. The mailbox orders accepted work and the switch generation prevents stale outgoing intents from reaching the new project. Undo and redo use native history in the shell. Gesture batches group edits.

[Dispatch facade](../../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts), [content driver](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts), [mailbox](../../apps/editor-ui/src/features/editor/bridge/command-mailbox.ts), [switch barrier](../../apps/editor-ui/src/features/editor/bridge/project-switch.ts), [revision mirror](../../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts), [Rust dispatch](../../apps/desktop/src-tauri/src/commands/dispatch.rs).

Snapping, track selection, clipboard and effect clipboard have dedicated commands. Selection and zoom can also be local. Keyframe and mask commands coexist with general dispatch, so a panel's actual call site determines the route. See the command index for individual names.

## 3. Project files, versions and recovery

```mermaid
flowchart TD
  UI["File menu and history panel"]
  P["Persistence client and switch barrier"]
  IO["Rust project I/O and lifecycle"]
  S["Native project store"]
  V["Version control and recovery"]
  DISK["Project files and version storage"]
  H["Frontend hydration"]
  UI --> P
  P --> IO
  IO --> S
  IO --> DISK
  UI --> V
  V --> DISK
  V --> S
  S --> H
  H --> UI
```

Save, save-copy, load, new project and hydration cross native command boundaries. Version-control commands expose versions, branches, milestones, integrity and recovery operations. Historical preview has its own begin/frame/end commands. VCS operations can have build or runtime gates; registration alone does not establish that all writes are enabled. Project lifecycle also invalidates or replaces related playback and media state.

[Persistence client](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts), [project commands](../../apps/desktop/src-tauri/src/commands/project.rs), [VCS commands](../../apps/desktop/src-tauri/src/commands/vcs.rs), [historical preview](../../apps/desktop/src-tauri/src/historical_preview.rs).

## 4. Media import, relinking and assets

```mermaid
flowchart TD
  UI["Media bin and import UI"]
  C["Native media client"]
  P["Probe and import commands"]
  B["Blob staging commands"]
  F["Local files and asset storage"]
  A["Project asset records"]
  U["Tauri asset URL"]
  UI --> C
  C --> P
  C --> B
  B --> F
  P --> F
  P --> A
  A --> UI
  F --> U
  U --> UI
```

Existing local files can be passed by path. Probe results describe streams and dimensions through ffprobe. Browser blobs are staged through start/chunk/finish or abort commands, with base64 chunks. Relinking prepares a replacement and must reconcile asset identity with the project. Audio extraction creates or imports an audio asset. A local asset URL lets the WebView read an authorized file without sending all bytes in the command payload.

[Media client](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts), [ingest](../../apps/editor-ui/src/features/editor/bridge/native-ingest.ts), [asset URL](../../apps/editor-ui/src/features/editor/bridge/native-asset-url.ts), [media commands](../../apps/desktop/src-tauri/src/commands/media.rs), [probe](../../rust/engine/crates/octavius-media/src/media_probe.rs).

## 5. Program monitor and preview presentation

```mermaid
flowchart TD
  T["Transport and requested timeline time"]
  S["Project snapshot and evaluation"]
  P["Media provider selection"]
  G["GStreamer video frames"]
  R["Rust render graph and wgpu composition"]
  N["Native surface when active"]
  B["ORPV binary frame channel"]
  C["WebGPU or WebGL canvas"]
  A["Fetched and ack messages"]
  T --> S
  S --> P
  P --> G
  G --> R
  S --> R
  R --> N
  R --> B
  B --> C
  C --> A
  A --> B
```

Video preview provider selection explicitly opens GStreamer for video. Still images and other media classes have their own providers. Timeline evaluation supplies transforms, effects, masks, text and layer order to the renderer. The render loop and scheduler coordinate frame requests, cancellation and presentation.

The native Win32 surface is opted in by default and becomes active only after attachment and successful presentation. An explicit environment opt-out or failure leaves the WebView frame route available. In that route, ORPV frame identity and RGBA payload cross a Tauri channel, the frontend uploads to a canvas and reports fetched/ack state. The stream coalesces and limits in-flight accounting. Its soft and hard caps are 64 MiB and 256 MiB. These caps describe the code, not a measured process-memory ceiling.

[Provider selection](../../apps/desktop/src-tauri/src/media_providers/slots.rs), [GStreamer provider](../../rust/export/crates/decoder/src/gstreamer_provider.rs), [render loop](../../apps/desktop/src-tauri/src/preview_loop/render.rs), [frame stream](../../apps/desktop/src-tauri/src/frame_stream.rs), [native surface](../../apps/desktop/src-tauri/src/preview_surface/mod.rs), [canvas](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx).

## 6. Source monitor, scrubbing and preview cache

```mermaid
flowchart TD
  UI["Source monitor or timeline scrub"]
  SRC["Source session commands"]
  PR["Program seek and render commands"]
  SP["Source provider and clock"]
  RP["Program scheduler and render loop"]
  SC["Source frame stream"]
  PC["Program frame stream or still readback"]
  CACHE["Preview cache jobs and segment store"]
  UI --> SRC
  UI --> PR
  SRC --> SP
  SP --> SC
  SC --> UI
  PR --> RP
  RP --> PC
  PC --> UI
  PR --> CACHE
  CACHE --> RP
```

Source open/play/pause/seek/step uses a separate source session and stream with its own acknowledgements. Source playback can pause program audio to enforce exclusive audio ownership. Program scrubbing and seek requests use program transport and rendering paths. Still acquisition and readback can return encoded image data. Preview-render jobs have generate/cancel/status/clear controls and status events. Cache settings and invalidation have separate commands.

[Source commands](../../apps/desktop/src-tauri/src/commands/source_monitor.rs), [source stream](../../apps/desktop/src-tauri/src/commands/source_stream.rs), [program preview](../../apps/desktop/src-tauri/src/commands/preview.rs), [preview job client](../../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts), [preview cache](../../rust/engine/crates/octavius-preview-cache/src/lib.rs).

## 7. Transport and audio playback

```mermaid
flowchart TD
  UI["Play, pause, seek, rate and loop"]
  T["Native transport commands"]
  CLOCK["Playback clock"]
  A["Native audio session"]
  MIX["Decode, mix, effects and resampling"]
  DEV["CPAL and OS audio device"]
  EV["Playback tick and anchor events"]
  UI --> T
  T --> CLOCK
  T --> A
  CLOCK --> A
  A --> MIX
  MIX --> DEV
  CLOCK --> EV
  EV --> UI
```

Transport controls send small messages. The Rust clock publishes playback ticks, anchors and end notifications. Audio session commands create, play, pause, seek, update volume, pan, effects and keyframes, and dispose the session. Symphonia decodes supported audio, FFmpeg covers fallback cases, and Rubato resamples where needed. CPAL sends output to the device. Device enumeration and selection have their own commands. Audio samples remain on the native playback path.

[Transport driver](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts), [playback clock](../../apps/desktop/src-tauri/src/playback_clock.rs), [audio client](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts), [audio session](../../rust/engine/crates/octavius-playback/src/audio_session.rs), [audio device commands](../../apps/desktop/src-tauri/src/commands/audio_output.rs).

## 8. Waveforms, audio analysis and Audio Lab

```mermaid
flowchart TD
  UI["Timeline waveform and audio panels"]
  W["Waveform prepare and peaks commands"]
  A["Audio analyze command"]
  L["Audio Lab process and apply"]
  N["Native decode and analysis"]
  DSP["DSP chain and optional RNNoise"]
  RES["Peaks, analysis or processed asset"]
  UI --> W
  UI --> A
  UI --> L
  W --> N
  A --> N
  L --> N
  N --> DSP
  N --> RES
  DSP --> RES
  RES --> UI
```

Waveform commands return peak data or preparation results. Audio analysis covers measurements such as loudness and spectrum. Audio Lab processes voice cleanup and other DSP operations, then exposes an apply route. Native processing uses soundcraft-dsp, RustFFT and optional RNNoise processing. Browser audio utilities also exist, including Remotion media-utils and Web Audio in selected panels. Their presence does not establish that native playback uses the browser audio graph.

[Waveform client](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts), [analysis client](../../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts), [lab client](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts), [audio commands](../../apps/desktop/src-tauri/src/commands/audio.rs), [lab commands](../../apps/desktop/src-tauri/src/commands/audio_lab.rs), [DSP integration](../../rust/engine/crates/octavius-audio-lab-core/src/process.rs).

## 9. Export and output

```mermaid
flowchart TD
  UI["Export settings and queue"]
  AD["Tauri export adapter"]
  JOB["Native export command and job"]
  SNAP["Frozen project snapshot and preflight"]
  R["Evaluate and render frames"]
  A["Mix audio"]
  FF["FFmpeg encode and mux"]
  FILE["Output file"]
  EV["Progress and done events"]
  UI --> AD
  AD --> JOB
  JOB --> SNAP
  SNAP --> R
  SNAP --> A
  R --> FF
  A --> FF
  FF --> FILE
  JOB --> EV
  EV --> UI
```

The native export path validates settings, freezes the project at submission and runs the Rust export pipeline. It evaluates the composition, renders frames, mixes audio and feeds FFmpeg for encoding/muxing. The worker reports progress and completion. Cancellation and a watchdog have separate handling. Save copies the completed artifact through the native flow.

The transport selector defaults to Tauri inside the shell and legacy WebSocket outside it, with a localStorage override. The legacy adapter is a distinct route. Its presence does not prove a legacy server is running.

[Export adapter](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts), [export commands](../../apps/desktop/src-tauri/src/commands/export.rs), [runtime](../../rust/export/crates/runtime/src/lib.rs), [muxer](../../rust/export/crates/muxer/src/lib.rs), [watchdog](../../apps/desktop/src-tauri/src/commands/export_watchdog.rs).

## 10. Effects, color, text and composition

```mermaid
flowchart TD
  UI["Inspector, color workspace and text tools"]
  D["Dispatch and keyframe commands"]
  S["Project effects and parameters"]
  E["Timeline evaluation and text layout"]
  G["Render graph and GPU passes"]
  P["Program preview"]
  X["Export frames"]
  UI --> D
  D --> S
  S --> E
  E --> G
  G --> P
  G --> X
```

Transform, opacity, color, transitions, text and masks are represented in project data. Evaluation resolves time-dependent parameters and keyframes. The renderer applies supported effects and composites layers. wgpu executes native GPU passes. Text uses Rustybuzz and font parsing for layout, with Skia painting when enabled and applicable. Preview and export share evaluation and rendering components, although equivalence still needs output testing.

Scene manipulation uses React selection/move controls and dispatch. Browser WebGPU/WebGL components and CSS/canvas helpers also exist for selected frontend paths. They are distinct from the native render graph.

[Renderer](../../rust/export/crates/renderer/src/lib.rs), [evaluation](../../rust/export/crates/evaluation/src/lib.rs), [GPU](../../rust/export/crates/gpu/src/lib.rs), [text paint](../../rust/export/crates/evaluation/src/text_renderer/skia_paint.rs), [scene interactions](../../apps/editor-ui/src/features/editor/scene/interactions.tsx).

## 11. Captions and transcription

```mermaid
flowchart TD
  UI["Caption panel and model setup"]
  C["Caption client commands"]
  M["Model status, download or import"]
  T["Native transcription pipeline"]
  W["Whisper.cpp"]
  R["Word timing and caption processing"]
  I["Caption import and timeline edits"]
  EV["Model and progress events"]
  UI --> C
  C --> M
  C --> T
  M --> W
  T --> W
  W --> R
  R --> I
  I --> UI
  T --> EV
  EV --> UI
```

Model operations and generation are separate commands with cancellation. The native pipeline runs Whisper through whisper-rs, processes timing and returns caption data. Frontend caption import and timeline helpers create editable clips through editing commands. Caption text then travels through the normal text rendering path. Local model availability matters.

[Caption client](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts), [caption commands](../../apps/desktop/src-tauri/src/commands/captions.rs), [Whisper adapter](../../rust/engine/crates/octavius-captions/src/inference/whisper.rs), [caption timeline](../../apps/editor-ui/src/features/editor/captions/caption-timeline.ts).

## 12. Short-form clipping

```mermaid
flowchart TD
  UI["Clipping panel"]
  C["Start, status and cancel"]
  W["Native clipping worker"]
  R["Rank transcript segments"]
  EV["Progress and done events"]
  IMP["Import selected clip result"]
  D["Project editing commands"]
  UI --> C
  C --> W
  W --> R
  W --> EV
  EV --> UI
  R --> IMP
  UI --> IMP
  IMP --> D
```

The clipping subsystem takes transcript segments, ranks candidate windows and returns results. Job controls and progress events are separate from importing selected results into the project. This route is not itself the final video encoder. Deleting results and cancellation are separate commands.

[Clipping client](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts), [commands](../../apps/desktop/src-tauri/src/commands/clipping.rs), [worker](../../apps/desktop/src-tauri/src/commands/clipping_worker.rs), [import](../../apps/desktop/src-tauri/src/commands/clipping_import.rs), [clipping engine](../../rust/engine/crates/octavius-clipping/src/lib.rs).

## 13. Masks, rotoscoping and mattes

```mermaid
flowchart TD
  UI["Mask and rotoscope controls"]
  SEG["Segment or refine command"]
  ONNX["Native ONNX Runtime inference"]
  TRACK["Track sequence worker"]
  STAGE["Matte staging commands"]
  STORE["Matte files and project references"]
  GPU["Renderer consumes mattes"]
  UI --> SEG
  SEG --> ONNX
  UI --> TRACK
  TRACK --> ONNX
  ONNX --> STAGE
  STAGE --> STORE
  STORE --> GPU
```

Mask shape edits and segmentation are separate operations. Native segmentation uses ONNX Runtime with a DirectML provider available. Tracking reports progress and supports cancellation. Matte staging transfers data into files that renderers can resolve. Mask invalidation handles changed ranges. A browser rotoscope worker also uses MediaPipe and postMessage with transferable data. Browser-produced mattes can cross the staging boundary for native use.

[Mask tracking client](../../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts), [mask commands](../../apps/desktop/src-tauri/src/commands/mask_intel.rs), [matte commands](../../apps/desktop/src-tauri/src/commands/mattes.rs), [ONNX adapter](../../rust/export/crates/mask-intel/src/ort_sys.rs), [browser segmentation](../../apps/editor-ui/src/features/editor/rotoscope/browser/engine/mediapipe-engine.ts).

## 14. Scopes and visual analysis

```mermaid
flowchart TD
  UI["Scopes panel"]
  C["Compute scopes command"]
  R["Native image or frame analysis"]
  B["Browser canvas analysis path"]
  V["Scope values and drawing"]
  UI --> C
  C --> R
  R --> V
  UI --> B
  B --> V
  V --> UI
```

The registered compute-scopes command connects native analysis to the UI. Browser scope helpers also sample drawable surfaces and draw scope canvases. Which path is used depends on the panel and available frame surface. The native presentation surface can affect what pixels the browser can access.

[Scope commands](../../apps/desktop/src-tauri/src/commands/scopes.rs), [browser scope computation](../../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts).

## 15. AI gateway and editor agent

```mermaid
flowchart TD
  UI["Agent chat and editor tools"]
  G["AI gateway commands"]
  P["Configured provider"]
  CH["Streaming channel"]
  TOOLS["Frontend tool execution"]
  D["Editor dispatch and native clients"]
  UI --> G
  G --> P
  P --> CH
  CH --> UI
  UI --> TOOLS
  TOOLS --> D
```

The AI gateway exposes configuration, discovery, tests, generation, streaming and cancellation. Streaming responses use a Tauri channel. The editor agent can invoke tools that route to existing editor commands and subsystem clients. This is distinct from local Whisper and mask inference. Provider credentials and network access depend on configuration.

[AI commands](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs), [gateway stream sink](../../apps/desktop/src-tauri/src/ai/gateway/stream_sink.rs), [agent hook](../../apps/editor-ui/src/features/editor/ai/hooks/use-agent-chat.ts), [tool registry](../../apps/editor-ui/src/features/editor/ai/tools/registry.ts).

## 16. Browser agent, research and media search

```mermaid
flowchart TD
  UI["Browser agent and media search UI"]
  C["Browser and search commands"]
  H["Native browser host and session"]
  R["Research and extraction"]
  F["Media fetch and import"]
  P["Project assets and timeline"]
  EV["Browser state and download events"]
  UI --> C
  C --> H
  C --> R
  C --> F
  H --> EV
  EV --> UI
  F --> P
  H --> P
```

Browser commands manage sessions, navigation, perception, actions and authorization. Host commands control window bounds, visibility and lifecycle. Research commands cover discovery, acquisition and continuation. Media search and fetch can bring assets into the project; browser import and add-to-timeline have their own commands. The native browser host is separate from the editor's preview surface and from Tauri's own WebView.

[Browser commands](../../apps/desktop/src-tauri/src/commands/browser_cmd), [browser host](../../apps/desktop/src-tauri/src/browser/host), [browser UI](../../apps/editor-ui/src/features/browser-agent), [media search](../../apps/desktop/src-tauri/src/media_search.rs), [media fetch](../../apps/desktop/src-tauri/src/media_fetch.rs).

## 17. Resource management, diagnostics and telemetry

```mermaid
flowchart TD
  R["Render, decode, audio and jobs"]
  G["Resource governor and cache budgets"]
  M["Metrics and MDS events"]
  C["Telemetry and diagnostic commands"]
  UI["Diagnostics and performance panels"]
  UI --> C
  R --> G
  G --> R
  R --> M
  G --> M
  M --> C
  C --> UI
```

Resource governance and cache controls influence admission and retention. Native commands expose cache capacity, invalidation, media-slot metrics, timeline metrics and system/resource telemetry. MDS records typed runtime and visual-state evidence and supports session controls, snapshots and analysis. Frontend IPC tracing can record command spans. Diagnostic calls are control/measurement paths and do not by themselves prove budget compliance.

[Resource governor](../../apps/desktop/src-tauri/src/resource_governor.rs), [cache commands](../../apps/desktop/src-tauri/src/commands/cache.rs), [resource telemetry](../../apps/desktop/src-tauri/src/resource_telemetry.rs), [MDS commands](../../apps/desktop/src-tauri/src/commands/mds.rs), [MDS client](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts).

## 18. Browser workers and local-only UI

```mermaid
flowchart TD
  UI["React panels and local interaction state"]
  W["Web workers and browser APIs"]
  T["TypeScript engine and WASM curves"]
  B["Native bridge when required"]
  R["Rust engine"]
  UI --> W
  W --> UI
  UI --> T
  T --> UI
  UI --> B
  B --> R
```

Pointer gestures, panel layout, selection visuals, animation easing and some browser analysis stay in the frontend. Workers communicate through postMessage and can transfer buffers. Rust-derived easing is compiled to WebAssembly for browser use. Native shell detection selects bridge behavior; the local TypeScript editor remains available when no Tauri host exists. Local processing is not automatically a native call.

[WASM easing](../../apps/editor-ui/src/features/editor/curves/easing-wasm.ts), [browser rotoscope worker](../../apps/editor-ui/src/features/editor/rotoscope/browser/rotoscope.worker.ts), [authority selection](../../apps/editor-ui/src/features/editor/bridge/native-authority.ts).

## 19. Timeline gestures, snapping and editing tools

```mermaid
flowchart TD
  G["Drag, trim and selection gestures"]
  S["Snap and track-selection commands"]
  B["Gesture batch and dispatch facade"]
  C["Clipboard, effect and keyframe commands"]
  R["Native editing state and history"]
  V["Revision and receipt reconciliation"]
  U["Timeline and inspector projection"]
  G --> S
  G --> B
  G --> C
  S --> U
  B --> R
  C --> R
  R --> V
  V --> U
  U --> G
```

Snap begin/evaluate/end and track-forward selection are query-like interactions used to determine editing targets. Clipboard copy/cut/paste and effect copy/paste have native endpoints. Keyframe add/update/remove/move and shape/mask operations can mutate project data. Gesture batching groups changes for history. Timeline hit testing, drag visuals and selection overlays can remain local while native commands commit the edit.

[Snap commands](../../apps/desktop/src-tauri/src/commands/snap.rs), [track forwarding](../../apps/desktop/src-tauri/src/commands/track_forward.rs), [native content driver](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts), [gesture batching](../../apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts), [keyframe store](../../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts).

## 20. Preview geometry and presentation control

```mermaid
flowchart TD
  L["React monitor layout"]
  B["Attach, bounds and visibility commands"]
  W["Win32 child window and surface"]
  R["Native GPU frame"]
  P["Presentation state event"]
  F["WebView canvas fallback"]
  L --> B
  B --> W
  R --> W
  W --> P
  P --> L
  R --> F
  P --> F
```

The frontend measures the monitor rectangle and reports bounds and visibility. Rust owns the native surface state and reports whether it is presenting. Direct presentation requires an active surface. If it is disabled or fails, the binary channel and canvas route can carry frames. The child-window boundary also matters for overlays and layout changes.

[Surface host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts), [surface commands](../../apps/desktop/src-tauri/src/preview_surface/commands.rs), [surface state](../../apps/desktop/src-tauri/src/preview_surface/mod.rs).

## Connection risks to investigate

| Boundary | What to verify in a running session |
|---|---|
| UI projection to Rust store | Revision, epoch and receipt agreement after rapid edits, undo and project replacement |
| Decode to render | Seek accuracy, provider lifetime, repeated clips and decode cache pressure |
| GPU to WebView | Whether the native surface is active, frame payload size, readback and acknowledgement delay |
| Clock to audio | Device output, underruns, seek synchronization and multitrack mixing |
| Preview to export | Same frame time, effects, text, color and audio duration in actual outputs |
| Job to UI | Cancellation, completion events and cleanup after project switches |
| Model to memory | Model loading order, resident memory and release after caption or mask jobs |
| Blob to disk | Chunk copying, abort cleanup and large-file staging |

## Reading the evidence

The diagrams are a source-level synthesis of the provided reports, registered commands and implementation files. The command index is generated from source. A command definition or literal reference is evidence of a possible connection, and does not establish that the UI reaches it in a particular session. Some commands are conditionally compiled and some frontend references are indirect or generated. No editor session, performance benchmark or end-to-end test was run for this map.
