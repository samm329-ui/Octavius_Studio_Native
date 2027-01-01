# Octavius Studio architecture investigation

## Scope and status

This report records six read-only investigation tracks and a consolidated architecture map. The tracks were examined separately by one investigator. Independent agent reports were not available in this side conversation.

The product is a native editor with a React interface. The integration checkpoint remains pending. All simplification candidates below are hypotheses for later verification. No cleanup is approved by this report.

The investigation used source inspection and local runtime directory sizes. It did not include runtime profiling, installer measurement, behavioral parity testing, or independent agent review.

## 1. Frontend and web runtime

**Finding** — React owns essential interface behavior. Browser-side media processing is a concrete candidate for further investigation.

| Component | Assessment |
|---|---|
| React panels, timeline, selection and interaction | Keep |
| Next.js application shell | Investigate desktop-only requirements |
| Browser rotoscoping worker | Compare with native capabilities before consolidation |
| Rust-backed easing WASM | Keep pending profiling |
| Browser media fallback paths | Investigate actual callers |
| Next.js API-dependent workflows | Review desktop compatibility |

### Evidence

- [Rotoscope worker client](../apps/editor-ui/src/features/editor/rotoscope/browser/worker-client.ts#L80) creates a worker and uses external MediaPipe model and WASM URLs.
- [Frame capture](../apps/editor-ui/src/features/editor/rotoscope/browser/frame-capture.ts) seeks a hidden video element and creates resized ImageBitmaps.
- [Rotoscope panel](../apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx#L357) instantiates the browser engine, so this path has a live caller.
- [Easing WASM](../apps/editor-ui/src/features/editor/curves/easing-wasm.ts) delegates evaluation to compiled Rust.
- [Next configuration](../apps/editor-ui/next.config.ts) contains build settings and development-specific optimizations.

### Follow-up

Measure browser rotoscoping CPU, memory, seek time and frame processing on representative clips. Compare functionality with the native mask pipeline before considering migration. Preserve local UI drafts, pointer feedback and presentation geometry.

## 2. Rust engine and native architecture

**Finding** — Native ownership and transaction boundaries are important. Whole-project serialization deserves targeted measurement.

| Component | Assessment |
|---|---|
| octavius-core project model and reducers | Keep |
| octavius-app transactions and history | Keep |
| Revision fences and receipts | Keep |
| Native edit scopes | Keep |
| Tauri command adapters | Consolidate selectively after caller review |
| Whole-project serialization | High-priority investigation |
| Legacy compatibility entry points | Trace callers |

### Evidence

- [Native transactions](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs) implement fences, receipts, scopes and history operations.
- [Dispatch commands](../apps/desktop/src-tauri/src/commands/dispatch.rs#L338) serialize the project for a mask tracking operation while holding the store lock.
- [Native project store](../rust/engine/crates/octavius-app/src/dispatch.rs) owns project state.
- [Render snapshot](../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L118) retains derived state and font resources across frames.

### Follow-up

Measure serialization size, lock duration and frequency for mask tracking. Determine which project fields the operation actually consumes before proposing a bounded request. Preserve atomicity, scoped cancellation, undo/redo and revision checks.

## 3. Media, rendering and preview

**Finding** — Native Win32 presentation exists. Different delivery paths have different costs and must be measured independently.

| Component | Assessment |
|---|---|
| Native Win32 swapchain | Keep |
| Native decoding and compositing | Keep |
| Snapshot and font caches | Keep with lifetime limits |
| PNG still delivery | Measure |
| WebGPU/WebGL canvas delivery | Verify active usage |
| Frame acknowledgements and generation checks | Keep |
| Retired SharedBuffer compatibility references | Removal candidate after caller verification |

### Evidence

- [Native presentation](../apps/desktop/src-tauri/src/preview_surface/mod.rs) owns a Win32 child swapchain and reports presentation status.
- [Preview rendering](../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L12) distinguishes RGBA delivery from native texture presentation.
- [Still rendering](../apps/desktop/src-tauri/src/state/render.rs#L287) describes the retired SharedBuffer handoff and PNG pre-attach stills.
- [WebGPU preview canvas](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L180) accepts binary pixels and a numeric-array conversion path.
- [Media providers](../apps/desktop/src-tauri/src/media_providers/slots.rs#L161) deliberately avoid an FFmpeg video fallback when GStreamer fails.

### Follow-up

Measure native presentation, scrubbing, pre-attach stills and any active canvas stream separately. Track decode time, allocations, CPU-to-GPU transfers, frame latency and dropped frames. A canvas implementation existing in the tree does not establish that native playback continuously uses it.

## 4. AI, machine learning and model infrastructure

**Finding** — Native and browser inference paths coexist. Repeated native model initialization is a specific risk to investigate.

| Component | Assessment |
|---|---|
| Native ONNX mask inference | Keep |
| Native Whisper transcription | Keep |
| Browser MediaPipe rotoscope | Compare capabilities before consolidation |
| Model manager and checksum validation | Keep |
| Repeated model initialization | High-priority investigation |
| Remote AI provider integration | Keep as a product capability |

### Evidence

- [Mask command loader](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L16) constructs a segmentation engine. Calls occur at lines 187 and 562.
- [SAM2 engine](../rust/export/crates/mask-intel/src/sam2_engine.rs#L51) creates five ONNX sessions for its model bundle.
- [Native inference](../rust/export/crates/mask-intel/src/inference.rs#L37) supports shared ownership of the engine through Arc.
- [Whisper implementation](../rust/engine/crates/octavius-captions/src/inference/whisper.rs#L20) retains native Whisper state.
- [Model resolver](../rust/engine/crates/octavius-captions/src/models/resolver.rs) centralizes installed model locations.
- [Desktop manifest](../apps/desktop/src-tauri/Cargo.toml#L104) enables Whisper.

### Follow-up

Measure model creation count, cold and warm latency, peak memory and session lifetime across repeated mask operations. If repeated initialization is confirmed, evaluate a bounded native session owner with explicit invalidation and cleanup. Browser selfie segmentation and native SAM2 have different capabilities and need a feature comparison.

## 5. Dependencies, build system and packaging

**Finding** — Local runtime directories occupy substantial disk space. Their size does not establish resident memory consumption or compressed installer size.

| Local directory | Disk size | Files |
|---|---:|---:|
| browser-runtime | 443.2 MiB | 307 |
| ffmpeg-9.0.2-essentials_build | 200.9 MiB | 3 |
| onnx-runtime | 26.8 MiB | 7 |
| gstreamer-runtime | 1,089.3 MiB | 779 |
| Total | 1,760.2 MiB | 1,096 |

Sizes were measured by summing file lengths under the four directories in `apps/desktop/src-tauri`. They exclude other application assets.

### Evidence

- [Tauri configuration](../apps/desktop/src-tauri/tauri.conf.json) bundles browser, FFmpeg, GStreamer and ONNX resources.
- [Chromium host](../apps/desktop/src-tauri/src/browser/chromium_host/process.rs#L97) resolves a separate browser runtime for the embedded browser feature.
- [Desktop frontend build script](../apps/editor-ui/scripts/build-tauri.mjs) builds Next.js and copies static output for Tauri.
- [Cargo configuration](../.cargo/config.toml) limits compilation to one job because of local memory pressure.

### Follow-up

Inventory GStreamer plugins and their supported codec requirements. Assess optional installation of the embedded browser runtime. Trace FFmpeg use for decoding, export and auxiliary operations before considering binary changes. Measure packaged size and clean build time separately from application RAM.

## 6. Cross-system duplication and product architecture

**Finding** — Ownership boundaries are the best place to investigate simplification. The number of bridge modules alone does not establish redundancy.

| Boundary | Observation | Assessment |
|---|---|---|
| React and Rust project state | Native authority coexists with UI projections and reconciliation | Keep reconciliation and investigate duplicate computation |
| Browser and native rotoscoping | Different processing approaches | Compare feature coverage and usage |
| Native preview and canvas | Multiple presentation mechanisms | Measure active paths |
| AI search and Next APIs | Native-first flow with web compatibility paths | Review desktop reachability |
| Native and UI animation | Rust-backed WASM and frontend track handling | Preserve interaction and inspect evaluation overlap |
| Tauri and Chromium host | Separate runtime for an embedded browser feature | Evaluate optional packaging |

### Evidence

- [Native authority](../apps/editor-ui/src/features/editor/bridge/native-authority.ts) requires the native shell for project edits.
- [Dispatch facade](../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts) routes commands and reconciles projections.
- [Media search](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts#L69) documents native-first operation and web compatibility.
- [Gesture batching](../apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts) handles interaction batching and reconciliation.

## Consolidated architecture map

```mermaid
flowchart TB
    UI["React interface<br/>Panels, timeline, interaction"]
    Bridge["Tauri boundary<br/>Commands, fences, receipts"]
    Engine["Rust editor engine<br/>Project, validation, history"]
    Media["Native media runtime<br/>Decode, audio, render, export"]
    AI["Native inference<br/>ONNX, Whisper"]
    Surface["Native preview surface"]
    Browser["Embedded browser feature"]
    Legacy["Browser processing paths<br/>Investigate reachability"]
    UI --> Bridge
    Bridge --> Engine
    Engine --> Media
    Engine --> AI
    Media --> Surface
    Surface --> UI
    UI --> Browser
    UI -.-> Legacy
```

## Consolidated inventory

| Classification | Candidates |
|---|---|
| Keep | React UI, native project engine, transaction fences, undo/redo, native audio, native rendering and resource lifetime management |
| Consolidate if confirmed | Repeated ONNX initialization, overlapping rotoscoping capabilities, oversized project transfers |
| Replace after parity | Browser frame acquisition or inference where equivalent native functionality is demonstrated |
| Remove after verification | Retired SharedBuffer compatibility arguments, unreachable historical adapters, unused packaged resources |
| Investigate | Canvas delivery frequency, PNG still costs, GStreamer footprint, Next API reachability, duplicate evaluation |

## Priorities after the integration checkpoint

1. Measure preview frame transport across native presentation, scrubbing and canvas paths.
2. Measure ONNX session creation and lifetime during repeated mask operations.
3. Measure whole-project serialization and lock duration during mask tracking and ordinary editing.
4. Compare native and browser rotoscoping for feature coverage and resource consumption.
5. Inventory bundled runtime dependencies by actual feature usage.
6. Trace historical adapters to live callers before proposing deletion.

## Essential complexity to protect

- Revision fences, transaction receipts and scoped cancellation
- Undo/redo and project compatibility
- Frame-generation validation and audio synchronization
- Native resource ownership and cache invalidation
- UI input drafts and immediate interaction feedback

## Conclusion

The strongest investigation candidates are repeated model initialization, unnecessary data conversion, browser-side rotoscoping and oversized project transfers. GStreamer is the largest measured local runtime directory, at approximately 1.06 GiB. That size alone does not justify removal.

The integration checkpoint should remain undisturbed. Revisit these candidates with runtime measurements and compatibility evidence before making cleanup decisions.

---

## Low-level architecture reconstruction

This supplement extends the preliminary inventory with source-level traces. It covers the principal paths and selected contracts. The full component, store, IPC schema, feature-resolution and lock-order inventories remain open. No runtime profiling or behavioral qualification was performed.

### 1. React composition and state

The main composition is in [editor.tsx](../apps/editor-ui/src/features/editor/editor.tsx#L480), [editor-areas.tsx](../apps/editor-ui/src/features/editor/layout/editor-areas.tsx) and [sidebar-panels.tsx](../apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx).

```mermaid
flowchart TD
    Entry["Next.js page / edit route"] --> Editor
    Editor --> EngineProvider --> PanelVisibilityProvider --> MaskDrawingProvider --> HSLEyedropperProvider --> EditorShell
    EditorShell --> WorkspaceProvider
    WorkspaceProvider --> MainWorkspace
    WorkspaceProvider --> RightSidebar
    WorkspaceProvider --> AIPanel
    MainWorkspace --> Scene
    MainWorkspace --> SourceMonitor
    MainWorkspace --> Timeline
    MainWorkspace --> KeyframeEditorStrip
    MainWorkspace --> ProjectPanel
    RightSidebar --> EffectControlsPanel
    RightSidebar --> TextPropertiesPanel
    RightSidebar --> SubtitlePanel
```

The diagram describes principal composition and dependencies. Conditional layouts, portals, dialogs and lazy components are omitted. The editor shell also mounts floating controls and recovery, scope, rotoscope and audio-lab surfaces according to their own visibility rules.

| Store or subsystem | Responsibility | Ownership |
|---|---|---|
| [EngineProvider](../apps/editor-ui/src/features/editor/engine/engine-provider.tsx) | Project projection subscriptions | React-facing projection |
| [Keyframe store](../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts) | Keyframe access and interaction | Shared native/project boundary |
| [Keyframe selection](../apps/editor-ui/src/features/editor/store/use-keyframe-selection.ts) | Selection and focus | UI |
| [Layout store](../apps/editor-ui/src/features/editor/store/use-layout-store.ts) | Panel layout | UI |
| [Crop store](../apps/editor-ui/src/features/editor/store/use-crop-store.ts) | Crop interaction | UI draft |
| [Font library](../apps/editor-ui/src/features/editor/store/use-font-library.ts) | Font-library state | Persisted frontend state |
| [Audio workspace store](../apps/editor-ui/src/features/editor/panels/audio-workspace/audio-editor-store.ts) | Audio workspace interaction | External UI store |
| [Download state](../apps/editor-ui/src/features/editor/store/use-download-state.ts) | Download progress | UI job projection |

For each remaining store, trace writers, subscribers, persistence and native synchronization. Project-shaped data can be a projection, temporary draft or competing authority.

### 2. Tauri IPC and serialization

The [registration macro](../apps/desktop/src-tauri/src/app.rs) contains 312 unique command names in a static source count, including conditionally compiled entries. This count does not establish runtime reachability or frequency.

| Command family | Entries |
|---|---:|
| Audio | 38 |
| Browser | 38 |
| Version control | 34 |
| Preview | 28 |
| Diagnostics/MDS | 20 |
| AI | 12 |
| Source | 11 |
| Playback | 10 |
| Mask | 8 |
| Project | 7 |
| Captions | 7 |
| Clipping | 6 |
| Export | 6 |

These families use the first underscore-delimited name after the `octavius_` prefix. Other families account for the remaining entries.

```mermaid
sequenceDiagram
    participant UI as React panel
    participant F as Dispatch facade
    participant R as Native content router
    participant T as Tauri
    participant S as Rust Store
    UI->>F: Editor command
    F->>R: Routable mutation
    R->>T: Fenced command and transaction ID
    T->>S: Validate fence and execute
    S-->>T: Receipt and revision
    T-->>R: Result
    R-->>F: Outcome
    F-->>UI: Reconciled projection
```

| Contract | Purpose |
|---|---|
| `octavius_store_fence` | Read epoch and revision |
| `octavius_project_envelope` | Read authoritative project and fence |
| `octavius_dispatch_fenced` | Execute one fenced command |
| `octavius_dispatch_batch_fenced` | Execute a fenced batch |
| `octavius_transaction_status` | Resolve uncertain transaction outcomes |
| `octavius_render_frame` | Request a rendered still |
| `octavius_preview_attach_stream` | Attach a preview stream |
| `octavius_preview_ack` | Acknowledge frame presentation |
| `octavius_project_save` | Save a project |
| `octavius_project_load` | Load a project |

The [dispatch facade](../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts) routes mutations and reconciles projections. The [content driver](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L460) queues operations and tracks confirmed fences. [Native invoke](../apps/editor-ui/src/features/editor/bridge/native-invoke.ts#L78) bounds response waiting. The [Tauri adapter](../apps/desktop/src-tauri/src/commands/dispatch.rs) delegates to [native fenced dispatch](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs).

The mask tracking handler [serializes the full project](../apps/desktop/src-tauri/src/commands/dispatch.rs#L338) while holding the store lock. Measure payload size and lock duration before considering a smaller contract. Full request/response schemas, callers, events and serialization costs for every command remain to be catalogued.

### 3. Rust crate dependencies

```mermaid
flowchart TD
    Shell["octavius-tauri-shell"] --> App["octavius-app"]
    Shell --> Playback["octavius-playback"]
    Shell --> Runtime["ner-runtime"]
    Shell --> Cache["octavius-preview-cache"]
    Shell --> Format["octavius-format"]
    App --> Core["octavius-core"]
    App --> Format
    App --> Media["octavius-media"]
    Format --> Core
    Playback --> Core
    Playback --> Media
    Playback --> Eval["ner-evaluation"]
    Playback --> Renderer["ner-renderer"]
    Media --> Decoder["ner-decoder"]
    Runtime --> Renderer
    Runtime --> GPU["ner-gpu"]
    Runtime --> Eval
    Renderer --> Eval
    Renderer --> GPU
    GPU --> Eval
    Eval --> Mask["ner-mask-intel"]
    Audio["ner-audio"] --> Decoder
```

Selected production edges from the [engine workspace](../rust/engine/Cargo.toml), [export workspace](../rust/export/Cargo.toml) and [desktop manifest](../apps/desktop/src-tauri/Cargo.toml). This is a source-manifest graph. Target-specific dependencies, feature activation and resolved external transitive dependencies require a resolved Cargo graph.

| Crate | Local dependencies |
|---|---|
| `octavius-core` | `ner-snapshot`, `ner-curves` |
| `octavius-vcs` | `octavius-core`, `octavius-format` |
| `octavius-clipping` | `octavius-core` |
| `octavius-audio-lab-core` | `rnnoise`, `soundcraft-dsp`, `craft-audio` |
| `ner-decoder` | `ner-protocol`, `ner-color` |
| `ner-audio` | `ner-protocol`, `ner-decoder`, `ner-curves` |
| `ner-render-graph` | `ner-protocol`, `ner-evaluation`, `ner-mask-intel` |
| `ner-muxer` | `ner-protocol`, `ner-encoder`, `ner-decoder` |
| `ner-curves-wasm` | `ner-curves` |

### 4. Thread and concurrency ownership

| Lane | Source | Responsibility |
|---|---|---|
| UI/WebView | [Editor](../apps/editor-ui/src/features/editor/editor.tsx) | Interaction and presentation |
| Tauri commands | [Commands](../apps/desktop/src-tauri/src/commands) | IPC entry points |
| Blocking tasks | [Dispatch](../apps/desktop/src-tauri/src/commands/dispatch.rs#L378) | Heavy work outside async execution |
| Preview workers | [Render scheduler](../apps/desktop/src-tauri/src/state/render_scheduler.rs) | Bounded scheduled rendering |
| Still acquisition | [Still acquisition](../apps/desktop/src-tauri/src/state/still_acquisition.rs) | Dedicated acquisition worker |
| GPU warmup | [App state](../apps/desktop/src-tauri/src/state/core.rs#L794) | Shared GPU initialization |
| Audio preparation and render | [Audio session](../rust/engine/crates/octavius-playback/src/audio_session.rs#L3395) | Audio worker lanes |
| Audio lane B | [Audio session](../rust/engine/crates/octavius-playback/src/audio_session.rs#L3345) | Additional audio lane |
| Export | [Export commands](../apps/desktop/src-tauri/src/commands/export.rs) | Export queue and execution |

```mermaid
flowchart LR
    UI["React UI"] --> IPC["Tauri commands"]
    IPC --> Store["Mutex-protected Store"]
    Store --> Snapshot["Render snapshot cache"]
    Snapshot --> Scheduler["Render scheduler"]
    Still["Still acquisition"] --> Scheduler
    Scheduler --> GPU["Shared GPU device"]
    Store --> Audio["Audio session workers"]
    Store --> Export["Export worker"]
```

[AppState](../apps/desktop/src-tauri/src/state/core.rs#L54) owns separate mutexes, generation counters, cancellation flags and resource owners. Important fields include `store`, `transport_gate`, `audio_session`, `preview_snapshot`, `preview_generation`, `preview_gpu_budget`, `render_scheduler`, `still_executor`, `native_presentation_gate`, `project_lifecycle`, `project_save_serial` and `recovery_session`.

Trace lock ordering, hold times, shutdown, cancellation propagation and queue capacities before judging any synchronization redundant.

### 5. GPU and preview architecture

```mermaid
flowchart TD
    Project["Native project state"] --> Snapshot["Cached render snapshot"]
    Snapshot --> Evaluation["Native scene evaluation"]
    Evaluation --> Render["Native render graph"]
    Providers["Media frame providers"] --> Render
    Render --> GPU["Shared GPU device"]
    GPU --> Surface["Win32 child swapchain"]
    Render --> Still["Still-image encoding"]
    Render -. "alternate delivery" .-> Canvas["WebGPU/WebGL canvas"]
    Evaluation --> Export["Export pipeline"]
```

The [native preview surface](../apps/desktop/src-tauri/src/preview_surface/mod.rs) manages child-window presentation and recovery. The [GPU crate](../rust/export/crates/gpu/src) owns GPU rendering and surface mechanisms. [Preview rendering](../apps/desktop/src-tauri/src/preview_pipeline/render.rs) distinguishes native texture presentation from RGBA delivery. The [canvas](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx) has a separate upload and acknowledgement path.

| Resource | Owner |
|---|---|
| Project-derived render state and fonts | [Snapshot cache](../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs) |
| Media providers | Native media provider cache |
| GPU device | Shared native GPU owner |
| Window surface | Native preview surface |
| Canvas textures | WebView renderer |
| Still payload | Render delivery path |
| Frame identity | Presentation validation infrastructure |

Actual GPU residency, copy counts and presentation frequency require runtime measurements.

### 6. Persistence and recovery

```mermaid
flowchart TD
    Store["Canonical Rust project"] --> Encode["Versioned project encoding"]
    Encode --> Atomic["Atomic file write"] --> File["Project file"]
    Store --> Recovery["Recovery session"]
    File --> Decode["Decode and migrate"]
    Recovery --> Decode
    Decode --> Repair["Load normalization"] --> Hydrate["Native project replacement"]
    Hydrate --> UI["React projection"]
```

| Subsystem | Source | Responsibility |
|---|---|---|
| Encoding and migration | [Format library](../rust/engine/crates/octavius-format/src/lib.rs) | Versioned format |
| Atomic writes | [atomic.rs](../rust/engine/crates/octavius-format/src/atomic.rs) | Durable file replacement |
| Recovery | [recovery.rs](../rust/engine/crates/octavius-format/src/recovery.rs) | Recovery sessions and snapshots |
| Load repair | [load_repair.rs](../rust/engine/crates/octavius-format/src/load_repair.rs) | Sequence-setting normalization |
| Desktop project IO | [project.rs](../apps/desktop/src-tauri/src/commands/project.rs) | Save/load orchestration |
| Version history | [octavius-vcs](../rust/engine/crates/octavius-vcs/src) | Version-control operations |

Undo/redo history, file persistence, crash recovery and version control have distinct lifetimes. Trace project replacement and saved revisions under failure before proposing consolidation.

### 7. Subsystem execution paths

| Subsystem | Source-level execution path |
|---|---|
| Editing | React intent → dispatch facade → fenced IPC → Rust reducer → receipt |
| Preview | Project snapshot → media providers → evaluation → rendering → presenter |
| Audio | Project audio plan → preparation → render worker → output device |
| Export | Project snapshot → export queue → `ner-runtime` → renderer/encoder/muxer |
| Captions | UI request → native caption engine → transcription/planning → project commands |
| Mask inference | Native command → model loader → ONNX sessions → mask processing |
| Rotoscope | Panel → browser worker → hidden video → ImageBitmap → segmentation |
| Persistence | Project → format encoder → atomic write → file/recovery |
| Version control | Native VCS command → version graph and stored project dependencies |

These are principal traces. Each requires a complete caller-to-implementation and failure-path inventory for exhaustive source traceability.

### 8. Architectural style

Octavius uses a hybrid layered architecture with a native domain engine.

| Layer | Principal implementation |
|---|---|
| Presentation | React/TypeScript |
| Application boundary | Tauri commands and IPC |
| Domain | `octavius-core` |
| Application services | `octavius-app` |
| Infrastructure | File IO, media providers, model loaders |
| Execution | Native rendering, audio, GPU and export crates |

There are recognizable Clean Architecture boundaries. Full dependency inversion has not been established. The shell directly depends on execution crates and some lower layers share export-oriented infrastructure.

### 9. Priorities and remaining evidence

| Priority | Target | Evidence required |
|---|---|---|
| P1 | Whole-project serialization | Bytes, duration, lock contention |
| P1 | ONNX session recreation | Creation count and memory lifetime |
| P1 | Preview delivery | Active path and frame copy measurements |
| P2 | Browser rotoscoping | Native feature parity and resource comparison |
| P2 | GStreamer packaging | Plugin usage and supported codec coverage |
| P2 | Frontend state ownership | Store writers, subscribers and native authority |
| P3 | Historical IPC adapters | Reachability and compatibility evidence |

Remaining documentation work includes the complete React component/provider inventory, every frontend store's writers and persistence, all 312 IPC schemas and events, resolved Cargo features and targets, thread lifecycle and lock ordering, GPU upload/readback/release paths, failure recovery and subsystem source traces.

Keep cleanup decisions pending until the integration checkpoint and the required evidence are available.
