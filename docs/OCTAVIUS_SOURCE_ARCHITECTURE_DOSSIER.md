# Octavius Studio — Source-grounded architecture investigation

**Scope** — Read-only inspection, proceeding from application architecture down to implementation details. Source files and dependency manifests provide the evidence. Documentation was not used as architectural authority.

**Repository baseline**

| Property | Observed |
|---|---|
| Repository | `D:\Octavius_Studio_Native` |
| Branch | `production-readiness` |
| HEAD | `f26309319155f756ac4d6c472c6df07c44bf36f2` |
| Modified files | 167 |
| Deleted files | 50 |
| Untracked files | 33 |
| Working tree | Uncommitted changes present |
| Investigation actions | Source inspection only |

The working tree is shared with ongoing development. These findings describe the source observed during inspection. Ownership of individual changes is unknown.

## 1. Complete application architecture

```mermaid
flowchart TB
    subgraph UI["Web frontend — Next.js / React / TypeScript"]
        Routes["app/layout.tsx and page.tsx"]
        Editor["features/editor/editor.tsx"]
        Panels["Timeline, Effects, Text, Captions, AI, Audio"]
        Store["engine/engine-core/store.ts"]
        Selectors["engine/engine-provider.tsx"]
        Bridge["bridge/dispatch-facade.ts"]
        NativeDriver["bridge/native-content-driver.ts"]
        Monitor["player/native-preview.ts"]
        Routes --> Editor
        Editor --> Panels
        Panels --> Store
        Store --> Selectors
        Panels --> Bridge
        Bridge --> NativeDriver
    end

    subgraph Shell["Desktop process — Tauri / Rust"]
        Registry["src-tauri/src/app.rs"]
        Commands["src-tauri/src/commands"]
        State["AppState"]
        Registry --> Commands
        Commands --> State
    end

    subgraph Engine["Rust engine"]
        StoreR["octavius_app::dispatch::Store"]
        Fence["dispatch_fenced"]
        Reducer["octavius_core::reducer::reduce"]
        Project["Project"]
        History["History"]
        Fence --> StoreR
        StoreR --> Reducer
        Reducer --> Project
        StoreR --> History
    end

    subgraph Output["Native processing"]
        Scene["octavius_playback::scene"]
        Eval["ner_evaluation"]
        Render["ner_renderer / GPU"]
        Audio["Native audio session"]
        Export["Encoder / muxer / export runtime"]
        Scene --> Eval
        Eval --> Render
        Project --> Scene
        Project --> Audio
        Project --> Export
    end

    NativeDriver --> Registry
    State --> Fence
    Render -->|"Tauri frame channel"| Monitor
    State -->|"project-changed event"| Bridge
```

### What the source establishes

Octavius is a hybrid desktop editor with a React interface, a Tauri host and several Rust workspaces.

The native engine provides project mutation, history, media, playback, rendering and persistence capabilities. The frontend maintains a project projection, presentation state and interaction logic.

The architecture includes multiple native processing layers. Their boundaries depend on the operation being executed.

**Primary source anchors**

- [Desktop composition root](../apps/desktop/src-tauri/src/app.rs)
- [React editor composition](../apps/editor-ui/src/features/editor/editor.tsx)
- [Native project store](../rust/engine/crates/octavius-app/src/dispatch.rs)
- [Native reducer](../rust/engine/crates/octavius-core/src/reducer/reduce.rs)

## 2. Frontend architecture

### Startup and component hierarchy

```mermaid
flowchart TD
    Root["app/layout.tsx"]
    Theme["ThemeProvider"]
    Query["QueryProvider"]
    Page["app/page.tsx"]
    Dynamic["Dynamic import of features/editor"]
    Editor["editor.tsx"]
    Engine["EngineProvider"]
    Visibility["PanelVisibilityProvider"]
    UI["Editor layout"]
    Timeline["Timeline"]
    Effects["Effect Controls"]
    Monitor["Preview monitor"]
    AI["AI panel"]
    Tools["Scopes, Rotoscope, Audio Lab"]

    Root --> Theme --> Query --> Page
    Page --> Dynamic --> Editor
    Editor --> Engine --> Visibility --> UI
    UI --> Timeline
    UI --> Effects
    UI --> Monitor
    UI --> AI
    UI --> Tools
```

`apps/editor-ui/src/app/layout.tsx` supplies the root HTML, theme, query provider and toast UI.

`apps/editor-ui/src/app/page.tsx` dynamically imports the editor with server-side rendering disabled.

`apps/editor-ui/src/features/editor/index.ts` re-exports `editor.tsx`.

The editor installs native transport, revision mirroring, audio and preview integrations through React effects. Their cleanup functions are called when the corresponding lifecycle ends.

### Frontend state ownership

```mermaid
flowchart LR
    UI["React controls"]
    Hooks["Editor hooks"]
    Store["engineStore"]
    Selectors["useEngineSelector"]
    Dispatch["dispatch-facade"]
    Native["Rust Store"]
    Projection["Native projection reconciliation"]

    UI --> Hooks
    Hooks --> Dispatch
    Dispatch --> Native
    Native --> Projection
    Projection --> Store
    Store --> Selectors
    Selectors --> UI
```

| Source under `apps/editor-ui/src/features/editor/` | Responsibility |
|---|---|
| `engine/engine-core/store.ts` | Stores the frontend project representation and manages subscriptions |
| `engine/engine-provider.tsx` | Exposes the store through React context |
| `useEngineSelector` | Subscribes components to selected state using `useSyncExternalStore` |
| `bridge/dispatch-facade.ts` | Routes editor commands and handles native dispatch results |
| `bridge/native-content-driver.ts` | Implements native command transport and receipt handling |
| `bridge/native-revision-mirror.ts` | Observes native project revisions |
| `bridge/native-projection-transactions.ts` | Coordinates projection reconciliation |
| `engine/engine-core/presentation` | Contains presentation-command handling |

Authoritative project mutation and frontend presentation updates have distinct paths. Selection, playhead changes and local interaction state can be handled differently from committed content edits.

`useEngineSelector` defaults to skipping playhead-only notifications. Consumers that require playhead updates must opt in.

**Source evidence**

- [Engine provider](../apps/editor-ui/src/features/editor/engine/engine-provider.tsx)
- [Dispatch facade](../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts)
- [Revision mirror](../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts)

## 3. Tauri IPC architecture

### Request and response flow

```mermaid
sequenceDiagram
    participant UI as React control
    participant F as dispatch-facade
    participant D as native-content-driver
    participant T as Tauri IPC
    participant H as octavius_dispatch_fenced
    participant S as Rust Store
    participant R as Core reducer

    UI->>F: EditorCommand
    F->>D: Native mutation
    D->>T: Invoke with transaction ID and fence
    T->>H: Deserialize command
    H->>S: dispatch_fenced
    S->>R: reduce(project, command)
    R-->>S: Mutation result
    S-->>H: TransactionReceipt and fence
    H-->>T: FencedDispatchResponse
    T-->>D: Response
    D-->>F: Applied / rejected
    H-->>UI: project-changed event
```

The event in the last step is consumed through the frontend event bridge and revision subscribers. It is separate from the invoke response.

### Native invocation

`apps/editor-ui/src/features/editor/bridge/native-invoke.ts`

The `invokeNative<T>` function checks `window.__TAURI_INTERNALS__.invoke`, returns `null` when the native capability is unavailable, calls the injected Tauri invocation function, tracks IPC instrumentation through `mdsTrackIpc` and applies a default timeout of 60 seconds.

A JavaScript timeout does not by itself establish that Rust stopped executing the operation.

### Native command registration

`apps/desktop/src-tauri/src/app.rs`

`octavius_registered_commands!` expands to `tauri::generate_handler!`. The source includes registration for project, media, dispatch, playback, preview, export, captions, AI, masks and version-control operations.

`run()` creates the Tauri builder, initializes plugins, constructs `AppState`, manages it through Tauri, installs setup hooks and runs the application.

### Dispatch contract

`apps/desktop/src-tauri/src/commands/dispatch.rs`

`octavius_dispatch_fenced` accepts a transaction ID, expected fence, command, optional diagnostic trace identifiers and Tauri-managed `AppState`.

It validates wire input, deserializes `EditorCommand`, locks the native store and calls `dispatch_fenced`.

`octavius_dispatch_batch_fenced` accepts multiple commands and an optional scope ID. Its handler selects scoped or ordinary batch dispatch.

`octavius_project_envelope` retrieves project state with a revision fence. `octavius_transaction_status` exposes transaction lookup.

### Wire structures

`rust/engine/crates/octavius-app/src/dispatch_fenced.rs`

| Type | Fields |
|---|---|
| `RevisionFence` | `epoch`, `revision` |
| `ProjectEnvelope` | `fence`, `project` |
| `TransactionReceipt` | `transaction`, `command_tag`, `payload_digest`, `base`, `result`, `outcome`, `id_mappings` |
| `ReceiptOutcome` | Committed, NoOp, Rejected, Expired |
| `IdMapping` | Temporary ID, authoritative ID, entity kind |
| `StoreError` | Divergence, batch state, approval errors, ID reuse |

Serde uses camelCase for these wire structures.

### Other communication mechanisms

| Mechanism | Source | Purpose |
|---|---|---|
| Tauri invoke | `bridge/native-invoke.ts` | Request/response commands |
| Tauri events | `bridge/native-event-bridge.ts` | Native notifications |
| Project revision event | `bridge/native-revision-mirror.ts` | Revision and changed-slice observation |
| Tauri channel | `commands/preview_stream.rs` | Frame delivery |
| AI channel | `commands/ai_cmd.rs` | Streaming gateway events |
| Cancellation token | `commands/export.rs` | Export job cancellation |
| Atomic cancellation flag | `commands/captions.rs` | Caption-generation cancellation |

The inspected frame-stream path sends raw RGBA8 frames with a compact header through a Tauri channel to the frontend WebGPU canvas.

## 4. Rust architecture

### Workspace boundaries

```mermaid
flowchart TD
    Shell["octavius-tauri-shell"]
    App["octavius-app"]
    Core["octavius-core"]
    Format["octavius-format"]
    Media["octavius-media"]
    Playback["octavius-playback"]
    VCS["octavius-vcs"]
    Cache["octavius-preview-cache"]
    Eval["ner-evaluation"]
    Decoder["ner-decoder"]
    Renderer["ner-renderer"]
    GPU["ner-gpu"]
    Audio["ner-audio"]
    Encoder["ner-encoder"]
    Muxer["ner-muxer"]

    Shell --> App
    Shell --> Core
    Shell --> Playback
    Shell --> Media
    Shell --> VCS
    Shell --> Cache
    Shell --> Eval
    Shell --> GPU
    App --> Core
    App --> Format
    Playback --> Eval
    Playback --> Renderer
    Playback --> Decoder
    Encoder --> Muxer
```

This diagram shows selected relationships. It is not a complete Cargo dependency graph.

### Engine crates

| Crate | Main responsibility |
|---|---|
| `octavius-core` | Project types, commands, reducers, time, history, selectors and domain logic |
| `octavius-app` | Store orchestration, fenced dispatch, application operations and export queue |
| `octavius-format` | Project encoding, decoding and file operations |
| `octavius-vcs` | Version-control operations and project history infrastructure |
| `octavius-media` | Media-related native capabilities |
| `octavius-playback` | Transport, scene projection, playback and audio integration |
| `octavius-preview-cache` | Preview caching |
| `octavius-captions` | Caption generation and processing |
| `octavius-clipping` | Clipping-related processing |
| `octavius-audio-lab-core` | Audio Lab integration |
| `soundcraft-dsp` | DSP implementation |
| `craft-media`, `craft-audio`, `craft-xml` | Supporting media, audio and XML capabilities |
| `rnnoise` | Noise suppression integration |

### Export/runtime crates

| Crate | Main responsibility |
|---|---|
| `ner-protocol` | Shared protocol and configuration types |
| `ner-evaluation` | Frame, effect, typography and animation evaluation |
| `ner-decoder` | Media decoding and source access |
| `ner-renderer` | Frame rendering |
| `ner-gpu` | GPU processing |
| `ner-encoder` | Encoded output |
| `ner-muxer` | Container output |
| `ner-audio` | Audio processing |
| `ner-effects` | Effect processing helpers |
| `ner-color` | Color processing |
| `ner-preflight` | Export validation |
| `ner-render-graph` | Render graph structures |
| `ner-snapshot` | Snapshot structures |
| `ner-runtime` | Export orchestration and runtime |
| `ner-mask-intel` | Intelligent masking |
| `ner-curves` | Curve and easing evaluation |
| `ner-curves-wasm` | WebAssembly curve interface |
| `ner-forensic` | Diagnostic instrumentation |
| `octavius-mds` | Runtime measurement and tracing |

These responsibilities are derived from workspace structure and inspected call sites. Individual module coverage remains incomplete.

## 5. Canonical project data

`rust/engine/crates/octavius-core/src/model.rs` contains the main project model.

| Type | Role |
|---|---|
| `Project` | Root project representation |
| `Sequence` | Timeline sequence |
| `Track` | Track identity and clip membership |
| `Clip` | Timeline item and associated properties |
| `TimeRange` | Time interval |
| `Transform` | Spatial transform |
| `AppliedEffect` | Effect instance |
| `Transition` | Transition relationship |
| `TransitionHandles` | Transition handle data |
| `ClipType` | Clip classification |
| `TrackType` / `TrackGroup` | Track classification |

`commands.rs` defines the serialized editor command enum. `reducer/reduce.rs` routes commands to mutation implementations.

`dispatch.rs` owns the project and history in the native application store. It also contains clipboard state, edit scopes, revision counters and transaction receipts.

### Data lifecycle

```mermaid
stateDiagram-v2
    [*] --> ProjectLoaded
    ProjectLoaded --> CommandPrepared
    CommandPrepared --> FenceChecked
    FenceChecked --> Rejected: Stale or invalid
    FenceChecked --> Mutated: Accepted
    Mutated --> Receipt
    Receipt --> Projection
    Projection --> ProjectLoaded
    Mutated --> History
    ProjectLoaded --> Save
    Save --> ProjectFile
    ProjectFile --> ProjectLoaded: Load and validate
```

The project revision and preview snapshot revision are distinct concepts. The preview snapshot cache maintains its own invalidation counter.

## 6. Product subsystem reconstruction

### 6.1 Project and document management

**Frontend** — `bridge/native-persistence-client.ts`, `bridge/project-switch.ts`

**Native** — `commands/project.rs`

**Engine** — `octavius-app/src/persistence_ops.rs`, `octavius-format`

`octavius_project_save` consumes a Rust-issued save target token and invokes the asynchronous save path. `octavius_project_save_copy` writes a copy without switching the active project target.

`save_project_atomic` clones the project, prunes dangling clip references, synthesizes missing asset records where supported, encodes the project and calls `atomic_write`.

`load_project_from_file` and `load_project_from_value` provide loading entry points.

```mermaid
sequenceDiagram
    participant UI
    participant P as Project command
    participant S as Native Store
    participant F as Persistence
    participant D as Disk
    UI->>P: Save token
    P->>S: Obtain project snapshot
    P->>F: Save project
    F->>F: Normalize and encode
    F->>D: Atomic write
    D-->>UI: Result via Tauri
```

### 6.2 Timeline

**Frontend** — `timeline/`, `engine/commands/`, `engine/engine-core/`

**Native** — `octavius-core/src/reducer/`, `timeline_ops.rs`, `ripple_delete/`

**Application** — `octavius-app/src/timeline_ops/`

`moveClip` constructs a command in `engine/commands/part_01.ts`.

`startClipTrimDrag` handles trim interaction in `timeline/timeline-trim-handler.ts`.

The frontend dispatch facade transports committed operations. The native reducer changes project data under the store's revision and history mechanisms.

The code also contains specialized timeline operations for ripple deletion and source editing.

```mermaid
sequenceDiagram
    participant Gesture
    participant Command as Command builder
    participant Bridge
    participant Store
    participant Reducer
    Gesture->>Command: Move or trim intent
    Command->>Bridge: EditorCommand
    Bridge->>Store: Fenced dispatch
    Store->>Reducer: Apply edit
    Reducer-->>Store: Changed
    Store-->>Bridge: Receipt
    Bridge-->>Gesture: Reconcile
```

Exact drag-preview and trim-edge branches require further caller-by-caller tracing.

### 6.3 Media import and management

**Frontend** — `bridge/native-media-client.ts`, `bridge/native-ingest.ts`, `media/`

**Native** — `commands/media.rs`

**Engine** — `octavius-app/src/media_ops.rs`, `ner-decoder`

`octavius_import_media` is asynchronous and delegates blocking work through `tauri::async_runtime::spawn_blocking`.

`octavius_probe_media` probes source media. `octavius_prepare_relink_media` prepares relinking. `octavius_cancel_import` exposes cancellation.

Blob ingestion has start, chunk, finish, abort and status commands.

```mermaid
flowchart LR
    File["Selected media"]
    Probe["octavius_probe_media"]
    Import["octavius_import_media"]
    Worker["Blocking worker"]
    Ops["media_ops"]
    Assets["Project media records"]
    File --> Probe --> Import --> Worker --> Ops --> Assets
```

The media command module also contains bounded child-process waiting and audio extraction paths.

### 6.4 Text and typography

**Frontend** — `panels/components/text-section.tsx`

**Native** — `octavius-core/src/reducer/text_edit.rs`, `text.rs`

**Evaluation** — `ner-evaluation/src/clip_eval/typography.rs`

**Rendering** — `ner-evaluation/src/text_renderer/`

Text input maintains local composition and draft state. The inspected text section submits `SET_CLIP_TEXT` commands after a debounce.

`replace_clip_text` performs native structural text mutation. It maps existing words, preserves indexed formatting where possible and rejects some ambiguous or unsafe edits.

`FontStore` in `text_renderer/font_store.rs` provides font loading and styled measurement. The text rendering pipeline includes Skia-based rendering.

```mermaid
flowchart LR
    Input["Text input / IME"]
    Draft["Local draft"]
    Command["SET_CLIP_TEXT"]
    Reducer["replace_clip_text"]
    Project["Clip details and word metadata"]
    Typography["evaluate_typography"]
    Render["Text renderer"]
    Input --> Draft --> Command --> Reducer --> Project --> Typography --> Render
```

The exact shaping and font-fallback behavior for every script remains unverified.

### 6.5 Captions and subtitles

**Frontend** — `hooks/use-caption-import.ts`, `captions/caption-file-import.ts`, `bridge/native-caption-file-client.ts`

**Native** — `commands/captions.rs`, `commands/dispatch.rs`

**Core** — `caption_file_plan.rs`, `caption_plan.rs`, `reducer/captions.rs`

The import hook parses a selected SRT/VTT file and invokes `octavius_caption_file_plan`.

The native planner constructs commands against the project and returns a fence. The frontend commits the plan through `submitOwnedNativeBatch`.

Caption generation follows a separate path. `octavius_captions_generate` starts blocking work, creates a temporary WAV through FFmpeg, resolves installed models and runs the caption pipeline. Cancellation is tracked by job ID.

`octavius_caption_measure_plan` uses the preview snapshot's font store to measure caption words and returns a fenced `REGROUP_CAPTIONS` command.

```mermaid
sequenceDiagram
    participant UI
    participant Parse
    participant Planner
    participant Store
    UI->>Parse: SRT or VTT file
    Parse->>Planner: Parsed cues
    Planner-->>UI: Plan and revision fence
    UI->>Store: Fenced command batch
    Store-->>UI: Receipt
```

### 6.6 Effects and adjustments

**Frontend** — `panels/effect-controls/`, `panels/components/effect-keyframe-control.tsx`

**Native** — `octavius-core/src/effects.rs`, `reducer/effects.rs`

**Evaluation** — `ner-evaluation/src/effect_eval/`

`AppliedEffect` represents an instance. The effect kind identifies its behavior, while the instance ID distinguishes multiple applications.

`UPDATE_EFFECT_AT` carries parameter changes and keyframe edits together. `update_effect_at` stages validation before writing the parameter and animation data.

`SET_ADJUSTMENT` routes quick adjustments into owned effect instances. Legacy display fields are synchronized by native helpers.

```mermaid
flowchart LR
    Slider["Effect control"]
    Hook["useEffectParamKeyframes"]
    Command["UPDATE_EFFECT_AT"]
    Reducer["update_effect_at"]
    Stack["AppliedEffect"]
    Keys["keyframesByClip"]
    Eval["evaluate_effect_timed"]
    Slider --> Hook --> Command --> Reducer
    Reducer --> Stack
    Reducer --> Keys
    Stack --> Eval
    Keys --> Eval
```

Effect definitions in `effects_registry/` provide control types, ranges, defaults and animation metadata. A registry entry alone does not establish renderer support.

### 6.7 Transitions

**Frontend** — `transitions/`, `panels/adopted-transition-panel.tsx`

**Core** — `transitions.rs`, `transitions_registry.rs`, `model.rs`

**Evaluation** — `ner-evaluation/src/transition_eval.rs`

The project model stores transition placement, alignment, easing and handles.

`evaluate_transitions` evaluates transition behavior at frame time. Transition relationships also participate in native timeline mutation and history logic.

The fenced dispatch implementation includes pending transition approval structures for operations requiring explicit approval.

### 6.8 Audio

**Frontend** — `audio/`, `player/native-audio-driver.ts`, `bridge/audio-param-sync.ts`

**Native** — `octavius-playback/src/audio_session.rs`, `audio_sink.rs`, `audio_chain.rs`

The playback crate maintains audio session state and device-facing processing.

`play_at`, `pause`, `seek_ms` and `render_into` operate on the session.

`render_project_audio` and `render_project_to_wav` provide offline audio rendering entry points.

```mermaid
flowchart LR
    Project --> AudioPlan["Audio plan"]
    AudioPlan --> Session["Native audio session"]
    Session --> Sink["Audio device sink"]
    AudioPlan --> Offline["Offline audio rendering"]
```

The audio session contains worker threads, atomic playback state and command channels. Detailed real-time scheduling and device-specific behavior require additional tracing.

### 6.9 Color management and scopes

**Frontend** — `panels/`, `data/`, `bridge/`

**Native** — `commands/scopes.rs`, `octavius-core/src/scopes.rs`, `lumetri.rs`

**Processing** — `ner-color`, `ner-evaluation`

`octavius_compute_scopes` accepts an optional expected sequence identifier and returns `NativeScopeData`.

Color adjustment and grading parameters are represented through native effect definitions and project data. Evaluation and rendering consume these values.

### 6.10 Masking and segmentation

**Frontend** — `rotoscope/`, `bridge/native-mask-tracking-client.ts`

**Native** — `commands/mask_intel.rs`, `commands/dispatch.rs`

**Processing** — `ner-mask-intel`, `octavius-core/src/masks.rs`, `masks_matte.rs`

Native entry points include `octavius_mask_segment_frame`, `octavius_mask_store_selection_matte`, `octavius_mask_refine_matte`, `octavius_mask_track_sequence`, `octavius_mask_invalidate_range` and `octavius_track_mask_cancel`.

Mask evaluation is represented in `ner-evaluation/src/clip_eval/masks.rs`.

### 6.11 AI and model infrastructure

**Frontend** — `ai/`, `bridge/native-*` AI integrations

**Native** — `commands/ai_cmd.rs`, `ai/gateway/`, `ai/credentials.rs`

`octavius_ai_generate` delegates to the gateway. `octavius_ai_stream` accepts a `Channel<GatewayEvent>`. `octavius_ai_cancel` identifies the stream to cancel.

Provider configuration, credentials and streaming are native capabilities.

Caption generation uses a distinct local model pipeline through `octavius-captions`. The inspected code resolves installed model profiles and language settings before execution.

### 6.12 Preview

**Frontend** — `player/native-preview.ts`, `player/native-preview-always-on.ts`

**Native** — `preview_loop/`, `preview_pipeline/`, `frame_stream`, `commands/preview_stream.rs`

**Engine** — `octavius-playback/src/scene/`

```mermaid
flowchart TD
    Store["Native project"]
    Snapshot["SnapshotCache"]
    Scene["ProjectState"]
    Eval["Frame evaluation"]
    Decode["Frame providers"]
    Render["Native render"]
    Stream["FrameStream"]
    Channel["Tauri channel"]
    Canvas["WebGPU canvas"]

    Store --> Snapshot
    Snapshot --> Scene
    Scene --> Eval
    Decode --> Render
    Eval --> Render
    Render --> Stream --> Channel --> Canvas
```

`RenderSnapshot` holds an `Arc<Project>`, projected scene state, frame providers and a font store.

`SnapshotCache` supports invalidation and reuse. Its current snapshot may temporarily be stale while a replacement is built.

`octavius_preview_attach_stream` attaches a frontend channel and returns a binding containing context identity, generation, revision and timebase.

### 6.13 Rendering and compositing

**Native** — `ner-evaluation/src/lib.rs`, `clip_eval/`, `effect_eval/`

**Rendering** — `ner-renderer`, `ner-gpu`

`EvaluationEngine::evaluate` and cancellable variants evaluate project state at a frame context.

The evaluation module contains separate transform, crop, compositing, masks, typography, effect and transition processing.

`octavius-playback/src/scene/rendering.rs` exposes preview rendering functions including `render_monitor_with_cached_resources`.

```mermaid
flowchart LR
    Project --> Evaluation
    Evaluation --> Layers
    Sources["Decoded sources"] --> Layers
    Layers --> Effects
    Effects --> Composite
    Composite --> Frame
```

The ordering above is conceptual. Exact ordering for each effect and compositing path must be established from renderer implementations.

### 6.14 Export

**Frontend** — `native-export/`, `render/native-export-adapter.ts`

**Native** — `commands/export.rs`

**Application** — `octavius-app/src/export_manager.rs`

**Runtime** — `ner-runtime`, `ner-encoder`, `ner-muxer`

`octavius_export_start` delegates to `queue_native_export`.

The export manager stores job status and cancellation requests. The native export worker constructs scene state and audio snapshots, reserves background resources and executes the export pipeline.

```mermaid
sequenceDiagram
    participant UI
    participant H as Export handler
    participant Q as Export manager
    participant W as Worker
    participant R as Render and encode
    UI->>H: Export configuration
    H->>Q: Queue job
    H-->>UI: Job ID
    Q->>W: Start job
    W->>R: Project state and settings
    R-->>W: Output
    W->>Q: Terminal status
    UI->>H: Status or cancel
```

The inspected code places output in a Rust-owned work location and exposes `octavius_export_save` for user-selected destinations.

### 6.15 Persistence and recovery

**Native** — `commands/project.rs`, `commands/vcs.rs`, `commands/recovery_paths.rs`

**Engine** — `octavius-format`, `octavius-vcs`, `octavius-app/src/persistence_ops.rs`

The Tauri registration includes recovery scanning, candidate recovery, recovery snapshot creation, version restoration and integrity operations.

The persistence writer normalizes some relationship data before encoding. The loader performs validation of project relationships.

Version-control and ordinary project save operations have separate command surfaces. Their complete transaction and recovery interaction has not been exhaustively traced.

## 7. Threading and concurrency

```mermaid
flowchart TB
    UI["WebView JavaScript event loop"]
    Tauri["Tauri command execution"]
    Store["parking_lot::Mutex Store"]
    Async["Tauri async runtime"]
    Blocking["spawn_blocking"]
    Render["Preview render worker"]
    Audio["Audio worker / device callbacks"]
    GPU["GPU submission"]
    Child["FFmpeg / external processes"]

    UI --> Tauri
    Tauri --> Store
    Tauri --> Async
    Async --> Blocking
    Blocking --> Child
    Store --> Render
    Render --> GPU
    Store --> Audio
```

Observed synchronization and lifecycle mechanisms include

| Primitive | Example |
|---|---|
| `parking_lot::Mutex` | Native store and managed state |
| `Arc` | Shared render snapshots and cancellation flags |
| `AtomicBool` | Cancellation, shutdown and playback flags |
| `AtomicU64` | Revision and audio session counters |
| `CancellationToken` | Export and preview worker cancellation |
| `std::sync::mpsc` | Audio commands and worker communication |
| `spawn_blocking` | Media import and caption generation |
| `std::thread::spawn` | Native workers and some child-process support |

`app.rs` implements shutdown coordination. The exit path requests shutdown, closes worker admission, wakes preview waiters, cancels active renders and exports, stops playback and joins owned worker pools with bounded waits.

## 8. Memory and resource ownership

### Preview resources

`preview_pipeline/snapshot.rs` retains shared `Arc` references to project, scene state, frame providers and fonts.

`preview_pipeline/gpu_flight.rs` contains atomic completion and release state for GPU work.

`preview_pipeline/render.rs` carries cancellation flags through rendering.

### Audio resources

`octavius-playback/src/audio_session.rs` contains session state, background workers, audio window preparation and shutdown flags.

`audio_sink.rs` owns device-facing command communication.

### Temporary resources

The caption-generation command creates a temporary WAV directory and uses guard types for cleanup.

Export commands maintain cancellation tokens and resource reservations across the job lifetime.

### Persistence copies

`save_project_atomic` explicitly clones the project before normalization and serialization.

A clone in one code path does not establish its frequency or runtime memory cost. Those require measurement.

## 9. Architectural style assessment

The inspected implementation supports the following classification.

| Pattern | Evidence |
|---|---|
| Modular monolith | Tauri process composes multiple Rust crates |
| Layered architecture | UI, IPC handlers, application store, domain reducer and processing layers |
| Ports and adapters elements | Tauri command wrappers delegate to engine operations |
| Command pattern | `EditorCommand`, fenced dispatch and reducer routing |
| Projection pattern | Native project state is projected into frontend state and render snapshots |
| Event-driven communication | Project-change events, frame channels and AI streaming |
| Shared evaluation | Preview and export reuse evaluation-related crates |

A strict Clean Architecture classification is not established by the inspected source. The domain, application and processing crates have concrete dependencies on serialization and other infrastructure types. Complete dependency-direction verification would require examining all manifest edges and public interfaces.

## 10. Startup and shutdown sequence

```mermaid
sequenceDiagram
    participant Main
    participant Run as app.rs run
    participant State as AppState
    participant UI as React editor
    participant Workers
    Main->>Run: run()
    Run->>State: AppState::new()
    Run->>State: kick_gpu_warm()
    Run->>Run: manage and setup
    Run->>UI: Load web frontend
    UI->>Workers: Install transport and preview
    UI->>State: Native initialization requests
    Run->>Workers: Shutdown request
    Workers-->>Run: Join or timeout
```

The native application installs process containment on Windows before initializing state. It initializes tracing, plugins and managed state before entering the Tauri runtime.

## 11. Playback execution sequence

```mermaid
sequenceDiagram
    participant UI
    participant Transport as Playback command
    participant Engine as PlaybackEngine
    participant Audio as Audio session
    participant Preview as Preview worker
    participant Canvas
    UI->>Transport: octavius_playback_play
    Transport->>Engine: transport_play_checked
    Engine->>Audio: Playback coordination
    Engine->>Preview: Transport position
    Preview->>Canvas: Frame channel
    UI->>Transport: octavius_playback_seek
    Transport->>Engine: transport_seek_with_origin
    Engine-->>UI: PlaybackTransport
```

`commands/playback.rs` provides play, pause, stop, seek, frame step, rate, loop and transport-query operations.

`octavius-playback/src/engine.rs` implements transport methods such as `play`, `pause` and `seek`.

The exact synchronization behavior across all playback modes remains unverified at runtime.

## 12. Source traceability register

| Element | Source path | Symbol | Upstream | Downstream |
|---|---|---|---|---|
| Startup | `apps/desktop/src-tauri/src/app.rs` | `run` | `main` | Tauri builder |
| UI root | `apps/editor-ui/src/app/page.tsx` | `Home` | Next router | Editor |
| Editor | `apps/editor-ui/src/features/editor/editor.tsx` | Editor component | `Home` | Panels and native integrations |
| Selection | `apps/editor-ui/src/features/editor/engine/engine-provider.tsx` | `useEngineSelector` | React components | Store subscription |
| Dispatch | `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts` | `createEditorDispatcher` | UI commands | Native driver |
| IPC | `apps/desktop/src-tauri/src/commands/dispatch.rs` | `octavius_dispatch_fenced` | Tauri | Native store |
| Transaction | `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` | `dispatch_fenced` | Tauri handler | Reducer |
| Mutation | `rust/engine/crates/octavius-core/src/reducer/reduce.rs` | `reduce` | Store | Domain reducers |
| Text | `rust/engine/crates/octavius-core/src/reducer/text_edit.rs` | `replace_clip_text` | Reducer | Clip details |
| Effects | `rust/engine/crates/octavius-core/src/reducer/effects.rs` | `update_effect_at` | Reducer | Effects and keyframes |
| Import | `rust/engine/crates/octavius-core/src/caption_file_plan.rs` | `plan` | Caption command | Native edit plan |
| Preview | `apps/desktop/src-tauri/src/commands/preview_stream.rs` | `octavius_preview_attach_stream` | UI | Frame channel |
| Evaluation | `rust/export/crates/evaluation/src/lib.rs` | `EvaluationEngine::evaluate` | Scene rendering | Evaluated frame |
| Audio | `rust/engine/crates/octavius-playback/src/audio_session.rs` | `render_into` | Audio processing | Sample buffer |
| Export | `apps/desktop/src-tauri/src/commands/export.rs` | `queue_native_export` | Export handler | Export worker |
| Save | `rust/engine/crates/octavius-app/src/persistence_ops.rs` | `save_project_atomic` | Project command | Format and disk |

All entries above are source-inspection findings. No runtime verification was performed in this side conversation.

## 13. Completeness register

| Subsystem | Entry points | State | IPC | Threading | Persistence | Runtime |
|---|---|---|---|---|---|---|
| Project | Partial | Partial | Partial | Partial | Partial | Unverified |
| Timeline | Partial | Partial | Partial | Unverified | Unverified | Unverified |
| Media | Partial | Partial | Partial | Partial | Unverified | Unverified |
| Text | Partial | Partial | Partial | Unverified | Unverified | Unverified |
| Captions | Partial | Partial | Partial | Partial | Unverified | Unverified |
| Effects | Partial | Partial | Partial | Unverified | Unverified | Unverified |
| Transitions | Partial | Partial | Partial | Unverified | Unverified | Unverified |
| Audio | Partial | Partial | Partial | Partial | Unverified | Unverified |
| Color/scopes | Partial | Partial | Partial | Unverified | Unverified | Unverified |
| Masks | Partial | Partial | Partial | Unverified | Unverified | Unverified |
| AI | Partial | Partial | Partial | Partial | Unverified | Unverified |
| Preview | Partial | Partial | Partial | Partial | N/A | Unverified |
| Rendering | Partial | Partial | N/A | Partial | N/A | Unverified |
| Export | Partial | Partial | Partial | Partial | Partial | Unverified |
| Recovery | Partial | Partial | Partial | Unverified | Partial | Unverified |

## 14. Important architectural observations

1. **The native store is central to committed editor operations.** The source includes revision fencing, receipts, history and scoped edit support.
2. **The frontend still has substantial state and interaction infrastructure.** React selectors, drafts, presentation commands and native projection reconciliation are distinct mechanisms.
3. **Native preview includes frontend presentation.** The inspected frame-stream implementation sends native-rendered RGBA8 data through a Tauri channel to a WebGPU canvas.
4. **Preview and export share processing infrastructure.** They have separate orchestration, resource management and output paths.
5. **IPC has multiple forms.** Commands, events and channels serve different lifecycle and delivery requirements.
6. **Cancellation is operation-specific.** The source uses cancellation tokens, atomic flags and job identifiers across different subsystems.
7. **Project data and render snapshots have different lifecycles.** Revision tracking and snapshot invalidation are separate mechanisms.

## 15. Investigation limits

This is a source-grounded architectural reconstruction of the principal paths inspected. It is **partial** relative to an exhaustive dossier.

The following have not been established completely

- Every React component and every hook caller.
- Every registered Tauri command and its complete request/response schema.
- Every event emitter and subscriber pair.
- Every Rust module and dependency edge.
- Every GPU resource allocation and release path.
- All cancellation, error and shutdown branches.
- Full execution sequences for every timeline operation.
- Exact platform-specific behavior.
- Runtime behavior and performance measurements.
- A complete list of modified, deleted and untracked paths.

No application source was modified, and no builds or tests were started during the investigation. No application behavior was claimed from runtime execution.

The key architectural conclusion supported by the inspected source is that Octavius Studio is a **React/Tauri desktop application backed by a modular Rust editor and media-processing engine**, with native project mutation, native rendering and audio capabilities, and frontend interaction and presentation layers.
