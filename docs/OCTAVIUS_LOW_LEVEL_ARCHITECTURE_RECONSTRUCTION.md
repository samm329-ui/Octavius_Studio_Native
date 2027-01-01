# Octavius Studio low-level architecture reconstruction

## Status and scope

This source-level investigation supplements the [preliminary report](OCTAVIUS_SIX_LAYER_ARCHITECTURE_INVESTIGATION.md). It preserves the integration checkpoint and makes no implementation changes. The appendices index registered commands, local manifest dependencies, state-related source files and execution sites.

**Source verified** means a path, declaration or behavior was found in source. **Inferred** means an architectural interpretation of those paths. **Unverified** means runtime behavior, reachability, cost or a failure scenario still needs evidence. No runtime profiling, builds or behavioral tests were run for this investigation.

The intended ownership boundary is React for interaction, Rust for committed project state and execution, and Tauri for transport. This report does not certify that every caller conforms. Literal references and lexical scans cannot prove dynamic reachability.

## State and command flow

```mermaid
sequenceDiagram
    participant U as React control
    participant F as Dispatch facade
    participant R as Native content router
    participant T as Tauri command
    participant S as Rust Store
    U->>F: Editor command or local presentation intent
    F->>R: Routable content command
    R->>T: Transaction ID, expected fence, command
    T->>S: Validate and dispatch under store lock
    S-->>T: Receipt and fence
    T-->>R: Result
    R-->>F: Outcome or reconciliation
    F-->>U: Updated projection
```

Source verified — [dispatch facade](../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts), [content driver](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts), [Tauri dispatch](../apps/desktop/src-tauri/src/commands/dispatch.rs), [fenced store](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs).

The fence contains an epoch and revision. Receipts carry the transaction ID, command tag, payload digest, base and result fences, outcome and optional ID mappings. The native router checks transaction status after uncertain transport results. A timeout does not prove that execution failed.

The Rust command enum uses a `type` and `payload` wire representation. The frontend engine store maintains a presentation projection and subscriptions. The [keyframe store](../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts) also retains a module-level keyframe view and rehydrates it from engine changes. Its mutation paths dispatch commands. This is a synchronization boundary worth tracing for stale projections.

The [project-changed event](../apps/desktop/src-tauri/src/models.rs#L238) is best-effort. A rejected or no-op mutation may produce no event. The frontend has an explicit reconciliation path for native declines. Full project envelopes can be substantially larger than individual commands.

### Concrete batch dispatch contract

The [batch handler](../apps/desktop/src-tauri/src/commands/dispatch.rs#L884) accepts a transaction ID, expected fence, command values and optional scope ID. The app handle and managed state are supplied by Tauri. It rejects editing during historical preview, parses the UUID, validates settings wire values and deserializes each command before acquiring the store lock. The batch has one native lock and one history boundary. Validation failures return a command error envelope.

The [Rust wire types](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs#L17) use Serde camel-case field names. `RevisionFence` contains `epoch` (UUID) and `revision` (u64). The response contains `applied`, `fence`, `receipt` and `changed`. A receipt contains `transaction`, `commandTag`, `payloadDigest`, `base`, nullable `result`, `outcome` and optional `idMappings` (omitted when empty). `ReceiptOutcome` has committed, no-op, rejected-with-reason and expired variants. `payloadDigest` is a Rust u64, so JavaScript consumers should avoid relying on exact numeric precision for arbitrary values.

The [event emitter](../apps/desktop/src-tauri/src/state/core.rs#L625) publishes `octavius://project-changed` with `revision`, `changed` and `audio_revision` as declared in [ProjectChanged](../apps/desktop/src-tauri/src/models.rs#L215). Its `changed` list is an over-approximation. The revision and slice list are read together under the store lock, and the event is emitted after release. The event is best-effort and is not a transaction receipt.

## Ownership and conformance

| Subsystem | Classification | Source evidence and limitation |
|---|---|---|
| Project edits | Native authority | [Store](../rust/engine/crates/octavius-app/src/dispatch.rs), [reducers](../rust/engine/crates/octavius-core/src/reducer). Inspect legacy dispatch paths as well as fenced calls. |
| Panel layout and focus | UI presentation | [Layout store](../apps/editor-ui/src/features/editor/store/use-layout-store.ts), [panel visibility](../apps/editor-ui/src/features/editor/panel-visibility-context.tsx). |
| Keyframe view | Projection with local interaction state | [Keyframe store](../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts) maintains a shared view and dispatches edits. Reject/reconcile paths need caller-level verification. |
| Font favorites | UI presentation | [Font library](../apps/editor-ui/src/features/editor/store/use-font-library.ts) persists favorites and recent fonts through Zustand. Project font references have a separate native lifetime. |
| Crop and mask handles | Temporary interaction state | [Crop store](../apps/editor-ui/src/features/editor/store/use-crop-store.ts), [mask context](../apps/editor-ui/src/features/editor/panels/mask-drawing-context.tsx). Verify commit paths separately. |
| Preview and export | Native execution with presentation alternatives | [Preview rendering](../apps/desktop/src-tauri/src/preview_pipeline/render.rs), [export commands](../apps/desktop/src-tauri/src/commands/export.rs). Runtime parity remains unverified. |
| Browser rotoscoping | Compatibility or alternative processing path | [Worker client](../apps/editor-ui/src/features/editor/rotoscope/browser/worker-client.ts) and [panel](../apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx). Native SAM2 has different capabilities. |
| Media search | Native-first with web compatibility | [Media search tools](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts). Desktop reachability of web branches needs verification. |

The architecture has a domain and application boundary, but the shell directly depends on execution crates and some engine crates depend on export-oriented infrastructure. This is a layered hybrid. A strict dependency-inverted Clean Architecture implementation has not been established.

## Concurrency and resource ownership

| Execution site | Ownership and behavior | Evidence |
|---|---|---|
| Preview scheduler | Fixed worker count and bounded pending queue. Priorities and supersession govern admission. | [render_scheduler.rs](../apps/desktop/src-tauri/src/state/render_scheduler.rs) |
| Still acquisition | One dedicated consumer with bounded newest-wins admission, cancellation and shutdown handling. | [still_acquisition.rs](../apps/desktop/src-tauri/src/state/still_acquisition.rs) |
| Audio session | Preparation, rendering and lane B workers; device and session lifetimes differ from UI lifetimes. | [audio_session.rs](../rust/engine/crates/octavius-playback/src/audio_session.rs#L3345) |
| GPU warmup | Dedicated named warmup thread for shared device initialization. | [state/core.rs](../apps/desktop/src-tauri/src/state/core.rs#L794) |
| Heavy IPC tasks | Tauri blocking pool used for selected media, audio, caption and preview operations. | [commands](../apps/desktop/src-tauri/src/commands) |
| Export | Shell owns queue and worker orchestration. Native runtime executes jobs. | [export.rs](../apps/desktop/src-tauri/src/commands/export.rs) |
| Shutdown | Worker supervisor and shutdown coordinator in shell. | [process_lifecycle.rs](../apps/desktop/src-tauri/src/process_lifecycle.rs) |

[AppState](../apps/desktop/src-tauri/src/state/core.rs#L54) owns distinct project, playback, audio, cache, GPU, cancellation and persistence resources. Observed save ordering acquires the async save-serialization gate, then the project lifecycle gate and store lock for the snapshot. The blocking write checks the fence under the lifecycle gate. Load also takes the lifecycle gate before replacing the store. A complete global lock-order proof remains unverified.

## GPU and media flow

```mermaid
flowchart TD
    Media["Native media providers"] --> Render["Native evaluation and render graph"]
    Snapshot["Project and font snapshot"] --> Render
    Render --> GPU["Shared GPU device and texture"]
    GPU --> Surface["Win32 child swapchain"]
    Render --> RGBA["CPU RGBA delivery when needed"]
    RGBA --> PNG["PNG still"]
    RGBA --> Canvas["Canvas upload and acknowledgement"]
    Render --> Export["Export renderer / encoder / muxer"]
```

[Native surface presentation](../apps/desktop/src-tauri/src/preview_surface/mod.rs#L616) requires a texture and validates dimensions. It retains an Arc to the texture for presentation. [GPU surface code](../rust/export/crates/gpu/src/surface.rs) includes diagnostic readback using copy-to-buffer and map operations. [GPU passes](../rust/export/crates/gpu/src/executor/passes.rs) include CPU uploads and readback paths. [Preview rendering](../apps/desktop/src-tauri/src/preview_pipeline/render.rs) distinguishes native texture and RGBA delivery. [Canvas](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx) uploads and acknowledges frames.

Actual frame residency, copy count, bandwidth and the active path during playback remain unverified. The [still rendering code](../apps/desktop/src-tauri/src/state/render.rs#L287) describes the retired SharedBuffer handoff. The older [Cargo comment](../apps/desktop/src-tauri/Cargo.toml#L135) is not proof of a live SharedBuffer path.

## Persistence and failure boundaries

```mermaid
flowchart TD
    Store["Native Store"] --> Save["Save snapshot and fence"]
    Save --> Gate["Serialized write and lifecycle gate"]
    Gate --> File["Versioned atomic project file"]
    Store --> Recovery["Recovery session snapshot"]
    File --> Decode["Decode, migrate, normalize"]
    Recovery --> Decode
    Decode --> Validate["Publication validation"]
    Validate --> Replace["Replace project and invalidate resources"]
    Replace --> UI["Refresh projection"]
```

[Project commands](../apps/desktop/src-tauri/src/commands/project.rs) use consumed IO capabilities for paths. Save and Save a Copy share serialized write orchestration. A stale fence can reject a queued save. Loading validates before replacement, retires preview, resets relevant caches and establishes recovery state. Post-replacement asset synchronization can still fail, so end-to-end rollback on every failure is not established.

[Format decoding](../rust/engine/crates/octavius-format/src/lib.rs) handles version migrations and normalization. [Atomic writes](../rust/engine/crates/octavius-format/src/atomic.rs) and [recovery sessions](../rust/engine/crates/octavius-format/src/recovery.rs) manage durable replacement and recovery candidates. [VCS commands](../apps/desktop/src-tauri/src/commands/vcs.rs) separately manage version state. A plain file save and VCS saved revision have different meanings.

## Subsystem execution traces

Each line identifies the principal source path. These are source traces, with runtime behavior and all edge cases unverified.

1. **Timeline editing** — [Timeline UI](../apps/editor-ui/src/features/editor/timeline) → [dispatch facade](../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts) → [fenced dispatch](../apps/desktop/src-tauri/src/commands/dispatch.rs) → [reducers](../rust/engine/crates/octavius-core/src/reducer) → receipt and project event. Stale fences reject and trigger reconciliation.
2. **Effect Controls** — [Panel](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx) → effect commands → [effect reducers](../rust/engine/crates/octavius-core/src/reducer/effects.rs) → native evaluation. Parameter display can use local drafts; trace all specialized panels for atomic commits.
3. **Text and typography** — [Text panel](../apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx) → text commands → [text editing](../rust/engine/crates/octavius-core/src/reducer/text_edit.rs) → [native typography](../rust/export/crates/evaluation/src/typography_eval). Structural edits can reject ambiguous word mappings.
4. **Subtitles and transcription** — [Subtitle panel](../apps/editor-ui/src/features/editor/panels/subtitle-panel.tsx) and import hook → [caption commands](../apps/desktop/src-tauri/src/commands/captions.rs) or native planning → [caption engine](../rust/engine/crates/octavius-captions) → project commands. Model availability and cancellation are distinct failure paths.
5. **Native preview** — [snapshot cache](../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs) → [render pipeline](../apps/desktop/src-tauri/src/preview_pipeline/render.rs) → [surface](../apps/desktop/src-tauri/src/preview_surface/mod.rs). Stale generation checks and surface failure handling protect presentation.
6. **Audio playback** — [playback commands](../apps/desktop/src-tauri/src/commands/playback.rs) → [audio session](../rust/engine/crates/octavius-playback/src/audio_session.rs) → preparation and rendering workers → device output. Cancellation and device loss require separate runtime qualification.
7. **Export** — [export commands](../apps/desktop/src-tauri/src/commands/export.rs) → export queue → [native runtime](../rust/export/crates/runtime/src) → renderer, encoder and muxer. Progress and completion events cross back to the UI.
8. **Rotoscoping and masks** — [Rotoscope panel](../apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx) → browser worker and hidden video, or [native mask commands](../apps/desktop/src-tauri/src/commands/mask_intel.rs) → [SAM2 sessions](../rust/export/crates/mask-intel/src/sam2_engine.rs). The paths have distinct model and storage lifetimes.
9. **AI tools** — [AI tool runtime](../apps/editor-ui/src/features/editor/ai) → [AI commands](../apps/desktop/src-tauri/src/commands/ai_cmd.rs) → provider gateway or editor command dispatch. Provider streaming and project mutation have separate failure handling.
10. **Media import and relinking** — [native media client](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts) → [media commands](../apps/desktop/src-tauri/src/commands/media.rs) → [media crate](../rust/engine/crates/octavius-media) → native project updates. Missing media must be tracked through asset identity and relink results.
11. **Persistence and recovery** — [persistence client](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts) → [project commands](../apps/desktop/src-tauri/src/commands/project.rs) → [format](../rust/engine/crates/octavius-format) → atomic file or recovery session. Stale saves and invalid loads can reject.
12. **Version control** — [VCS client](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts) → [VCS commands](../apps/desktop/src-tauri/src/commands/vcs.rs) → [VCS crate](../rust/engine/crates/octavius-vcs) → version graph and project replacement where applicable.

## Findings and unresolved questions

| Target | Source finding | Evidence still needed |
|---|---|---|
| ONNX initialization | [Mask loader](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L16) constructs SAM2 sessions when the model is available. Multiple call sites exist. | Actual creation frequency, memory lifetime and cold/warm latency |
| Whole-project serialization | [Mask tracking](../apps/desktop/src-tauri/src/commands/dispatch.rs#L329) serializes the project while holding the store lock. | Payload size, lock duration and usage frequency |
| Browser rotoscope | Browser worker and native segmentation coexist. | Feature parity and measured resource use |
| Preview delivery | Native surface, still and canvas paths exist. | Active-path frequency, GPU copies and frame timing |
| GStreamer | Local runtime footprint was measured in the preliminary report. | Plugin reachability, codec coverage and installer impact |
| SharedBuffer | Source describes a retired handoff. | Remaining compatibility callers and platform scope |

No deletion or replacement is approved. Complete semantic schemas, dynamic callers, lock-order proof, per-store writer/subscriber analysis and failure qualification remain open where the appendices cannot establish them.

## Subsystem execution diagrams

The arrows show source-level ownership and transport. They do not assert that every branch executes in a running session. Failure handling shown is the identified boundary, with untraced cases left explicit.

### Timeline editing

```mermaid
flowchart LR
    UI["Timeline gesture"] --> Facade["Dispatch facade"]
    Facade --> IPC["Fenced Tauri dispatch"]
    IPC --> Reducer["Native timeline reducer"]
    Reducer --> History["History and revision"]
    History --> Receipt["Receipt and change event"]
    Receipt --> UI
    IPC --> Reject["Stale fence / rejection"]
    Reject --> Resync["Read native projection"]
    Resync --> UI
```

[Timeline](../apps/editor-ui/src/features/editor/timeline) · [Dispatch facade](../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts) · [Reducers](../rust/engine/crates/octavius-core/src/reducer)

### Effect Controls

```mermaid
flowchart LR
    UI["Effect control draft"] --> Command["Effect command"]
    Command --> Store["Fenced native store"]
    Store --> Effects["Effect reducer and keyframes"]
    Effects --> Eval["Native evaluation"]
    Eval --> Preview["Preview"]
    Eval --> Export["Export"]
    Store --> Receipt["Receipt / rejection"]
    Receipt --> UI
```

[Effect Controls](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx) · [Effect reducer](../rust/engine/crates/octavius-core/src/reducer/effects.rs). Specialized controls and audio synchronization require individual caller tracing.

### Text and typography

```mermaid
flowchart LR
    UI["Text input and composition"] --> Intent["Committed text / style command"]
    Intent --> Store["Native project"]
    Store --> Text["Structural text mutation"]
    Text --> Layout["Native typography evaluation"]
    Layout --> Preview["Preview"]
    Layout --> Export["Export"]
    Text --> Result["Receipt or rejected mapping"]
    Result --> UI
```

[Text panel](../apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx) · [Text editing](../rust/engine/crates/octavius-core/src/reducer/text_edit.rs) · [Typography](../rust/export/crates/evaluation/src/typography_eval)

### Subtitles and transcription

```mermaid
flowchart LR
    UI["Import or generation request"] --> Parse["Parse input / native transcription"]
    Parse --> Plan["Native caption planning"]
    Plan --> Batch["Fenced project commands"]
    Batch --> Store["Caption clips"]
    Store --> Render["Native evaluation"]
    Parse --> Failure["Invalid input / unavailable model / cancellation"]
    Batch --> Reject["Reject stale or invalid commit"]
    Failure --> UI
    Reject --> UI
```

[Import hook](../apps/editor-ui/src/features/editor/hooks/use-caption-import.ts) · [Caption commands](../apps/desktop/src-tauri/src/commands/captions.rs) · [File planner](../rust/engine/crates/octavius-core/src/caption_file_plan.rs) · [Caption engine](../rust/engine/crates/octavius-captions)

### Native preview

```mermaid
flowchart LR
    Project["Project revision"] --> Snapshot["Render snapshot"]
    Source["Media provider"] --> Render["Native render"]
    Snapshot --> Render
    Render --> Surface["Native surface"]
    Render --> Still["Still delivery"]
    Render --> Canvas["Canvas delivery where selected"]
    Surface --> Status["Presentation status"]
    Status --> Recovery["Retry or hide on surface failure"]
```

[Snapshot](../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs) · [Render](../apps/desktop/src-tauri/src/preview_pipeline/render.rs) · [Surface](../apps/desktop/src-tauri/src/preview_surface/mod.rs). Delivery frequency and residency are unverified.

### Audio playback

```mermaid
flowchart LR
    UI["Transport and audio edits"] --> Commands["Playback / audio commands"]
    Commands --> Session["Native audio session"]
    Session --> Prep["Preparation lane"]
    Prep --> Render["Audio render worker"]
    Render --> Device["Output device"]
    Session --> Status["Transport and error status"]
    Status --> UI
```

[Playback commands](../apps/desktop/src-tauri/src/commands/playback.rs) · [Audio commands](../apps/desktop/src-tauri/src/commands/audio.rs) · [Audio session](../rust/engine/crates/octavius-playback/src/audio_session.rs)

### Export

```mermaid
flowchart LR
    UI["Export settings"] --> Command["Export command"]
    Command --> Queue["Native export queue"]
    Queue --> Runtime["Native export runtime"]
    Runtime --> Render["Render / encode / mux"]
    Render --> File["Output file"]
    Runtime --> Events["Progress / completion / failure"]
    Events --> UI
```

[Export commands](../apps/desktop/src-tauri/src/commands/export.rs) · [Runtime](../rust/export/crates/runtime) · [Muxer](../rust/export/crates/muxer). Cancellation and partial output behavior depend on the active job stage.

### Rotoscoping and masks

```mermaid
flowchart LR
    UI["Mask or rotoscope panel"] --> Native["Native mask commands"]
    Native --> Model["ONNX session loader"]
    Model --> Matte["Native matte processing"]
    UI --> Worker["Browser rotoscope worker"]
    Worker --> Bitmap["Hidden video / ImageBitmap"]
    Bitmap --> Segment["MediaPipe segmentation"]
    Matte --> Store["Matte storage and project references"]
    Segment --> Store
    Model --> Error["Model unavailable / failure"]
    Error --> UI
```

[Native mask commands](../apps/desktop/src-tauri/src/commands/mask_intel.rs) · [SAM2 engine](../rust/export/crates/mask-intel/src/sam2_engine.rs) · [Browser worker](../apps/editor-ui/src/features/editor/rotoscope/browser/worker-client.ts). These branches have different feature sets.

### AI tools

```mermaid
flowchart LR
    UI["AI panel"] --> Agent["Tool orchestration"]
    Agent --> Gateway["Native AI gateway"]
    Gateway --> Provider["Remote provider"]
    Provider --> Stream["Stream / tool request"]
    Stream --> Agent
    Agent --> Dispatch["Editor command facade"]
    Dispatch --> Store["Native project mutation"]
    Gateway --> Failure["Cancel / provider error"]
    Failure --> UI
```

[AI runtime](../apps/editor-ui/src/features/editor/ai/runtime) · [AI commands](../apps/desktop/src-tauri/src/commands/ai_cmd.rs) · [Gateway](../apps/desktop/src-tauri/src/ai/gateway). Tool execution can also involve browser and media services.

### Media import and relinking

```mermaid
flowchart LR
    UI["Media picker / relink UI"] --> Cap["Native media command"]
    Cap --> Probe["Probe and validate source"]
    Probe --> Assets["Native asset registry"]
    Assets --> Store["Project references"]
    Probe --> Failure["Missing or invalid source"]
    Failure --> UI
    Store --> UI
```

[Media client](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts) · [Media commands](../apps/desktop/src-tauri/src/commands/media.rs) · [Media crate](../rust/engine/crates/octavius-media). Asset registration and project insertion have distinct lifetimes.

### Persistence and recovery

```mermaid
flowchart LR
    UI["Save / open request"] --> Capability["Project IO capability"]
    Capability --> Save["Snapshot and atomic save"]
    Capability --> Load["Decode / migration / validation"]
    Save --> File["Project file"]
    File --> Load
    Load --> Replace["Replace native project"]
    Replace --> Refresh["Invalidate resources and hydrate UI"]
    Load --> Reject["Invalid file"]
    Reject --> UI
```

[Project commands](../apps/desktop/src-tauri/src/commands/project.rs) · [Format](../rust/engine/crates/octavius-format/src/lib.rs) · [Recovery](../rust/engine/crates/octavius-format/src/recovery.rs)

### Version control

```mermaid
flowchart LR
    UI["Version history UI"] --> Client["Native VCS client"]
    Client --> VCS["VCS command"]
    VCS --> Graph["Version graph and stored dependencies"]
    Graph --> Restore["Validated restore / branch operation"]
    Restore --> Store["Native project replacement when applicable"]
    Store --> UI
    VCS --> Conflict["Conflict or integrity error"]
    Conflict --> UI
```

[VCS client](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts) · [VCS commands](../apps/desktop/src-tauri/src/commands/vcs.rs) · [VCS crate](../rust/engine/crates/octavius-vcs)

## Source inventories

The following appendices contain static source indexes. Rust signatures preserve declared types and link to their definitions. Tauri-injected arguments are not supplied by the UI. Literal frontend references include strings outside direct invocation sites and omit dynamically constructed names. These indexes do not establish runtime reachability.

### Appendix A — Registered command index

Each entry records the declared Rust signature and literal frontend references. Signatures include injected Tauri state and handles. The serialized fields of named types are defined at their Rust declarations. These are source signatures, not a fully expanded JSON schema. References may be comments, tests or wrappers; absence does not prove an unused command. Conditional registrations are included. Event, lock and failure ownership needs per-handler review.

Registered names: 312. Names with literal frontend references: 244.

#### octavius_vcs_current_state

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:132](../apps/desktop/src-tauri/src/commands/vcs.rs#L132).

~~~rust
fn octavius_vcs_current_state( state: State<'_, AppState>, ) -> Result<VcsStateReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:255](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L255).

#### octavius_vcs_save_version

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:169](../apps/desktop/src-tauri/src/commands/vcs.rs#L169).

~~~rust
fn octavius_vcs_save_version( app: tauri::AppHandle, state: State<'_, AppState>, message: Option<String>, description: Option<String>, thumbnail_base64: Option<String>, ) -> Result<SaveVersionResponse, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:264](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L264).

#### octavius_vcs_get_graph

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:243](../apps/desktop/src-tauri/src/commands/vcs.rs#L243).

~~~rust
fn octavius_vcs_get_graph( state: State<'_, AppState>, ) -> Result<GraphView, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:275](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L275).

#### octavius_vcs_list_versions

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:252](../apps/desktop/src-tauri/src/commands/vcs.rs#L252).

~~~rust
fn octavius_vcs_list_versions( state: State<'_, AppState>, ) -> Result<Vec<CommitSummary>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:280](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L280).

#### octavius_vcs_compare_versions

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:261](../apps/desktop/src-tauri/src/commands/vcs.rs#L261).

~~~rust
fn octavius_vcs_compare_versions( state: State<'_, AppState>, base_commit_id: Option<String>, target_commit_id: String, ) -> Result<SemanticDiffReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:288](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L288).

#### octavius_vcs_switch_branch

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:285](../apps/desktop/src-tauri/src/commands/vcs.rs#L285).

~~~rust
fn octavius_vcs_switch_branch( app: tauri::AppHandle, state: State<'_, AppState>, target_branch_id: String, ) -> Result<Option<serde_json::Value>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:296](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L296).

#### octavius_vcs_create_branch

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:333](../apps/desktop/src-tauri/src/commands/vcs.rs#L333).

~~~rust
fn octavius_vcs_create_branch( app: tauri::AppHandle, state: State<'_, AppState>, name: String, from_commit_id: Option<String>, color: Option<String>, ) -> Result<BranchRef, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:309](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L309).

#### octavius_vcs_restore_version

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:350](../apps/desktop/src-tauri/src/commands/vcs.rs#L350).

~~~rust
fn octavius_vcs_restore_version( app: tauri::AppHandle, state: State<'_, AppState>, commit_id: String, create_new_version: bool, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:323](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L323).

#### octavius_vcs_preview_version

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:372](../apps/desktop/src-tauri/src/commands/vcs.rs#L372).

~~~rust
fn octavius_vcs_preview_version( state: State<'_, AppState>, commit_id: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:333](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L333).

#### octavius_vcs_preview_begin

Handler [apps/desktop/src-tauri/src/historical_preview.rs:205](../apps/desktop/src-tauri/src/historical_preview.rs#L205).

~~~rust
fn octavius_vcs_preview_begin( state: State<'_, AppState>, project: serde_json::Value, commit_id: String, ) -> Result<PreviewStreamBinding, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:343](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L343).

#### octavius_vcs_preview_frame

Handler [apps/desktop/src-tauri/src/historical_preview.rs:214](../apps/desktop/src-tauri/src/historical_preview.rs#L214).

~~~rust
async fn octavius_vcs_preview_frame( app: tauri::AppHandle, time_ms: f64, width: u32, height: u32, ) -> Result<HistoricalPreviewFrameAck, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:355](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L355).

#### octavius_vcs_preview_end

Handler [apps/desktop/src-tauri/src/historical_preview.rs:229](../apps/desktop/src-tauri/src/historical_preview.rs#L229).

~~~rust
fn octavius_vcs_preview_end(state: State<'_, AppState>) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:364](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L364).

#### octavius_vcs_historical_export

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:386](../apps/desktop/src-tauri/src/commands/vcs.rs#L386).

~~~rust
fn octavius_vcs_historical_export( app: tauri::AppHandle, state: State<'_, AppState>, commit_id: String, output_path: String, asset_dir: String, fps: u32, width: u32, height: u32, container: Option<String>, codec: Option<String>, audio_codec: Option<String>, quality: Option<String>, ) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:380](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L380).

#### octavius_vcs_combine_branches

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:451](../apps/desktop/src-tauri/src/commands/vcs.rs#L451).

~~~rust
fn octavius_vcs_combine_branches( app: tauri::AppHandle, state: State<'_, AppState>, source_commit_id: String, resolutions: Option<ConflictResolutionMap>, expected_head_commit_id: String, ) -> Result<CombineResponse, VcsCommandError>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:407](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L407).

#### octavius_vcs_revert_commit

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:807](../apps/desktop/src-tauri/src/commands/vcs.rs#L807).

~~~rust
async fn octavius_vcs_revert_commit( app: tauri::AppHandle, state: State<'_, AppState>, commit_id: String, resolutions: Option<ConflictResolutionMap>, expected_head_commit_id: Option<String>, ) -> Result<VcsDeltaResponse, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_cherry_pick

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:825](../apps/desktop/src-tauri/src/commands/vcs.rs#L825).

~~~rust
async fn octavius_vcs_cherry_pick( app: tauri::AppHandle, state: State<'_, AppState>, source_commit_id: String, resolutions: Option<ConflictResolutionMap>, expected_head_commit_id: Option<String>, ) -> Result<VcsDeltaResponse, VcsCommandError>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:422](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L422).

#### octavius_vcs_list_milestones

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:843](../apps/desktop/src-tauri/src/commands/vcs.rs#L843).

~~~rust
async fn octavius_vcs_list_milestones( state: State<'_, AppState>, ) -> Result<Vec<MilestoneRef>, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_render_dependency_manifest

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:853](../apps/desktop/src-tauri/src/commands/vcs.rs#L853).

~~~rust
async fn octavius_vcs_render_dependency_manifest( state: State<'_, AppState>, ) -> Result<RenderManifest, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_verify_render_dependencies

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:873](../apps/desktop/src-tauri/src/commands/vcs.rs#L873).

~~~rust
async fn octavius_vcs_verify_render_dependencies( state: State<'_, AppState>, request: VerifyDependenciesRequest, ) -> Result<ManifestVerificationReport, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_create_milestone

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:499](../apps/desktop/src-tauri/src/commands/vcs.rs#L499).

~~~rust
fn octavius_vcs_create_milestone( app: tauri::AppHandle, state: State<'_, AppState>, commit_id: String, name: String, description: Option<String>, color: Option<String>, is_protected: bool, ) -> Result<MilestoneRef, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:439](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L439).

#### octavius_vcs_delete_milestone

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:518](../apps/desktop/src-tauri/src/commands/vcs.rs#L518).

~~~rust
fn octavius_vcs_delete_milestone( app: tauri::AppHandle, state: State<'_, AppState>, milestone_id: String, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:452](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L452).

#### octavius_vcs_rollback_branch

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:533](../apps/desktop/src-tauri/src/commands/vcs.rs#L533).

~~~rust
fn octavius_vcs_rollback_branch( app: tauri::AppHandle, state: State<'_, AppState>, branch_id: String, target_commit_id: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:463](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L463).

#### octavius_vcs_scan_recovery

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:555](../apps/desktop/src-tauri/src/commands/vcs.rs#L555).

~~~rust
fn octavius_vcs_scan_recovery( state: State<'_, AppState>, ) -> Result<Vec<RecoveryCandidate>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:473](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L473).

#### octavius_vcs_recover_candidate

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:567](../apps/desktop/src-tauri/src/commands/vcs.rs#L567).

~~~rust
fn octavius_vcs_recover_candidate( app: tauri::AppHandle, state: State<'_, AppState>, candidate_path: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:478](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L478).

#### octavius_vcs_discard_recovery_candidate

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:606](../apps/desktop/src-tauri/src/commands/vcs.rs#L606).

~~~rust
fn octavius_vcs_discard_recovery_candidate( state: State<'_, AppState>, candidate_path: String, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:487](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L487).

#### octavius_vcs_trigger_recovery_snapshot

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:622](../apps/desktop/src-tauri/src/commands/vcs.rs#L622).

~~~rust
fn octavius_vcs_trigger_recovery_snapshot( state: State<'_, AppState>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:496](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L496).

#### octavius_vcs_history_page

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:905](../apps/desktop/src-tauri/src/commands/vcs.rs#L905).

~~~rust
async fn octavius_vcs_history_page( state: State<'_, AppState>, anchor: Option<String>, offset: usize, limit: usize, ) -> Result<Vec<DagIndexEntry>, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_update_milestone

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:919](../apps/desktop/src-tauri/src/commands/vcs.rs#L919).

~~~rust
async fn octavius_vcs_update_milestone( app: tauri::AppHandle, state: State<'_, AppState>, milestone_id: String, name: Option<String>, description: Option<String>, protected: Option<bool>, ) -> Result<MilestoneRef, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_unprotect_milestone

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:937](../apps/desktop/src-tauri/src/commands/vcs.rs#L937).

~~~rust
async fn octavius_vcs_unprotect_milestone( app: tauri::AppHandle, state: State<'_, AppState>, milestone_id: String, ) -> Result<MilestoneRef, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_verify_integrity

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:950](../apps/desktop/src-tauri/src/commands/vcs.rs#L950).

~~~rust
async fn octavius_vcs_verify_integrity( state: State<'_, AppState>, ) -> Result<IntegrityReport, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_garbage_collect

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:960](../apps/desktop/src-tauri/src/commands/vcs.rs#L960).

~~~rust
async fn octavius_vcs_garbage_collect( state: State<'_, AppState>, grace_period_secs: Option<u64>, dry_run: bool, ) -> Result<GcReport, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_list_blocking_transactions

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:972](../apps/desktop/src-tauri/src/commands/vcs.rs#L972).

~~~rust
async fn octavius_vcs_list_blocking_transactions( state: State<'_, AppState>, ) -> Result<Vec<BlockingTransactionSummary>, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_abandon_conflict

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:982](../apps/desktop/src-tauri/src/commands/vcs.rs#L982).

~~~rust
async fn octavius_vcs_abandon_conflict( app: tauri::AppHandle, state: State<'_, AppState>, txn_id: String, ) -> Result<bool, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_vcs_resolve_conflict

Handler [apps/desktop/src-tauri/src/commands/vcs.rs:1004](../apps/desktop/src-tauri/src/commands/vcs.rs#L1004).

~~~rust
async fn octavius_vcs_resolve_conflict( app: tauri::AppHandle, state: State<'_, AppState>, txn_id: String, resolved_project: serde_json::Value, ) -> Result<serde_json::Value, VcsCommandError>
~~~

Literal UI references none found.

#### octavius_ping

Handler [apps/desktop/src-tauri/src/commands/system.rs:10](../apps/desktop/src-tauri/src/commands/system.rs#L10).

~~~rust
fn octavius_ping() -> String
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts:116](../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L116), [apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts:125](../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L125).

#### octavius_clock_anchor

Handler [apps/desktop/src-tauri/src/commands/system.rs:18](../apps/desktop/src-tauri/src/commands/system.rs#L18).

~~~rust
fn octavius_clock_anchor() -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:10](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L10), [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:138](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L138).

#### octavius_versions

Handler [apps/desktop/src-tauri/src/commands/system.rs:25](../apps/desktop/src-tauri/src/commands/system.rs#L25).

~~~rust
fn octavius_versions() -> Versions
~~~

Literal UI references none found.

#### octavius_new_project

Handler [apps/desktop/src-tauri/src/commands/project.rs:22](../apps/desktop/src-tauri/src/commands/project.rs#L22).

~~~rust
fn octavius_new_project( app: tauri::AppHandle, state: State<'_, AppState>, name: Option<String>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:10](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L10), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:217](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L217).

#### octavius_probe_media

Handler [apps/desktop/src-tauri/src/commands/media.rs:141](../apps/desktop/src-tauri/src/commands/media.rs#L141).

~~~rust
async fn octavius_probe_media(path: String) -> ProbeResult
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:9](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L9), [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:175](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L175).

#### octavius_pick_media

Handler [apps/desktop/src-tauri/src/commands/media.rs:220](../apps/desktop/src-tauri/src/commands/media.rs#L220).

~~~rust
fn octavius_pick_media() -> Option<String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:8](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L8), [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:168](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L168).

#### octavius_project_io_begin

Handler [apps/desktop/src-tauri/src/commands/project.rs:72](../apps/desktop/src-tauri/src/commands/project.rs#L72).

~~~rust
fn octavius_project_io_begin( state: State<'_, AppState>, operation: String, ) -> Result<Option<ProjectIoBeginResponse>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:11](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L11), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:196](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L196).

#### octavius_project_save

Handler [apps/desktop/src-tauri/src/commands/project.rs:151](../apps/desktop/src-tauri/src/commands/project.rs#L151).

~~~rust
async fn octavius_project_save( state: State<'_, AppState>, token: String, ) -> Result<ProjectIo, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:199](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L199).

#### octavius_project_save_copy

Handler [apps/desktop/src-tauri/src/commands/project.rs:167](../apps/desktop/src-tauri/src/commands/project.rs#L167).

~~~rust
async fn octavius_project_save_copy( state: State<'_, AppState>, token: String, ) -> Result<ProjectIo, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:202](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L202).

#### octavius_project_save_current

Handler [apps/desktop/src-tauri/src/commands/project.rs:179](../apps/desktop/src-tauri/src/commands/project.rs#L179).

~~~rust
async fn octavius_project_save_current( state: State<'_, AppState>, ) -> Result<Option<ProjectIo>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:205](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L205).

#### octavius_project_load

Handler [apps/desktop/src-tauri/src/commands/project.rs:273](../apps/desktop/src-tauri/src/commands/project.rs#L273).

~~~rust
fn octavius_project_load( app: tauri::AppHandle, state: State<'_, AppState>, token: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:100](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L100), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:210](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L210).

#### octavius_project_hydrate

Handler [apps/desktop/src-tauri/src/commands/project.rs:373](../apps/desktop/src-tauri/src/commands/project.rs#L373).

~~~rust
fn octavius_project_hydrate( app: tauri::AppHandle, state: State<'_, AppState>, project: serde_json::Value, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:12](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L12), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:38](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L38), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:100](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L100), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:226](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L226).

#### octavius_assets_init

Handler [apps/desktop/src-tauri/src/commands/media.rs:241](../apps/desktop/src-tauri/src/commands/media.rs#L241).

~~~rust
fn octavius_assets_init(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/media-reconciliation.ts:256](../apps/editor-ui/src/features/editor/bridge/media-reconciliation.ts#L256), [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:198](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L198).

#### octavius_import_media

Handler [apps/desktop/src-tauri/src/commands/media.rs:646](../apps/desktop/src-tauri/src/commands/media.rs#L646).

~~~rust
async fn octavius_import_media( app: tauri::AppHandle, path: String, ) -> Result<ImportResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:9](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L9), [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:178](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L178).

#### octavius_prepare_relink_media

Handler [apps/desktop/src-tauri/src/commands/media.rs:728](../apps/desktop/src-tauri/src/commands/media.rs#L728).

~~~rust
async fn octavius_prepare_relink_media( app: tauri::AppHandle, path: String, expected_epoch: uuid::Uuid, ) -> Result<PreparedRelinkResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:181](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L181).

#### octavius_cancel_import

Handler [apps/desktop/src-tauri/src/commands/media.rs:790](../apps/desktop/src-tauri/src/commands/media.rs#L790).

~~~rust
fn octavius_cancel_import(state: State<'_, AppState>)
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:184](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L184).

#### octavius_extract_audio

Handler [apps/desktop/src-tauri/src/commands/media.rs:1158](../apps/desktop/src-tauri/src/commands/media.rs#L1158).

~~~rust
async fn octavius_extract_audio( app: tauri::AppHandle, path: String, in_ms: Option<f64>, out_ms: Option<f64>, ) -> Result<ImportResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:191](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L191).

#### octavius_ingest_blob_start

Handler [apps/desktop/src-tauri/src/commands/media.rs:835](../apps/desktop/src-tauri/src/commands/media.rs#L835).

~~~rust
fn octavius_ingest_blob_start(state: State<'_, AppState>, file_name: String) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:201](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L201).

#### octavius_ingest_blob_chunk

Handler [apps/desktop/src-tauri/src/commands/media.rs:891](../apps/desktop/src-tauri/src/commands/media.rs#L891).

~~~rust
fn octavius_ingest_blob_chunk( state: State<'_, AppState>, upload_id: String, chunk_base64: String, ) -> Result<u64, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:206](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L206).

#### octavius_ingest_blob_abort

Handler [apps/desktop/src-tauri/src/commands/media.rs:918](../apps/desktop/src-tauri/src/commands/media.rs#L918).

~~~rust
fn octavius_ingest_blob_abort(state: State<'_, AppState>, upload_id: String) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:210](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L210).

#### octavius_ingest_blob_finish

Handler [apps/desktop/src-tauri/src/commands/media.rs:979](../apps/desktop/src-tauri/src/commands/media.rs#L979).

~~~rust
async fn octavius_ingest_blob_finish( app: tauri::AppHandle, upload_id: String, ) -> Result<ImportResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:214](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L214).

#### octavius_ingest_blob_status

Handler [apps/desktop/src-tauri/src/commands/media.rs:1069](../apps/desktop/src-tauri/src/commands/media.rs#L1069).

~~~rust
fn octavius_ingest_blob_status( state: State<'_, AppState>, upload_id: String, ) -> crate::models::BlobFinishStatus
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:217](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L217).

#### octavius_dispatch

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:164](../apps/desktop/src-tauri/src/commands/dispatch.rs#L164).

~~~rust
fn octavius_dispatch( app: tauri::AppHandle, state: State<'_, AppState>, command: serde_json::Value, // Optional MDS trace correlation supplied by the frontend MDS client. // Missing values (legacy callers / UI) are valid: a new trace is allocated. mds_trace_id: Option<u64>, mds_parent_span_id: Option<u64>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:508](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L508), [apps/editor-ui/src/features/editor/bridge/mds-client.ts:514](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L514), [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:441](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L441), [apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts:9](../apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts#L9).

#### octavius_dispatch_fenced

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:1011](../apps/desktop/src-tauri/src/commands/dispatch.rs#L1011).

~~~rust
fn octavius_dispatch_fenced( app: tauri::AppHandle, state: State<'_, AppState>, transaction_id: String, expected_fence: octavius_app::dispatch_fenced::RevisionFence, command: serde_json::Value, mds_trace_id: Option<u64>, mds_parent_span_id: Option<u64>, ) -> Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:510](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L510).

#### octavius_dispatch_batch_fenced

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:891](../apps/desktop/src-tauri/src/commands/dispatch.rs#L891).

~~~rust
fn octavius_dispatch_batch_fenced( app: tauri::AppHandle, state: State<'_, AppState>, transaction_id: String, expected_fence: octavius_app::dispatch_fenced::RevisionFence, commands: Vec<serde_json::Value>, scope_id: Option<String>, ) -> Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:597](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L597).

#### octavius_project_envelope

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:937](../apps/desktop/src-tauri/src/commands/dispatch.rs#L937).

~~~rust
fn octavius_project_envelope( state: State<'_, AppState>, ) -> Result<octavius_app::dispatch_fenced::ProjectEnvelope, crate::error_envelope::CommandErrorEnvelope>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:452](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L452), [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:482](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L482), [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:492](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L492), [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:588](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L588).

#### octavius_ripple_preview

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:946](../apps/desktop/src-tauri/src/commands/dispatch.rs#L946).

~~~rust
async fn octavius_ripple_preview( state: State<'_, AppState>, regions: Vec<octavius_core::model::TimeRange>, scope: octavius_core::commands::RippleScope, preserve_linked_sync: bool, ) -> Result<serde_json::Value, crate::error_envelope::CommandErrorEnvelope>
~~~

Literal UI references [apps/editor-ui/src/features/editor/timeline/ripple-preview.ts:29](../apps/editor-ui/src/features/editor/timeline/ripple-preview.ts#L29).

#### octavius_transaction_status

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:976](../apps/desktop/src-tauri/src/commands/dispatch.rs#L976).

~~~rust
fn octavius_transaction_status( state: State<'_, AppState>, transaction_id: String, expected_fence: Option<octavius_app::dispatch_fenced::RevisionFence>, commands: Option<Vec<serde_json::Value>>, ) -> Result<octavius_app::dispatch_fenced::ReceiptLookup, crate::error_envelope::CommandErrorEnvelope>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:456](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L456), [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:544](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L544), [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:609](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L609).

#### octavius_drop_media

Handler [apps/desktop/src-tauri/src/commands/media.rs:1457](../apps/desktop/src-tauri/src/commands/media.rs#L1457).

~~~rust
fn octavius_drop_media( app: tauri::AppHandle, state: State<'_, AppState>, intent: serde_json::Value, ) -> Result<DropMediaResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/project-panel.tsx:325](../apps/editor-ui/src/features/editor/panels/project-panel.tsx#L325).

#### octavius_undo

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:451](../apps/desktop/src-tauri/src/commands/dispatch.rs#L451).

~~~rust
fn octavius_undo(app: tauri::AppHandle, state: State<'_, AppState>) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-history-client.ts:53](../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L53).

#### octavius_redo

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:470](../apps/desktop/src-tauri/src/commands/dispatch.rs#L470).

~~~rust
fn octavius_redo(app: tauri::AppHandle, state: State<'_, AppState>) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-history-client.ts:55](../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L55).

#### octavius_history_fenced

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:489](../apps/desktop/src-tauri/src/commands/dispatch.rs#L489).

~~~rust
fn octavius_history_fenced( app: tauri::AppHandle, state: State<'_, AppState>, expected_fence: octavius_app::dispatch_fenced::RevisionFence, redo: bool, ) -> Result<Option<octavius_app::dispatch_fenced::RevisionFence>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/runtime/agent-tasks.ts:210](../apps/editor-ui/src/features/editor/ai/runtime/agent-tasks.ts#L210).

#### octavius_caption_plan

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:1128](../apps/desktop/src-tauri/src/commands/dispatch.rs#L1128).

~~~rust
fn octavius_caption_plan( request: octavius_core::caption_plan::CaptionPlanRequest, ) -> Result<Vec<octavius_core::caption_plan::Caption>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/captions/caption-timeline.ts:85](../apps/editor-ui/src/features/editor/captions/caption-timeline.ts#L85).

#### octavius_caption_file_plan

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:1137](../apps/desktop/src-tauri/src/commands/dispatch.rs#L1137).

~~~rust
fn octavius_caption_file_plan( state: State<'_, AppState>, request: octavius_core::caption_file_plan::FileImportRequest, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-caption-file-client.ts:35](../apps/editor-ui/src/features/editor/bridge/native-caption-file-client.ts#L35).

#### octavius_caption_measure_plan

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:1150](../apps/desktop/src-tauri/src/commands/dispatch.rs#L1150).

~~~rust
fn octavius_caption_measure_plan( state: State<'_, AppState>, clip_ids: Vec<String>, lines_per_caption: usize, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/control-item/common/caption-words.tsx:181](../apps/editor-ui/src/features/editor/control-item/common/caption-words.tsx#L181).

#### octavius_edit_scope_begin

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:553](../apps/desktop/src-tauri/src/commands/dispatch.rs#L553).

~~~rust
fn octavius_edit_scope_begin(state: State<'_, AppState>) -> Result<String, crate::error_envelope::CommandErrorEnvelope>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:631](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L631).

#### octavius_edit_scope_finish

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:559](../apps/desktop/src-tauri/src/commands/dispatch.rs#L559).

~~~rust
fn octavius_edit_scope_finish(app: tauri::AppHandle, state: State<'_, AppState>, scope_id: String, commit: bool) -> Result<Option<octavius_app::dispatch_fenced::RevisionFence>, crate::error_envelope::CommandErrorEnvelope>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:634](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L634).

#### octavius_batch_begin

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:521](../apps/desktop/src-tauri/src/commands/dispatch.rs#L521).

~~~rust
fn octavius_batch_begin(state: State<'_, AppState>)
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:637](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L637).

#### octavius_batch_end

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:531](../apps/desktop/src-tauri/src/commands/dispatch.rs#L531).

~~~rust
fn octavius_batch_end(app: tauri::AppHandle, state: State<'_, AppState>) -> Option<octavius_app::dispatch_fenced::RevisionFence>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:644](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L644).

#### octavius_batch_cancel

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:580](../apps/desktop/src-tauri/src/commands/dispatch.rs#L580).

~~~rust
fn octavius_batch_cancel(app: tauri::AppHandle, state: State<'_, AppState>, restore: bool)
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:653](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L653).

#### octavius_snap_begin

Handler [apps/desktop/src-tauri/src/commands/snap.rs:96](../apps/desktop/src-tauri/src/commands/snap.rs#L96).

~~~rust
fn octavius_snap_begin( clips: Vec<Clip>, playhead_ms: Option<f64>, ) -> Result<u64, String>
~~~

Literal UI references none found.

#### octavius_snap_evaluate

Handler [apps/desktop/src-tauri/src/commands/snap.rs:119](../apps/desktop/src-tauri/src/commands/snap.rs#L119).

~~~rust
fn octavius_snap_evaluate( session_id: u64, desired_ms: f64, clip_duration_ms: f64, pixels_per_ms: f64, exclude_clip_id: String, track_id: String, snap_enabled: Option<bool>, allow_overlap: Option<bool>, ) -> Result<SnapEvaluateOut, String>
~~~

Literal UI references none found.

#### octavius_snap_end

Handler [apps/desktop/src-tauri/src/commands/snap.rs:164](../apps/desktop/src-tauri/src/commands/snap.rs#L164).

~~~rust
fn octavius_snap_end(session_id: u64) -> bool
~~~

Literal UI references none found.

#### octavius_track_forward_selection

Handler [apps/desktop/src-tauri/src/commands/track_forward.rs:21](../apps/desktop/src-tauri/src/commands/track_forward.rs#L21).

~~~rust
fn octavius_track_forward_selection( state: State<'_, AppState>, anchor_clip_id: Option<String>, origin_ms: Option<f64>, all_tracks: Option<bool>, ) -> Result<Vec<String>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/engine/track-forward-selection.ts:32](../apps/editor-ui/src/features/editor/engine/track-forward-selection.ts#L32).

#### octavius_undo_redo_state

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:871](../apps/desktop/src-tauri/src/commands/dispatch.rs#L871).

~~~rust
fn octavius_undo_redo_state(state: State<'_, AppState>) -> UndoRedoState
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-history-client.ts:59](../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L59).

#### octavius_get_project

Handler [apps/desktop/src-tauri/src/commands/project.rs:549](../apps/desktop/src-tauri/src/commands/project.rs#L549).

~~~rust
fn octavius_get_project(state: State<'_, AppState>) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:219](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L219), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:10](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L10), [apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts:221](../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L221).

#### octavius_store_revision

Handler [apps/desktop/src-tauri/src/commands/project.rs:560](../apps/desktop/src-tauri/src/commands/project.rs#L560).

~~~rust
fn octavius_store_revision(state: State<'_, AppState>) -> u64
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-history-client.ts:65](../apps/editor-ui/src/features/editor/bridge/native-history-client.ts#L65).

#### octavius_store_fence

Handler [apps/desktop/src-tauri/src/commands/project.rs:566](../apps/desktop/src-tauri/src/commands/project.rs#L566).

~~~rust
fn octavius_store_fence( state: State<'_, AppState>, ) -> octavius_app::dispatch_fenced::RevisionFence
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:448](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L448).

#### octavius_get_media

Handler [apps/desktop/src-tauri/src/commands/media.rs:1496](../apps/desktop/src-tauri/src/commands/media.rs#L1496).

~~~rust
fn octavius_get_media(state: State<'_, AppState>) -> Vec<MediaRowView>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:9](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L9), [apps/editor-ui/src/features/editor/bridge/native-media-client.ts:186](../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L186).

#### octavius_runtime_status

Handler [apps/desktop/src-tauri/src/commands/system.rs:37](../apps/desktop/src-tauri/src/commands/system.rs#L37).

~~~rust
fn octavius_runtime_status() -> RuntimeStatus
~~~

Literal UI references none found.

#### octavius_playback_play

Handler [apps/desktop/src-tauri/src/commands/playback.rs:150](../apps/desktop/src-tauri/src/commands/playback.rs#L150).

~~~rust
fn octavius_playback_play(state: State<'_, AppState>) -> Result<PlaybackTransport, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:386](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L386), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:179](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L179), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:187](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L187).

#### octavius_playback_pause

Handler [apps/desktop/src-tauri/src/commands/playback.rs:181](../apps/desktop/src-tauri/src/commands/playback.rs#L181).

~~~rust
fn octavius_playback_pause(state: State<'_, AppState>) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:386](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L386), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:181](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L181), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:186](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L186).

#### octavius_playback_stop

Handler [apps/desktop/src-tauri/src/commands/playback.rs:194](../apps/desktop/src-tauri/src/commands/playback.rs#L194).

~~~rust
fn octavius_playback_stop(state: State<'_, AppState>) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:223](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L223).

#### octavius_playback_seek

Handler [apps/desktop/src-tauri/src/commands/playback.rs:205](../apps/desktop/src-tauri/src/commands/playback.rs#L205).

~~~rust
fn octavius_playback_seek( state: State<'_, AppState>, time_ms: f64, origin: Option<String>, ) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:376](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L376), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:196](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L196), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:198](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L198).

#### octavius_playback_step_frame

Handler [apps/desktop/src-tauri/src/commands/playback.rs:229](../apps/desktop/src-tauri/src/commands/playback.rs#L229).

~~~rust
fn octavius_playback_step_frame(state: State<'_, AppState>, direction: i32) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:212](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L212), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:213](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L213).

#### octavius_playback_set_rate

Handler [apps/desktop/src-tauri/src/commands/playback.rs:236](../apps/desktop/src-tauri/src/commands/playback.rs#L236).

~~~rust
fn octavius_playback_set_rate(state: State<'_, AppState>, rate: f64) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:227](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L227).

#### octavius_playback_set_loop

Handler [apps/desktop/src-tauri/src/commands/playback.rs:244](../apps/desktop/src-tauri/src/commands/playback.rs#L244).

~~~rust
fn octavius_playback_set_loop( state: State<'_, AppState>, enabled: bool, in_ms: f64, out_ms: f64, ) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:233](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L233), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:234](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L234).

#### octavius_playback_get_transport

Handler [apps/desktop/src-tauri/src/commands/playback.rs:256](../apps/desktop/src-tauri/src/commands/playback.rs#L256).

~~~rust
fn octavius_playback_get_transport(state: State<'_, AppState>) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:243](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L243).

#### octavius_preview_diagnostics

Handler [apps/desktop/src-tauri/src/commands/preview.rs:42](../apps/desktop/src-tauri/src/commands/preview.rs#L42).

~~~rust
fn octavius_preview_diagnostics(state: State<'_, AppState>) -> PreviewDiagnosticsView
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:178](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L178).

#### octavius_playback_tick

Handler [apps/desktop/src-tauri/src/commands/playback.rs:270](../apps/desktop/src-tauri/src/commands/playback.rs#L270).

~~~rust
fn octavius_playback_tick(state: State<'_, AppState>, dt_ms: f64) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:580](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L580).

#### octavius_playback_sync_from_store

Handler [apps/desktop/src-tauri/src/commands/playback.rs:283](../apps/desktop/src-tauri/src/commands/playback.rs#L283).

~~~rust
fn octavius_playback_sync_from_store( state: State<'_, AppState>, playhead_ms: f64, playing: bool, rate: f64, ) -> PlaybackTransport
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:249](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L249), [apps/editor-ui/src/features/editor/player/native-transport-driver.ts:250](../apps/editor-ui/src/features/editor/player/native-transport-driver.ts#L250).

#### octavius_evaluate_scene

Handler [apps/desktop/src-tauri/src/commands/preview.rs:246](../apps/desktop/src-tauri/src/commands/preview.rs#L246).

~~~rust
fn octavius_evaluate_scene(state: State<'_, AppState>, time_ms: f64) -> EvaluatedSceneView
~~~

Literal UI references none found.

#### octavius_evaluate_scene_at_playhead

Handler [apps/desktop/src-tauri/src/commands/preview.rs:256](../apps/desktop/src-tauri/src/commands/preview.rs#L256).

~~~rust
fn octavius_evaluate_scene_at_playhead(state: State<'_, AppState>) -> EvaluatedSceneView
~~~

Literal UI references none found.

#### octavius_render_frame

Handler [apps/desktop/src-tauri/src/commands/preview.rs:560](../apps/desktop/src-tauri/src/commands/preview.rs#L560).

~~~rust
async fn octavius_render_frame( app: tauri::AppHandle, time_ms: f64, width: u32, height: u32, req_id: Option<u64>, reason: Option<String>, // v13 Phase 2 explicit still quality: '"inspect"' selects the full-canvas // InspectRaster policy; absent/any other value keeps Delivered. This is // deliberately NOT overloaded onto 'reason' (drag/seek/manual, etc.). still_quality: Option<String>, frontend_timing: Option<crate::preview_production_diag::FrontendTiming>, ) -> Result<RenderedFrameView, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/export-client.ts:197](../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L197), [apps/editor-ui/src/features/editor/export-workspace/export-client.ts:217](../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L217), [apps/editor-ui/src/features/editor/export-workspace/preview-panel.tsx:4](../apps/editor-ui/src/features/editor/export-workspace/preview-panel.tsx#L4), [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:18](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L18), [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:215](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L215), [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:522](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L522), [apps/editor-ui/src/features/editor/player/native-preview-scrub.ts:14](../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L14), [apps/editor-ui/src/features/editor/player/native-preview.ts:18](../apps/editor-ui/src/features/editor/player/native-preview.ts#L18), [apps/editor-ui/src/features/editor/player/native-preview.ts:141](../apps/editor-ui/src/features/editor/player/native-preview.ts#L141), [apps/editor-ui/src/features/editor/player/native-preview.ts:598](../apps/editor-ui/src/features/editor/player/native-preview.ts#L598).

#### octavius_cancel_export_preview

Handler [apps/desktop/src-tauri/src/commands/preview.rs:549](../apps/desktop/src-tauri/src/commands/preview.rs#L549).

~~~rust
fn octavius_cancel_export_preview(state: State<'_, AppState>, req_id: u64)
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/export-client.ts:205](../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L205).

#### octavius_preview_attach_stream

Handler [apps/desktop/src-tauri/src/commands/preview_stream.rs:29](../apps/desktop/src-tauri/src/commands/preview_stream.rs#L29).

~~~rust
async fn octavius_preview_attach_stream( app: AppHandle, webview: Webview, channel: tauri::ipc::JavaScriptChannelId, ) -> Result<PreviewStreamBinding, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/preview-context.ts:10](../apps/editor-ui/src/features/editor/player/preview-context.ts#L10), [apps/editor-ui/src/features/editor/player/preview-context.ts:43](../apps/editor-ui/src/features/editor/player/preview-context.ts#L43), [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:12](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L12), [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:555](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L555).

#### octavius_preview_detach_stream

Handler [apps/desktop/src-tauri/src/commands/preview_stream.rs:100](../apps/desktop/src-tauri/src/commands/preview_stream.rs#L100).

~~~rust
fn octavius_preview_detach_stream( app: AppHandle, context_id: Option<u64>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:351](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L351).

#### octavius_preview_stream_status

Handler [apps/desktop/src-tauri/src/commands/preview_stream.rs:122](../apps/desktop/src-tauri/src/commands/preview_stream.rs#L122).

~~~rust
fn octavius_preview_stream_status(app: AppHandle) -> Result<bool, String>
~~~

Literal UI references none found.

#### octavius_preview_ack

Handler [apps/desktop/src-tauri/src/commands/preview_stream.rs:147](../apps/desktop/src-tauri/src/commands/preview_stream.rs#L147).

~~~rust
fn octavius_preview_ack( app: AppHandle, context_id: u64, sequence: u64, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:581](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L581), [apps/editor-ui/src/features/editor/player/presentation-trace.ts:47](../apps/editor-ui/src/features/editor/player/presentation-trace.ts#L47), [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:440](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L440).

#### octavius_preview_fetched

Handler [apps/desktop/src-tauri/src/commands/preview_stream.rs:132](../apps/desktop/src-tauri/src/commands/preview_stream.rs#L132).

~~~rust
fn octavius_preview_fetched( app: AppHandle, context_id: u64, sequence: u64, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:582](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L582), [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:517](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L517).

#### octavius_source_open

Handler [apps/desktop/src-tauri/src/commands/source_monitor.rs:29](../apps/desktop/src-tauri/src/commands/source_monitor.rs#L29).

~~~rust
async fn octavius_source_open( app: AppHandle, asset_id: String, restore_position_ms: Option<f64>, ) -> Result<SourceOpenResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:173](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L173).

#### octavius_source_close

Handler [apps/desktop/src-tauri/src/commands/source_monitor.rs:272](../apps/desktop/src-tauri/src/commands/source_monitor.rs#L272).

~~~rust
fn octavius_source_close(app: AppHandle, session_id: String) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:224](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L224), [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:247](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L247).

#### octavius_source_play

Handler [apps/desktop/src-tauri/src/commands/source_monitor.rs:288](../apps/desktop/src-tauri/src/commands/source_monitor.rs#L288).

~~~rust
fn octavius_source_play( app: AppHandle, session_id: String, rate: Option<f64>, ) -> Result<SourceClockSnapshot, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:260](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L260).

#### octavius_source_pause

Handler [apps/desktop/src-tauri/src/commands/source_monitor.rs:335](../apps/desktop/src-tauri/src/commands/source_monitor.rs#L335).

~~~rust
fn octavius_source_pause( app: AppHandle, session_id: String, ) -> Result<SourceClockSnapshot, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:275](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L275).

#### octavius_source_seek

Handler [apps/desktop/src-tauri/src/commands/source_monitor.rs:356](../apps/desktop/src-tauri/src/commands/source_monitor.rs#L356).

~~~rust
async fn octavius_source_seek( app: AppHandle, session_id: String, position_ms: f64, ) -> Result<SourceClockSnapshot, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:302](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L302).

#### octavius_source_step_frame

Handler [apps/desktop/src-tauri/src/commands/source_monitor.rs:385](../apps/desktop/src-tauri/src/commands/source_monitor.rs#L385).

~~~rust
async fn octavius_source_step_frame( app: AppHandle, session_id: String, frames: i64, ) -> Result<SourceClockSnapshot, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:316](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L316).

#### octavius_source_status

Handler [apps/desktop/src-tauri/src/commands/source_stream.rs:15](../apps/desktop/src-tauri/src/commands/source_stream.rs#L15).

~~~rust
fn octavius_source_status( app: AppHandle, session_id: Option<String>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:110](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L110).

#### octavius_source_attach_stream

Handler [apps/desktop/src-tauri/src/commands/source_stream.rs:70](../apps/desktop/src-tauri/src/commands/source_stream.rs#L70).

~~~rust
async fn octavius_source_attach_stream( app: AppHandle, webview: Webview, channel: tauri::ipc::JavaScriptChannelId, ) -> Result<PreviewStreamBinding, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:551](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L551).

#### octavius_source_detach_stream

Handler [apps/desktop/src-tauri/src/commands/source_stream.rs:103](../apps/desktop/src-tauri/src/commands/source_stream.rs#L103).

~~~rust
fn octavius_source_detach_stream( app: AppHandle, context_id: Option<u64>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:347](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L347).

#### octavius_source_ack

Handler [apps/desktop/src-tauri/src/commands/source_stream.rs:130](../apps/desktop/src-tauri/src/commands/source_stream.rs#L130).

~~~rust
fn octavius_source_ack( app: AppHandle, context_id: u64, sequence: u64, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:422](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L422).

#### octavius_source_fetched

Handler [apps/desktop/src-tauri/src/commands/source_stream.rs:118](../apps/desktop/src-tauri/src/commands/source_stream.rs#L118).

~~~rust
fn octavius_source_fetched( app: AppHandle, context_id: u64, sequence: u64, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:509](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L509).

#### octavius_preview_presentation_status

Handler [apps/desktop/src-tauri/src/commands/preview_stream.rs:218](../apps/desktop/src-tauri/src/commands/preview_stream.rs#L218).

~~~rust
fn octavius_preview_presentation_status(app: AppHandle) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_preview_render_set_enabled

Handler [apps/desktop/src-tauri/src/preview_render/commands.rs:24](../apps/desktop/src-tauri/src/preview_render/commands.rs#L24).

~~~rust
async fn octavius_preview_render_set_enabled( state: State<'_, AppState>, enabled: bool, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts:112](../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L112).

#### octavius_preview_render_generate

Handler [apps/desktop/src-tauri/src/preview_render/commands.rs:42](../apps/desktop/src-tauri/src/preview_render/commands.rs#L42).

~~~rust
async fn octavius_preview_render_generate( state: State<'_, AppState>, from_ms: Option<f64>, to_ms: Option<f64>, tier: Option<String>, ) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts:116](../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L116).

#### octavius_preview_render_cancel

Handler [apps/desktop/src-tauri/src/preview_render/commands.rs:71](../apps/desktop/src-tauri/src/preview_render/commands.rs#L71).

~~~rust
async fn octavius_preview_render_cancel( state: State<'_, AppState>, job_id: Option<String>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts:123](../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L123).

#### octavius_preview_render_status

Handler [apps/desktop/src-tauri/src/preview_render/commands.rs:83](../apps/desktop/src-tauri/src/preview_render/commands.rs#L83).

~~~rust
async fn octavius_preview_render_status( state: State<'_, AppState>, ) -> Result<PreviewRenderStatusWire, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts:126](../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L126), [apps/editor-ui/src/features/editor/hooks/use-preview-render-status.ts:10](../apps/editor-ui/src/features/editor/hooks/use-preview-render-status.ts#L10).

#### octavius_preview_render_clear

Handler [apps/desktop/src-tauri/src/preview_render/commands.rs:129](../apps/desktop/src-tauri/src/preview_render/commands.rs#L129).

~~~rust
async fn octavius_preview_render_clear( state: State<'_, AppState>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts:128](../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L128).

#### octavius_preview_readback

Handler [apps/desktop/src-tauri/src/commands/preview.rs:737](../apps/desktop/src-tauri/src/commands/preview.rs#L737).

~~~rust
async fn octavius_preview_readback<R: tauri::Runtime>(app: tauri::AppHandle<R>, expected_sequence: Option<u64>) -> Result<PreviewReadbackView, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:9](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L9), [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:175](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L175), [apps/editor-ui/src/features/editor/preview-readback/preview-readback.ts:139](../apps/editor-ui/src/features/editor/preview-readback/preview-readback.ts#L139).

#### octavius_compute_scopes

Handler [apps/desktop/src-tauri/src/commands/scopes.rs:30](../apps/desktop/src-tauri/src/commands/scopes.rs#L30).

~~~rust
async fn octavius_compute_scopes<R: tauri::Runtime>(app: tauri::AppHandle<R>, expected_sequence: Option<u64>) -> Result<NativeScopeData, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts:99](../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts#L99), [apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts:105](../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts#L105).

#### octavius_preview_config

Handler [apps/desktop/src-tauri/src/commands/preview.rs:773](../apps/desktop/src-tauri/src/commands/preview.rs#L773).

~~~rust
fn octavius_preview_config( state: State<'_, AppState>, enabled: bool, width: u32, height: u32, rendering_profile: Option<String>, ) -> Result<PreviewConfigResponse, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:14](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L14), [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:170](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L170), [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:241](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L241), [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:278](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L278), [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:487](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L487).

#### octavius_preview_get_config

Handler [apps/desktop/src-tauri/src/commands/preview.rs:798](../apps/desktop/src-tauri/src/commands/preview.rs#L798).

~~~rust
fn octavius_preview_get_config(state: State<'_, AppState>) -> PreviewConfig
~~~

Literal UI references none found.

#### octavius_audio_load

Handler [apps/desktop/src-tauri/src/commands/audio.rs:122](../apps/desktop/src-tauri/src/commands/audio.rs#L122).

~~~rust
async fn octavius_audio_load(state: State<'_, AppState>, assets_dir: String) -> Result<(), String>
~~~

Literal UI references none found.

#### octavius_audio_play

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1771](../apps/desktop/src-tauri/src/commands/audio.rs#L1771).

~~~rust
async fn octavius_audio_play(state: State<'_, AppState>) -> Result<(), String>
~~~

Literal UI references none found.

#### octavius_audio_pause

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1791](../apps/desktop/src-tauri/src/commands/audio.rs#L1791).

~~~rust
async fn octavius_audio_pause(state: State<'_, AppState>) -> Result<String, String>
~~~

Literal UI references none found.

#### octavius_audio_seek

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1808](../apps/desktop/src-tauri/src/commands/audio.rs#L1808).

~~~rust
async fn octavius_audio_seek(state: State<'_, AppState>, time_ms: f64) -> Result<(), String>
~~~

Literal UI references none found.

#### octavius_audio_set_volume

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1822](../apps/desktop/src-tauri/src/commands/audio.rs#L1822).

~~~rust
async fn octavius_audio_set_volume( state: State<'_, AppState>, volume_0_1: f32, ) -> Result<(), String>
~~~

Literal UI references none found.

#### octavius_audio_set_fade

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1836](../apps/desktop/src-tauri/src/commands/audio.rs#L1836).

~~~rust
async fn octavius_audio_set_fade( _state: State<'_, AppState>, _fade_in_ms: f64, _fade_out_ms: f64, ) -> Result<(), String>
~~~

Literal UI references none found.

#### octavius_audio_playhead

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1850](../apps/desktop/src-tauri/src/commands/audio.rs#L1850).

~~~rust
async fn octavius_audio_playhead(state: State<'_, AppState>) -> Result<f64, String>
~~~

Literal UI references none found.

#### octavius_audio_is_active

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1861](../apps/desktop/src-tauri/src/commands/audio.rs#L1861).

~~~rust
async fn octavius_audio_is_active(state: State<'_, AppState>) -> Result<bool, String>
~~~

Literal UI references none found.

#### octavius_audio_session_create

Handler [apps/desktop/src-tauri/src/commands/audio.rs:353](../apps/desktop/src-tauri/src/commands/audio.rs#L353).

~~~rust
async fn octavius_audio_session_create( state: State<'_, AppState>, assets_dir: String, follow_transport: Option<bool>, ) -> Result<AudioSessionInfo, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:83](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L83), [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:357](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L357).

#### octavius_audio_session_play

Handler [apps/desktop/src-tauri/src/commands/audio.rs:510](../apps/desktop/src-tauri/src/commands/audio.rs#L510).

~~~rust
async fn octavius_audio_session_play( state: State<'_, AppState>, follow_transport: Option<bool>, ) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:364](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L364).

#### octavius_audio_session_pause

Handler [apps/desktop/src-tauri/src/commands/audio.rs:549](../apps/desktop/src-tauri/src/commands/audio.rs#L549).

~~~rust
async fn octavius_audio_session_pause(state: State<'_, AppState>) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:366](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L366).

#### octavius_audio_session_seek

Handler [apps/desktop/src-tauri/src/commands/audio.rs:562](../apps/desktop/src-tauri/src/commands/audio.rs#L562).

~~~rust
async fn octavius_audio_session_seek( state: State<'_, AppState>, time_ms: f64, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:370](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L370).

#### octavius_audio_session_playhead

Handler [apps/desktop/src-tauri/src/commands/audio.rs:588](../apps/desktop/src-tauri/src/commands/audio.rs#L588).

~~~rust
async fn octavius_audio_session_playhead( state: State<'_, AppState>, ) -> Result<f64, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:584](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L584), [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:373](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L373).

#### octavius_audio_session_is_active

Handler [apps/desktop/src-tauri/src/commands/audio.rs:601](../apps/desktop/src-tauri/src/commands/audio.rs#L601).

~~~rust
async fn octavius_audio_session_is_active( state: State<'_, AppState>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:585](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L585), [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:376](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L376).

#### octavius_audio_session_is_playing

Handler [apps/desktop/src-tauri/src/commands/audio.rs:614](../apps/desktop/src-tauri/src/commands/audio.rs#L614).

~~~rust
async fn octavius_audio_session_is_playing( state: State<'_, AppState>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:586](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L586), [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:379](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L379).

#### octavius_audio_session_stats

Handler [apps/desktop/src-tauri/src/commands/audio.rs:627](../apps/desktop/src-tauri/src/commands/audio.rs#L627).

~~~rust
async fn octavius_audio_session_stats( state: State<'_, AppState>, ) -> Result<Option<octavius_playback::audio_session::StreamStats>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts:214](../apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts#L214), [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:532](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L532), [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:159](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L159), [apps/editor-ui/src/features/editor/panels/session-health-notice.tsx:10](../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx#L10).

#### octavius_audio_session_prep_stats

Handler [apps/desktop/src-tauri/src/commands/audio.rs:638](../apps/desktop/src-tauri/src/commands/audio.rs#L638).

~~~rust
async fn octavius_audio_session_prep_stats( state: State<'_, AppState>, ) -> Result<Option<octavius_playback::audio_session::PrepReadiness>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:102](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L102), [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:535](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L535).

#### octavius_audio_session_is_rerendering

Handler [apps/desktop/src-tauri/src/commands/audio.rs:647](../apps/desktop/src-tauri/src/commands/audio.rs#L647).

~~~rust
async fn octavius_audio_session_is_rerendering( state: State<'_, AppState>, clip_id: Option<String>, ) -> Result<bool, String>
~~~

Literal UI references none found.

#### octavius_audio_session_set_effect_param

Handler [apps/desktop/src-tauri/src/commands/audio.rs:669](../apps/desktop/src-tauri/src/commands/audio.rs#L669).

~~~rust
async fn octavius_audio_session_set_effect_param( state: State<'_, AppState>, session_token: String, clip_id: String, effect_id: String, param: String, value: serde_json::Value, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:390](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L390).

#### octavius_audio_session_set_clip_volume

Handler [apps/desktop/src-tauri/src/commands/audio.rs:701](../apps/desktop/src-tauri/src/commands/audio.rs#L701).

~~~rust
async fn octavius_audio_session_set_clip_volume( state: State<'_, AppState>, session_token: String, clip_id: String, volume_pct: f64, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:401](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L401).

#### octavius_audio_session_set_volume

Handler [apps/desktop/src-tauri/src/commands/audio.rs:720](../apps/desktop/src-tauri/src/commands/audio.rs#L720).

~~~rust
async fn octavius_audio_session_set_volume( state: State<'_, AppState>, volume01: f64, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:410](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L410), [apps/editor-ui/src/features/editor/engine/commands/part_03.ts:186](../apps/editor-ui/src/features/editor/engine/commands/part_03.ts#L186).

#### octavius_audio_session_set_clip_keyframes

Handler [apps/desktop/src-tauri/src/commands/audio.rs:739](../apps/desktop/src-tauri/src/commands/audio.rs#L739).

~~~rust
async fn octavius_audio_session_set_clip_keyframes( state: State<'_, AppState>, session_token: String, clip_id: String, tracks: std::collections::HashMap<String, serde_json::Value>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:420](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L420).

#### octavius_audio_session_set_clip_range_effects

Handler [apps/desktop/src-tauri/src/commands/audio.rs:805](../apps/desktop/src-tauri/src/commands/audio.rs#L805).

~~~rust
async fn octavius_audio_session_set_clip_range_effects( state: State<'_, AppState>, session_token: String, clip_id: String, range_effects: serde_json::Value, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:488](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L488).

#### octavius_audio_session_set_clip_pan

Handler [apps/desktop/src-tauri/src/commands/audio.rs:758](../apps/desktop/src-tauri/src/commands/audio.rs#L758).

~~~rust
async fn octavius_audio_session_set_clip_pan( state: State<'_, AppState>, session_token: String, clip_id: String, pan: f64, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:429](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L429).

#### octavius_audio_session_set_track_effect_param

Handler [apps/desktop/src-tauri/src/commands/audio.rs:779](../apps/desktop/src-tauri/src/commands/audio.rs#L779).

~~~rust
async fn octavius_audio_session_set_track_effect_param( state: State<'_, AppState>, session_token: String, track_id: String, effect_id: String, param: String, value: f64, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:440](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L440).

#### octavius_audio_session_track_tap

Handler [apps/desktop/src-tauri/src/commands/audio.rs:824](../apps/desktop/src-tauri/src/commands/audio.rs#L824).

~~~rust
async fn octavius_audio_session_track_tap( state: State<'_, AppState>, track_id: String, ) -> Result<Option<octavius_playback::audio_session::TrackTap>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:465](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L465).

#### octavius_audio_session_tap

Handler [apps/desktop/src-tauri/src/commands/audio.rs:841](../apps/desktop/src-tauri/src/commands/audio.rs#L841).

~~~rust
async fn octavius_audio_session_tap( state: State<'_, AppState>, frames: Option<usize>, columns: Option<usize>, fft_size: Option<usize>, ) -> Result<Option<octavius_playback::audio_session::SessionTap>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts:25](../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L25), [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:513](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L513), [apps/editor-ui/src/features/editor/panels/audio-analysis-engine.ts:14](../apps/editor-ui/src/features/editor/panels/audio-analysis-engine.ts#L14).

#### octavius_audio_effect_curve

Handler [apps/desktop/src-tauri/src/commands/audio.rs:863](../apps/desktop/src-tauri/src/commands/audio.rs#L863).

~~~rust
async fn octavius_audio_effect_curve( kind: String, params: std::collections::HashMap<String, serde_json::Value>, x_min: f64, x_max: f64, points: usize, ) -> Result<Vec<[f64; 2]>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:539](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L539).

#### octavius_audio_session_clip_preview

Handler [apps/desktop/src-tauri/src/commands/audio.rs:877](../apps/desktop/src-tauri/src/commands/audio.rs#L877).

~~~rust
async fn octavius_audio_session_clip_preview( state: State<'_, AppState>, clip_id: String, effect: Option<serde_json::Value>, columns: Option<usize>, ) -> Result<octavius_playback::audio_session::ClipPreview, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:555](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L555).

#### octavius_audio_session_dispose

Handler [apps/desktop/src-tauri/src/commands/audio.rs:901](../apps/desktop/src-tauri/src/commands/audio.rs#L901).

~~~rust
async fn octavius_audio_session_dispose( state: State<'_, AppState>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:563](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L563).

#### octavius_audio_diagnose

Handler [apps/desktop/src-tauri/src/commands/audio.rs:940](../apps/desktop/src-tauri/src/commands/audio.rs#L940).

~~~rust
fn octavius_audio_diagnose(state: State<'_, AppState>) -> Vec<AudioSourceReport>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:180](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L180).

#### octavius_audio_output_devices

Handler [apps/desktop/src-tauri/src/commands/audio_output.rs:64](../apps/desktop/src-tauri/src/commands/audio_output.rs#L64).

~~~rust
async fn octavius_audio_output_devices() -> Result<Vec<AudioOutputDeviceView>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-output.ts:10](../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L10).

#### octavius_audio_output_set

Handler [apps/desktop/src-tauri/src/commands/audio_output.rs:81](../apps/desktop/src-tauri/src/commands/audio_output.rs#L81).

~~~rust
async fn octavius_audio_output_set<R: tauri::Runtime>( app: AppHandle<R>, state: State<'_, AppState>, name: Option<String>, ) -> Result<Vec<AudioOutputDeviceView>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-output.ts:23](../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L23).

#### octavius_audio_waveform_peaks

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1339](../apps/desktop/src-tauri/src/commands/audio.rs#L1339).

~~~rust
async fn octavius_audio_waveform_peaks( state: State<'_, AppState>, native_path: String, start_sec: f64, duration_sec: f64, buckets: usize, asset_id: Option<String>, audio_stream: Option<usize>, ) -> Result<WaveformPeaksView, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts:110](../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L110).

#### octavius_audio_waveform_prepare

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1545](../apps/desktop/src-tauri/src/commands/audio.rs#L1545).

~~~rust
async fn octavius_audio_waveform_prepare( state: State<'_, AppState>, native_path: String, duration_secs: f64, asset_id: Option<String>, audio_stream: Option<usize>, ) -> Result<WaveformPrepareView, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts:121](../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L121).

#### octavius_audio_analyze

Handler [apps/desktop/src-tauri/src/commands/audio.rs:1737](../apps/desktop/src-tauri/src/commands/audio.rs#L1737).

~~~rust
async fn octavius_audio_analyze( state: State<'_, AppState>, native_path: String, options: Option<ner_audio::analysis::AnalysisOptions>, ) -> Result<ner_audio::analysis::AnalysisReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts:198](../apps/editor-ui/src/features/editor/ai/capability-map/categories/media-effects/audio-and-masks.ts#L198), [apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts:4](../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L4), [apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts:181](../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L181), [apps/editor-ui/src/features/editor/engine/silence-detection.ts:10](../apps/editor-ui/src/features/editor/engine/silence-detection.ts#L10), [apps/editor-ui/src/features/editor/engine/silence-native.ts:11](../apps/editor-ui/src/features/editor/engine/silence-native.ts#L11).

#### octavius_audio_lab_process

Handler [apps/desktop/src-tauri/src/commands/audio_lab.rs:344](../apps/desktop/src-tauri/src/commands/audio_lab.rs#L344).

~~~rust
async fn octavius_audio_lab_process( app: tauri::AppHandle, native_path: String, in_ms: Option<f64>, out_ms: Option<f64>, fx_state: serde_json::Value, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts:5](../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L5), [apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts:102](../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L102).

#### octavius_timeline_spectrogram

Handler [apps/desktop/src-tauri/src/commands/audio_lab.rs:196](../apps/desktop/src-tauri/src/commands/audio_lab.rs#L196).

~~~rust
async fn octavius_timeline_spectrogram( app: tauri::AppHandle, native_path: String, start_ms: f64, end_ms: f64, cols: usize, rows: usize, audio_stream: Option<usize>, ) -> Result<tauri::ipc::Response, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/timeline/items/clip-spectrogram.tsx:99](../apps/editor-ui/src/features/editor/timeline/items/clip-spectrogram.tsx#L99).

#### octavius_audio_lab_apply

Handler [apps/desktop/src-tauri/src/commands/audio_lab.rs:412](../apps/desktop/src-tauri/src/commands/audio_lab.rs#L412).

~~~rust
async fn octavius_audio_lab_apply( app: tauri::AppHandle, native_path: String, in_ms: Option<f64>, out_ms: Option<f64>, fx_state: serde_json::Value, display_name: Option<String>, expected_epoch: Option<String>, ) -> Result<PreparedAudioLabResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts:5](../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L5), [apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts:113](../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L113).

#### octavius_captions_probe

Handler [apps/desktop/src-tauri/src/commands/captions.rs:99](../apps/desktop/src-tauri/src/commands/captions.rs#L99).

~~~rust
fn octavius_captions_probe(app: AppHandle) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:105](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L105).

#### octavius_captions_status

Handler [apps/desktop/src-tauri/src/commands/captions.rs:139](../apps/desktop/src-tauri/src/commands/captions.rs#L139).

~~~rust
fn octavius_captions_status(app: AppHandle, profile: String) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:109](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L109).

#### octavius_captions_download

Handler [apps/desktop/src-tauri/src/commands/captions.rs:147](../apps/desktop/src-tauri/src/commands/captions.rs#L147).

~~~rust
async fn octavius_captions_download( app: AppHandle, state: State<'_, AppState>, profile: String, job_id: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:117](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L117).

#### octavius_captions_cancel_download

Handler [apps/desktop/src-tauri/src/commands/captions.rs:187](../apps/desktop/src-tauri/src/commands/captions.rs#L187).

~~~rust
fn octavius_captions_cancel_download( state: State<'_, AppState>, job_id: String, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:124](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L124).

#### octavius_captions_import

Handler [apps/desktop/src-tauri/src/commands/captions.rs:202](../apps/desktop/src-tauri/src/commands/captions.rs#L202).

~~~rust
async fn octavius_captions_import( app: AppHandle, profile: String, role: String, path: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:133](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L133).

#### octavius_captions_generate

Handler [apps/desktop/src-tauri/src/commands/captions.rs:219](../apps/desktop/src-tauri/src/commands/captions.rs#L219).

~~~rust
async fn octavius_captions_generate( app: AppHandle, state: State<'_, AppState>, source_path: String, language: String, intensity: String, profile: String, words_per_line: usize, job_id: String, ) -> Result<GenerateResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:147](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L147).

#### octavius_captions_cancel_generate

Handler [apps/desktop/src-tauri/src/commands/captions.rs:326](../apps/desktop/src-tauri/src/commands/captions.rs#L326).

~~~rust
fn octavius_captions_cancel_generate( state: State<'_, AppState>, job_id: String, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:160](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L160).

#### octavius_clipping_start

Handler [apps/desktop/src-tauri/src/commands/clipping.rs:111](../apps/desktop/src-tauri/src/commands/clipping.rs#L111).

~~~rust
fn octavius_clipping_start( app: AppHandle, state: State<'_, AppState>, clip_id: String, language: Option<String>, ) -> Result<ClippingStartResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:147](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L147), [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:151](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L151).

#### octavius_clipping_cancel

Handler [apps/desktop/src-tauri/src/commands/clipping.rs:250](../apps/desktop/src-tauri/src/commands/clipping.rs#L250).

~~~rust
fn octavius_clipping_cancel(state: State<'_, AppState>, job_id: String) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:156](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L156).

#### octavius_clipping_status

Handler [apps/desktop/src-tauri/src/commands/clipping.rs:261](../apps/desktop/src-tauri/src/commands/clipping.rs#L261).

~~~rust
fn octavius_clipping_status(state: State<'_, AppState>, job_id: String) -> Result<ClippingStatusDto, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:161](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L161), [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:162](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L162).

#### octavius_clipping_results

Handler [apps/desktop/src-tauri/src/commands/clipping.rs:274](../apps/desktop/src-tauri/src/commands/clipping.rs#L274).

~~~rust
fn octavius_clipping_results(app: AppHandle, clip_id: String) -> Result<Option<crate::commands::clipping_dto::ClipSetDto>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:168](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L168), [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:169](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L169).

#### octavius_clipping_delete

Handler [apps/desktop/src-tauri/src/commands/clipping.rs:338](../apps/desktop/src-tauri/src/commands/clipping.rs#L338).

~~~rust
fn octavius_clipping_delete( app: AppHandle, state: State<'_, AppState>, clip_id: String, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:174](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L174).

#### octavius_clipping_import

Handler [apps/desktop/src-tauri/src/commands/clipping_import.rs:20](../apps/desktop/src-tauri/src/commands/clipping_import.rs#L20).

~~~rust
async fn octavius_clipping_import( app: AppHandle, state: State<'_, AppState>, clip_id: String, candidate_ids: Vec<String>, expected_revision: Option<u64>, ) -> Result<ClippingImportResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:183](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L183), [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:188](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L188).

#### octavius_preview_perf_snapshot

Handler [apps/desktop/src-tauri/src/commands/preview.rs:825](../apps/desktop/src-tauri/src/commands/preview.rs#L825).

~~~rust
async fn octavius_preview_perf_snapshot( state: State<'_, AppState>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:10](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L10), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:397](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L397), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:398](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L398).

#### octavius_preview_perf_export

Handler [apps/desktop/src-tauri/src/commands/preview.rs:846](../apps/desktop/src-tauri/src/commands/preview.rs#L846).

~~~rust
async fn octavius_preview_perf_export( app: tauri::AppHandle, file_name: Option<String>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:12](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L12), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:407](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L407), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:410](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L410).

#### octavius_preview_perf_reset

Handler [apps/desktop/src-tauri/src/commands/preview.rs:875](../apps/desktop/src-tauri/src/commands/preview.rs#L875).

~~~rust
async fn octavius_preview_perf_reset() -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:14](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L14), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:65](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L65), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:417](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L417), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:419](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L419).

#### octavius_system_telemetry

Handler [apps/desktop/src-tauri/src/commands/system.rs:57](../apps/desktop/src-tauri/src/commands/system.rs#L57).

~~~rust
async fn octavius_system_telemetry() -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:16](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L16), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:424](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L424), [apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts:425](../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L425), [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:160](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L160).

#### octavius_resource_telemetry_start

Handler [apps/desktop/src-tauri/src/commands/system.rs:64](../apps/desktop/src-tauri/src/commands/system.rs#L64).

~~~rust
fn octavius_resource_telemetry_start() -> serde_json::Value
~~~

Literal UI references none found.

#### octavius_resource_telemetry_stop

Handler [apps/desktop/src-tauri/src/commands/system.rs:75](../apps/desktop/src-tauri/src/commands/system.rs#L75).

~~~rust
fn octavius_resource_telemetry_stop() -> serde_json::Value
~~~

Literal UI references none found.

#### octavius_resource_telemetry_summary

Handler [apps/desktop/src-tauri/src/commands/system.rs:82](../apps/desktop/src-tauri/src/commands/system.rs#L82).

~~~rust
fn octavius_resource_telemetry_summary( state: tauri::State<'_, crate::state::AppState>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:587](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L587), [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:155](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L155).

#### octavius_resource_telemetry_export

Handler [apps/desktop/src-tauri/src/commands/system.rs:104](../apps/desktop/src-tauri/src/commands/system.rs#L104).

~~~rust
fn octavius_resource_telemetry_export( app: tauri::AppHandle, state: tauri::State<'_, crate::state::AppState>, file_name: Option<String>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:156](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L156).

#### octavius_cache_stats

Handler [apps/desktop/src-tauri/src/commands/cache.rs:34](../apps/desktop/src-tauri/src/commands/cache.rs#L34).

~~~rust
fn octavius_cache_stats(state: State<'_, AppState>) -> CacheStats
~~~

Literal UI references none found.

#### octavius_cache_clear

Handler [apps/desktop/src-tauri/src/commands/cache.rs:40](../apps/desktop/src-tauri/src/commands/cache.rs#L40).

~~~rust
fn octavius_cache_clear(state: State<'_, AppState>)
~~~

Literal UI references none found.

#### octavius_cache_set_capacity

Handler [apps/desktop/src-tauri/src/commands/cache.rs:46](../apps/desktop/src-tauri/src/commands/cache.rs#L46).

~~~rust
fn octavius_cache_set_capacity(state: State<'_, AppState>, capacity: usize) -> CacheStats
~~~

Literal UI references none found.

#### octavius_cache_invalidate

Handler [apps/desktop/src-tauri/src/commands/cache.rs:54](../apps/desktop/src-tauri/src/commands/cache.rs#L54).

~~~rust
fn octavius_cache_invalidate(state: State<'_, AppState>, from_ms: f64)
~~~

Literal UI references none found.

#### octavius_cache_tier

Handler [apps/desktop/src-tauri/src/commands/cache.rs:61](../apps/desktop/src-tauri/src/commands/cache.rs#L61).

~~~rust
fn octavius_cache_tier(state: State<'_, AppState>, time_ms: f64) -> String
~~~

Literal UI references none found.

#### octavius_perf_snapshot

Handler [apps/desktop/src-tauri/src/commands/system.rs:160](../apps/desktop/src-tauri/src/commands/system.rs#L160).

~~~rust
fn octavius_perf_snapshot(state: State<'_, AppState>) -> std::collections::HashMap<String, u64>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:78](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L78), [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:94](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L94), [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:158](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L158).

#### octavius_clock_probe

Handler [apps/desktop/src-tauri/src/commands/system.rs:155](../apps/desktop/src-tauri/src/commands/system.rs#L155).

~~~rust
fn octavius_clock_probe() -> u64
~~~

Literal UI references none found.

#### octavius_media_slot_metrics

Handler [apps/desktop/src-tauri/src/commands/media.rs:1516](../apps/desktop/src-tauri/src/commands/media.rs#L1516).

~~~rust
fn octavius_media_slot_metrics() -> serde_json::Value
~~~

Literal UI references none found.

#### octavius_timeline_metrics

Handler [apps/desktop/src-tauri/src/commands/media.rs:1523](../apps/desktop/src-tauri/src/commands/media.rs#L1523).

~~~rust
fn octavius_timeline_metrics() -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/store/upload-store.ts:66](../apps/editor-ui/src/store/upload-store.ts#L66).

#### octavius_record_timeline_metric

Handler [apps/desktop/src-tauri/src/commands/media.rs:1530](../apps/desktop/src-tauri/src/commands/media.rs#L1530).

~~~rust
fn octavius_record_timeline_metric( stage: String, elapsed_ms: f64, clip_id: Option<String>, )
~~~

Literal UI references [apps/editor-ui/src/store/upload-store.ts:65](../apps/editor-ui/src/store/upload-store.ts#L65), [apps/editor-ui/src/store/upload-store.ts:75](../apps/editor-ui/src/store/upload-store.ts#L75).

#### octavius_media_slot_metrics_reset

Handler [apps/desktop/src-tauri/src/commands/media.rs:1541](../apps/desktop/src-tauri/src/commands/media.rs#L1541).

~~~rust
fn octavius_media_slot_metrics_reset()
~~~

Literal UI references none found.

#### octavius_preview_diag

Handler [apps/desktop/src-tauri/src/commands/preview.rs:950](../apps/desktop/src-tauri/src/commands/preview.rs#L950).

~~~rust
fn octavius_preview_diag() -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:583](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L583), [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:186](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L186), [apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts:157](../apps/editor-ui/src/features/editor/bridge/stage5-telemetry.ts#L157).

#### octavius_mds_start

Handler [apps/desktop/src-tauri/src/commands/mds.rs:24](../apps/desktop/src-tauri/src/commands/mds.rs#L24).

~~~rust
fn octavius_mds_start( app: tauri::AppHandle, output_root: Option<String>, profile: Option<String>, scenario_id: Option<String>, auto_idle_throttle: Option<bool>, deep_window_ms: Option<u64>, event_buffer_capacity: Option<usize>, capture_visual_state: Option<bool>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:8](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L8).

#### octavius_mds_stop

Handler [apps/desktop/src-tauri/src/commands/mds.rs:61](../apps/desktop/src-tauri/src/commands/mds.rs#L61).

~~~rust
fn octavius_mds_stop(app: tauri::AppHandle) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_mds_pause

Handler [apps/desktop/src-tauri/src/commands/mds.rs:72](../apps/desktop/src-tauri/src/commands/mds.rs#L72).

~~~rust
fn octavius_mds_pause(app: tauri::AppHandle) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_mds_resume

Handler [apps/desktop/src-tauri/src/commands/mds.rs:80](../apps/desktop/src-tauri/src/commands/mds.rs#L80).

~~~rust
fn octavius_mds_resume(app: tauri::AppHandle) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_mds_flush

Handler [apps/desktop/src-tauri/src/commands/mds.rs:89](../apps/desktop/src-tauri/src/commands/mds.rs#L89).

~~~rust
fn octavius_mds_flush(timeout_ms: Option<u64>) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_mds_mark

Handler [apps/desktop/src-tauri/src/commands/mds.rs:107](../apps/desktop/src-tauri/src/commands/mds.rs#L107).

~~~rust
fn octavius_mds_mark( label: String, detail: Option<String>, ) -> Result<bool, String>
~~~

Literal UI references none found.

#### octavius_mds_annotate

Handler [apps/desktop/src-tauri/src/commands/mds.rs:117](../apps/desktop/src-tauri/src/commands/mds.rs#L117).

~~~rust
fn octavius_mds_annotate( label: String, detail: Option<String>, ) -> Result<bool, String>
~~~

Literal UI references none found.

#### octavius_mds_snapshot

Handler [apps/desktop/src-tauri/src/commands/mds.rs:128](../apps/desktop/src-tauri/src/commands/mds.rs#L128).

~~~rust
fn octavius_mds_snapshot(reason: Option<String>) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_mds_request_deep

Handler [apps/desktop/src-tauri/src/commands/mds.rs:135](../apps/desktop/src-tauri/src/commands/mds.rs#L135).

~~~rust
fn octavius_mds_request_deep(duration_ms: Option<u64>) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_mds_status

Handler [apps/desktop/src-tauri/src/commands/mds.rs:144](../apps/desktop/src-tauri/src/commands/mds.rs#L144).

~~~rust
fn octavius_mds_status() -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:246](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L246).

#### octavius_mds_alloc_ids

Handler [apps/desktop/src-tauri/src/commands/mds.rs:157](../apps/desktop/src-tauri/src/commands/mds.rs#L157).

~~~rust
fn octavius_mds_alloc_ids() -> serde_json::Value
~~~

Literal UI references none found.

#### octavius_mds_alloc_span

Handler [apps/desktop/src-tauri/src/commands/mds.rs:166](../apps/desktop/src-tauri/src/commands/mds.rs#L166).

~~~rust
fn octavius_mds_alloc_span() -> serde_json::Value
~~~

Literal UI references none found.

#### octavius_mds_clock_sync

Handler [apps/desktop/src-tauri/src/commands/mds.rs:97](../apps/desktop/src-tauri/src/commands/mds.rs#L97).

~~~rust
fn octavius_mds_clock_sync() -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:21](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L21), [apps/editor-ui/src/features/editor/bridge/mds-client.ts:218](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L218).

#### octavius_mds_record_events

Handler [apps/desktop/src-tauri/src/commands/mds.rs:176](../apps/desktop/src-tauri/src/commands/mds.rs#L176).

~~~rust
fn octavius_mds_record_events( events: Vec<serde_json::Value>, ) -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:353](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L353).

#### octavius_mds_record_interaction

Handler [apps/desktop/src-tauri/src/commands/mds.rs:187](../apps/desktop/src-tauri/src/commands/mds.rs#L187).

~~~rust
fn octavius_mds_record_interaction( kind: String, event: Option<serde_json::Value>, ) -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:729](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L729), [apps/editor-ui/src/features/editor/bridge/mds-client.ts:769](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L769).

#### octavius_mds_note_runtime_activity

Handler [apps/desktop/src-tauri/src/commands/mds.rs:220](../apps/desktop/src-tauri/src/commands/mds.rs#L220).

~~~rust
fn octavius_mds_note_runtime_activity() -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:778](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L778).

#### octavius_mds_record_visual_state

Handler [apps/desktop/src-tauri/src/commands/mds.rs:232](../apps/desktop/src-tauri/src/commands/mds.rs#L232).

~~~rust
fn octavius_mds_record_visual_state( record: serde_json::Value, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/mds-client.ts:784](../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L784).

#### octavius_mds_analyze

Handler [apps/desktop/src-tauri/src/commands/mds.rs:243](../apps/desktop/src-tauri/src/commands/mds.rs#L243).

~~~rust
fn octavius_mds_analyze(dir: String) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_mds_registry

Handler [apps/desktop/src-tauri/src/commands/mds.rs:251](../apps/desktop/src-tauri/src/commands/mds.rs#L251).

~~~rust
fn octavius_mds_registry() -> serde_json::Value
~~~

Literal UI references none found.

#### octavius_mds_self_check

Handler [apps/desktop/src-tauri/src/commands/mds.rs:267](../apps/desktop/src-tauri/src/commands/mds.rs#L267).

~~~rust
fn octavius_mds_self_check( output_root: Option<String>, ) -> Result<serde_json::Value, String>
~~~

Literal UI references none found.

#### octavius_preview_decode_diagnosis

Handler [apps/desktop/src-tauri/src/commands/preview.rs:1027](../apps/desktop/src-tauri/src/commands/preview.rs#L1027).

~~~rust
fn octavius_preview_decode_diagnosis(enabled: bool)
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-readback-client.ts:182](../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L182).

#### octavius_matte_stage_begin

Handler [apps/desktop/src-tauri/src/commands/mattes.rs:372](../apps/desktop/src-tauri/src/commands/mattes.rs#L372).

~~~rust
fn octavius_matte_stage_begin( state: State<'_, AppState>, set_id: String, version: u32, width: u32, height: u32, format: Option<String>, fps: f64, total_frames: u32, expected_pts_us: Vec<i64>, ) -> Result<MatteStageBegin, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts:249](../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L249).

#### octavius_matte_stage_append

Handler [apps/desktop/src-tauri/src/commands/mattes.rs:387](../apps/desktop/src-tauri/src/commands/mattes.rs#L387).

~~~rust
fn octavius_matte_stage_append( state: State<'_, AppState>, staging_id: String, pts_us: i64, data_base64: String, ) -> Result<usize, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts:289](../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L289).

#### octavius_matte_stage_finish

Handler [apps/desktop/src-tauri/src/commands/mattes.rs:400](../apps/desktop/src-tauri/src/commands/mattes.rs#L400).

~~~rust
fn octavius_matte_stage_finish( state: State<'_, AppState>, staging_id: String, ) -> Result<MatteStageFinished, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts:298](../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L298).

#### octavius_matte_stage_abort

Handler [apps/desktop/src-tauri/src/commands/mattes.rs:418](../apps/desktop/src-tauri/src/commands/mattes.rs#L418).

~~~rust
fn octavius_matte_stage_abort( state: State<'_, AppState>, staging_id: String, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts:84](../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L84), [apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts:227](../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-stage-client.ts#L227).

#### octavius_matte_preview_sync

Handler [apps/desktop/src-tauri/src/commands/mattes.rs:410](../apps/desktop/src-tauri/src/commands/mattes.rs#L410).

~~~rust
fn octavius_matte_preview_sync( state: State<'_, AppState>, force: Option<bool>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx:283](../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L283), [apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts:23](../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L23), [apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts:85](../apps/editor-ui/src/features/editor/rotoscope/bridge/matte-preview-stager.ts#L85).

#### octavius_mask_segment_frame

Handler [apps/desktop/src-tauri/src/commands/mask_intel.rs:171](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L171).

~~~rust
async fn octavius_mask_segment_frame<R: tauri::Runtime>( app: tauri::AppHandle<R>, state: State<'_, AppState>, clip_id: Option<String>, mask_id: Option<String>, time_ms: Option<f64>, prompts: Vec<PromptInput>, ) -> Result<SegmentFrameResponse, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx:70](../apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx#L70), [apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx:99](../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L99).

#### octavius_mask_store_selection_matte

Handler [apps/desktop/src-tauri/src/commands/mask_intel.rs:86](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L86).

~~~rust
async fn octavius_mask_store_selection_matte( app: tauri::AppHandle, input: StoreSelectionMatteInput, ) -> Result<StoredSelectionMatte, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx:198](../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L198).

#### octavius_mask_refine_matte

Handler [apps/desktop/src-tauri/src/commands/mask_intel.rs:306](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L306).

~~~rust
fn octavius_mask_refine_matte( input: MatteRefineInput, ) -> Result<Vec<u8>, String>
~~~

Literal UI references none found.

#### octavius_mask_track_sequence

Handler [apps/desktop/src-tauri/src/commands/mask_intel.rs:425](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L425).

~~~rust
async fn octavius_mask_track_sequence( app: tauri::AppHandle, state: State<'_, AppState>, input: TrackSequenceInput, ) -> Result<TrackSequenceResponse, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts:337](../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L337).

#### octavius_mask_invalidate_range

Handler [apps/desktop/src-tauri/src/commands/mask_intel.rs:813](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L813).

~~~rust
fn octavius_mask_invalidate_range( state: State<'_, AppState>, mask_id: String, from_micros: i64, direction: Option<String>, ) -> usize
~~~

Literal UI references none found.

#### octavius_export_start

Handler [apps/desktop/src-tauri/src/commands/export.rs:879](../apps/desktop/src-tauri/src/commands/export.rs#L879).

~~~rust
fn octavius_export_start( app: tauri::AppHandle, state: State<'_, AppState>, output_path: String, asset_dir: String, fps: u32, // Exact rational rate (EA-02). Absent on legacy clients → derived from // 'fps'/'config'/the frozen project sequence timebase. fps_num: Option<u32>, fps_den: Option<u32>, width: u32, height: u32, container: Option<String>, codec: Option<String>, audio_codec: Option<String>, quality: Option<String>, range_in_ms: Option<f64>, range_out_ms: Option<f64>, config: Option<ner_protocol::export_config::ExportConfiguration>, mds_trace_id: Option<u64>, mds_parent_span_id: Option<u64>, ) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/export-client.ts:184](../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L184), [apps/editor-ui/src/features/editor/render/export/export-config.ts:7](../apps/editor-ui/src/features/editor/render/export/export-config.ts#L7), [apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts:21](../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L21), [apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts:172](../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L172).

#### octavius_export_capabilities

Handler [apps/desktop/src-tauri/src/commands/export.rs:1479](../apps/desktop/src-tauri/src/commands/export.rs#L1479).

~~~rust
fn octavius_export_capabilities( ) -> Result<ner_muxer::capabilities::CapabilitiesSnapshot, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/export-client.ts:172](../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L172).

#### octavius_export_status

Handler [apps/desktop/src-tauri/src/commands/export.rs:1512](../apps/desktop/src-tauri/src/commands/export.rs#L1512).

~~~rust
fn octavius_export_status(state: State<'_, AppState>) -> Vec<ExportJob>
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/export-client.ts:178](../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L178), [apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts:215](../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L215).

#### octavius_export_cancel

Handler [apps/desktop/src-tauri/src/commands/export.rs:1487](../apps/desktop/src-tauri/src/commands/export.rs#L1487).

~~~rust
fn octavius_export_cancel(state: State<'_, AppState>, job_id: String) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/export-workspace/export-client.ts:188](../apps/editor-ui/src/features/editor/export-workspace/export-client.ts#L188), [apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts:258](../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L258).

#### octavius_export_clear

Handler [apps/desktop/src-tauri/src/commands/export.rs:1518](../apps/desktop/src-tauri/src/commands/export.rs#L1518).

~~~rust
fn octavius_export_clear(state: State<'_, AppState>)
~~~

Literal UI references none found.

#### octavius_export_save

Handler [apps/desktop/src-tauri/src/commands/export.rs:1536](../apps/desktop/src-tauri/src/commands/export.rs#L1536).

~~~rust
fn octavius_export_save( state: State<'_, AppState>, job_id: String, suggested_name: String, ) -> Result<Option<String>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/download-progress-modal.tsx:54](../apps/editor-ui/src/features/editor/download-progress-modal.tsx#L54).

#### octavius_clipboard_copy

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:638](../apps/desktop/src-tauri/src/commands/dispatch.rs#L638).

~~~rust
fn octavius_clipboard_copy(state: State<'_, AppState>, clip_ids: Vec<String>) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:660](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L660).

#### octavius_clipboard_paste

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:645](../apps/desktop/src-tauri/src/commands/dispatch.rs#L645).

~~~rust
fn octavius_clipboard_paste( app: tauri::AppHandle, state: State<'_, AppState>, playhead_ms: Option<f64>, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:664](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L664).

#### octavius_clipboard_cut

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:661](../apps/desktop/src-tauri/src/commands/dispatch.rs#L661).

~~~rust
fn octavius_clipboard_cut( app: tauri::AppHandle, state: State<'_, AppState>, clip_ids: Vec<String>, ) -> bool
~~~

Literal UI references none found.

#### octavius_effect_copy

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:675](../apps/desktop/src-tauri/src/commands/dispatch.rs#L675).

~~~rust
fn octavius_effect_copy(state: State<'_, AppState>, clip_id: String, effect_ids: Vec<String>) -> bool
~~~

Literal UI references none found.

#### octavius_effect_copy_all

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:684](../apps/desktop/src-tauri/src/commands/dispatch.rs#L684).

~~~rust
fn octavius_effect_copy_all(state: State<'_, AppState>, clip_id: String) -> bool
~~~

Literal UI references none found.

#### octavius_effect_paste

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:690](../apps/desktop/src-tauri/src/commands/dispatch.rs#L690).

~~~rust
fn octavius_effect_paste(app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String) -> bool
~~~

Literal UI references none found.

#### octavius_keyframe_add

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:696](../apps/desktop/src-tauri/src/commands/dispatch.rs#L696).

~~~rust
fn octavius_keyframe_add( app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String, property: String, time_ms: f64, value: serde_json::Value, interpolation: Option<String>, keyframe_id: Option<String>, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:668](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L668).

#### octavius_keyframe_update

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:722](../apps/desktop/src-tauri/src/commands/dispatch.rs#L722).

~~~rust
fn octavius_keyframe_update( app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String, property: String, keyframe_id: String, value: Option<serde_json::Value>, interpolation: Option<String>, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:679](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L679).

#### octavius_keyframe_remove

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:746](../apps/desktop/src-tauri/src/commands/dispatch.rs#L746).

~~~rust
fn octavius_keyframe_remove( app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String, property: String, keyframe_id: String, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:689](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L689).

#### octavius_keyframe_move

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:766](../apps/desktop/src-tauri/src/commands/dispatch.rs#L766).

~~~rust
fn octavius_keyframe_move( app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String, property: String, keyframe_id: String, time_ms: f64, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:698](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L698).

#### octavius_mask_add

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:788](../apps/desktop/src-tauri/src/commands/dispatch.rs#L788).

~~~rust
fn octavius_mask_add( app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String, mask: serde_json::Value, effect_id: Option<String>, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:714](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L714).

#### octavius_mask_update

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:808](../apps/desktop/src-tauri/src/commands/dispatch.rs#L808).

~~~rust
fn octavius_mask_update( app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String, mask_id: String, mask: serde_json::Value, effect_id: Option<String>, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:723](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L723).

#### octavius_mask_remove

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:830](../apps/desktop/src-tauri/src/commands/dispatch.rs#L830).

~~~rust
fn octavius_mask_remove( app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String, mask_id: String, effect_id: Option<String>, ) -> bool
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-content-driver.ts:739](../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L739).

#### octavius_shape_add

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:851](../apps/desktop/src-tauri/src/commands/dispatch.rs#L851).

~~~rust
fn octavius_shape_add( app: tauri::AppHandle, state: State<'_, AppState>, clip: serde_json::Value, track_id: Option<String>, ) -> Result<bool, String>
~~~

Literal UI references none found.

#### octavius_browser_status

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:7](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L7).

~~~rust
fn octavius_browser_status( _app: tauri::AppHandle, state: State<'_, AppState>, ) -> browser::runtime::BrowserStatus
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:555](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L555).

#### octavius_browser_open

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:27](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L27).

~~~rust
async fn octavius_browser_open( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<browser::runtime::BrowserStatus, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:560](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L560), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:9](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L9).

#### octavius_browser_close

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:100](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L100).

~~~rust
async fn octavius_browser_close( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:565](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L565), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:24](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L24).

#### octavius_browser_command

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:143](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L143).

~~~rust
async fn octavius_browser_command( app: tauri::AppHandle, state: State<'_, AppState>, command: serde_json::Value, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:455](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L455), [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:743](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L743), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:39](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L39), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:54](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L54), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:69](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L69), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:84](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L84), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:99](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L99), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:114](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L114), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:129](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L129), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:144](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L144), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:159](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L159), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:174](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L174), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:189](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L189), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:219](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L219), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:234](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L234), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:249](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L249), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:279](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L279), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:309](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L309).

#### octavius_browser_perceive

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:171](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L171).

~~~rust
async fn octavius_browser_perceive( app: tauri::AppHandle, state: State<'_, AppState>, _session_id: String, tab_id: Option<String>, level: Option<u8>, intent: Option<String>, ) -> Result<browser::perception::model::PageModel, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:742](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L742), [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:754](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L754), [apps/editor-ui/src/features/browser-agent/perception-projection.ts:116](../apps/editor-ui/src/features/browser-agent/perception-projection.ts#L116).

#### octavius_browser_act

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:211](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L211).

~~~rust
async fn octavius_browser_act( app: tauri::AppHandle, state: State<'_, AppState>, command: serde_json::Value, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:786](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L786), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:644](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L644), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:659](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L659), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:674](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L674), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:689](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L689), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:705](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L705), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:721](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L721), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:737](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L737), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:752](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L752), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:768](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L768), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:784](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L784), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:799](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L799).

#### octavius_browser_diagnostics

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:230](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L230).

~~~rust
fn octavius_browser_diagnostics(state: State<'_, AppState>) -> serde_json::Value
~~~

Literal UI references none found.

#### octavius_browser_diag_snapshot

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:244](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L244).

~~~rust
fn octavius_browser_diag_snapshot( app: tauri::AppHandle, state: State<'_, AppState>, ) -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-diagnostics-panel.tsx:15](../apps/editor-ui/src/features/browser-agent/browser-diagnostics-panel.tsx#L15), [apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts:6](../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L6), [apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts:53](../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L53).

#### octavius_browser_diag_events

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:289](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L289).

~~~rust
fn octavius_browser_diag_events( subsystem: Option<String>, launch_id: Option<String>, limit: Option<usize>, ) -> serde_json::Value
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts:8](../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L8), [apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts:67](../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L67).

#### octavius_browser_spawn_matrix

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:265](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L265).

~~~rust
fn octavius_browser_spawn_matrix() -> bool
~~~

Literal UI references none found.

#### octavius_track_mask

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:329](../apps/desktop/src-tauri/src/commands/dispatch.rs#L329).

~~~rust
async fn octavius_track_mask( app: tauri::AppHandle, state: tauri::State<'_, AppState>, payload: serde_json::Value, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts:117](../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L117).

#### octavius_track_mask_cancel

Handler [apps/desktop/src-tauri/src/commands/dispatch.rs:428](../apps/desktop/src-tauri/src/commands/dispatch.rs#L428).

~~~rust
fn octavius_track_mask_cancel( state: tauri::State<'_, AppState>, request_id: String, ) -> bool
~~~

Literal UI references none found.

#### octavius_browser_spawn_reproducer

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:278](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L278).

~~~rust
fn octavius_browser_spawn_reproducer() -> bool
~~~

Literal UI references none found.

#### octavius_browser_stop

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:313](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L313).

~~~rust
async fn octavius_browser_stop( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:577](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L577), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:264](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L264).

#### octavius_browser_authorize

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:357](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L357).

~~~rust
async fn octavius_browser_authorize( state: State<'_, AppState>, action_type: String, target_id: String, ) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:984](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L984), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:294](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L294).

#### octavius_browser_list_sessions

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:366](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L366).

~~~rust
fn octavius_browser_list_sessions( _app: tauri::AppHandle, state: State<'_, AppState>, ) -> Vec<browser::runtime::BrowserStatus>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:571](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L571).

#### octavius_browser_research_start

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs:143](../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L143).

~~~rust
async fn octavius_browser_research_start( app: tauri::AppHandle, state: State<'_, AppState>, query: String, count: Option<u8>, ) -> Result<browser::research_start::ResearchStartReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:623](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L623), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:372](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L372).

#### octavius_browser_research_discover

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs:215](../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L215).

~~~rust
async fn octavius_browser_research_discover( app: tauri::AppHandle, state: State<'_, AppState>, task_id: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:648](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L648), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:404](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L404).

#### octavius_browser_research_expand

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs:29](../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L29).

~~~rust
async fn octavius_browser_research_expand( app: tauri::AppHandle, state: State<'_, AppState>, task_id: String, ) -> Result<browser::research_expand::ExpandReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:634](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L634), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:388](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L388).

#### octavius_browser_research_status

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs:12](../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L12).

~~~rust
async fn octavius_browser_research_status( state: State<'_, AppState>, task_id: String, ) -> Result<browser::research_session::TaskReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:656](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L656), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:419](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L419).

#### octavius_browser_research_takeover

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs:54](../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L54).

~~~rust
async fn octavius_browser_research_takeover( app: tauri::AppHandle, state: State<'_, AppState>, task_id: String, tab_id: Option<String>, reason: String, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:669](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L669), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:435](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L435).

#### octavius_browser_research_resume

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs:119](../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L119).

~~~rust
async fn octavius_browser_research_resume( app: tauri::AppHandle, state: State<'_, AppState>, task_id: String, tab_id: Option<String>, ) -> Result<browser::research_resume::ResumeReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:687](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L687), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:451](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L451).

#### octavius_browser_research_acquire

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs:50](../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L50).

~~~rust
async fn octavius_browser_research_acquire( app: tauri::AppHandle, state: State<'_, AppState>, task_id: String, source_url: String, direct_media_url: Option<String>, media_kind: String, requires_human: Option<bool>, ) -> Result<browser::research_acquisition::AcquisitionReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:728](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L728), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:467](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L467), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:515](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L515).

#### octavius_browser_research_fulfill

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs:590](../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L590).

~~~rust
fn octavius_browser_research_fulfill( state: State<'_, AppState>, task_id: String, requested_assets: usize, ) -> Result<browser::research_fulfillment::FulfillmentVerdict, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:704](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L704), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:483](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L483).

#### octavius_web_search

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/media.rs:13](../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L13).

~~~rust
fn octavius_web_search( app: tauri::AppHandle, state: State<'_, AppState>, query: String, count: Option<u8>, ) -> Result<browser::search::WebSearchReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:563](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L563), [apps/editor-ui/src/features/editor/ai/tools/web-search-tools.ts:47](../apps/editor-ui/src/features/editor/ai/tools/web-search-tools.ts#L47).

#### octavius_media_search

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/media.rs:47](../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L47).

~~~rust
async fn octavius_media_search( query: String, page_size: Option<u32>, page: Option<u32>, api_key: String, ) -> Result<media_search::MediaSearchResponse, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts:76](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts#L76).

#### octavius_media_fetch

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/media.rs:81](../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L81).

~~~rust
async fn octavius_media_fetch( app: tauri::AppHandle, state: State<'_, AppState>, url: String, file_name: Option<String>, source_page_url: Option<String>, ) -> Result<ImportResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts:234](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts#L234).

#### octavius_browser_clear_session

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:379](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L379).

~~~rust
async fn octavius_browser_clear_session(state: State<'_, AppState>) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:567](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L567).

#### octavius_browser_import_download

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs:718](../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L718).

~~~rust
async fn octavius_browser_import_download( app: tauri::AppHandle, state: State<'_, AppState>, download_id: String, expected_revision: Option<u64>, ) -> Result<ImportResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:992](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L992), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:324](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L324).

#### octavius_browser_add_to_timeline

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs:809](../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L809).

~~~rust
async fn octavius_browser_add_to_timeline( app: tauri::AppHandle, state: State<'_, AppState>, download_id: String, target_track_id: Option<String>, drop_time_ms: Option<f64>, expected_revision: Option<u64>, ) -> Result<DropMediaResult, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1005](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1005), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:340](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L340).

#### octavius_browser_window_minimize

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:401](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L401).

~~~rust
async fn octavius_browser_window_minimize(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:598](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L598).

#### octavius_browser_window_front

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:391](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L391).

~~~rust
async fn octavius_browser_window_front(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:601](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L601).

#### octavius_browser_host_ensure

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:29](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L29).

~~~rust
async fn octavius_browser_host_ensure( app: tauri::AppHandle, state: State<'_, AppState>, entry: Option<String>, request_id: Option<String>, ) -> Result<browser::host::HostSessionInfo, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1064](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1064).

#### octavius_browser_host_set_bounds

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:60](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L60).

~~~rust
async fn octavius_browser_host_set_bounds( app: tauri::AppHandle, state: State<'_, AppState>, x: f64, y: f64, width: f64, height: f64, ) -> Result<browser::region::RegionPlan, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1080](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1080).

#### octavius_browser_host_set_surface

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:78](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L78).

~~~rust
async fn octavius_browser_host_set_surface( app: tauri::AppHandle, state: State<'_, AppState>, x: f64, y: f64, width: f64, height: f64, visible: bool, ) -> Result<browser::host::SurfacePlacement, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1107](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1107).

#### octavius_browser_host_geometry_proof

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:139](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L139).

~~~rust
async fn octavius_browser_host_geometry_proof( app: tauri::AppHandle, state: State<'_, AppState>, x: f64, y: f64, width: f64, height: f64, ) -> Result<browser::region::GeometryProof, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1138](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1138).

#### octavius_browser_host_set_visible

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:158](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L158).

~~~rust
async fn octavius_browser_host_set_visible( app: tauri::AppHandle, state: State<'_, AppState>, visible: bool, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1114](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1114).

#### octavius_browser_host_window_state

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:177](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L177).

~~~rust
fn octavius_browser_host_window_state( state: State<'_, AppState>, ) -> browser::chromium_host::NativeWindowState
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1168](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1168).

#### octavius_browser_host_session_info

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:184](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L184).

~~~rust
fn octavius_browser_host_session_info( app: tauri::AppHandle, state: State<'_, AppState>, ) -> browser::host::HostSessionInfo
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1146](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1146).

#### octavius_browser_auth_prompt

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:109](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L109).

~~~rust
fn octavius_browser_auth_prompt(state: State<'_, AppState>) -> Option<String>
~~~

Literal UI references none found.

#### octavius_browser_set_popup_policy

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:116](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L116).

~~~rust
fn octavius_browser_set_popup_policy( state: State<'_, AppState>, policy: String, ) -> Result<String, String>
~~~

Literal UI references none found.

#### octavius_browser_host_destroy

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:192](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L192).

~~~rust
async fn octavius_browser_host_destroy( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1196](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1196).

#### octavius_browser_host_runtime_version

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:206](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L206).

~~~rust
fn octavius_browser_host_runtime_version() -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1181](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1181), [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:356](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L356).

#### octavius_research_extract

Handler [apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs:910](../apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs#L910).

~~~rust
async fn octavius_research_extract( app: tauri::AppHandle, state: State<'_, AppState>, url: String, schema: serde_json::Value, ) -> Result<serde_json::Value, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts:547](../apps/editor-ui/src/features/editor/ai/capability-map/categories/research-browser.ts#L547), [apps/editor-ui/src/features/editor/ai/tools/research-tools.ts:54](../apps/editor-ui/src/features/editor/ai/tools/research-tools.ts#L54).

#### octavius_ai_status

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:10](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L10).

~~~rust
fn octavius_ai_status(state: State<'_, AppState>) -> AiStatus
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts:295](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L295).

#### octavius_ai_configure

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:15](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L15).

~~~rust
fn octavius_ai_configure( state: State<'_, AppState>, provider_id: String, model: String, api_key: String, persist: bool, ) -> Result<AiStatus, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts:309](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L309).

#### octavius_ai_clear

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:26](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L26).

~~~rust
fn octavius_ai_clear(state: State<'_, AppState>, wipe_vault: bool) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts:337](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L337).

#### octavius_ai_generate

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:31](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L31).

~~~rust
async fn octavius_ai_generate( state: State<'_, AppState>, request: LlmRequest, ) -> Result<LlmResponse, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts:359](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L359), [apps/editor-ui/src/features/editor/ai/gateway/gateway-model.ts:656](../apps/editor-ui/src/features/editor/ai/gateway/gateway-model.ts#L656).

#### octavius_ai_stream

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:39](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L39).

~~~rust
async fn octavius_ai_stream( state: State<'_, AppState>, request: LlmRequest, on_event: Channel<GatewayEvent>, ) -> Result<String, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts:102](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L102), [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts:147](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L147).

#### octavius_ai_cancel

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:48](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L48).

~~~rust
fn octavius_ai_cancel(state: State<'_, AppState>, stream_id: String) -> Result<bool, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts:182](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L182).

#### octavius_ai_discover

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:53](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L53).

~~~rust
async fn octavius_ai_discover( state: State<'_, AppState>, provider_id: String, base_url: Option<String>, ) -> Result<Vec<String>, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts:192](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L192), [apps/editor-ui/src/features/editor/ai/provider-registry.ts:49](../apps/editor-ui/src/features/editor/ai/provider-registry.ts#L49).

#### octavius_ai_test

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:62](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L62).

~~~rust
async fn octavius_ai_test( state: State<'_, AppState>, provider_id: String, base_url: Option<String>, model: String, ) -> Result<ConnectionTest, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts:203](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L203), [apps/editor-ui/src/features/editor/ai/provider-registry.ts:107](../apps/editor-ui/src/features/editor/ai/provider-registry.ts#L107).

#### octavius_ai_stream_probe

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:72](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L72).

~~~rust
async fn octavius_ai_stream_probe( state: State<'_, AppState>, provider_id: String, base_url: Option<String>, model: String, ) -> Result<ai::gateway::ProbeReport, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts:222](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L222), [apps/editor-ui/src/features/editor/ai/hooks/use-agent-chat.ts:399](../apps/editor-ui/src/features/editor/ai/hooks/use-agent-chat.ts#L399), [apps/editor-ui/src/features/editor/ai/provider-registry.ts:280](../apps/editor-ui/src/features/editor/ai/provider-registry.ts#L280).

#### octavius_ai_trace

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:90](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L90).

~~~rust
fn octavius_ai_trace(event: String, detail: String) -> String
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts:13](../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L13), [apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts:68](../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L68).

#### octavius_ai_trace_path

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:98](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L98).

~~~rust
fn octavius_ai_trace_path() -> String
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts:97](../apps/editor-ui/src/features/editor/ai/runtime/ai-trace.ts#L97).

#### octavius_ai_activate_provider

Handler [apps/desktop/src-tauri/src/commands/ai_cmd.rs:103](../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L103).

~~~rust
fn octavius_ai_activate_provider( state: State<'_, AppState>, provider_id: String, model: String, ) -> Result<crate::ai::credentials::AiStatus, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts:327](../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_01.ts#L327).

#### octavius_preview_surface_status

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:8](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L8).

~~~rust
fn octavius_preview_surface_status(state: State<'_, AppState>) -> PreviewSurfaceStatus
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:9](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L9), [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:54](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L54).

#### octavius_preview_surface_attach

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:14](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L14).

~~~rust
fn octavius_preview_surface_attach( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<PreviewSurfaceStatus, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:203](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L203).

#### octavius_preview_surface_set_bounds

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:23](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L23).

~~~rust
fn octavius_preview_surface_set_bounds( app: tauri::AppHandle, state: State<'_, AppState>, x: f64, y: f64, width: f64, height: f64, occlusions: Option<Vec<OcclusionRect>>, clip: Option<OcclusionRect>, ) -> Result<PreviewSurfaceStatus, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:156](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L156).

#### octavius_preview_surface_set_visible

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:45](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L45).

~~~rust
fn octavius_preview_surface_set_visible( app: tauri::AppHandle, state: State<'_, AppState>, visible: bool, ) -> Result<PreviewSurfaceStatus, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:213](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L213), [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:254](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L254), [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:277](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L277).

#### octavius_preview_surface_set_overlay

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:79](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L79).

~~~rust
fn octavius_preview_surface_set_overlay( state: State<'_, AppState>, overlay: Option<ner_gpu::surface::SurfaceOverlay>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/scene/guides/native-passive-overlays.ts:19](../apps/editor-ui/src/features/editor/scene/guides/native-passive-overlays.ts#L19).

#### octavius_preview_surface_mask_input

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:55](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L55).

~~~rust
fn octavius_preview_surface_mask_input( app: tauri::AppHandle, state: State<'_, AppState>, session: Option<String>, cancel: Option<bool>, ) -> Result<(), String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx:22](../apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx#L22), [apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx:26](../apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx#L26).

#### octavius_preview_surface_detach

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:98](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L98).

~~~rust
fn octavius_preview_surface_detach( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<PreviewSurfaceStatus, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:259](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L259), [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:262](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L262).

#### octavius_preview_surface_geometry_proof

Handler [apps/desktop/src-tauri/src/preview_surface/commands.rs:107](../apps/desktop/src-tauri/src/preview_surface/commands.rs#L107).

~~~rust
fn octavius_preview_surface_geometry_proof( app: tauri::AppHandle, state: State<'_, AppState>, x: f64, y: f64, width: f64, height: f64, ) -> Result<win32::GeometryProof, String>
~~~

Literal UI references [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:183](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L183).

### Appendix B — Local Cargo manifest edges

Direct local package-name matches from manifests, separated by dependency kind and target. Workspace-inherited declarations are included by name. This is not a resolved feature graph. Optional edges may be inactive. External dependencies and transitive versions require Cargo resolution.

- **octavius-tauri-shell** — [apps/desktop/src-tauri/Cargo.toml:1](../apps/desktop/src-tauri/Cargo.toml#L1)
  - all / dependencies → octavius-core, octavius-format, octavius-vcs, octavius-app, octavius-media, octavius-preview-cache, octavius-playback, ner-protocol, ner-gpu, ner-muxer, ner-evaluation, ner-renderer, ner-decoder, ner-audio, ner-runtime, octavius-captions, octavius-clipping, octavius-audio-lab-core, craft-audio, ner-mask-intel, octavius-mds
- **craft-audio** — [rust/engine/crates/craft-audio/Cargo.toml:1](../rust/engine/crates/craft-audio/Cargo.toml#L1)
  - all / dependencies → craft-media, craft-xml (optional)
- **craft-media** — [rust/engine/crates/craft-media/Cargo.toml:1](../rust/engine/crates/craft-media/Cargo.toml#L1)
- **craft-xml** — [rust/engine/crates/craft-xml/Cargo.toml:1](../rust/engine/crates/craft-xml/Cargo.toml#L1)
- **octavius-app** — [rust/engine/crates/octavius-app/Cargo.toml:1](../rust/engine/crates/octavius-app/Cargo.toml#L1)
  - all / dependencies → octavius-core, octavius-format, octavius-media, octavius-mds (workspace)
- **octavius-audio-lab-core** — [rust/engine/crates/octavius-audio-lab-core/Cargo.toml:1](../rust/engine/crates/octavius-audio-lab-core/Cargo.toml#L1)
  - all / dependencies → rnnoise, soundcraft-dsp, craft-audio
- **octavius-captions** — [rust/engine/crates/octavius-captions/Cargo.toml:1](../rust/engine/crates/octavius-captions/Cargo.toml#L1)
- **octavius-clipping** — [rust/engine/crates/octavius-clipping/Cargo.toml:1](../rust/engine/crates/octavius-clipping/Cargo.toml#L1)
  - all / dependencies → octavius-core
- **octavius-core** — [rust/engine/crates/octavius-core/Cargo.toml:1](../rust/engine/crates/octavius-core/Cargo.toml#L1)
  - all / dependencies → ner-snapshot (workspace), ner-curves (workspace)
- **octavius-format** — [rust/engine/crates/octavius-format/Cargo.toml:1](../rust/engine/crates/octavius-format/Cargo.toml#L1)
  - all / dependencies → octavius-core
- **octavius-media** — [rust/engine/crates/octavius-media/Cargo.toml:1](../rust/engine/crates/octavius-media/Cargo.toml#L1)
  - all / dependencies → ner-decoder (workspace)
- **octavius-playback** — [rust/engine/crates/octavius-playback/Cargo.toml:1](../rust/engine/crates/octavius-playback/Cargo.toml#L1)
  - all / dependencies → octavius-core, octavius-media, ner-protocol (workspace), ner-snapshot (workspace), ner-evaluation (workspace), ner-renderer (workspace), ner-mask-intel (workspace), ner-decoder (workspace), ner-encoder (workspace), ner-muxer (workspace), ner-audio (workspace)
  - all / dev-dependencies → ner-gpu (workspace), octavius-format
- **octavius-preview-cache** — [rust/engine/crates/octavius-preview-cache/Cargo.toml:1](../rust/engine/crates/octavius-preview-cache/Cargo.toml#L1)
  - all / dependencies → octavius-core, octavius-media, ner-snapshot (workspace), ner-protocol (workspace), ner-evaluation (workspace), ner-decoder (workspace)
  - all / dev-dependencies → octavius-playback
- **octavius-vcs** — [rust/engine/crates/octavius-vcs/Cargo.toml:1](../rust/engine/crates/octavius-vcs/Cargo.toml#L1)
  - all / dependencies → octavius-core, octavius-format
- **rnnoise** — [rust/engine/crates/rnnoise/Cargo.toml:1](../rust/engine/crates/rnnoise/Cargo.toml#L1)
- **soundcraft-dsp** — [rust/engine/crates/soundcraft-dsp/Cargo.toml:1](../rust/engine/crates/soundcraft-dsp/Cargo.toml#L1)
- **ner-audio** — [rust/export/crates/audio/Cargo.toml:1](../rust/export/crates/audio/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-decoder (workspace), ner-curves (workspace)
- **trimora-bootstrap** — [rust/export/crates/bootstrap/Cargo.toml:1](../rust/export/crates/bootstrap/Cargo.toml#L1)
- **ner-color** — [rust/export/crates/color/Cargo.toml:1](../rust/export/crates/color/Cargo.toml#L1)
- **ner-curves-wasm** — [rust/export/crates/curves-wasm/Cargo.toml:1](../rust/export/crates/curves-wasm/Cargo.toml#L1)
  - all / dependencies → ner-curves
- **ner-curves** — [rust/export/crates/curves/Cargo.toml:1](../rust/export/crates/curves/Cargo.toml#L1)
- **ner-decoder** — [rust/export/crates/decoder/Cargo.toml:1](../rust/export/crates/decoder/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-color (workspace)
- **ner-effects** — [rust/export/crates/effects/Cargo.toml:1](../rust/export/crates/effects/Cargo.toml#L1)
- **ner-encoder** — [rust/export/crates/encoder/Cargo.toml:1](../rust/export/crates/encoder/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-color (workspace)
- **ner-evaluation** — [rust/export/crates/evaluation/Cargo.toml:1](../rust/export/crates/evaluation/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-snapshot (workspace), ner-effects (workspace), ner-forensic (workspace), ner-mask-intel (workspace), ner-curves (workspace), ner-color (workspace)
  - all / dev-dependencies → ner-render-graph (workspace), ner-renderer (workspace)
- **ner-forensic** — [rust/export/crates/forensic/Cargo.toml:1](../rust/export/crates/forensic/Cargo.toml#L1)
- **ner-gpu** — [rust/export/crates/gpu/Cargo.toml:1](../rust/export/crates/gpu/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-color (workspace), ner-render-graph, ner-decoder, ner-evaluation, ner-forensic, ner-mask-intel (workspace)
- **ner-mask-intel** — [rust/export/crates/mask-intel/Cargo.toml:1](../rust/export/crates/mask-intel/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace)
- **octavius-mds** — [rust/export/crates/mds/Cargo.toml:1](../rust/export/crates/mds/Cargo.toml#L1)
- **ner-muxer** — [rust/export/crates/muxer/Cargo.toml:1](../rust/export/crates/muxer/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-encoder (workspace), ner-decoder
- **ner-preflight** — [rust/export/crates/preflight/Cargo.toml:1](../rust/export/crates/preflight/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-snapshot (workspace), ner-evaluation (workspace)
  - all / dev-dependencies → ner-renderer (workspace), ner-gpu
- **ner-protocol** — [rust/export/crates/protocol/Cargo.toml:1](../rust/export/crates/protocol/Cargo.toml#L1)
- **ner-render-graph** — [rust/export/crates/render-graph/Cargo.toml:1](../rust/export/crates/render-graph/Cargo.toml#L1)
  - all / dependencies → ner-protocol, ner-evaluation, ner-mask-intel (workspace)
  - all / dev-dependencies → ner-snapshot, ner-forensic
- **ner-renderer** — [rust/export/crates/renderer/Cargo.toml:1](../rust/export/crates/renderer/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-decoder (workspace), ner-evaluation (workspace), ner-effects (workspace), ner-color (workspace), ner-snapshot (workspace), ner-render-graph, ner-gpu (workspace), ner-mask-intel (workspace), ner-forensic (workspace)
- **ner-runtime** — [rust/export/crates/runtime/Cargo.toml:1](../rust/export/crates/runtime/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-snapshot (workspace), ner-decoder (workspace), ner-renderer (workspace), ner-evaluation (workspace), ner-gpu (workspace), ner-encoder (workspace), ner-audio (workspace), ner-muxer (workspace), ner-preflight (workspace), ner-render-graph (workspace), ner-forensic (workspace), ner-mask-intel (workspace)
- **ner-snapshot** — [rust/export/crates/snapshot/Cargo.toml:1](../rust/export/crates/snapshot/Cargo.toml#L1)
  - all / dependencies → ner-protocol (workspace), ner-curves (workspace)

### Appendix C — Frontend state-related source index

This index finds Zustand imports, context creation and external-store subscriptions. Some files are consumers rather than owners. Writers, subscribers and lifecycle must be traced individually before assigning authority.

- [apps/editor-ui/src/components/ui/toggle-group.tsx:10](../apps/editor-ui/src/components/ui/toggle-group.tsx#L10) — 
- [apps/editor-ui/src/features/browser-agent/workspace-visibility.ts:138](../apps/editor-ui/src/features/browser-agent/workspace-visibility.ts#L138) — isBrowserWorkspaceOpen, isBrowserWorkspaceMinimized, isBrowserWorkspaceVisible, setBrowserWorkspaceOpen, setBrowserWorkspaceMinimized, toggleBrowserWorkspace, closeBrowserWorkspace, restoreBrowserWorkspace, useBrowserWorkspaceOpen, useBrowserWorkspaceMinimized, useBrowserWorkspaceVisible
- [apps/editor-ui/src/features/editor/ai/runtime/agent-run.ts:256](../apps/editor-ui/src/features/editor/ai/runtime/agent-run.ts#L256) — AWAITING_STATES, beginRun, cancelRun, onTransition, isCurrentRun, getRunTelemetry, getCancelReason, useAgentRunState, __resetAgentRunForTests
- [apps/editor-ui/src/features/editor/ai/runtime/frame-capture.ts:17](../apps/editor-ui/src/features/editor/ai/runtime/frame-capture.ts#L17) — useVisionQueue, currentModelHasVision
- [apps/editor-ui/src/features/editor/ai/runtime/usage-store.ts:6](../apps/editor-ui/src/features/editor/ai/runtime/usage-store.ts#L6) — useUsageStore, recordUsageStep, recordAgentPlan, estimateSessionCostUsd, formatTokens, formatCost
- [apps/editor-ui/src/features/editor/ai/skills/skills-store.ts:9](../apps/editor-ui/src/features/editor/ai/skills/skills-store.ts#L9) — BUILTIN_MODES, useSkillsStore, composePersonalization
- [apps/editor-ui/src/features/editor/ai/store/ai-store.ts:1](../apps/editor-ui/src/features/editor/ai/store/ai-store.ts#L1) — useAIStore, getAIConnection
- [apps/editor-ui/src/features/editor/drag/pointer-media-drag.ts:272](../apps/editor-ui/src/features/editor/drag/pointer-media-drag.ts#L272) — MEDIA_POINTER_ACTIVATION_PX, TIMELINE_DROP_SELECTOR, TRACK_LANE_SELECTOR, pointerMediaDragSession, usePointerMediaDrag, beginPointerMediaDrag, isInteractiveDragOrigin
- [apps/editor-ui/src/features/editor/engine/engine-hooks.ts:32](../apps/editor-ui/src/features/editor/engine/engine-hooks.ts#L32) — useEngineState, useEngineSelector, useEngineSelection, useEngineZoom, useEngineTracks, useEngineClips, useEngineSelectedClips, useLayoutState, useCropState, useDownloadState, useFolderState, useUploads …
- [apps/editor-ui/src/features/editor/engine/engine-provider.tsx:35](../apps/editor-ui/src/features/editor/engine/engine-provider.tsx#L35) — EngineProvider, useEngine, useEngineStore, useEngineSelector, useEngineDispatch, useEngineSelection, useEngineActiveId, useEnginePlayhead, useEngineZoom, useEngineScroll, useEngineDuration, useTimelineDuration …
- [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:96](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L96) — useExportWorkspace
- [apps/editor-ui/src/features/editor/history/historical-preview-banner.tsx:13](../apps/editor-ui/src/features/editor/history/historical-preview-banner.tsx#L13) — 
- [apps/editor-ui/src/features/editor/layout/editor-context.tsx:9](../apps/editor-ui/src/features/editor/layout/editor-context.tsx#L9) — FullscreenContext, useFullscreen, PanelSelectionContext, usePanelSelection, FullscreenProvider, FLOATING_PANEL_IDS, getPanelExpansionLayer
- [apps/editor-ui/src/features/editor/menu-adoption/timeline-snap.ts:22](../apps/editor-ui/src/features/editor/menu-adoption/timeline-snap.ts#L22) — getTimelineSnap, setTimelineSnap, subscribeTimelineSnap, useTimelineSnap
- [apps/editor-ui/src/features/editor/panel-visibility-context.tsx:56](../apps/editor-ui/src/features/editor/panel-visibility-context.tsx#L56) — usePanelVisibility, PanelVisibilityProvider, useIsRevealing
- [apps/editor-ui/src/features/editor/panels/audio-workspace/audio-editor-store.ts:184](../apps/editor-ui/src/features/editor/panels/audio-workspace/audio-editor-store.ts#L184) — audioEditorStore, useAudioEditor, useAudioEditorTool, useAudioEditorViewMode, useAudioEditorSnapEnabled, useAudioEditorSelectedTrackId, useAudioEditorApplyScope, useAudioBrowserTab, useAudioConsoleTab, useAudioAnalysisTab
- [apps/editor-ui/src/features/editor/panels/hsl-eyedropper-context.tsx:68](../apps/editor-ui/src/features/editor/panels/hsl-eyedropper-context.tsx#L68) — useOptionalHSLEyedropper, HSLEyedropperProvider, useHSLEyedropper
- [apps/editor-ui/src/features/editor/panels/mask-drawing-context.tsx:38](../apps/editor-ui/src/features/editor/panels/mask-drawing-context.tsx#L38) — MaskDrawingProvider, useMaskDrawing
- [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:16](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L16) — useSourceMonitorStore
- [apps/editor-ui/src/features/editor/panels/transition-panel.tsx:632](../apps/editor-ui/src/features/editor/panels/transition-panel.tsx#L632) — advanceControlsFor, resolveEffectivePlacement
- [apps/editor-ui/src/features/editor/player/monitor-compare.tsx:53](../apps/editor-ui/src/features/editor/player/monitor-compare.tsx#L53) — MonitorCompareProvider, useMonitorCompare, isUngradedSide
- [apps/editor-ui/src/features/editor/player/native-preview-ownership.ts:21](../apps/editor-ui/src/features/editor/player/native-preview-ownership.ts#L21) — coverNativePreview, useNativePreviewCovered
- [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:79](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L79) — useNativeSurfaceStatus, useNativeSurfaceActive, nativeSurfaceStatusSnapshot, useNativeSurfaceGeometry
- [apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx:193](../apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx#L193) — NATIVE_PREVIEW_SURFACE_ATTR
- [apps/editor-ui/src/features/editor/scene/preview-quality-control.tsx:22](../apps/editor-ui/src/features/editor/scene/preview-quality-control.tsx#L22) — 
- [apps/editor-ui/src/features/editor/scene/preview-transport.tsx:90](../apps/editor-ui/src/features/editor/scene/preview-transport.tsx#L90) — 
- [apps/editor-ui/src/features/editor/settings/preferences-dialog.tsx:185](../apps/editor-ui/src/features/editor/settings/preferences-dialog.tsx#L185) — PreferencesDialog
- [apps/editor-ui/src/features/editor/store/use-font-library.ts:1](../apps/editor-ui/src/features/editor/store/use-font-library.ts#L1) — useFontLibrary
- [apps/editor-ui/src/features/editor/store/use-keyframe-selection.ts:6](../apps/editor-ui/src/features/editor/store/use-keyframe-selection.ts#L6) — useKeyframeSelection, requestKeyframePanelFocus, useKeyframePanelFocus
- [apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:426](../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts#L426) — PROPERTY_DEFAULTS, PROPERTY_RANGES, PROPERTY_LABELS, isBuiltInProperty, getDefaultValue, getKeyframesVersion, hydrateFromProject, getKeyframesDirect, sampleValueDirect, beginKeyframeEdit, endKeyframeEdit, cancelKeyframeEdit …
- [apps/editor-ui/src/features/editor/timeline/header.tsx:140](../apps/editor-ui/src/features/editor/timeline/header.tsx#L140) — 
- [apps/editor-ui/src/features/editor/timeline/timeline-ruler-overlay.tsx:43](../apps/editor-ui/src/features/editor/timeline/timeline-ruler-overlay.tsx#L43) — TimecodeDisplay, ScrollAwareOverlay
- [apps/editor-ui/src/features/editor/timeline/track-preview-manager.ts:208](../apps/editor-ui/src/features/editor/timeline/track-preview-manager.ts#L208) — trackPreviewManager, useTrackPreview, useTrackPreviewNonPayload, useTrackPreviewActions
- [apps/editor-ui/src/features/media-search/state/media-search-store.ts:3](../apps/editor-ui/src/features/media-search/state/media-search-store.ts#L3) — useMediaSearchStore, getMediaResultByRef, getLatestMediaResults
- [apps/editor-ui/src/features/media-search/state/media-sources-store.ts:3](../apps/editor-ui/src/features/media-search/state/media-sources-store.ts#L3) — MEDIA_PROVIDER_CONFIGS, useMediaSourcesStore, getMediaProviderKey

### Appendix D — Execution-site index

Lexical spawn sites below include some test functions embedded in production files and conditional code. They are not a count of live threads. Review surrounding functions, feature gates, ownership and joins before using them as a production thread map.

- [apps/desktop/src-tauri/src/ai/trace.rs:146](../apps/desktop/src-tauri/src/ai/trace.rs#L146) — lines 146
- [apps/desktop/src-tauri/src/app.rs:714](../apps/desktop/src-tauri/src/app.rs#L714) — lines 714, 798
- [apps/desktop/src-tauri/src/browser/cdp_client.rs:163](../apps/desktop/src-tauri/src/browser/cdp_client.rs#L163) — lines 163, 378
- [apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs:401](../apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs#L401) — lines 401, 545, 745
- [apps/desktop/src-tauri/src/browser/chromium_host/tabs_cdp.rs:281](../apps/desktop/src-tauri/src/browser/chromium_host/tabs_cdp.rs#L281) — lines 281
- [apps/desktop/src-tauri/src/browser/dispatch.rs:557](../apps/desktop/src-tauri/src/browser/dispatch.rs#L557) — lines 557, 588, 600, 669, 716
- [apps/desktop/src-tauri/src/browser/host/imp/windows_imp/events_sync.rs:181](../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/events_sync.rs#L181) — lines 181
- [apps/desktop/src-tauri/src/browser/native_input.rs:140](../apps/desktop/src-tauri/src/browser/native_input.rs#L140) — lines 140
- [apps/desktop/src-tauri/src/commands/audio.rs:145](../apps/desktop/src-tauri/src/commands/audio.rs#L145) — lines 145, 387, 1058, 1654, 1752
- [apps/desktop/src-tauri/src/commands/audio_lab.rs:210](../apps/desktop/src-tauri/src/commands/audio_lab.rs#L210) — lines 210, 351, 421
- [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:266](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L266) — lines 266, 279
- [apps/desktop/src-tauri/src/commands/browser_cmd/win32_e2e.rs:247](../apps/desktop/src-tauri/src/commands/browser_cmd/win32_e2e.rs#L247) — lines 247, 522
- [apps/desktop/src-tauri/src/commands/captions.rs:162](../apps/desktop/src-tauri/src/commands/captions.rs#L162) — lines 162, 207, 242
- [apps/desktop/src-tauri/src/commands/clipping.rs:170](../apps/desktop/src-tauri/src/commands/clipping.rs#L170) — lines 170
- [apps/desktop/src-tauri/src/commands/clipping_import.rs:41](../apps/desktop/src-tauri/src/commands/clipping_import.rs#L41) — lines 41
- [apps/desktop/src-tauri/src/commands/dispatch.rs:378](../apps/desktop/src-tauri/src/commands/dispatch.rs#L378) — lines 378
- [apps/desktop/src-tauri/src/commands/export.rs:1205](../apps/desktop/src-tauri/src/commands/export.rs#L1205) — lines 1205
- [apps/desktop/src-tauri/src/commands/export_watchdog.rs:82](../apps/desktop/src-tauri/src/commands/export_watchdog.rs#L82) — lines 82
- [apps/desktop/src-tauri/src/commands/mask_intel.rs:90](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L90) — lines 90, 491
- [apps/desktop/src-tauri/src/commands/media.rs:100](../apps/desktop/src-tauri/src/commands/media.rs#L100) — lines 100, 144, 654, 733, 1001, 1164
- [apps/desktop/src-tauri/src/commands/preview.rs:606](../apps/desktop/src-tauri/src/commands/preview.rs#L606) — lines 606, 738
- [apps/desktop/src-tauri/src/commands/preview_stream.rs:59](../apps/desktop/src-tauri/src/commands/preview_stream.rs#L59) — lines 59
- [apps/desktop/src-tauri/src/commands/project.rs:244](../apps/desktop/src-tauri/src/commands/project.rs#L244) — lines 244
- [apps/desktop/src-tauri/src/commands/scopes.rs:31](../apps/desktop/src-tauri/src/commands/scopes.rs#L31) — lines 31
- [apps/desktop/src-tauri/src/commands/source_monitor.rs:109](../apps/desktop/src-tauri/src/commands/source_monitor.rs#L109) — lines 109, 158, 183, 248, 377, 414
- [apps/desktop/src-tauri/src/historical_preview.rs:220](../apps/desktop/src-tauri/src/historical_preview.rs#L220) — lines 220, 297, 323
- [apps/desktop/src-tauri/src/preview_loop/delivery.rs:473](../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L473) — lines 473
- [apps/desktop/src-tauri/src/preview_loop/render.rs:1690](../apps/desktop/src-tauri/src/preview_loop/render.rs#L1690) — lines 1690
- [apps/desktop/src-tauri/src/preview_perf.rs:350](../apps/desktop/src-tauri/src/preview_perf.rs#L350) — lines 350
- [apps/desktop/src-tauri/src/preview_pipeline/tests.rs:1915](../apps/desktop/src-tauri/src/preview_pipeline/tests.rs#L1915) — lines 1915, 2072, 2122, 2130, 2134
- [apps/desktop/src-tauri/src/preview_production_diag.rs:74](../apps/desktop/src-tauri/src/preview_production_diag.rs#L74) — lines 74
- [apps/desktop/src-tauri/src/preview_render/service.rs:294](../apps/desktop/src-tauri/src/preview_render/service.rs#L294) — lines 294
- [apps/desktop/src-tauri/src/preview_render/status.rs:97](../apps/desktop/src-tauri/src/preview_render/status.rs#L97) — lines 97
- [apps/desktop/src-tauri/src/process_lifecycle.rs:526](../apps/desktop/src-tauri/src/process_lifecycle.rs#L526) — lines 526, 543, 559
- [apps/desktop/src-tauri/src/proxy.rs:386](../apps/desktop/src-tauri/src/proxy.rs#L386) — lines 386
- [apps/desktop/src-tauri/src/resource_governor.rs:82](../apps/desktop/src-tauri/src/resource_governor.rs#L82) — lines 82
- [apps/desktop/src-tauri/src/resource_telemetry.rs:172](../apps/desktop/src-tauri/src/resource_telemetry.rs#L172) — lines 172, 222
- [apps/desktop/src-tauri/src/source_monitor.rs:225](../apps/desktop/src-tauri/src/source_monitor.rs#L225) — lines 225
- [apps/desktop/src-tauri/src/startup_probe.rs:182](../apps/desktop/src-tauri/src/startup_probe.rs#L182) — lines 182
- [apps/desktop/src-tauri/src/state/core.rs:794](../apps/desktop/src-tauri/src/state/core.rs#L794) — lines 794
- [apps/desktop/src-tauri/src/state/render_scheduler.rs:182](../apps/desktop/src-tauri/src/state/render_scheduler.rs#L182) — lines 182, 851
- [apps/desktop/src-tauri/src/state/still_acquisition.rs:143](../apps/desktop/src-tauri/src/state/still_acquisition.rs#L143) — lines 143
- [rust/engine/crates/octavius-clipping/src/render.rs:113](../rust/engine/crates/octavius-clipping/src/render.rs#L113) — lines 113, 398
- [rust/engine/crates/octavius-media/src/media_probe.rs:129](../rust/engine/crates/octavius-media/src/media_probe.rs#L129) — lines 129, 136
- [rust/engine/crates/octavius-media/src/media_thumb.rs:55](../rust/engine/crates/octavius-media/src/media_thumb.rs#L55) — lines 55
- [rust/engine/crates/octavius-playback/src/audio_session.rs:3345](../rust/engine/crates/octavius-playback/src/audio_session.rs#L3345) — lines 3345, 3395, 3415, 4776, 8306, 8333, 8612, 8663, 8679, 8878, 8944, 8988, 9014, 9094, 11236, 11718, 11861, 11884, 11976
- [rust/engine/crates/octavius-playback/src/audio_session_probe.rs:275](../rust/engine/crates/octavius-playback/src/audio_session_probe.rs#L275) — lines 275
- [rust/engine/crates/octavius-playback/src/audio_sink.rs:192](../rust/engine/crates/octavius-playback/src/audio_sink.rs#L192) — lines 192
- [rust/engine/crates/octavius-playback/src/audio_trace.rs:126](../rust/engine/crates/octavius-playback/src/audio_trace.rs#L126) — lines 126
- [rust/engine/crates/octavius-playback/src/preparation_identity.rs:244](../rust/engine/crates/octavius-playback/src/preparation_identity.rs#L244) — lines 244
- [rust/engine/crates/octavius-playback/src/source_versions.rs:303](../rust/engine/crates/octavius-playback/src/source_versions.rs#L303) — lines 303, 323
- [rust/engine/crates/octavius-preview-cache/src/queue.rs:700](../rust/engine/crates/octavius-preview-cache/src/queue.rs#L700) — lines 700
- [rust/engine/crates/octavius-preview-cache/src/reader.rs:255](../rust/engine/crates/octavius-preview-cache/src/reader.rs#L255) — lines 255
- [rust/export/crates/audio/src/lib.rs:548](../rust/export/crates/audio/src/lib.rs#L548) — lines 548, 5517
- [rust/export/crates/decoder/src/audio_provider.rs:501](../rust/export/crates/decoder/src/audio_provider.rs#L501) — lines 501, 1329, 1385, 1497, 1524, 1565, 1579
- [rust/export/crates/decoder/src/ffmpeg.rs:124](../rust/export/crates/decoder/src/ffmpeg.rs#L124) — lines 124, 132, 211, 223
- [rust/export/crates/decoder/src/gstreamer_provider.rs:1496](../rust/export/crates/decoder/src/gstreamer_provider.rs#L1496) — lines 1496, 3198, 3288, 3844, 4258
- [rust/export/crates/decoder/src/prefetch.rs:60](../rust/export/crates/decoder/src/prefetch.rs#L60) — lines 60
- [rust/export/crates/decoder/src/streaming/process.rs:361](../rust/export/crates/decoder/src/streaming/process.rs#L361) — lines 361, 402
- [rust/export/crates/decoder/src/streaming/tests.rs:1113](../rust/export/crates/decoder/src/streaming/tests.rs#L1113) — lines 1113
- [rust/export/crates/decoder/src/tests.rs:444](../rust/export/crates/decoder/src/tests.rs#L444) — lines 444, 478, 541, 638
- [rust/export/crates/decoder/src/video_provider.rs:1621](../rust/export/crates/decoder/src/video_provider.rs#L1621) — lines 1621
- [rust/export/crates/evaluation/src/clip_eval/tests.rs:1262](../rust/export/crates/evaluation/src/clip_eval/tests.rs#L1262) — lines 1262
- [rust/export/crates/evaluation/src/interval_index.rs:1367](../rust/export/crates/evaluation/src/interval_index.rs#L1367) — lines 1367
- [rust/export/crates/mask-intel/src/worker.rs:59](../rust/export/crates/mask-intel/src/worker.rs#L59) — lines 59
- [rust/export/crates/mds/src/session.rs:578](../rust/export/crates/mds/src/session.rs#L578) — lines 578
- [rust/export/crates/muxer/src/lib.rs:213](../rust/export/crates/muxer/src/lib.rs#L213) — lines 213, 924, 1209, 1733, 1767, 1910, 1982, 2000
- [rust/export/crates/protocol/src/perf.rs:1902](../rust/export/crates/protocol/src/perf.rs#L1902) — lines 1902, 1912
- [rust/export/crates/protocol/src/resource_pressure.rs:1235](../rust/export/crates/protocol/src/resource_pressure.rs#L1235) — lines 1235
- [rust/export/crates/protocol/src/vram.rs:295](../rust/export/crates/protocol/src/vram.rs#L295) — lines 295
- [rust/export/crates/renderer/src/pipeline.rs:1777](../rust/export/crates/renderer/src/pipeline.rs#L1777) — lines 1777
- [rust/export/crates/renderer/src/types.rs:874](../rust/export/crates/renderer/src/types.rs#L874) — lines 874
- [rust/export/crates/runtime/src/job.rs:46](../rust/export/crates/runtime/src/job.rs#L46) — lines 46
- [rust/export/crates/runtime/src/main.rs:155](../rust/export/crates/runtime/src/main.rs#L155) — lines 155
- [rust/export/crates/runtime/src/server.rs:42](../rust/export/crates/runtime/src/server.rs#L42) — lines 42, 54, 139, 150
- [rust/export/crates/runtime/src/service.rs:118](../rust/export/crates/runtime/src/service.rs#L118) — lines 118
- [rust/export/crates/runtime/src/session.rs:140](../rust/export/crates/runtime/src/session.rs#L140) — lines 140, 157, 202, 234

### Appendix E — Literal event names

Literal names only. Constants, generated event names and plugin events require separate tracing. A reference does not prove a live subscription.

- `octavius://browser-download` — native [apps/desktop/src-tauri/src/browser/runtime/types.rs:31](../apps/desktop/src-tauri/src/browser/runtime/types.rs#L31), [apps/desktop/src-tauri/src/commands/browser_cmd/win32_e2e.rs:618](../apps/desktop/src-tauri/src/commands/browser_cmd/win32_e2e.rs#L618), [apps/desktop/src-tauri/src/commands/browser_cmd/win32_e2e.rs:813](../apps/desktop/src-tauri/src/commands/browser_cmd/win32_e2e.rs#L813); UI no literal found
- `octavius://browser-event` — native [apps/desktop/src-tauri/src/browser/host/imp/windows_imp/shared_core.rs:42](../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/shared_core.rs#L42), [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:89](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L89), [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:150](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L150), [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:218](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L218), [apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs:197](../apps/desktop/src-tauri/src/commands/browser_cmd/research_session.rs#L197); UI [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1016](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1016)
- `octavius://browser-host-state` — native [apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs:622](../apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs#L622), [apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs:661](../apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs#L661), [apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs:703](../apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs#L703), [apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs:750](../apps/desktop/src-tauri/src/browser/chromium_host/lifecycle.rs#L750), [apps/desktop/src-tauri/src/browser/host/imp/windows_imp/events_sync.rs:552](../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/events_sync.rs#L552), [apps/desktop/src-tauri/src/browser/runtime/policy.rs:286](../apps/desktop/src-tauri/src/browser/runtime/policy.rs#L286), [apps/desktop/src-tauri/src/commands/browser_cmd/host.rs:22](../apps/desktop/src-tauri/src/commands/browser_cmd/host.rs#L22); UI [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:164](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L164), [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1033](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1033)
- `octavius://browser-model` — native [apps/desktop/src-tauri/src/commands/browser_cmd/control.rs:199](../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L199); UI no literal found
- `octavius://browser-tab-event` — native [apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs:585](../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs#L585), [apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs:598](../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs#L598), [apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs:611](../apps/desktop/src-tauri/src/browser/host/imp/windows_imp/lifecycle.rs#L611); UI [apps/editor-ui/src/features/browser-agent/browser-agent-client.ts:1048](../apps/editor-ui/src/features/browser-agent/browser-agent-client.ts#L1048)
- `octavius://captions-model-event` — native [apps/desktop/src-tauri/src/commands/captions.rs:59](../apps/desktop/src-tauri/src/commands/captions.rs#L59); UI [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:113](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L113), [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:167](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L167)
- `octavius://captions-progress` — native [apps/desktop/src-tauri/src/commands/captions.rs:60](../apps/desktop/src-tauri/src/commands/captions.rs#L60); UI [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:173](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L173)
- `octavius://clipping-done` — native [apps/desktop/src-tauri/src/commands/clipping.rs:22](../apps/desktop/src-tauri/src/commands/clipping.rs#L22); UI [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:14](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L14)
- `octavius://clipping-progress` — native [apps/desktop/src-tauri/src/commands/clipping_worker.rs:23](../apps/desktop/src-tauri/src/commands/clipping_worker.rs#L23); UI [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:13](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L13)
- `octavius://export-done` — native [apps/desktop/src-tauri/src/commands/export.rs:594](../apps/desktop/src-tauri/src/commands/export.rs#L594), [apps/desktop/src-tauri/src/commands/export.rs:769](../apps/desktop/src-tauri/src/commands/export.rs#L769), [apps/desktop/src-tauri/src/commands/export.rs:874](../apps/desktop/src-tauri/src/commands/export.rs#L874), [apps/desktop/src-tauri/src/commands/export.rs:1470](../apps/desktop/src-tauri/src/commands/export.rs#L1470), [apps/desktop/src-tauri/src/commands/export_watchdog.rs:110](../apps/desktop/src-tauri/src/commands/export_watchdog.rs#L110); UI [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:168](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L168), [apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts:156](../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L156)
- `octavius://export-progress` — native [apps/desktop/src-tauri/src/commands/export.rs:594](../apps/desktop/src-tauri/src/commands/export.rs#L594), [apps/desktop/src-tauri/src/commands/export.rs:745](../apps/desktop/src-tauri/src/commands/export.rs#L745), [apps/desktop/src-tauri/src/commands/export.rs:844](../apps/desktop/src-tauri/src/commands/export.rs#L844), [apps/desktop/src-tauri/src/commands/export.rs:874](../apps/desktop/src-tauri/src/commands/export.rs#L874), [apps/desktop/src-tauri/src/commands/export_watchdog.rs:136](../apps/desktop/src-tauri/src/commands/export_watchdog.rs#L136); UI [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:164](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L164), [apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts:143](../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L143)
- `octavius://mask-track-progress` — native [apps/desktop/src-tauri/src/commands/dispatch.rs:389](../apps/desktop/src-tauri/src/commands/dispatch.rs#L389), [apps/desktop/src-tauri/src/commands/mask_intel.rs:706](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L706); UI [apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts:27](../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L27), [apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts:319](../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-run.ts#L319)
- `octavius://mds-state` — native [apps/desktop/src-tauri/src/mds.rs:317](../apps/desktop/src-tauri/src/mds.rs#L317); UI no literal found
- `octavius://playback-anchor` — native [apps/desktop/src-tauri/src/playback_clock.rs:754](../apps/desktop/src-tauri/src/playback_clock.rs#L754), [apps/desktop/src-tauri/src/tests/preview_pipeline_tests.rs:767](../apps/desktop/src-tauri/src/tests/preview_pipeline_tests.rs#L767); UI [apps/editor-ui/src/features/editor/player/native-playhead-anchor.ts:17](../apps/editor-ui/src/features/editor/player/native-playhead-anchor.ts#L17), [apps/editor-ui/src/features/editor/player/native-transport.ts:54](../apps/editor-ui/src/features/editor/player/native-transport.ts#L54)
- `octavius://playback-ended` — native [apps/desktop/src-tauri/src/playback_clock.rs:779](../apps/desktop/src-tauri/src/playback_clock.rs#L779); UI no literal found
- `octavius://playback-tick` — native [apps/desktop/src-tauri/src/playback_clock.rs:343](../apps/desktop/src-tauri/src/playback_clock.rs#L343), [apps/desktop/src-tauri/src/playback_clock.rs:820](../apps/desktop/src-tauri/src/playback_clock.rs#L820); UI [apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts:88](../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L88), [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:171](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L171), [apps/editor-ui/src/features/editor/player/native-playhead-anchor.ts:8](../apps/editor-ui/src/features/editor/player/native-playhead-anchor.ts#L8), [apps/editor-ui/src/features/editor/player/native-playhead-anchor.ts:29](../apps/editor-ui/src/features/editor/player/native-playhead-anchor.ts#L29), [apps/editor-ui/src/features/editor/player/native-transport.ts:4](../apps/editor-ui/src/features/editor/player/native-transport.ts#L4), [apps/editor-ui/src/features/editor/player/native-transport.ts:46](../apps/editor-ui/src/features/editor/player/native-transport.ts#L46)
- `octavius://preview-frame` — native [apps/desktop/src-tauri/src/commands/preview.rs:926](../apps/desktop/src-tauri/src/commands/preview.rs#L926), [apps/desktop/src-tauri/src/preview_identity.rs:103](../apps/desktop/src-tauri/src/preview_identity.rs#L103), [apps/desktop/src-tauri/src/preview_loop.rs:33](../apps/desktop/src-tauri/src/preview_loop.rs#L33); UI [apps/editor-ui/src/features/editor/player/native-preview-driver.ts:6](../apps/editor-ui/src/features/editor/player/native-preview-driver.ts#L6), [apps/editor-ui/src/features/editor/player/native-preview-scrub.ts:8](../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts#L8), [apps/editor-ui/src/features/editor/player/native-preview.ts:4](../apps/editor-ui/src/features/editor/player/native-preview.ts#L4), [apps/editor-ui/src/features/editor/player/native-preview.ts:16](../apps/editor-ui/src/features/editor/player/native-preview.ts#L16), [apps/editor-ui/src/features/editor/player/native-preview.ts:132](../apps/editor-ui/src/features/editor/player/native-preview.ts#L132), [apps/editor-ui/src/features/editor/player/native-preview.ts:139](../apps/editor-ui/src/features/editor/player/native-preview.ts#L139), [apps/editor-ui/src/features/editor/player/native-preview.ts:597](../apps/editor-ui/src/features/editor/player/native-preview.ts#L597), [apps/editor-ui/src/features/editor/player/preview-context.ts:10](../apps/editor-ui/src/features/editor/player/preview-context.ts#L10)
- `octavius://preview-mask-pointer` — native [apps/desktop/src-tauri/src/preview_surface/interaction.rs:107](../apps/desktop/src-tauri/src/preview_surface/interaction.rs#L107); UI [apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx:81](../apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx#L81)
- `octavius://preview-render-status` — native [apps/desktop/src-tauri/src/preview_render/commands.rs:81](../apps/desktop/src-tauri/src/preview_render/commands.rs#L81), [apps/desktop/src-tauri/src/preview_render/status.rs:20](../apps/desktop/src-tauri/src/preview_render/status.rs#L20); UI [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts:11](../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L11), [apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts:38](../apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts#L38), [apps/editor-ui/src/features/editor/hooks/use-preview-render-status.ts:8](../apps/editor-ui/src/features/editor/hooks/use-preview-render-status.ts#L8), [apps/editor-ui/src/features/editor/timeline/preview-render-bar.tsx:11](../apps/editor-ui/src/features/editor/timeline/preview-render-bar.tsx#L11)
- `octavius://preview-surface-state` — native [apps/desktop/src-tauri/src/preview_surface/mod.rs:26](../apps/desktop/src-tauri/src/preview_surface/mod.rs#L26); UI [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:10](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L10), [apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts:30](../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L30)
- `octavius://project-changed` — native [apps/desktop/src-tauri/src/commands/dispatch.rs:218](../apps/desktop/src-tauri/src/commands/dispatch.rs#L218), [apps/desktop/src-tauri/src/commands/dispatch.rs:528](../apps/desktop/src-tauri/src/commands/dispatch.rs#L528), [apps/desktop/src-tauri/src/commands/dispatch.rs:610](../apps/desktop/src-tauri/src/commands/dispatch.rs#L610), [apps/desktop/src-tauri/src/models.rs:201](../apps/desktop/src-tauri/src/models.rs#L201), [apps/desktop/src-tauri/src/models.rs:238](../apps/desktop/src-tauri/src/models.rs#L238), [apps/desktop/src-tauri/src/models.rs:252](../apps/desktop/src-tauri/src/models.rs#L252); UI [apps/editor-ui/src/features/editor/bridge/native-history-state.ts:7](../apps/editor-ui/src/features/editor/bridge/native-history-state.ts#L7), [apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts:158](../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts#L158), [apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts:187](../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L187), [apps/editor-ui/src/features/editor/player/native-audio-driver.ts:17](../apps/editor-ui/src/features/editor/player/native-audio-driver.ts#L17)
- `octavius://vcs-changed` — native [apps/desktop/src-tauri/src/commands/vcs.rs:232](../apps/desktop/src-tauri/src/commands/vcs.rs#L232), [apps/desktop/src-tauri/src/commands/vcs.rs:321](../apps/desktop/src-tauri/src/commands/vcs.rs#L321), [apps/desktop/src-tauri/src/commands/vcs.rs:325](../apps/desktop/src-tauri/src/commands/vcs.rs#L325), [apps/desktop/src-tauri/src/commands/vcs.rs:344](../apps/desktop/src-tauri/src/commands/vcs.rs#L344), [apps/desktop/src-tauri/src/commands/vcs.rs:365](../apps/desktop/src-tauri/src/commands/vcs.rs#L365), [apps/desktop/src-tauri/src/commands/vcs.rs:480](../apps/desktop/src-tauri/src/commands/vcs.rs#L480), [apps/desktop/src-tauri/src/commands/vcs.rs:512](../apps/desktop/src-tauri/src/commands/vcs.rs#L512), [apps/desktop/src-tauri/src/commands/vcs.rs:527](../apps/desktop/src-tauri/src/commands/vcs.rs#L527), [apps/desktop/src-tauri/src/commands/vcs.rs:548](../apps/desktop/src-tauri/src/commands/vcs.rs#L548), [apps/desktop/src-tauri/src/commands/vcs.rs:599](../apps/desktop/src-tauri/src/commands/vcs.rs#L599), [apps/desktop/src-tauri/src/commands/vcs.rs:780](../apps/desktop/src-tauri/src/commands/vcs.rs#L780), [apps/desktop/src-tauri/src/commands/vcs.rs:789](../apps/desktop/src-tauri/src/commands/vcs.rs#L789), [apps/desktop/src-tauri/src/commands/vcs.rs:931](../apps/desktop/src-tauri/src/commands/vcs.rs#L931), [apps/desktop/src-tauri/src/commands/vcs.rs:944](../apps/desktop/src-tauri/src/commands/vcs.rs#L944), [apps/desktop/src-tauri/src/commands/vcs.rs:997](../apps/desktop/src-tauri/src/commands/vcs.rs#L997), [apps/desktop/src-tauri/src/commands/vcs.rs:1023](../apps/desktop/src-tauri/src/commands/vcs.rs#L1023); UI [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:12](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L12)

End of source indexes. Runtime profiling, resolved feature graphs and exhaustive semantic ownership remain unverified.

### Appendix F — IPC named-type navigation

Named Rust types appearing in the command signatures are indexed below. Multiple definitions require module resolution. Serde attributes and nested types at the declaration determine the wire schema. Primitive, library and injected types are omitted. Dynamic JSON values require separate variant-level tracing.

- `AcquisitionReport` — [apps/desktop/src-tauri/src/browser/research_acquisition.rs:453](../apps/desktop/src-tauri/src/browser/research_acquisition.rs#L453)
- `AiStatus` — [apps/desktop/src-tauri/src/ai/credentials.rs:33](../apps/desktop/src-tauri/src/ai/credentials.rs#L33)
- `AnalysisOptions` — [rust/export/crates/audio/src/analysis/mod.rs:140](../rust/export/crates/audio/src/analysis/mod.rs#L140)
- `AnalysisReport` — [rust/export/crates/audio/src/analysis/mod.rs:254](../rust/export/crates/audio/src/analysis/mod.rs#L254)
- `AppState` — [apps/desktop/src-tauri/src/state/core.rs:54](../apps/desktop/src-tauri/src/state/core.rs#L54), [rust/engine/crates/octavius-app/src/app_state.rs:136](../rust/engine/crates/octavius-app/src/app_state.rs#L136)
- `AudioOutputDeviceView` — [apps/desktop/src-tauri/src/commands/audio_output.rs:56](../apps/desktop/src-tauri/src/commands/audio_output.rs#L56)
- `AudioSessionInfo` — [apps/desktop/src-tauri/src/commands/audio.rs:280](../apps/desktop/src-tauri/src/commands/audio.rs#L280)
- `AudioSourceReport` — [apps/desktop/src-tauri/src/commands/audio.rs:924](../apps/desktop/src-tauri/src/commands/audio.rs#L924)
- `BlobFinishStatus` — [apps/desktop/src-tauri/src/models.rs:138](../apps/desktop/src-tauri/src/models.rs#L138)
- `BlockingTransactionSummary` — [rust/engine/crates/octavius-vcs/src/lib.rs:99](../rust/engine/crates/octavius-vcs/src/lib.rs#L99)
- `BranchRef` — [rust/engine/crates/octavius-vcs/src/objects.rs:283](../rust/engine/crates/octavius-vcs/src/objects.rs#L283)
- `BrowserStatus` — [apps/desktop/src-tauri/src/browser/runtime/types.rs:65](../apps/desktop/src-tauri/src/browser/runtime/types.rs#L65)
- `CacheStats` — [apps/desktop/src-tauri/src/commands/cache.rs:16](../apps/desktop/src-tauri/src/commands/cache.rs#L16), [rust/export/crates/mask-intel/src/cache.rs:56](../rust/export/crates/mask-intel/src/cache.rs#L56)
- `CapabilitiesSnapshot` — [rust/export/crates/muxer/src/capabilities.rs:104](../rust/export/crates/muxer/src/capabilities.rs#L104)
- `Caption` — [rust/engine/crates/octavius-core/src/caption_plan.rs:46](../rust/engine/crates/octavius-core/src/caption_plan.rs#L46)
- `CaptionPlanRequest` — [rust/engine/crates/octavius-core/src/caption_plan.rs:28](../rust/engine/crates/octavius-core/src/caption_plan.rs#L28)
- `Channel` — [rust/engine/crates/craft-audio/src/aac/sbr/mod.rs:120](../rust/engine/crates/craft-audio/src/aac/sbr/mod.rs#L120), [rust/engine/crates/craft-audio/src/ac3/encoder/bitstream.rs:127](../rust/engine/crates/craft-audio/src/ac3/encoder/bitstream.rs#L127), [rust/engine/crates/craft-audio/src/opus/decode/silk/mod.rs:59](../rust/engine/crates/craft-audio/src/opus/decode/silk/mod.rs#L59), [rust/engine/crates/craft-audio/src/opus/encoder/silk/mod.rs:175](../rust/engine/crates/craft-audio/src/opus/encoder/silk/mod.rs#L175), [rust/engine/crates/soundcraft-dsp/src/plugins/freq_shifter.rs:168](../rust/engine/crates/soundcraft-dsp/src/plugins/freq_shifter.rs#L168)
- `Clip` — [rust/engine/crates/octavius-core/src/model.rs:113](../rust/engine/crates/octavius-core/src/model.rs#L113), [rust/export/crates/snapshot/src/project_state.rs:45](../rust/export/crates/snapshot/src/project_state.rs#L45)
- `ClipPreview` — [rust/engine/crates/octavius-playback/src/audio_session.rs:5598](../rust/engine/crates/octavius-playback/src/audio_session.rs#L5598)
- `ClipSetDto` — [apps/desktop/src-tauri/src/commands/clipping_dto.rs:134](../apps/desktop/src-tauri/src/commands/clipping_dto.rs#L134)
- `ClippingImportResult` — [apps/desktop/src-tauri/src/commands/clipping_dto.rs:150](../apps/desktop/src-tauri/src/commands/clipping_dto.rs#L150)
- `ClippingStartResult` — [apps/desktop/src-tauri/src/commands/clipping_dto.rs:11](../apps/desktop/src-tauri/src/commands/clipping_dto.rs#L11)
- `ClippingStatusDto` — [apps/desktop/src-tauri/src/commands/clipping_dto.rs:18](../apps/desktop/src-tauri/src/commands/clipping_dto.rs#L18)
- `CombineResponse` — [apps/desktop/src-tauri/src/commands/vcs.rs:43](../apps/desktop/src-tauri/src/commands/vcs.rs#L43)
- `CommandErrorEnvelope` — [apps/desktop/src-tauri/src/error_envelope.rs:24](../apps/desktop/src-tauri/src/error_envelope.rs#L24)
- `CommitSummary` — [rust/engine/crates/octavius-vcs/src/objects.rs:257](../rust/engine/crates/octavius-vcs/src/objects.rs#L257)
- `ConflictResolutionMap` — [rust/engine/crates/octavius-vcs/src/merge/mod.rs:44](../rust/engine/crates/octavius-vcs/src/merge/mod.rs#L44)
- `ConnectionTest` — [apps/desktop/src-tauri/src/ai/gateway/types.rs:53](../apps/desktop/src-tauri/src/ai/gateway/types.rs#L53)
- `DagIndexEntry` — [rust/engine/crates/octavius-vcs/src/dag_index.rs:28](../rust/engine/crates/octavius-vcs/src/dag_index.rs#L28)
- `DropMediaResult` — [apps/desktop/src-tauri/src/models.rs:170](../apps/desktop/src-tauri/src/models.rs#L170)
- `EvaluatedSceneView` — [apps/desktop/src-tauri/src/commands/preview.rs:90](../apps/desktop/src-tauri/src/commands/preview.rs#L90)
- `ExpandReport` — [apps/desktop/src-tauri/src/browser/research_expand.rs:68](../apps/desktop/src-tauri/src/browser/research_expand.rs#L68)
- `ExportConfiguration` — [rust/export/crates/protocol/src/export_config.rs:132](../rust/export/crates/protocol/src/export_config.rs#L132)
- `ExportJob` — [rust/engine/crates/octavius-app/src/export_manager.rs:41](../rust/engine/crates/octavius-app/src/export_manager.rs#L41)
- `FencedDispatchResponse` — [apps/desktop/src-tauri/src/commands/dispatch.rs:881](../apps/desktop/src-tauri/src/commands/dispatch.rs#L881)
- `FileImportRequest` — [rust/engine/crates/octavius-core/src/caption_file_plan.rs:22](../rust/engine/crates/octavius-core/src/caption_file_plan.rs#L22)
- `FrontendTiming` — [apps/desktop/src-tauri/src/preview_production_diag.rs:12](../apps/desktop/src-tauri/src/preview_production_diag.rs#L12)
- `FulfillmentVerdict` — [apps/desktop/src-tauri/src/browser/research_fulfillment.rs:116](../apps/desktop/src-tauri/src/browser/research_fulfillment.rs#L116)
- `GatewayEvent` — [apps/desktop/src-tauri/src/ai/streaming.rs:12](../apps/desktop/src-tauri/src/ai/streaming.rs#L12)
- `GcReport` — [rust/engine/crates/octavius-media/src/blob_registry.rs:271](../rust/engine/crates/octavius-media/src/blob_registry.rs#L271), [rust/engine/crates/octavius-vcs/src/maintenance/gc.rs:32](../rust/engine/crates/octavius-vcs/src/maintenance/gc.rs#L32)
- `GenerateResult` — [apps/desktop/src-tauri/src/commands/captions_dto.rs:71](../apps/desktop/src-tauri/src/commands/captions_dto.rs#L71)
- `GeometryProof` — [apps/desktop/src-tauri/src/browser/region.rs:465](../apps/desktop/src-tauri/src/browser/region.rs#L465), [apps/desktop/src-tauri/src/preview_surface/win32.rs:282](../apps/desktop/src-tauri/src/preview_surface/win32.rs#L282)
- `GraphView` — [rust/engine/crates/octavius-vcs/src/dag.rs:45](../rust/engine/crates/octavius-vcs/src/dag.rs#L45)
- `HistoricalPreviewFrameAck` — [apps/desktop/src-tauri/src/historical_preview.rs:58](../apps/desktop/src-tauri/src/historical_preview.rs#L58)
- `HostSessionInfo` — [apps/desktop/src-tauri/src/browser/host/types.rs:476](../apps/desktop/src-tauri/src/browser/host/types.rs#L476)
- `ImportResult` — [apps/desktop/src-tauri/src/models.rs:78](../apps/desktop/src-tauri/src/models.rs#L78)
- `IntegrityReport` — [rust/engine/crates/octavius-vcs/src/maintenance/integrity.rs:10](../rust/engine/crates/octavius-vcs/src/maintenance/integrity.rs#L10)
- `LlmRequest` — [apps/desktop/src-tauri/src/ai/gateway/types.rs:6](../apps/desktop/src-tauri/src/ai/gateway/types.rs#L6)
- `LlmResponse` — [apps/desktop/src-tauri/src/ai/gateway/types.rs:46](../apps/desktop/src-tauri/src/ai/gateway/types.rs#L46)
- `ManifestVerificationReport` — [rust/engine/crates/octavius-vcs/src/operations/render_manifest.rs:152](../rust/engine/crates/octavius-vcs/src/operations/render_manifest.rs#L152)
- `MatteRefineInput` — [apps/desktop/src-tauri/src/commands/mask_intel.rs:295](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L295)
- `MatteStageBegin` — [apps/desktop/src-tauri/src/commands/mattes.rs:44](../apps/desktop/src-tauri/src/commands/mattes.rs#L44)
- `MatteStageFinished` — [apps/desktop/src-tauri/src/commands/mattes.rs:52](../apps/desktop/src-tauri/src/commands/mattes.rs#L52)
- `MediaRowView` — [apps/desktop/src-tauri/src/models.rs:182](../apps/desktop/src-tauri/src/models.rs#L182)
- `MediaSearchResponse` — [apps/desktop/src-tauri/src/media_search.rs:64](../apps/desktop/src-tauri/src/media_search.rs#L64)
- `MilestoneRef` — [rust/engine/crates/octavius-vcs/src/objects.rs:295](../rust/engine/crates/octavius-vcs/src/objects.rs#L295)
- `NativeScopeData` — [apps/desktop/src-tauri/src/commands/scopes.rs:15](../apps/desktop/src-tauri/src/commands/scopes.rs#L15)
- `NativeWindowState` — [apps/desktop/src-tauri/src/browser/chromium_host/types.rs:6](../apps/desktop/src-tauri/src/browser/chromium_host/types.rs#L6)
- `OcclusionRect` — [apps/desktop/src-tauri/src/preview_surface/mod.rs:29](../apps/desktop/src-tauri/src/preview_surface/mod.rs#L29)
- `PageModel` — [apps/desktop/src-tauri/src/browser/perception/model.rs:434](../apps/desktop/src-tauri/src/browser/perception/model.rs#L434)
- `Phase` — [rust/engine/crates/octavius-clipping/src/types.rs:247](../rust/engine/crates/octavius-clipping/src/types.rs#L247)
- `PlaybackTransport` — [apps/desktop/src-tauri/src/models.rs:266](../apps/desktop/src-tauri/src/models.rs#L266)
- `PrepReadiness` — [rust/engine/crates/octavius-playback/src/audio_session.rs:323](../rust/engine/crates/octavius-playback/src/audio_session.rs#L323)
- `PreparedAudioLabResult` — [apps/desktop/src-tauri/src/commands/audio_lab.rs:401](../apps/desktop/src-tauri/src/commands/audio_lab.rs#L401)
- `PreparedRelinkResult` — [apps/desktop/src-tauri/src/commands/media.rs:719](../apps/desktop/src-tauri/src/commands/media.rs#L719)
- `PreviewConfig` — [apps/desktop/src-tauri/src/models.rs:355](../apps/desktop/src-tauri/src/models.rs#L355)
- `PreviewConfigResponse` — [apps/desktop/src-tauri/src/commands/preview.rs:765](../apps/desktop/src-tauri/src/commands/preview.rs#L765)
- `PreviewDiagnosticsView` — [apps/desktop/src-tauri/src/commands/preview.rs:19](../apps/desktop/src-tauri/src/commands/preview.rs#L19)
- `PreviewReadbackView` — [apps/desktop/src-tauri/src/commands/preview.rs:312](../apps/desktop/src-tauri/src/commands/preview.rs#L312)
- `PreviewRenderStatusWire` — [apps/desktop/src-tauri/src/preview_render/commands.rs:152](../apps/desktop/src-tauri/src/preview_render/commands.rs#L152)
- `PreviewStreamBinding` — [apps/desktop/src-tauri/src/preview_identity.rs:105](../apps/desktop/src-tauri/src/preview_identity.rs#L105)
- `PreviewSurfaceStatus` — [apps/desktop/src-tauri/src/preview_surface/mod.rs:196](../apps/desktop/src-tauri/src/preview_surface/mod.rs#L196)
- `ProbeReport` — [apps/desktop/src-tauri/src/ai/gateway/types.rs:154](../apps/desktop/src-tauri/src/ai/gateway/types.rs#L154)
- `ProbeResult` — [apps/desktop/src-tauri/src/models.rs:32](../apps/desktop/src-tauri/src/models.rs#L32)
- `ProjectEnvelope` — [rust/engine/crates/octavius-app/src/dispatch_fenced.rs:31](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs#L31)
- `ProjectIo` — [apps/desktop/src-tauri/src/models.rs:70](../apps/desktop/src-tauri/src/models.rs#L70)
- `ProjectIoBeginResponse` — [apps/desktop/src-tauri/src/state/project_io_caps.rs:63](../apps/desktop/src-tauri/src/state/project_io_caps.rs#L63)
- `PromptInput` — [apps/desktop/src-tauri/src/commands/mask_intel.rs:36](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L36)
- `ReceiptLookup` — [rust/engine/crates/octavius-app/src/dispatch_fenced.rs:77](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs#L77)
- `RecoveryCandidate` — [rust/engine/crates/octavius-format/src/recovery.rs:38](../rust/engine/crates/octavius-format/src/recovery.rs#L38)
- `RegionPlan` — [apps/desktop/src-tauri/src/browser/region.rs:189](../apps/desktop/src-tauri/src/browser/region.rs#L189)
- `RenderManifest` — [rust/engine/crates/octavius-vcs/src/operations/render_manifest.rs:52](../rust/engine/crates/octavius-vcs/src/operations/render_manifest.rs#L52)
- `RenderedFrameView` — [apps/desktop/src-tauri/src/commands/preview.rs:282](../apps/desktop/src-tauri/src/commands/preview.rs#L282)
- `ResearchStartReport` — [apps/desktop/src-tauri/src/browser/research_start.rs:83](../apps/desktop/src-tauri/src/browser/research_start.rs#L83)
- `Result` — [rust/engine/crates/craft-audio/src/flac_decode.rs:33](../rust/engine/crates/craft-audio/src/flac_decode.rs#L33), [rust/engine/crates/craft-audio/src/lib.rs:258](../rust/engine/crates/craft-audio/src/lib.rs#L258), [rust/engine/crates/craft-audio/src/peak_file.rs:116](../rust/engine/crates/craft-audio/src/peak_file.rs#L116), [rust/engine/crates/craft-audio/src/s302m.rs:36](../rust/engine/crates/craft-audio/src/s302m.rs#L36), [rust/engine/crates/craft-audio/src/aac/mod.rs:113](../rust/engine/crates/craft-audio/src/aac/mod.rs#L113), [rust/engine/crates/craft-audio/src/ac3/mod.rs:61](../rust/engine/crates/craft-audio/src/ac3/mod.rs#L61), [rust/engine/crates/craft-audio/src/adpcm/mod.rs:38](../rust/engine/crates/craft-audio/src/adpcm/mod.rs#L38), [rust/engine/crates/craft-audio/src/alac/mod.rs:167](../rust/engine/crates/craft-audio/src/alac/mod.rs#L167), [rust/engine/crates/craft-audio/src/mp3/encoder.rs:35](../rust/engine/crates/craft-audio/src/mp3/encoder.rs#L35), [rust/engine/crates/craft-audio/src/mpa/mod.rs:61](../rust/engine/crates/craft-audio/src/mpa/mod.rs#L61), [rust/engine/crates/craft-audio/src/opus/decode/mod.rs:47](../rust/engine/crates/craft-audio/src/opus/decode/mod.rs#L47), [rust/engine/crates/craft-audio/src/vorbis/decoder/mod.rs:53](../rust/engine/crates/craft-audio/src/vorbis/decoder/mod.rs#L53), [rust/engine/crates/craft-audio/src/vorbis/encoder/mod.rs:57](../rust/engine/crates/craft-audio/src/vorbis/encoder/mod.rs#L57), [rust/engine/crates/craft-media/src/bitstream.rs:33](../rust/engine/crates/craft-media/src/bitstream.rs#L33), [rust/engine/crates/craft-media/src/avi/mod.rs:76](../rust/engine/crates/craft-media/src/avi/mod.rs#L76), [rust/engine/crates/craft-media/src/bink/mod.rs:76](../rust/engine/crates/craft-media/src/bink/mod.rs#L76), [rust/engine/crates/craft-media/src/isobmff/error.rs:36](../rust/engine/crates/craft-media/src/isobmff/error.rs#L36), [rust/engine/crates/craft-media/src/matroska/error.rs:53](../rust/engine/crates/craft-media/src/matroska/error.rs#L53), [rust/engine/crates/craft-media/src/mpegts/mod.rs:79](../rust/engine/crates/craft-media/src/mpegts/mod.rs#L79), [rust/engine/crates/craft-media/src/mxf/mod.rs:97](../rust/engine/crates/craft-media/src/mxf/mod.rs#L97), [rust/engine/crates/craft-media/src/ogg/mod.rs:76](../rust/engine/crates/craft-media/src/ogg/mod.rs#L76), [rust/engine/crates/craft-media/src/vmd/mod.rs:79](../rust/engine/crates/craft-media/src/vmd/mod.rs#L79), [rust/engine/crates/craft-media/src/mpegts/mux/mod.rs:152](../rust/engine/crates/craft-media/src/mpegts/mux/mod.rs#L152), [rust/engine/crates/octavius-clipping/src/errors.rs:26](../rust/engine/crates/octavius-clipping/src/errors.rs#L26)
- `ResumeReport` — [apps/desktop/src-tauri/src/browser/research_resume.rs:40](../apps/desktop/src-tauri/src/browser/research_resume.rs#L40)
- `RevisionFence` — [rust/engine/crates/octavius-app/src/dispatch_fenced.rs:24](../rust/engine/crates/octavius-app/src/dispatch_fenced.rs#L24)
- `RippleScope` — [rust/engine/crates/octavius-core/src/commands.rs:57](../rust/engine/crates/octavius-core/src/commands.rs#L57)
- `RuntimeStatus` — [apps/desktop/src-tauri/src/models.rs:62](../apps/desktop/src-tauri/src/models.rs#L62), [rust/export/crates/protocol/src/messages.rs:43](../rust/export/crates/protocol/src/messages.rs#L43)
- `SaveVersionResponse` — [apps/desktop/src-tauri/src/commands/vcs.rs:35](../apps/desktop/src-tauri/src/commands/vcs.rs#L35)
- `SegmentFrameResponse` — [apps/desktop/src-tauri/src/commands/mask_intel.rs:44](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L44)
- `SemanticDiffReport` — [rust/engine/crates/octavius-vcs/src/diff/types.rs:144](../rust/engine/crates/octavius-vcs/src/diff/types.rs#L144)
- `SessionTap` — [rust/engine/crates/octavius-playback/src/audio_session.rs:5548](../rust/engine/crates/octavius-playback/src/audio_session.rs#L5548)
- `SnapEvaluateOut` — [apps/desktop/src-tauri/src/commands/snap.rs:81](../apps/desktop/src-tauri/src/commands/snap.rs#L81)
- `SourceClockSnapshot` — [apps/desktop/src-tauri/src/commands/source_monitor_dto.rs:24](../apps/desktop/src-tauri/src/commands/source_monitor_dto.rs#L24)
- `SourceOpenResult` — [apps/desktop/src-tauri/src/commands/source_monitor_dto.rs:34](../apps/desktop/src-tauri/src/commands/source_monitor_dto.rs#L34)
- `State` — [apps/desktop/src-tauri/src/resource_telemetry.rs:112](../apps/desktop/src-tauri/src/resource_telemetry.rs#L112), [apps/desktop/src-tauri/src/state/still_acquisition.rs:87](../apps/desktop/src-tauri/src/state/still_acquisition.rs#L87), [rust/engine/crates/craft-audio/src/adpcm/ima.rs:16](../rust/engine/crates/craft-audio/src/adpcm/ima.rs#L16), [rust/engine/crates/craft-audio/src/adpcm/ms.rs:23](../rust/engine/crates/craft-audio/src/adpcm/ms.rs#L23), [rust/engine/crates/craft-audio/src/adpcm/swf.rs:29](../rust/engine/crates/craft-audio/src/adpcm/swf.rs#L29), [rust/engine/crates/craft-audio/src/adpcm/yamaha.rs:15](../rust/engine/crates/craft-audio/src/adpcm/yamaha.rs#L15), [rust/engine/crates/craft-media/src/mpegts/mux/mod.rs:541](../rust/engine/crates/craft-media/src/mpegts/mux/mod.rs#L541), [rust/export/crates/protocol/src/vram.rs:67](../rust/export/crates/protocol/src/vram.rs#L67)
- `StoreSelectionMatteInput` — [apps/desktop/src-tauri/src/commands/mask_intel.rs:65](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L65)
- `StoredSelectionMatte` — [apps/desktop/src-tauri/src/commands/mask_intel.rs:77](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L77)
- `StreamStats` — [apps/desktop/src-tauri/src/ai/gateway/stream_stats.rs:6](../apps/desktop/src-tauri/src/ai/gateway/stream_stats.rs#L6), [rust/engine/crates/octavius-playback/src/audio_session.rs:2449](../rust/engine/crates/octavius-playback/src/audio_session.rs#L2449)
- `SurfaceOverlay` — [rust/export/crates/gpu/src/surface/overlay.rs:31](../rust/export/crates/gpu/src/surface/overlay.rs#L31)
- `SurfacePlacement` — [apps/desktop/src-tauri/src/browser/host/types.rs:428](../apps/desktop/src-tauri/src/browser/host/types.rs#L428)
- `TaskReport` — [apps/desktop/src-tauri/src/browser/research_session.rs:788](../apps/desktop/src-tauri/src/browser/research_session.rs#L788)
- `TimeRange` — [rust/engine/crates/octavius-core/src/model.rs:180](../rust/engine/crates/octavius-core/src/model.rs#L180), [rust/export/crates/protocol/src/snapshot.rs:226](../rust/export/crates/protocol/src/snapshot.rs#L226)
- `TrackSequenceInput` — [apps/desktop/src-tauri/src/commands/mask_intel.rs:332](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L332)
- `TrackSequenceResponse` — [apps/desktop/src-tauri/src/commands/mask_intel.rs:345](../apps/desktop/src-tauri/src/commands/mask_intel.rs#L345)
- `TrackTap` — [rust/engine/crates/octavius-playback/src/audio_session.rs:5577](../rust/engine/crates/octavius-playback/src/audio_session.rs#L5577)
- `UndoRedoState` — [apps/desktop/src-tauri/src/models.rs:196](../apps/desktop/src-tauri/src/models.rs#L196)
- `VcsCommandError` — [apps/desktop/src-tauri/src/commands/vcs.rs:696](../apps/desktop/src-tauri/src/commands/vcs.rs#L696)
- `VcsDeltaResponse` — [apps/desktop/src-tauri/src/commands/vcs.rs:754](../apps/desktop/src-tauri/src/commands/vcs.rs#L754)
- `VcsStateReport` — [apps/desktop/src-tauri/src/commands/vcs.rs:25](../apps/desktop/src-tauri/src/commands/vcs.rs#L25)
- `VerifyDependenciesRequest` — [apps/desktop/src-tauri/src/commands/vcs.rs:862](../apps/desktop/src-tauri/src/commands/vcs.rs#L862)
- `Versions` — [apps/desktop/src-tauri/src/models.rs:10](../apps/desktop/src-tauri/src/models.rs#L10)
- `WaveformPeaksView` — [apps/desktop/src-tauri/src/commands/audio.rs:953](../apps/desktop/src-tauri/src/commands/audio.rs#L953)
- `WaveformPrepareView` — [apps/desktop/src-tauri/src/commands/audio.rs:980](../apps/desktop/src-tauri/src/commands/audio.rs#L980)
- `WebSearchReport` — [apps/desktop/src-tauri/src/browser/search.rs:36](../apps/desktop/src-tauri/src/browser/search.rs#L36)

### Appendix G — React composition source index

File-level JSX tags and locally resolved imports are shown as candidate composition edges. Conditional branches, aliases, dynamic imports, HOCs and portals require manual tracing. A tag appearing in a file does not establish a mounted component.

- [apps/editor-ui/src/app/edit/[...id]/page.tsx:1](../apps/editor-ui/src/app/edit/[...id]/page.tsx#L1) — EditorLoader → [apps/editor-ui/src/components/editor-loader.tsx:1](../apps/editor-ui/src/components/editor-loader.tsx#L1)
- [apps/editor-ui/src/app/edit/page.tsx:1](../apps/editor-ui/src/app/edit/page.tsx#L1) — EditorLoader → [apps/editor-ui/src/components/editor-loader.tsx:1](../apps/editor-ui/src/components/editor-loader.tsx#L1)
- [apps/editor-ui/src/app/export/page.tsx:1](../apps/editor-ui/src/app/export/page.tsx#L1) — BottomBar → [apps/editor-ui/src/features/editor/export-workspace/bottom-bar.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/bottom-bar.tsx#L1); ExportHeader → [apps/editor-ui/src/features/editor/export-workspace/header.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/header.tsx#L1); PreviewPanel → [apps/editor-ui/src/features/editor/export-workspace/preview-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/preview-panel.tsx#L1); PresetsPanel → [apps/editor-ui/src/features/editor/export-workspace/presets-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/presets-panel.tsx#L1); QueuePanel → [apps/editor-ui/src/features/editor/export-workspace/queue-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/queue-panel.tsx#L1); SettingsPanel → [apps/editor-ui/src/features/editor/export-workspace/settings-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/settings-panel.tsx#L1)
- [apps/editor-ui/src/app/layout.tsx:1](../apps/editor-ui/src/app/layout.tsx#L1) — Toaster → [apps/editor-ui/src/components/ui/sonner.tsx:1](../apps/editor-ui/src/components/ui/sonner.tsx#L1); QueryProvider → [apps/editor-ui/src/components/query-provider.tsx:1](../apps/editor-ui/src/components/query-provider.tsx#L1); ThemeProvider → [apps/editor-ui/src/components/theme-provider.tsx:1](../apps/editor-ui/src/components/theme-provider.tsx#L1)
- [apps/editor-ui/src/app/page.tsx:1](../apps/editor-ui/src/app/page.tsx#L1) — LoadingScreen → [apps/editor-ui/src/components/loading-screen.tsx:1](../apps/editor-ui/src/components/loading-screen.tsx#L1)
- [apps/editor-ui/src/components/color-picker/color-control.tsx:1](../apps/editor-ui/src/components/color-picker/color-control.tsx#L1) — Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/color-picker/popover.tsx:1](../apps/editor-ui/src/components/color-picker/popover.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1)
- [apps/editor-ui/src/components/color-picker/color-panel/alpha.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/alpha.tsx#L1) — TPropsCompAlpha → [apps/editor-ui/src/components/color-picker/color-panel/types.ts:1](../apps/editor-ui/src/components/color-picker/color-panel/types.ts#L1)
- [apps/editor-ui/src/components/color-picker/color-panel/board.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/board.tsx#L1) — TPropsComp → [apps/editor-ui/src/components/color-picker/color-panel/types.ts:1](../apps/editor-ui/src/components/color-picker/color-panel/types.ts#L1)
- [apps/editor-ui/src/components/color-picker/color-panel/index.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/index.tsx#L1) — Board → [apps/editor-ui/src/components/color-picker/color-panel/board.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/board.tsx#L1); Ribbon → [apps/editor-ui/src/components/color-picker/color-panel/ribbon.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/ribbon.tsx#L1); Alpha → [apps/editor-ui/src/components/color-picker/color-panel/alpha.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/alpha.tsx#L1); TPropsMain → [apps/editor-ui/src/components/color-picker/color-panel/types.ts:1](../apps/editor-ui/src/components/color-picker/color-panel/types.ts#L1)
- [apps/editor-ui/src/components/color-picker/color-panel/ribbon.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/ribbon.tsx#L1) — TPropsComp → [apps/editor-ui/src/components/color-picker/color-panel/types.ts:1](../apps/editor-ui/src/components/color-picker/color-panel/types.ts#L1)
- [apps/editor-ui/src/components/color-picker/gradient/index.tsx:1](../apps/editor-ui/src/components/color-picker/gradient/index.tsx#L1) — ColorPanel → [apps/editor-ui/src/components/color-picker/color-panel/index.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/index.tsx#L1); InputRgba → [apps/editor-ui/src/components/color-picker/color-control.tsx:1](../apps/editor-ui/src/components/color-picker/color-control.tsx#L1); GradientPanel → [apps/editor-ui/src/components/color-picker/gradient-panel/index.tsx:1](../apps/editor-ui/src/components/color-picker/gradient-panel/index.tsx#L1); IActiveColor, IPropsComp → [apps/editor-ui/src/components/color-picker/types.ts:1](../apps/editor-ui/src/components/color-picker/types.ts#L1)
- [apps/editor-ui/src/components/color-picker/gradient-panel/index.tsx:1](../apps/editor-ui/src/components/color-picker/gradient-panel/index.tsx#L1) — IPropsPanel → [apps/editor-ui/src/components/color-picker/gradient-panel/types.ts:1](../apps/editor-ui/src/components/color-picker/gradient-panel/types.ts#L1); Markers → [apps/editor-ui/src/components/color-picker/gradient-panel/Markers.tsx:1](../apps/editor-ui/src/components/color-picker/gradient-panel/Markers.tsx#L1)
- [apps/editor-ui/src/components/color-picker/gradient-panel/Markers.tsx:1](../apps/editor-ui/src/components/color-picker/gradient-panel/Markers.tsx#L1) — IPropsPanel → [apps/editor-ui/src/components/color-picker/gradient-panel/types.ts:1](../apps/editor-ui/src/components/color-picker/gradient-panel/types.ts#L1)
- [apps/editor-ui/src/components/color-picker/index.tsx:1](../apps/editor-ui/src/components/color-picker/index.tsx#L1) — Gradient → [apps/editor-ui/src/components/color-picker/gradient/index.tsx:1](../apps/editor-ui/src/components/color-picker/gradient/index.tsx#L1); Solid → [apps/editor-ui/src/components/color-picker/solid/index.tsx:1](../apps/editor-ui/src/components/color-picker/solid/index.tsx#L1); Tabs, TabsContent, TabsList, TabsTrigger → [apps/editor-ui/src/components/color-picker/tabs.tsx:1](../apps/editor-ui/src/components/color-picker/tabs.tsx#L1); IPropsMain → [apps/editor-ui/src/components/color-picker/types.ts:1](../apps/editor-ui/src/components/color-picker/types.ts#L1)
- [apps/editor-ui/src/components/color-picker/solid/index.tsx:1](../apps/editor-ui/src/components/color-picker/solid/index.tsx#L1) — ColorPickerPanel → [apps/editor-ui/src/components/color-picker/color-panel/index.tsx:1](../apps/editor-ui/src/components/color-picker/color-panel/index.tsx#L1); InputRgba → [apps/editor-ui/src/components/color-picker/color-control.tsx:1](../apps/editor-ui/src/components/color-picker/color-control.tsx#L1); IPropsComp → [apps/editor-ui/src/components/color-picker/types.ts:1](../apps/editor-ui/src/components/color-picker/types.ts#L1)
- [apps/editor-ui/src/components/editor-loader.tsx:1](../apps/editor-ui/src/components/editor-loader.tsx#L1) — LoadingScreen → [apps/editor-ui/src/components/loading-screen.tsx:1](../apps/editor-ui/src/components/loading-screen.tsx#L1)
- [apps/editor-ui/src/components/shared/octavius-icon-audio.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-audio.tsx#L1) — Glyph, OctaviusIconProps → [apps/editor-ui/src/components/shared/octavius-icon-core.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-core.tsx#L1)
- [apps/editor-ui/src/components/shared/octavius-icon-effects.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-effects.tsx#L1) — Glyph, OctaviusIconProps → [apps/editor-ui/src/components/shared/octavius-icon-core.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-core.tsx#L1)
- [apps/editor-ui/src/components/shared/octavius-icon-technical.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-technical.tsx#L1) — Glyph, OctaviusIconProps → [apps/editor-ui/src/components/shared/octavius-icon-core.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-core.tsx#L1)
- [apps/editor-ui/src/components/shared/octavius-icon-transitions.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-transitions.tsx#L1) — Glyph, OctaviusIconProps → [apps/editor-ui/src/components/shared/octavius-icon-core.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-core.tsx#L1)
- [apps/editor-ui/src/components/shared/octavius-icons.tsx:1](../apps/editor-ui/src/components/shared/octavius-icons.tsx#L1) — Glyph → [apps/editor-ui/src/components/shared/octavius-icon-core.tsx:1](../apps/editor-ui/src/components/shared/octavius-icon-core.tsx#L1)
- [apps/editor-ui/src/components/ui/chat-message.tsx:1](../apps/editor-ui/src/components/ui/chat-message.tsx#L1) — Accordion, AccordionContent, AccordionItem, AccordionTrigger → [apps/editor-ui/src/components/ui/accordion.tsx:1](../apps/editor-ui/src/components/ui/accordion.tsx#L1); FilePreview → [apps/editor-ui/src/components/ui/file-preview.tsx:1](../apps/editor-ui/src/components/ui/file-preview.tsx#L1); MarkdownRenderer → [apps/editor-ui/src/components/ui/markdown-renderer.tsx:1](../apps/editor-ui/src/components/ui/markdown-renderer.tsx#L1)
- [apps/editor-ui/src/components/ui/field-row.tsx:1](../apps/editor-ui/src/components/ui/field-row.tsx#L1) — NumericField → [apps/editor-ui/src/components/ui/numeric-field.tsx:1](../apps/editor-ui/src/components/ui/numeric-field.tsx#L1); Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1)
- [apps/editor-ui/src/components/ui/markdown-renderer.tsx:1](../apps/editor-ui/src/components/ui/markdown-renderer.tsx#L1) — Accordion, AccordionContent, AccordionItem, AccordionTrigger → [apps/editor-ui/src/components/ui/accordion.tsx:1](../apps/editor-ui/src/components/ui/accordion.tsx#L1); ScrollArea, ScrollBar → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/components/ui/section-renderer.tsx:1](../apps/editor-ui/src/components/ui/section-renderer.tsx#L1) — FieldRow → [apps/editor-ui/src/components/ui/field-row.tsx:1](../apps/editor-ui/src/components/ui/field-row.tsx#L1)
- [apps/editor-ui/src/components/ui/studio-color.tsx:1](../apps/editor-ui/src/components/ui/studio-color.tsx#L1) — ColorPicker → [apps/editor-ui/src/components/color-picker/index.tsx:1](../apps/editor-ui/src/components/color-picker/index.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1)
- [apps/editor-ui/src/components/ui/studio-select.tsx:1](../apps/editor-ui/src/components/ui/studio-select.tsx#L1) — Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1)
- [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Tooltip, TooltipContent, TooltipProvider, TooltipTrigger → [apps/editor-ui/src/components/ui/tooltip.tsx:1](../apps/editor-ui/src/components/ui/tooltip.tsx#L1); PopoverContent → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1)
- [apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx:1](../apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx#L1) — HostViewCursor → [apps/editor-ui/src/features/browser-agent/host-state.ts:1](../apps/editor-ui/src/features/browser-agent/host-state.ts#L1); BrowserStatus → [apps/editor-ui/src/features/browser-agent/types/index.ts:1](../apps/editor-ui/src/features/browser-agent/types/index.ts#L1)
- [apps/editor-ui/src/features/browser-agent/browser-diagnostics-panel.tsx:1](../apps/editor-ui/src/features/browser-agent/browser-diagnostics-panel.tsx#L1) — BrowserDiagSnapshot → [apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts:1](../apps/editor-ui/src/features/browser-agent/browser-diagnostics.ts#L1)
- [apps/editor-ui/src/features/editor/ai/ui/ai-input.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-input.tsx#L1) — SendArrowIcon → [apps/editor-ui/src/features/editor/ai/ui/agent-icons.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/agent-icons.tsx#L1); ModelPill → [apps/editor-ui/src/features/editor/ai/ui/ai-model-menu.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-model-menu.tsx#L1)
- [apps/editor-ui/src/features/editor/ai/ui/ai-model-menu.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-model-menu.tsx#L1) — Check, ChevronDown, Search, Settings2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx#L1) — MarkdownRenderer → [apps/editor-ui/src/components/ui/markdown-renderer.tsx:1](../apps/editor-ui/src/components/ui/markdown-renderer.tsx#L1); ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1); MediaSearchPanel → [apps/editor-ui/src/features/media-search/components/MediaSearchPanel.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaSearchPanel.tsx#L1); MediaSourcesDialog → [apps/editor-ui/src/features/media-search/components/MediaSourcesDialog.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaSourcesDialog.tsx#L1); SlashCommand → [apps/editor-ui/src/features/editor/ai/slash-commands/index.ts:1](../apps/editor-ui/src/features/editor/ai/slash-commands/index.ts#L1); CheckIcon, SettingsGearIcon → [apps/editor-ui/src/features/editor/ai/ui/agent-icons.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/agent-icons.tsx#L1); AIInput → [apps/editor-ui/src/features/editor/ai/ui/ai-input.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-input.tsx#L1); AISettingsDialog → [apps/editor-ui/src/features/editor/ai/ui/ai-settings-dialog.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-settings-dialog.tsx#L1); ToolApprovalCard → [apps/editor-ui/src/features/editor/ai/ui/tool-approval-card.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/tool-approval-card.tsx#L1); WebSearchPanel → [apps/editor-ui/src/features/editor/ai/ui/web-search-panel.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/web-search-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/ai/ui/ai-settings-dialog.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-settings-dialog.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1); AgentProbeResult → [apps/editor-ui/src/features/editor/ai/provider-registry.ts:1](../apps/editor-ui/src/features/editor/ai/provider-registry.ts#L1); AIProviderId → [apps/editor-ui/src/features/editor/ai/types.ts:1](../apps/editor-ui/src/features/editor/ai/types.ts#L1)
- [apps/editor-ui/src/features/editor/ai/ui/tool-approval-card.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/tool-approval-card.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1)
- [apps/editor-ui/src/features/editor/captions/model-setup-dialog.tsx:1](../apps/editor-ui/src/features/editor/captions/model-setup-dialog.tsx#L1) — CaptionModelEvent, CaptionProbe, CaptionProfileId → [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L1)
- [apps/editor-ui/src/features/editor/connector-export-modal.tsx:1](../apps/editor-ui/src/features/editor/connector-export-modal.tsx#L1) — Dialog, DialogContent, DialogDescription, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); ProgressBar → [apps/editor-ui/src/components/ui/progress-bar.tsx:1](../apps/editor-ui/src/components/ui/progress-bar.tsx#L1); CircleCheckIcon, FileText, Film, Loader2, Package, XIcon → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ConnectorExportResult → [apps/editor-ui/src/features/editor/interchange/adapter.ts:1](../apps/editor-ui/src/features/editor/interchange/adapter.ts#L1)
- [apps/editor-ui/src/features/editor/control-item/common/animation-duration.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/animation-duration.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/caption-colors.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/caption-colors.tsx#L1) — Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); ColorPicker → [apps/editor-ui/src/components/color-picker/index.tsx:1](../apps/editor-ui/src/components/color-picker/index.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); Switch → [apps/editor-ui/src/components/ui/switch.tsx:1](../apps/editor-ui/src/components/ui/switch.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/caption-words.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/caption-words.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/flip.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/flip.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx#L1) — Circle, Layers, ObjectSelectionIcon, Pen, Square, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); SingleMaskEditor → [apps/editor-ui/src/features/editor/control-item/common/single-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/single-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx#L1) — BookmarkCheck, IntelligentMaskIcon, Minus, Plus, RefreshCw → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/mask-property-row.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-property-row.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/mask-track-controls.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-track-controls.tsx#L1) — Loader2, Play, Repeat, Rewind, Settings, SkipBack, SkipForward → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); MaskTrackingMethod → [apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L1)
- [apps/editor-ui/src/features/editor/control-item/common/opacity.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/opacity.tsx#L1) — FieldRow → [apps/editor-ui/src/components/ui/field-row.tsx:1](../apps/editor-ui/src/components/ui/field-row.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/playback-rate.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/playback-rate.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/single-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/single-mask-editor.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); MaskPropertyRow → [apps/editor-ui/src/features/editor/control-item/common/mask-property-row.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-property-row.tsx#L1); MaskContextMenu → [apps/editor-ui/src/features/editor/control-item/common/mask-context-menu.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-context-menu.tsx#L1); MaskTrackControls → [apps/editor-ui/src/features/editor/control-item/common/mask-track-controls.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-track-controls.tsx#L1); MaskIntelligentControls → [apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-intelligent-controls.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/common/text/part_01.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/text/part_01.tsx#L1) — Alignment, FontCase, TextDecoration → [apps/editor-ui/src/features/editor/control-item/common/text/part_02.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/text/part_02.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1); ChevronDown, Search, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Opacity → [apps/editor-ui/src/features/editor/control-item/common/opacity.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/opacity.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); ColorPicker → [apps/editor-ui/src/components/color-picker/index.tsx:1](../apps/editor-ui/src/components/color-picker/index.tsx#L1); ICompactFont → [apps/editor-ui/src/features/editor/interfaces/editor.ts:1](../apps/editor-ui/src/features/editor/interfaces/editor.ts#L1)
- [apps/editor-ui/src/features/editor/control-item/common/text/part_02.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/text/part_02.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); ChevronDown, Strikethrough, Underline → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ToggleGroup, ToggleGroupItem → [apps/editor-ui/src/components/ui/toggle-group.tsx:1](../apps/editor-ui/src/components/ui/toggle-group.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/floating-controls/animation-caption.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/animation-caption.tsx#L1) — ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/floating-controls/animation-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/animation-picker.tsx#L1) — Tabs, TabsContent, TabsList, TabsTrigger → [apps/editor-ui/src/components/ui/tabs.tsx:1](../apps/editor-ui/src/components/ui/tabs.tsx#L1); ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1); AnimationDuration → [apps/editor-ui/src/features/editor/control-item/common/animation-duration.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/animation-duration.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/floating-controls/caption-preset-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/caption-preset-picker.tsx#L1) — ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/floating-controls/floating-control.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/floating-control.tsx#L1) — AnimationCaption → [apps/editor-ui/src/features/editor/control-item/floating-controls/animation-caption.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/animation-caption.tsx#L1); AnimationPicker → [apps/editor-ui/src/features/editor/control-item/floating-controls/animation-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/animation-picker.tsx#L1); CaptionPresetPicker → [apps/editor-ui/src/features/editor/control-item/floating-controls/caption-preset-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/caption-preset-picker.tsx#L1); FontFamilyPicker → [apps/editor-ui/src/features/editor/control-item/floating-controls/font-family-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/font-family-picker.tsx#L1); TextPresetPicker → [apps/editor-ui/src/features/editor/control-item/floating-controls/text-preset-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/text-preset-picker.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/floating-controls/font-family-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/font-family-picker.tsx#L1) — ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/features/editor/control-item/floating-controls/text-preset-picker.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/text-preset-picker.tsx#L1) — ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/features/editor/crop-modal/crop-modal.tsx:1](../apps/editor-ui/src/features/editor/crop-modal/crop-modal.tsx#L1) — Dialog, DialogContent, DialogOverlay, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); ElementCrop → [apps/editor-ui/src/features/editor/crop-modal/element-crop.tsx:1](../apps/editor-ui/src/features/editor/crop-modal/element-crop.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1)
- [apps/editor-ui/src/features/editor/curves/graph/curve-graph.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-graph.tsx#L1) — KeyframeTrack → [apps/editor-ui/src/features/editor/engine/keyframe-engine/index.ts:1](../apps/editor-ui/src/features/editor/engine/keyframe-engine/index.ts#L1)
- [apps/editor-ui/src/features/editor/curves/graph/curve-shape-controls.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-shape-controls.tsx#L1) — StudioSlider → [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1)
- [apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx#L1) — Check, ChevronDown, ChevronLeft, ChevronRight, ClipboardPaste, Copy, Diamond, RotateCcw → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1); CurveGraph → [apps/editor-ui/src/features/editor/curves/graph/curve-graph.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-graph.tsx#L1); PresetRail → [apps/editor-ui/src/features/editor/curves/graph/preset-rail.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/preset-rail.tsx#L1); ParamStrip → [apps/editor-ui/src/features/editor/curves/graph/param-strip.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/param-strip.tsx#L1); CurveShapeControls → [apps/editor-ui/src/features/editor/curves/graph/curve-shape-controls.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-shape-controls.tsx#L1)
- [apps/editor-ui/src/features/editor/curves/graph/param-strip.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/param-strip.tsx#L1) — StudioNumericInput, StudioSlider → [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1)
- [apps/editor-ui/src/features/editor/curves/graph/preset-rail.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/preset-rail.tsx#L1) — Search → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/curves/graph/track-view.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/track-view.tsx#L1) — KeyframeTrack → [apps/editor-ui/src/features/editor/engine/keyframe-engine/index.ts:1](../apps/editor-ui/src/features/editor/engine/keyframe-engine/index.ts#L1)
- [apps/editor-ui/src/features/editor/download-progress-modal.tsx:1](../apps/editor-ui/src/features/editor/download-progress-modal.tsx#L1) — Dialog, DialogContent → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); ProgressBar → [apps/editor-ui/src/components/ui/progress-bar.tsx:1](../apps/editor-ui/src/components/ui/progress-bar.tsx#L1)
- [apps/editor-ui/src/features/editor/editing-toolbar.tsx:1](../apps/editor-ui/src/features/editor/editing-toolbar.tsx#L1) — StaggeredMenu → [apps/editor-ui/src/features/editor/toolbox/StaggeredMenu.tsx:1](../apps/editor-ui/src/features/editor/toolbox/StaggeredMenu.tsx#L1)
- [apps/editor-ui/src/features/editor/editor.tsx:1](../apps/editor-ui/src/features/editor/editor.tsx#L1) — ResizableHandle, ResizablePanel, ResizablePanelGroup → [apps/editor-ui/src/components/ui/resizable.tsx:1](../apps/editor-ui/src/components/ui/resizable.tsx#L1); PanelVisibilityProvider → [apps/editor-ui/src/features/editor/panel-visibility-context.tsx:1](../apps/editor-ui/src/features/editor/panel-visibility-context.tsx#L1); EngineProvider → [apps/editor-ui/src/features/editor/engine/engine-provider.tsx:1](../apps/editor-ui/src/features/editor/engine/engine-provider.tsx#L1); MaskDrawingProvider → [apps/editor-ui/src/features/editor/panels/mask-drawing-context.tsx:1](../apps/editor-ui/src/features/editor/panels/mask-drawing-context.tsx#L1); HSLEyedropperProvider → [apps/editor-ui/src/features/editor/panels/hsl-eyedropper-context.tsx:1](../apps/editor-ui/src/features/editor/panels/hsl-eyedropper-context.tsx#L1); AudioGraphMount → [apps/editor-ui/src/features/editor/panels/audio-graph-mount.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-graph-mount.tsx#L1); PanelAnimationLayer → [apps/editor-ui/src/features/editor/panels/panel-animation-layer.tsx:1](../apps/editor-ui/src/features/editor/panels/panel-animation-layer.tsx#L1); BrowserAgentWindow → [apps/editor-ui/src/features/browser-agent/index.ts:1](../apps/editor-ui/src/features/browser-agent/index.ts#L1); FullscreenProvider → [apps/editor-ui/src/features/editor/layout/editor-context.tsx:1](../apps/editor-ui/src/features/editor/layout/editor-context.tsx#L1); ResizablePanelWrapper → [apps/editor-ui/src/features/editor/layout/resizable-panel-wrapper.tsx:1](../apps/editor-ui/src/features/editor/layout/resizable-panel-wrapper.tsx#L1); RightSidebar, RotoscopePanelWrapper, VideoScopesPanelWrapper → [apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx:1](../apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx#L1); AudioLabPanelWrapper → [apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx#L1); MainWorkspace, SceneContainer → [apps/editor-ui/src/features/editor/layout/editor-areas.tsx:1](../apps/editor-ui/src/features/editor/layout/editor-areas.tsx#L1); SceneRef → [apps/editor-ui/src/features/editor/scene/scene.types.ts:1](../apps/editor-ui/src/features/editor/scene/scene.types.ts#L1); Navbar → [apps/editor-ui/src/features/editor/navbar.tsx:1](../apps/editor-ui/src/features/editor/navbar.tsx#L1); FloatingControl → [apps/editor-ui/src/features/editor/control-item/floating-controls/floating-control.tsx:1](../apps/editor-ui/src/features/editor/control-item/floating-controls/floating-control.tsx#L1); CropModal → [apps/editor-ui/src/features/editor/crop-modal/crop-modal.tsx:1](../apps/editor-ui/src/features/editor/crop-modal/crop-modal.tsx#L1); RecoveryDialog → [apps/editor-ui/src/features/editor/history/recovery-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/recovery-dialog.tsx#L1); HistoricalPreviewBanner → [apps/editor-ui/src/features/editor/history/historical-preview-banner.tsx:1](../apps/editor-ui/src/features/editor/history/historical-preview-banner.tsx#L1); DragOverlay → [apps/editor-ui/src/features/editor/drag-overlay.tsx:1](../apps/editor-ui/src/features/editor/drag-overlay.tsx#L1); AIPanel → [apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx#L1); PointerMediaDragLayer → [apps/editor-ui/src/features/editor/drag/pointer-media-drag-layer.tsx:1](../apps/editor-ui/src/features/editor/drag/pointer-media-drag-layer.tsx#L1)
- [apps/editor-ui/src/features/editor/export-workspace/audio-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/audio-panel.tsx#L1) — ExportConfiguration → [apps/editor-ui/src/features/editor/render/export/export-config.ts:1](../apps/editor-ui/src/features/editor/render/export/export-config.ts#L1); Field, NumberInput, Section, Segmented, Select, Toggle → [apps/editor-ui/src/features/editor/export-workspace/ui.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/ui.tsx#L1)
- [apps/editor-ui/src/features/editor/export-workspace/color-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/color-panel.tsx#L1) — Field, Section, Segmented, Select, TextInput, UnsupportedRow → [apps/editor-ui/src/features/editor/export-workspace/ui.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/ui.tsx#L1)
- [apps/editor-ui/src/features/editor/export-workspace/header.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/header.tsx#L1) — LogoIcons → [apps/editor-ui/src/components/shared/logos.tsx:1](../apps/editor-ui/src/components/shared/logos.tsx#L1)
- [apps/editor-ui/src/features/editor/export-workspace/rendering-section.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/rendering-section.tsx#L1) — Expandable, Field, NumberInput, Select, TextInput, Toggle, UnsupportedRow → [apps/editor-ui/src/features/editor/export-workspace/ui.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/ui.tsx#L1); ExportConfiguration → [apps/editor-ui/src/features/editor/render/export/export-config.ts:1](../apps/editor-ui/src/features/editor/render/export/export-config.ts#L1)
- [apps/editor-ui/src/features/editor/export-workspace/settings-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/settings-panel.tsx#L1) — AudioPanel → [apps/editor-ui/src/features/editor/export-workspace/audio-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/audio-panel.tsx#L1); ColorPanel → [apps/editor-ui/src/features/editor/export-workspace/color-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/color-panel.tsx#L1); RenderingSection → [apps/editor-ui/src/features/editor/export-workspace/rendering-section.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/rendering-section.tsx#L1); VideoPanel → [apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/video-panel.tsx#L1) — ExportConfiguration, RateControl → [apps/editor-ui/src/features/editor/render/export/export-config.ts:1](../apps/editor-ui/src/features/editor/render/export/export-config.ts#L1); Field, NumberInput, Section, Segmented, Select, TextInput, UnsupportedRow → [apps/editor-ui/src/features/editor/export-workspace/ui.tsx:1](../apps/editor-ui/src/features/editor/export-workspace/ui.tsx#L1)
- [apps/editor-ui/src/features/editor/history/combine-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/combine-dialog.tsx#L1) — AlertTriangle, GitMerge, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); BranchRef, MergeConflict → [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L1)
- [apps/editor-ui/src/features/editor/history/create-branch-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/create-branch-dialog.tsx#L1) — GitBranch, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1)
- [apps/editor-ui/src/features/editor/history/history-compare-tab.tsx:1](../apps/editor-ui/src/features/editor/history/history-compare-tab.tsx#L1) — SemanticDiffReport → [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L1); ArrowRight, ChevronDown, ChevronRight, Film, RotateCcw, Sliders → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1)
- [apps/editor-ui/src/features/editor/history/history-workspace-modal.tsx:1](../apps/editor-ui/src/features/editor/history/history-workspace-modal.tsx#L1) — Bookmark, Calendar, CheckCircle2, ChevronDown, Clock, Diamond, Film, Folder, GitBranch, GitMerge, Maximize2, MessageSquare, Minimize2, MoreVertical, PenTool, Play, Plus, RefreshCw, RotateCcw, Sparkles, Trash2, User, Volume2, Wand2, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); CommitSummary, GraphView, VcsStateReport → [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L1); HistoryCompareTab → [apps/editor-ui/src/features/editor/history/history-compare-tab.tsx:1](../apps/editor-ui/src/features/editor/history/history-compare-tab.tsx#L1); CombineDialog → [apps/editor-ui/src/features/editor/history/combine-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/combine-dialog.tsx#L1); SaveVersionDialog → [apps/editor-ui/src/features/editor/history/save-version-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/save-version-dialog.tsx#L1); CreateBranchDialog → [apps/editor-ui/src/features/editor/history/create-branch-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/create-branch-dialog.tsx#L1)
- [apps/editor-ui/src/features/editor/history/recovery-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/recovery-dialog.tsx#L1) — ShieldAlert, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); RecoveryCandidate → [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L1)
- [apps/editor-ui/src/features/editor/history/save-version-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/save-version-dialog.tsx#L1) — Plus, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1)
- [apps/editor-ui/src/features/editor/layout/editor-areas.tsx:1](../apps/editor-ui/src/features/editor/layout/editor-areas.tsx#L1) — ResizableHandle, ResizablePanel, ResizablePanelGroup → [apps/editor-ui/src/components/ui/resizable.tsx:1](../apps/editor-ui/src/components/ui/resizable.tsx#L1); GeniePanel → [apps/editor-ui/src/features/editor/layout/genie-panel.tsx:1](../apps/editor-ui/src/features/editor/layout/genie-panel.tsx#L1); ResizablePanelWrapper → [apps/editor-ui/src/features/editor/layout/resizable-panel-wrapper.tsx:1](../apps/editor-ui/src/features/editor/layout/resizable-panel-wrapper.tsx#L1); CropModal → [apps/editor-ui/src/features/editor/crop-modal/crop-modal.tsx:1](../apps/editor-ui/src/features/editor/crop-modal/crop-modal.tsx#L1); Scene → [apps/editor-ui/src/features/editor/scene/index.ts:1](../apps/editor-ui/src/features/editor/scene/index.ts#L1); SceneRef → [apps/editor-ui/src/features/editor/scene/scene.types.ts:1](../apps/editor-ui/src/features/editor/scene/scene.types.ts#L1); MediaToolbar → [apps/editor-ui/src/features/editor/media-toolbar.tsx:1](../apps/editor-ui/src/features/editor/media-toolbar.tsx#L1); EditingToolbar → [apps/editor-ui/src/features/editor/editing-toolbar.tsx:1](../apps/editor-ui/src/features/editor/editing-toolbar.tsx#L1); Timeline → [apps/editor-ui/src/features/editor/timeline/index.ts:1](../apps/editor-ui/src/features/editor/timeline/index.ts#L1); KeyframeEditorStrip → [apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx#L1); ProjectPanel → [apps/editor-ui/src/features/editor/panels/project-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/project-panel.tsx#L1); SourceMonitor → [apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx#L1); SidePanel → [apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx:1](../apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx#L1)
- [apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx:1](../apps/editor-ui/src/features/editor/layout/sidebar-panels.tsx#L1) — Tabs, TabsContent, TabsList, TabsTrigger → [apps/editor-ui/src/components/ui/tabs.tsx:1](../apps/editor-ui/src/components/ui/tabs.tsx#L1); GeniePanel → [apps/editor-ui/src/features/editor/layout/genie-panel.tsx:1](../apps/editor-ui/src/features/editor/layout/genie-panel.tsx#L1); EffectControlsPanel → [apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx#L1); TextPropertiesPanel → [apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx#L1); SubtitlePanel → [apps/editor-ui/src/features/editor/panels/subtitle-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/subtitle-panel.tsx#L1); TransitionPanel → [apps/editor-ui/src/features/editor/panels/transition-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/transition-panel.tsx#L1); Timeline → [apps/editor-ui/src/features/editor/timeline/index.ts:1](../apps/editor-ui/src/features/editor/timeline/index.ts#L1); EditingToolbar → [apps/editor-ui/src/features/editor/editing-toolbar.tsx:1](../apps/editor-ui/src/features/editor/editing-toolbar.tsx#L1); VideoScopesPanel → [apps/editor-ui/src/features/editor/panels/video-scopes-panel/index.tsx:1](../apps/editor-ui/src/features/editor/panels/video-scopes-panel/index.tsx#L1); RotoscopePanel → [apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/media-toolbar.tsx:1](../apps/editor-ui/src/features/editor/media-toolbar.tsx#L1) — CaptionsIcon, ChevronDown, ImageIcon, Music, Type, Upload, VideoIcon, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/menu-adoption/adoption-dialogs.tsx:1](../apps/editor-ui/src/features/editor/menu-adoption/adoption-dialogs.tsx#L1) — AttributesDialog, AudioGainDialog, NewProjectDialog, PropertiesDialog, SimpleInfoDialog, SpeedDialog, TransitionPickerDialog → [apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx:1](../apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx#L1)
- [apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx:1](../apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx#L1) — AttributeFlags → [apps/editor-ui/src/features/editor/menu-adoption/actions.ts:1](../apps/editor-ui/src/features/editor/menu-adoption/actions.ts#L1)
- [apps/editor-ui/src/features/editor/menu-adoption/useMenuAdoptions.tsx:1](../apps/editor-ui/src/features/editor/menu-adoption/useMenuAdoptions.tsx#L1) — AdoptionContext → [apps/editor-ui/src/features/editor/menu-adoption/plan.ts:1](../apps/editor-ui/src/features/editor/menu-adoption/plan.ts#L1); AdoptionDialogs, DialogState → [apps/editor-ui/src/features/editor/menu-adoption/adoption-dialogs.tsx:1](../apps/editor-ui/src/features/editor/menu-adoption/adoption-dialogs.tsx#L1)
- [apps/editor-ui/src/features/editor/menu-bar.tsx:1](../apps/editor-ui/src/features/editor/menu-bar.tsx#L1) — EditorNoticeHost → [apps/editor-ui/src/features/editor/editor-notice.tsx:1](../apps/editor-ui/src/features/editor/editor-notice.tsx#L1); KeyboardShortcutsDialog → [apps/editor-ui/src/features/editor/layout/keyboard-shortcuts-dialog.tsx:1](../apps/editor-ui/src/features/editor/layout/keyboard-shortcuts-dialog.tsx#L1); PreferencesDialog, ProjectSettingsDialog, SequenceSettingsDialog → [apps/editor-ui/src/features/editor/settings/index.ts:1](../apps/editor-ui/src/features/editor/settings/index.ts#L1)
- [apps/editor-ui/src/features/editor/menu-item/texts.tsx:1](../apps/editor-ui/src/features/editor/menu-item/texts.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Draggable → [apps/editor-ui/src/components/shared/draggable.tsx:1](../apps/editor-ui/src/components/shared/draggable.tsx#L1); Clip → [apps/editor-ui/src/features/editor/engine/engine-core.ts:1](../apps/editor-ui/src/features/editor/engine/engine-core.ts#L1)
- [apps/editor-ui/src/features/editor/native-export-setup-modal.tsx:1](../apps/editor-ui/src/features/editor/native-export-setup-modal.tsx#L1) — Dialog, DialogContent → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); RuntimeState → [apps/editor-ui/src/features/editor/hooks/use-native-runtime.ts:1](../apps/editor-ui/src/features/editor/hooks/use-native-runtime.ts#L1)
- [apps/editor-ui/src/features/editor/navbar.tsx:1](../apps/editor-ui/src/features/editor/navbar.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Icons → [apps/editor-ui/src/components/shared/icons.tsx:1](../apps/editor-ui/src/components/shared/icons.tsx#L1); Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); ProportionsIcon → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); NativeExportSetupModal → [apps/editor-ui/src/features/editor/native-export-setup-modal.tsx:1](../apps/editor-ui/src/features/editor/native-export-setup-modal.tsx#L1); DownloadProgressModal → [apps/editor-ui/src/features/editor/download-progress-modal.tsx:1](../apps/editor-ui/src/features/editor/download-progress-modal.tsx#L1); ConnectorExportModal → [apps/editor-ui/src/features/editor/connector-export-modal.tsx:1](../apps/editor-ui/src/features/editor/connector-export-modal.tsx#L1); LogoIcons → [apps/editor-ui/src/components/shared/logos.tsx:1](../apps/editor-ui/src/components/shared/logos.tsx#L1); MenuBar → [apps/editor-ui/src/features/editor/menu-bar.tsx:1](../apps/editor-ui/src/features/editor/menu-bar.tsx#L1); ProjectNameLabel → [apps/editor-ui/src/features/editor/project-name-label.tsx:1](../apps/editor-ui/src/features/editor/project-name-label.tsx#L1); VcsStateReport → [apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L1); HistoryWorkspaceModal → [apps/editor-ui/src/features/editor/history/history-workspace-modal.tsx:1](../apps/editor-ui/src/features/editor/history/history-workspace-modal.tsx#L1); SaveVersionDialog → [apps/editor-ui/src/features/editor/history/save-version-dialog.tsx:1](../apps/editor-ui/src/features/editor/history/save-version-dialog.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/adopted-transition-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/adopted-transition-panel.tsx#L1) — Search → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); AdoptedTransitionDef → [apps/editor-ui/src/features/editor/data/adopted-transitions.ts:1](../apps/editor-ui/src/features/editor/data/adopted-transitions.ts#L1)
- [apps/editor-ui/src/features/editor/panels/animation-gallery-panel/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/animation-gallery-panel/part_02.tsx#L1) — AnimCard → [apps/editor-ui/src/features/editor/panels/animation-gallery-panel/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/animation-gallery-panel/part_01.tsx#L1); ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/audio-graph-mount.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-graph-mount.tsx#L1) — AudioGraphPanel → [apps/editor-ui/src/features/editor/panels/audio-graph-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-graph-panel.tsx#L1); SessionHealthNotice → [apps/editor-ui/src/features/editor/panels/session-health-notice.tsx:1](../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/audio-graph-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-graph-panel.tsx#L1) — Activity, GripVertical, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Tooltip, TooltipContent, TooltipProvider, TooltipTrigger → [apps/editor-ui/src/components/ui/tooltip.tsx:1](../apps/editor-ui/src/components/ui/tooltip.tsx#L1); AudioScope → [apps/editor-ui/src/features/editor/panels/audio-scope.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-scope.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel.tsx#L1) — EqSlider, Knob, LedToggle, PresetSelect, Segmented, VuMeter → [apps/editor-ui/src/features/editor/panels/audio-lab/components.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-lab/components.tsx#L1); FxState, PresetDef, ProcessResult → [apps/editor-ui/src/features/editor/panels/audio-lab/types.ts:1](../apps/editor-ui/src/features/editor/panels/audio-lab/types.ts#L1); Waveform → [apps/editor-ui/src/features/editor/panels/audio-lab/Waveform.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-lab/Waveform.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx#L1) — AudioLabPanel → [apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel.tsx:1](../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel.tsx#L1); FxState → [apps/editor-ui/src/features/editor/panels/audio-lab/types.ts:1](../apps/editor-ui/src/features/editor/panels/audio-lab/types.ts#L1)
- [apps/editor-ui/src/features/editor/panels/components/animations-section/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/animations-section/part_01.tsx#L1) — WordSelectorPanel → [apps/editor-ui/src/features/editor/panels/components/animations-section/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/components/animations-section/part_02.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/animations-section/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/components/animations-section/part_02.tsx#L1) — WordSelectorPanelProps → [apps/editor-ui/src/features/editor/panels/components/animations-section/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/animations-section/part_01.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/asccdl-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/asccdl-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/audio-effect-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-effect-graph.tsx#L1) — AudioAnalysisFrame → [apps/editor-ui/src/features/editor/panels/audio-analysis-engine.ts:1](../apps/editor-ui/src/features/editor/panels/audio-analysis-engine.ts#L1); PhaseScopeGraph, RoomResponseRadar, VectorscopeGraph → [apps/editor-ui/src/features/editor/panels/components/audio-graphs/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-graphs/index.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/audio-fx/AudioFxCard.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/AudioFxCard.tsx#L1) — AudioEffectGraph → [apps/editor-ui/src/features/editor/panels/components/audio-effect-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-effect-graph.tsx#L1); AdvancedRow, EffectHeader, PresetField → [apps/editor-ui/src/features/editor/panels/components/audio-fx/primitives.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/primitives.tsx#L1); FxParamRowRenderer → [apps/editor-ui/src/features/editor/panels/components/audio-fx/fx-param-row.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/fx-param-row.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/audio-fx/fx-param-row.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/fx-param-row.tsx#L1) — ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); FxParamRow, FxSliderValue, FxToggle → [apps/editor-ui/src/features/editor/panels/components/audio-fx/primitives.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/primitives.tsx#L1); ProfessionalRotaryControl → [apps/editor-ui/src/features/editor/panels/components/audio-fx/rotary-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/rotary-control.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/audio-fx/primitives.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/primitives.tsx#L1) — Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); ChevronDown, ChevronRight, MoreVertical, RotateCcw → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/audio-fx/rotary-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/rotary-control.tsx#L1) — RotaryBody → [apps/editor-ui/src/features/editor/panels/components/audio-fx/rotary-body.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/rotary-body.tsx#L1); ParameterValueDisplay → [apps/editor-ui/src/features/editor/panels/components/audio-fx/parameter-value-display.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/parameter-value-display.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/audio-health-banner.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-health-banner.tsx#L1) — TriangleAlert → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); DspHealthEvent → [apps/editor-ui/src/features/editor/audio/diagnostics.ts:1](../apps/editor-ui/src/features/editor/audio/diagnostics.ts#L1)
- [apps/editor-ui/src/features/editor/panels/components/background-section/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/components/background-section/part_02.tsx#L1) — BackgroundSectionProps → [apps/editor-ui/src/features/editor/panels/components/background-section/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/background-section/part_01.tsx#L1); ColorChip, HexInput → [apps/editor-ui/src/features/editor/panels/components/background-section/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/background-section/part_01.tsx#L1); StudioSelect → [apps/editor-ui/src/components/ui/studio-select.tsx:1](../apps/editor-ui/src/components/ui/studio-select.tsx#L1); PanelSwitch → [apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx:1](../apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx#L1); SliderInputRow → [apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx:1](../apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx#L1); SectionShell → [apps/editor-ui/src/components/ui/section-renderer.tsx:1](../apps/editor-ui/src/components/ui/section-renderer.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/camera-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/camera-blur-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/clip-info-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/clip-info-section.tsx#L1) — EffectSection → [apps/editor-ui/src/features/editor/panels/components/effect-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-section.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/color-balance-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-balance-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/color-controls/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/part_01.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/color-controls/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/part_02.tsx#L1) — ColorWheelProps → [apps/editor-ui/src/features/editor/panels/components/color-controls/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/part_01.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/color-controls/part_03.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/part_03.tsx#L1) — RangeSliderProps → [apps/editor-ui/src/features/editor/panels/components/color-controls/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/part_02.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/color-controls/part_04.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/part_04.tsx#L1) — AmountSliderProps → [apps/editor-ui/src/features/editor/panels/components/color-controls/part_03.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/part_03.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/colors-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/colors-section.tsx#L1) — ColorChip, HexInput → [apps/editor-ui/src/components/ui/studio-color.tsx:1](../apps/editor-ui/src/components/ui/studio-color.tsx#L1); StudioSelect → [apps/editor-ui/src/components/ui/studio-select.tsx:1](../apps/editor-ui/src/components/ui/studio-select.tsx#L1); NumericField → [apps/editor-ui/src/components/ui/numeric-field.tsx:1](../apps/editor-ui/src/components/ui/numeric-field.tsx#L1); Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); PanelSwitch → [apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx:1](../apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/directional-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/directional-blur-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/effect-color-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-color-control.tsx#L1) — Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1) — Diamond → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1) — MaskEditor → [apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/effects-section/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effects-section/part_01.tsx#L1) — PanelSwitch → [apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx:1](../apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/effects-section/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effects-section/part_02.tsx#L1) — EffectsSectionProps → [apps/editor-ui/src/features/editor/panels/components/effects-section/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effects-section/part_01.tsx#L1); ColorChip, EffectLayerRow, HexInput → [apps/editor-ui/src/features/editor/panels/components/effects-section/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effects-section/part_01.tsx#L1); SliderInputRow → [apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx:1](../apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx#L1); SectionShell → [apps/editor-ui/src/components/ui/section-renderer.tsx:1](../apps/editor-ui/src/components/ui/section-renderer.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/extract-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/extract-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/format-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/format-section.tsx#L1) — Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); SectionShell → [apps/editor-ui/src/components/ui/section-renderer.tsx:1](../apps/editor-ui/src/components/ui/section-renderer.tsx#L1); ToggleGroup, ToggleGroupItem → [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/gaussian-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/gaussian-blur-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/layout-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/layout-section.tsx#L1) — PanelSwitch → [apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx:1](../apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx#L1); SliderInputRow → [apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx:1](../apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx#L1); SectionShell → [apps/editor-ui/src/components/ui/section-renderer.tsx:1](../apps/editor-ui/src/components/ui/section-renderer.tsx#L1); StudioSelect → [apps/editor-ui/src/components/ui/studio-select.tsx:1](../apps/editor-ui/src/components/ui/studio-select.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/basic-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/basic-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); ControlRow → [apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/creative-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/creative-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); ColorWheel, ControlRow → [apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/curve-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/curve-graph.tsx#L1) — CurveGraphProps → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/types.ts:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/types.ts#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/curves-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/curves-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); RgbCurvesSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/rgb-curves-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/rgb-curves-section.tsx#L1); HueSatCurvesSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curves-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curves-section.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/hsl-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/hsl-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); ColorWheel, ControlRow, RangeSlider → [apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curve-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curve-graph.tsx#L1) — HueSatCurveGraphProps → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/types.ts:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/types.ts#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curves-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curves-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); CurveGraph → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/curve-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/curve-graph.tsx#L1); HueSatCurveGraph → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curve-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/huesat-curve-graph.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/rgb-curves-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/rgb-curves-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); CurveGraph → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/curve-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/curve-graph.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/vignette-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/vignette-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); ControlRow → [apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color/wheels-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/wheels-section.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1); AmountSlider, ColorWheel → [apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-controls/index.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/lumetri-color-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color-panel.tsx#L1) — ChevronDown, ChevronRight, MoreHorizontal, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1); BasicSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/basic-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/basic-section.tsx#L1); CreativeSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/creative-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/creative-section.tsx#L1); CurvesSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/curves-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/curves-section.tsx#L1); WheelsSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/wheels-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/wheels-section.tsx#L1); HslSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/hsl-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/hsl-section.tsx#L1); VignetteSection → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/vignette-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/vignette-section.tsx#L1); LumetriColorPanelProps → [apps/editor-ui/src/features/editor/panels/components/lumetri-color/types.ts:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color/types.ts#L1)
- [apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx:1](../apps/editor-ui/src/features/editor/panels/components/panel-switch.tsx#L1) — Switch → [apps/editor-ui/src/components/ui/switch.tsx:1](../apps/editor-ui/src/components/ui/switch.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/preset-dropdown.tsx:1](../apps/editor-ui/src/features/editor/panels/components/preset-dropdown.tsx#L1) — ChevronDown, Plus, Star, Trash2, Upload → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1); SavePresetModal → [apps/editor-ui/src/features/editor/panels/components/save-preset-modal.tsx:1](../apps/editor-ui/src/features/editor/panels/components/save-preset-modal.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/presets-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/presets-section.tsx#L1) — ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/reduce-flicker-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/reduce-flicker-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/save-preset-modal.tsx:1](../apps/editor-ui/src/features/editor/panels/components/save-preset-modal.tsx#L1) — Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx:1](../apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx#L1) — AutoKeyframeIcon, Diamond, RotateCcw → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); StudioNumericInput, StudioSlider → [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx:1](../apps/editor-ui/src/features/editor/panels/components/slider-input-row.tsx#L1) — FieldRow → [apps/editor-ui/src/components/ui/field-row.tsx:1](../apps/editor-ui/src/components/ui/field-row.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/spacing-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/spacing-section.tsx#L1) — SectionRenderer → [apps/editor-ui/src/components/ui/section-renderer.tsx:1](../apps/editor-ui/src/components/ui/section-renderer.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/text-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/text-section.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); NumericField → [apps/editor-ui/src/components/ui/numeric-field.tsx:1](../apps/editor-ui/src/components/ui/numeric-field.tsx#L1); Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); Textarea → [apps/editor-ui/src/components/ui/textarea.tsx:1](../apps/editor-ui/src/components/ui/textarea.tsx#L1); Check, ChevronDown, ChevronRight, Minus, Plus, Search, Star → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/tint-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/tint-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, Pipette, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); PresetDropdown → [apps/editor-ui/src/features/editor/panels/components/preset-dropdown.tsx:1](../apps/editor-ui/src/features/editor/panels/components/preset-dropdown.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/transform-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/transform-section.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); NumericField → [apps/editor-ui/src/components/ui/numeric-field.tsx:1](../apps/editor-ui/src/components/ui/numeric-field.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/components/unsharp-mask-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/unsharp-mask-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, MoreHorizontal, RotateCcw, Trash2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls/applied-effect-row.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/applied-effect-row.tsx#L1) — AudioFxCard → [apps/editor-ui/src/features/editor/panels/components/audio-fx/AudioFxCard.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-fx/AudioFxCard.tsx#L1); AudioEffectGraph → [apps/editor-ui/src/features/editor/panels/components/audio-effect-graph.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-effect-graph.tsx#L1); EffectMaskEditor → [apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-mask-editor.tsx#L1); EffectColorControl → [apps/editor-ui/src/features/editor/panels/components/effect-color-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-color-control.tsx#L1); AdvancedSection → [apps/editor-ui/src/features/editor/panels/components/effect-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-section.tsx#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1); StudioEffectCard, StudioIconButton → [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1); EffectParamRangeControl → [apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls/custom-effect-panels.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/custom-effect-panels.tsx#L1) — LumetriColorPanel → [apps/editor-ui/src/features/editor/panels/components/lumetri-color-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/lumetri-color-panel.tsx#L1); ASCCDLPanel → [apps/editor-ui/src/features/editor/panels/components/asccdl-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/asccdl-panel.tsx#L1); ColorBalancePanel → [apps/editor-ui/src/features/editor/panels/components/color-balance-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/color-balance-panel.tsx#L1); TintPanel → [apps/editor-ui/src/features/editor/panels/components/tint-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/tint-panel.tsx#L1); ExtractPanel → [apps/editor-ui/src/features/editor/panels/components/extract-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/extract-panel.tsx#L1); CameraBlurPanel → [apps/editor-ui/src/features/editor/panels/components/camera-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/camera-blur-panel.tsx#L1); GaussianBlurPanel → [apps/editor-ui/src/features/editor/panels/components/gaussian-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/gaussian-blur-panel.tsx#L1); DirectionalBlurPanel → [apps/editor-ui/src/features/editor/panels/components/directional-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/directional-blur-panel.tsx#L1); ReduceFlickerPanel → [apps/editor-ui/src/features/editor/panels/components/reduce-flicker-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/reduce-flicker-panel.tsx#L1); UnsharpMaskPanel → [apps/editor-ui/src/features/editor/panels/components/unsharp-mask-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/unsharp-mask-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls/effect-controls-inner.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/effect-controls-inner.tsx#L1) — AppliedEffect → [apps/editor-ui/src/features/editor/engine/engine-core.ts:1](../apps/editor-ui/src/features/editor/engine/engine-core.ts#L1); ClipInfoSection → [apps/editor-ui/src/features/editor/panels/components/clip-info-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/clip-info-section.tsx#L1); ColormatteSection, MotionSection → [apps/editor-ui/src/features/editor/panels/effect-controls/sections/motion-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/motion-section.tsx#L1); OpacitySection → [apps/editor-ui/src/features/editor/panels/effect-controls/sections/time-opacity-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/time-opacity-section.tsx#L1); AdjustmentsSection, AudioSection, CropSection → [apps/editor-ui/src/features/editor/panels/effect-controls/sections/adjustments-crop-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/adjustments-crop-section.tsx#L1); AppliedEffectsSection → [apps/editor-ui/src/features/editor/panels/effect-controls/sections/applied-effects-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/applied-effects-section.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls/sections/adjustments-crop-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/adjustments-crop-section.tsx#L1) — EffectSection → [apps/editor-ui/src/features/editor/panels/components/effect-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-section.tsx#L1); PropertyRow → [apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls/sections/applied-effects-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/applied-effects-section.tsx#L1) — BypassIcon → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); EffectSection → [apps/editor-ui/src/features/editor/panels/components/effect-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-section.tsx#L1); AudioHealthBanner → [apps/editor-ui/src/features/editor/panels/components/audio-health-banner.tsx:1](../apps/editor-ui/src/features/editor/panels/components/audio-health-banner.tsx#L1); SimpleEffectList → [apps/editor-ui/src/features/editor/panels/components/effect-reorder-list.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-reorder-list.tsx#L1); AppliedEffectsContextMenu, EffectContextMenu → [apps/editor-ui/src/features/editor/panels/components/effect-context-menu.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-context-menu.tsx#L1); AppliedEffectRow → [apps/editor-ui/src/features/editor/panels/effect-controls/applied-effect-row.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/applied-effect-row.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls/sections/motion-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/motion-section.tsx#L1) — Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); EffectSection → [apps/editor-ui/src/features/editor/panels/components/effect-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-section.tsx#L1); PropertyRow → [apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls/sections/time-opacity-section.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls/sections/time-opacity-section.tsx#L1) — EffectSection → [apps/editor-ui/src/features/editor/panels/components/effect-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-section.tsx#L1); PropertyRow → [apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx#L1); MaskEditor → [apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-editor.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); NumericField → [apps/editor-ui/src/components/ui/numeric-field.tsx:1](../apps/editor-ui/src/components/ui/numeric-field.tsx#L1); EffectParamGesture → [apps/editor-ui/src/features/editor/engine/effect-param-coalescer.ts:1](../apps/editor-ui/src/features/editor/engine/effect-param-coalescer.ts#L1); ParamStopwatch → [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/effects-tab/part_02.tsx:1](../apps/editor-ui/src/features/editor/panels/effects-tab/part_02.tsx#L1) — SubTab → [apps/editor-ui/src/features/editor/panels/effects-tab/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/effects-tab/part_01.tsx#L1); EffectCard → [apps/editor-ui/src/features/editor/panels/effects-tab/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/effects-tab/part_01.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); ChevronDown, ChevronRight, Search, Star, Timer → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); TAB_GLYPHS → [apps/editor-ui/src/components/shared/octavius-icons.tsx:1](../apps/editor-ui/src/components/shared/octavius-icons.tsx#L1); AdoptedTransitionBrowser → [apps/editor-ui/src/features/editor/panels/adopted-transition-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/adopted-transition-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx#L1) — KeyframeStripRuler → [apps/editor-ui/src/features/editor/panels/keyframe-strip-ruler.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-strip-ruler.tsx#L1); KeyframeTimelineLane → [apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx:1](../apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx#L1) — PropertyGroup → [apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:1](../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts#L1); KeyframeTimelineLane → [apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx:1](../apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx#L1); SelectedKeyframeDetail → [apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx:1](../apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/preset-gallery-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/preset-gallery-panel.tsx#L1) — ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/project-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/project-panel.tsx#L1) — ChevronDown, ChevronRight, FileAudio, Film, Folder, FolderInput, FolderOpen, FolderPlus, Grid3X3, Image, Layers, List, Palette, Pencil, Plus, Search, Trash2, Upload, Video → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); StudioAssetRow → [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1); EffectsTab → [apps/editor-ui/src/features/editor/panels/effects-tab/index.tsx:1](../apps/editor-ui/src/features/editor/panels/effects-tab/index.tsx#L1); MetadataFields, SortState → [apps/editor-ui/src/features/editor/panels/project-panel-menu-model.ts:1](../apps/editor-ui/src/features/editor/panels/project-panel-menu-model.ts#L1)
- [apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/rotoscope/rotoscope-panel.tsx#L1) — AlertTriangle, Brush, Check, ChevronRight, Eraser, GripVertical, ImageDown, Loader2, MousePointer2, Redo2, Scissors, Undo2, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Tooltip, TooltipContent, TooltipProvider, TooltipTrigger → [apps/editor-ui/src/components/ui/tooltip.tsx:1](../apps/editor-ui/src/components/ui/tooltip.tsx#L1); Clip → [apps/editor-ui/src/features/editor/engine/engine-core.ts:1](../apps/editor-ui/src/features/editor/engine/engine-core.ts#L1); ClipFrameProvider, MaskPreviewMode, MediaPipeSegmentationEngine, RotoscopeState → [apps/editor-ui/src/features/editor/rotoscope/browser/index.ts:1](../apps/editor-ui/src/features/editor/rotoscope/browser/index.ts#L1)
- [apps/editor-ui/src/features/editor/panels/session-health-notice.tsx:1](../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx#L1) — NativeSessionStats → [apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts:1](../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L1)
- [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-chrome.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-chrome.tsx#L1) — PatchingState → [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-model.ts:1](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-model.ts#L1)
- [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx#L1) — TransportButton → [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-chrome.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-chrome.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx#L1) — WebGPUPreviewCanvas → [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:1](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L1); SourceMonitorHeader, SourcePatchingPanel, SourceRuler → [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-chrome.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-chrome.tsx#L1); SourceActionStrip, SourceInfoRow, SourceTransportRow, SourceViewportOverlays → [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-controls.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx#L1) — ScrollArea → [apps/editor-ui/src/components/ui/scroll-area.tsx:1](../apps/editor-ui/src/components/ui/scroll-area.tsx#L1); TextSection → [apps/editor-ui/src/features/editor/panels/components/text-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/text-section.tsx#L1); TransformSection → [apps/editor-ui/src/features/editor/panels/components/transform-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/transform-section.tsx#L1); SpacingSection → [apps/editor-ui/src/features/editor/panels/components/spacing-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/spacing-section.tsx#L1); EffectsSection → [apps/editor-ui/src/features/editor/panels/components/effects-section/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effects-section/index.tsx#L1); FormatSection → [apps/editor-ui/src/features/editor/panels/components/format-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/format-section.tsx#L1); ColorsSection → [apps/editor-ui/src/features/editor/panels/components/colors-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/colors-section.tsx#L1); BackgroundSection → [apps/editor-ui/src/features/editor/panels/components/background-section/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/background-section/index.tsx#L1); LayoutSection → [apps/editor-ui/src/features/editor/panels/components/layout-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/layout-section.tsx#L1); CaptionPreview → [apps/editor-ui/src/features/editor/panels/caption-preview.tsx:1](../apps/editor-ui/src/features/editor/panels/caption-preview.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/subtitle-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/subtitle-panel.tsx#L1) — Tabs, TabsContent, TabsList, TabsTrigger → [apps/editor-ui/src/components/ui/tabs.tsx:1](../apps/editor-ui/src/components/ui/tabs.tsx#L1); SubtitleEditPanel → [apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx#L1); PresetGalleryPanel → [apps/editor-ui/src/features/editor/panels/preset-gallery-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/preset-gallery-panel.tsx#L1); AnimationGalleryPanel → [apps/editor-ui/src/features/editor/panels/animation-gallery-panel/index.tsx:1](../apps/editor-ui/src/features/editor/panels/animation-gallery-panel/index.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx#L1) — AnimationsSection → [apps/editor-ui/src/features/editor/panels/components/animations-section/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/animations-section/index.tsx#L1); BackgroundSection → [apps/editor-ui/src/features/editor/panels/components/background-section/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/background-section/index.tsx#L1); ColorsSection → [apps/editor-ui/src/features/editor/panels/components/colors-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/colors-section.tsx#L1); EffectsSection → [apps/editor-ui/src/features/editor/panels/components/effects-section/index.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effects-section/index.tsx#L1); FormatSection → [apps/editor-ui/src/features/editor/panels/components/format-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/format-section.tsx#L1); PresetsSection → [apps/editor-ui/src/features/editor/panels/components/presets-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/presets-section.tsx#L1); TextSection → [apps/editor-ui/src/features/editor/panels/components/text-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/text-section.tsx#L1); TransformSection → [apps/editor-ui/src/features/editor/panels/components/transform-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/transform-section.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/timeline-markers.tsx:1](../apps/editor-ui/src/features/editor/panels/timeline-markers.tsx#L1) — MarkerColor, TimelineMarker → [apps/editor-ui/src/features/editor/engine/index.ts:1](../apps/editor-ui/src/features/editor/engine/index.ts#L1)
- [apps/editor-ui/src/features/editor/panels/transition-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/transition-panel.tsx#L1) — ArrowRight, Check, ChevronDown, ChevronLeft, Film, MoreHorizontal, Trash2, Undo2 → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); OctaviusCompose → [apps/editor-ui/src/components/shared/octavius-icons.tsx:1](../apps/editor-ui/src/components/shared/octavius-icons.tsx#L1); Tabs, TabsContent, TabsList, TabsTrigger → [apps/editor-ui/src/components/ui/tabs.tsx:1](../apps/editor-ui/src/components/ui/tabs.tsx#L1); StudioDropdown, StudioDropdownItem, StudioIconButton, StudioNumericInput, StudioSection, StudioSegmentedControl, StudioSegmentedItem, StudioSlider, StudioToggle → [apps/editor-ui/src/components/ui/studio.tsx:1](../apps/editor-ui/src/components/ui/studio.tsx#L1); Clip → [apps/editor-ui/src/features/editor/engine/engine-core.ts:1](../apps/editor-ui/src/features/editor/engine/engine-core.ts#L1); AdoptedTransitionBrowser → [apps/editor-ui/src/features/editor/panels/adopted-transition-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/adopted-transition-panel.tsx#L1); KeyframePanel → [apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx#L1); CurveTab → [apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx#L1)
- [apps/editor-ui/src/features/editor/panels/video-scopes-panel/part_01.tsx:1](../apps/editor-ui/src/features/editor/panels/video-scopes-panel/part_01.tsx#L1) — Move, Settings, X → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1)
- [apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx:1](../apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx#L1) — ClipMasks, Mask → [apps/editor-ui/src/features/editor/engine/engine-core.ts:1](../apps/editor-ui/src/features/editor/engine/engine-core.ts#L1); MaskOverlay → [apps/editor-ui/src/features/editor/player/mask-overlay.tsx:1](../apps/editor-ui/src/features/editor/player/mask-overlay.tsx#L1)
- [apps/editor-ui/src/features/editor/player/mask-overlay.tsx:1](../apps/editor-ui/src/features/editor/player/mask-overlay.tsx#L1) — Mask → [apps/editor-ui/src/features/editor/engine/engine-core.ts:1](../apps/editor-ui/src/features/editor/engine/engine-core.ts#L1)
- [apps/editor-ui/src/features/editor/player/preview-drawing-overlay.tsx:1](../apps/editor-ui/src/features/editor/player/preview-drawing-overlay.tsx#L1) — Mask → [apps/editor-ui/src/features/editor/engine/engine-core.ts:1](../apps/editor-ui/src/features/editor/engine/engine-core.ts#L1)
- [apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx:1](../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L1) — BlitRenderer, ViewportRefs → [apps/editor-ui/src/features/editor/player/preview-blit-renderers.ts:1](../apps/editor-ui/src/features/editor/player/preview-blit-renderers.ts#L1); FrameIdentity, PreviewStreamBinding → [apps/editor-ui/src/features/editor/player/preview-context.ts:1](../apps/editor-ui/src/features/editor/player/preview-context.ts#L1)
- [apps/editor-ui/src/features/editor/scene/guides/GuidesPopover.tsx:1](../apps/editor-ui/src/features/editor/scene/guides/GuidesPopover.tsx#L1) — Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); Switch → [apps/editor-ui/src/components/ui/switch.tsx:1](../apps/editor-ui/src/components/ui/switch.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1); PreviewGuideState → [apps/editor-ui/src/features/editor/scene/guides/types.ts:1](../apps/editor-ui/src/features/editor/scene/guides/types.ts#L1)
- [apps/editor-ui/src/features/editor/scene/interactions.tsx:1](../apps/editor-ui/src/features/editor/scene/interactions.tsx#L1) — SelectionInfo → [apps/editor-ui/src/features/editor/utils/target.ts:1](../apps/editor-ui/src/features/editor/utils/target.ts#L1)
- [apps/editor-ui/src/features/editor/scene/monitor-view-menu.tsx:1](../apps/editor-ui/src/features/editor/scene/monitor-view-menu.tsx#L1) — ChevronDown → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Popover, PopoverContent, PopoverTrigger → [apps/editor-ui/src/components/ui/popover.tsx:1](../apps/editor-ui/src/components/ui/popover.tsx#L1); DisplayModeControl → [apps/editor-ui/src/features/editor/scene/display-mode-control.tsx:1](../apps/editor-ui/src/features/editor/scene/display-mode-control.tsx#L1); PreviewQualityControl → [apps/editor-ui/src/features/editor/scene/preview-quality-control.tsx:1](../apps/editor-ui/src/features/editor/scene/preview-quality-control.tsx#L1); ScaleControl → [apps/editor-ui/src/features/editor/scene/scale-control.tsx:1](../apps/editor-ui/src/features/editor/scene/scale-control.tsx#L1)
- [apps/editor-ui/src/features/editor/scene/preview-transport.tsx:1](../apps/editor-ui/src/features/editor/scene/preview-transport.tsx#L1) — Slider → [apps/editor-ui/src/components/ui/slider.tsx:1](../apps/editor-ui/src/components/ui/slider.tsx#L1); MonitorViewMenu → [apps/editor-ui/src/features/editor/scene/monitor-view-menu.tsx:1](../apps/editor-ui/src/features/editor/scene/monitor-view-menu.tsx#L1); GuidesPopover → [apps/editor-ui/src/features/editor/scene/guides/GuidesPopover.tsx:1](../apps/editor-ui/src/features/editor/scene/guides/GuidesPopover.tsx#L1)
- [apps/editor-ui/src/features/editor/scene/scene.tsx:1](../apps/editor-ui/src/features/editor/scene/scene.tsx#L1) — DisplayMode → [apps/editor-ui/src/features/editor/player/preview-geometry.ts:1](../apps/editor-ui/src/features/editor/player/preview-geometry.ts#L1); MonitorCompareProvider → [apps/editor-ui/src/features/editor/player/monitor-compare.tsx:1](../apps/editor-ui/src/features/editor/player/monitor-compare.tsx#L1); HSLEyedropperOverlay → [apps/editor-ui/src/features/editor/player/components/hsl-eyedropper-overlay.tsx:1](../apps/editor-ui/src/features/editor/player/components/hsl-eyedropper-overlay.tsx#L1); PreviewDrawingOverlay → [apps/editor-ui/src/features/editor/player/preview-drawing-overlay.tsx:1](../apps/editor-ui/src/features/editor/player/preview-drawing-overlay.tsx#L1); MaskOverlayHost → [apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx:1](../apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx#L1); NativeMaskInteraction → [apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx:1](../apps/editor-ui/src/features/editor/player/native-mask-interaction.tsx#L1); NativeOverlay → [apps/editor-ui/src/features/editor/scene/guides/native-overlay-geometry.ts:1](../apps/editor-ui/src/features/editor/scene/guides/native-overlay-geometry.ts#L1); ObjectSelectionOverlay → [apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx:1](../apps/editor-ui/src/features/editor/player/object-selection-overlay.tsx#L1); Board → [apps/editor-ui/src/features/editor/scene/board.tsx:1](../apps/editor-ui/src/features/editor/scene/board.tsx#L1); SceneEmpty → [apps/editor-ui/src/features/editor/scene/empty.tsx:1](../apps/editor-ui/src/features/editor/scene/empty.tsx#L1); GuideLayer → [apps/editor-ui/src/features/editor/scene/guides/GuideLayer.tsx:1](../apps/editor-ui/src/features/editor/scene/guides/GuideLayer.tsx#L1); SceneInteractions → [apps/editor-ui/src/features/editor/scene/interactions.tsx:1](../apps/editor-ui/src/features/editor/scene/interactions.tsx#L1); MonitorGrid, MonitorGridMode → [apps/editor-ui/src/features/editor/scene/monitor-grid.tsx:1](../apps/editor-ui/src/features/editor/scene/monitor-grid.tsx#L1); NativePreviewSurface → [apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx:1](../apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx#L1); PreviewTransport → [apps/editor-ui/src/features/editor/scene/preview-transport.tsx:1](../apps/editor-ui/src/features/editor/scene/preview-transport.tsx#L1); SceneRef → [apps/editor-ui/src/features/editor/scene/scene.types.ts:1](../apps/editor-ui/src/features/editor/scene/scene.types.ts#L1)
- [apps/editor-ui/src/features/editor/settings/preferences-dialog.tsx:1](../apps/editor-ui/src/features/editor/settings/preferences-dialog.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Dialog, DialogClose, DialogContent, DialogDescription, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1); AudioOutputDeviceView → [apps/editor-ui/src/features/editor/bridge/native-audio-output.ts:1](../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L1)
- [apps/editor-ui/src/features/editor/settings/project-settings-dialog.tsx:1](../apps/editor-ui/src/features/editor/settings/project-settings-dialog.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Dialog, DialogClose, DialogContent, DialogDescription, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1)
- [apps/editor-ui/src/features/editor/settings/sequence-settings-dialog.tsx:1](../apps/editor-ui/src/features/editor/settings/sequence-settings-dialog.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Dialog, DialogClose, DialogContent, DialogDescription, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); Select, SelectContent, SelectItem, SelectTrigger, SelectValue → [apps/editor-ui/src/components/ui/select.tsx:1](../apps/editor-ui/src/components/ui/select.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/add-tracks-modal.tsx:1](../apps/editor-ui/src/features/editor/timeline/add-tracks-modal.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx:1](../apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Dialog, DialogContent, DialogHeader, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); PreviewRegion, SilenceAnalysisResult → [apps/editor-ui/src/features/editor/engine/silence-types.ts:1](../apps/editor-ui/src/features/editor/engine/silence-types.ts#L1); FadeCurve → [apps/editor-ui/src/features/editor/timeline/fade-curve.tsx:1](../apps/editor-ui/src/features/editor/timeline/fade-curve.tsx#L1); InteractiveWaveform → [apps/editor-ui/src/features/editor/timeline/interactive-waveform.tsx:1](../apps/editor-ui/src/features/editor/timeline/interactive-waveform.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/caption-import-dialog.tsx:1](../apps/editor-ui/src/features/editor/timeline/caption-import-dialog.tsx#L1) — Dialog, DialogContent, DialogDescription, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/clip-this-video-panel.tsx:1](../apps/editor-ui/src/features/editor/timeline/clip-this-video-panel.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Dialog, DialogContent, DialogDescription, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); ProgressBar → [apps/editor-ui/src/components/ui/progress-bar.tsx:1](../apps/editor-ui/src/components/ui/progress-bar.tsx#L1); ClipSetDto → [apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L1)
- [apps/editor-ui/src/features/editor/timeline/delete-track-modal.tsx:1](../apps/editor-ui/src/features/editor/timeline/delete-track-modal.tsx#L1) — Checkbox → [apps/editor-ui/src/components/ui/checkbox.tsx:1](../apps/editor-ui/src/components/ui/checkbox.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/header.tsx:1](../apps/editor-ui/src/features/editor/timeline/header.tsx#L1) — Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); AutoCaptionModal → [apps/editor-ui/src/features/editor/timeline/auto-caption-modal.tsx:1](../apps/editor-ui/src/features/editor/timeline/auto-caption-modal.tsx#L1); AutoCaptionConfig → [apps/editor-ui/src/features/editor/timeline/auto-caption-modal.tsx:1](../apps/editor-ui/src/features/editor/timeline/auto-caption-modal.tsx#L1); ModelSetupDialog → [apps/editor-ui/src/features/editor/captions/model-setup-dialog.tsx:1](../apps/editor-ui/src/features/editor/captions/model-setup-dialog.tsx#L1); CaptionProfileId → [apps/editor-ui/src/features/editor/bridge/native-captions-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L1); CaptionImportDialog → [apps/editor-ui/src/features/editor/timeline/caption-import-dialog.tsx:1](../apps/editor-ui/src/features/editor/timeline/caption-import-dialog.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx:1](../apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx#L1) — NativeWaveformPeaks → [apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts:1](../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L1); WaveformTile → [apps/editor-ui/src/features/editor/timeline/items/waveform-envelope.ts:1](../apps/editor-ui/src/features/editor/timeline/items/waveform-envelope.ts#L1)
- [apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx:1](../apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx#L1) — AudioWaveform → [apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx:1](../apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx#L1); ClipSpectrogram → [apps/editor-ui/src/features/editor/timeline/items/clip-spectrogram.tsx:1](../apps/editor-ui/src/features/editor/timeline/items/clip-spectrogram.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/timeline-context-menu-manager.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-context-menu-manager.tsx#L1) — ClipContextMenu → [apps/editor-ui/src/features/editor/timeline/clip-context-menu.tsx:1](../apps/editor-ui/src/features/editor/timeline/clip-context-menu.tsx#L1); AutoCutSilencePanel → [apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx:1](../apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx#L1); ClipThisVideoPanel → [apps/editor-ui/src/features/editor/timeline/clip-this-video-panel.tsx:1](../apps/editor-ui/src/features/editor/timeline/clip-this-video-panel.tsx#L1); RippleDeletePreviewPanel → [apps/editor-ui/src/features/editor/panels/ripple-delete-preview-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/ripple-delete-preview-panel.tsx#L1); RenameDialog, SpeedDialog → [apps/editor-ui/src/features/editor/timeline/timeline-dialogs.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-dialogs.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/timeline-header-toolbar.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-header-toolbar.tsx#L1) — Header → [apps/editor-ui/src/features/editor/timeline/header.tsx:1](../apps/editor-ui/src/features/editor/timeline/header.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/timeline-track-headers-column.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-track-headers-column.tsx#L1) — TrackHeaders → [apps/editor-ui/src/features/editor/timeline/track-headers/index.tsx:1](../apps/editor-ui/src/features/editor/timeline/track-headers/index.tsx#L1); TimecodeDisplay → [apps/editor-ui/src/features/editor/timeline/timeline-ruler-overlay.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-ruler-overlay.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/timeline-tracks-layer.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-tracks-layer.tsx#L1) — TimelineClip → [apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx:1](../apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx#L1); InLaneDropGhost, NewTrackPreviewLane → [apps/editor-ui/src/features/editor/timeline/track-preview-lane.tsx:1](../apps/editor-ui/src/features/editor/timeline/track-preview-lane.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/timeline.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline.tsx#L1) — PreviewRenderBar → [apps/editor-ui/src/features/editor/timeline/preview-render-bar.tsx:1](../apps/editor-ui/src/features/editor/timeline/preview-render-bar.tsx#L1); Ruler → [apps/editor-ui/src/features/editor/timeline/ruler.tsx:1](../apps/editor-ui/src/features/editor/timeline/ruler.tsx#L1); Playhead → [apps/editor-ui/src/features/editor/timeline/playhead.tsx:1](../apps/editor-ui/src/features/editor/timeline/playhead.tsx#L1); TimelineMarkersLayer → [apps/editor-ui/src/features/editor/panels/timeline-markers.tsx:1](../apps/editor-ui/src/features/editor/panels/timeline-markers.tsx#L1); ScrollAwareOverlay → [apps/editor-ui/src/features/editor/timeline/timeline-ruler-overlay.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-ruler-overlay.tsx#L1); TimelineOverlaysLayer → [apps/editor-ui/src/features/editor/timeline/timeline-overlays-layer.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-overlays-layer.tsx#L1); TimelineTracksLayer → [apps/editor-ui/src/features/editor/timeline/timeline-tracks-layer.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-tracks-layer.tsx#L1); TimelineContextMenuManager → [apps/editor-ui/src/features/editor/timeline/timeline-context-menu-manager.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-context-menu-manager.tsx#L1); TimelineHeaderToolbar → [apps/editor-ui/src/features/editor/timeline/timeline-header-toolbar.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-header-toolbar.tsx#L1); TimelineTrackHeadersColumn → [apps/editor-ui/src/features/editor/timeline/timeline-track-headers-column.tsx:1](../apps/editor-ui/src/features/editor/timeline/timeline-track-headers-column.tsx#L1); AudioRangeOverlay → [apps/editor-ui/src/features/editor/timeline/audio-range-overlay.tsx:1](../apps/editor-ui/src/features/editor/timeline/audio-range-overlay.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/track-headers/part_02.tsx:1](../apps/editor-ui/src/features/editor/timeline/track-headers/part_02.tsx#L1) — ContextMenu → [apps/editor-ui/src/features/editor/timeline/context-menu.tsx:1](../apps/editor-ui/src/features/editor/timeline/context-menu.tsx#L1); AddTracksModal → [apps/editor-ui/src/features/editor/timeline/add-tracks-modal.tsx:1](../apps/editor-ui/src/features/editor/timeline/add-tracks-modal.tsx#L1); DeleteTrackModal → [apps/editor-ui/src/features/editor/timeline/delete-track-modal.tsx:1](../apps/editor-ui/src/features/editor/timeline/delete-track-modal.tsx#L1); NewTrackPreviewHeaderRow → [apps/editor-ui/src/features/editor/timeline/track-preview-lane.tsx:1](../apps/editor-ui/src/features/editor/timeline/track-preview-lane.tsx#L1)
- [apps/editor-ui/src/features/editor/timeline/useClipAdoptionActions.tsx:1](../apps/editor-ui/src/features/editor/timeline/useClipAdoptionActions.tsx#L1) — AttributesDialog → [apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx:1](../apps/editor-ui/src/features/editor/menu-adoption/dialogs.tsx#L1)
- [apps/editor-ui/src/features/media-search/components/MediaResultCard.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaResultCard.tsx#L1) — AlertCircle, Download, ExternalLink, Loader2, Pause, Play → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1)
- [apps/editor-ui/src/features/media-search/components/MediaSearchPanel.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaSearchPanel.tsx#L1) — AlertTriangle, Check, ImageIcon, Loader2, Search → [apps/editor-ui/src/components/shared/premium-lucide.tsx:1](../apps/editor-ui/src/components/shared/premium-lucide.tsx#L1); MediaResultCard → [apps/editor-ui/src/features/media-search/components/MediaResultCard.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaResultCard.tsx#L1)
- [apps/editor-ui/src/features/media-search/components/MediaSourcesDialog.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaSourcesDialog.tsx#L1) — Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle → [apps/editor-ui/src/components/ui/dialog.tsx:1](../apps/editor-ui/src/components/ui/dialog.tsx#L1); Button → [apps/editor-ui/src/components/ui/button.tsx:1](../apps/editor-ui/src/components/ui/button.tsx#L1); Input → [apps/editor-ui/src/components/ui/input.tsx:1](../apps/editor-ui/src/components/ui/input.tsx#L1); Label → [apps/editor-ui/src/components/ui/label.tsx:1](../apps/editor-ui/src/components/ui/label.tsx#L1); MediaProviderId → [apps/editor-ui/src/features/media-search/state/media-sources-store.ts:1](../apps/editor-ui/src/features/media-search/state/media-sources-store.ts#L1)

### Appendix H — State symbol reference index

These are lexical references to exported state-related symbols. They include consumers, writers, type references and comments. Use the linked definitions to determine which references actually mutate or subscribe. Stores without these patterns and dynamically accessed symbols may be absent.

- [apps/editor-ui/src/features/browser-agent/workspace-visibility.ts:1](../apps/editor-ui/src/features/browser-agent/workspace-visibility.ts#L1) — `setBrowserWorkspaceOpen` (1 other files), `setBrowserWorkspaceMinimized` (2 other files), `useBrowserWorkspaceOpen` (3 other files), `useBrowserWorkspaceMinimized` (3 other files), `useBrowserWorkspaceVisible` (2 other files)
  - `setBrowserWorkspaceOpen` references — [apps/editor-ui/src/features/browser-agent/index.ts:1](../apps/editor-ui/src/features/browser-agent/index.ts#L1)
  - `setBrowserWorkspaceMinimized` references — [apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx:1](../apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx#L1), [apps/editor-ui/src/features/browser-agent/index.ts:1](../apps/editor-ui/src/features/browser-agent/index.ts#L1)
  - `useBrowserWorkspaceOpen` references — [apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx:1](../apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx#L1), [apps/editor-ui/src/features/browser-agent/index.ts:1](../apps/editor-ui/src/features/browser-agent/index.ts#L1), [apps/editor-ui/src/features/editor/menu-bar.tsx:1](../apps/editor-ui/src/features/editor/menu-bar.tsx#L1)
  - `useBrowserWorkspaceMinimized` references — [apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx:1](../apps/editor-ui/src/features/browser-agent/browser-agent-window.tsx#L1), [apps/editor-ui/src/features/browser-agent/index.ts:1](../apps/editor-ui/src/features/browser-agent/index.ts#L1), [apps/editor-ui/src/features/editor/menu-bar.tsx:1](../apps/editor-ui/src/features/editor/menu-bar.tsx#L1)
  - `useBrowserWorkspaceVisible` references — [apps/editor-ui/src/features/browser-agent/index.ts:1](../apps/editor-ui/src/features/browser-agent/index.ts#L1), [apps/editor-ui/src/features/editor/menu-bar.tsx:1](../apps/editor-ui/src/features/editor/menu-bar.tsx#L1)
- [apps/editor-ui/src/features/editor/ai/runtime/frame-capture.ts:1](../apps/editor-ui/src/features/editor/ai/runtime/frame-capture.ts#L1) — `useVisionQueue` (2 other files)
  - `useVisionQueue` references — [apps/editor-ui/src/features/editor/ai/hooks/use-agent-chat.ts:1](../apps/editor-ui/src/features/editor/ai/hooks/use-agent-chat.ts#L1), [apps/editor-ui/src/features/editor/ai/tools/visual-tools.ts:1](../apps/editor-ui/src/features/editor/ai/tools/visual-tools.ts#L1)
- [apps/editor-ui/src/features/editor/ai/runtime/usage-store.ts:1](../apps/editor-ui/src/features/editor/ai/runtime/usage-store.ts#L1) — `useUsageStore` (1 other files)
  - `useUsageStore` references — [apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/ai/skills/skills-store.ts:1](../apps/editor-ui/src/features/editor/ai/skills/skills-store.ts#L1) — `useSkillsStore` (1 other files)
  - `useSkillsStore` references — [apps/editor-ui/src/features/editor/ai/tools/skill-tools.ts:1](../apps/editor-ui/src/features/editor/ai/tools/skill-tools.ts#L1)
- [apps/editor-ui/src/features/editor/ai/store/ai-store.ts:1](../apps/editor-ui/src/features/editor/ai/store/ai-store.ts#L1) — `useAIStore` (6 other files), `getAIConnection` (1 other files)
  - `useAIStore` references — [apps/editor-ui/src/features/editor/ai/hooks/use-agent-chat.ts:1](../apps/editor-ui/src/features/editor/ai/hooks/use-agent-chat.ts#L1), [apps/editor-ui/src/features/editor/ai/ui/ai-input.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-input.tsx#L1), [apps/editor-ui/src/features/editor/ai/ui/ai-model-menu.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-model-menu.tsx#L1), [apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-panel.tsx#L1), [apps/editor-ui/src/features/editor/ai/ui/ai-settings-dialog.tsx:1](../apps/editor-ui/src/features/editor/ai/ui/ai-settings-dialog.tsx#L1), [apps/editor-ui/src/features/editor/editor.tsx:1](../apps/editor-ui/src/features/editor/editor.tsx#L1)
  - `getAIConnection` references — [apps/editor-ui/src/features/editor/ai/tools/visual-tools.ts:1](../apps/editor-ui/src/features/editor/ai/tools/visual-tools.ts#L1)
- [apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts:1](../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L1) — `useSourceMonitorStore` (2 other files)
  - `useSourceMonitorStore` references — [apps/editor-ui/src/features/editor/panels/project-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/project-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx:1](../apps/editor-ui/src/features/editor/panels/source-monitor/SourceMonitor.tsx#L1)
- [apps/editor-ui/src/features/editor/store/use-font-library.ts:1](../apps/editor-ui/src/features/editor/store/use-font-library.ts#L1) — `useFontLibrary` (1 other files)
  - `useFontLibrary` references — [apps/editor-ui/src/features/editor/panels/components/text-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/text-section.tsx#L1)
- [apps/editor-ui/src/features/editor/store/use-keyframe-selection.ts:1](../apps/editor-ui/src/features/editor/store/use-keyframe-selection.ts#L1) — `useKeyframeSelection` (4 other files), `useKeyframePanelFocus` (2 other files)
  - `useKeyframeSelection` references — [apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx:1](../apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx#L1)
  - `useKeyframePanelFocus` references — [apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/transition-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/transition-panel.tsx#L1)
- [apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:1](../apps/editor-ui/src/features/editor/store/use-keyframe-store.ts#L1) — `getDefaultValue` (1 other files), `getKeyframesVersion` (3 other files), `hydrateFromProject` (1 other files), `getKeyframesDirect` (3 other files), `getKeyframeClipboard` (0 other files), `getAnimatedPropertiesForClip` (3 other files), `useKeyframeStore` (20 other files)
  - `getDefaultValue` references — [apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx:1](../apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx#L1)
  - `getKeyframesVersion` references — [apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx:1](../apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx#L1)
  - `hydrateFromProject` references — [apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts:1](../apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts#L1)
  - `getKeyframesDirect` references — [apps/editor-ui/src/features/editor/control-item/common/mask-tracking-actions.ts:1](../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-actions.ts#L1), [apps/editor-ui/src/features/editor/control-item/common/mask-tracking-keyframes.ts:1](../apps/editor-ui/src/features/editor/control-item/common/mask-tracking-keyframes.ts#L1), [apps/editor-ui/src/features/editor/player/mask-tracking.ts:1](../apps/editor-ui/src/features/editor/player/mask-tracking.ts#L1)
  - `getAnimatedPropertiesForClip` references — [apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx#L1)
  - `useKeyframeStore` references — [apps/editor-ui/src/features/editor/control-item/common/mask-property-row.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-property-row.tsx#L1), [apps/editor-ui/src/features/editor/control-item/common/mask-track-controls.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/mask-track-controls.tsx#L1), [apps/editor-ui/src/features/editor/control-item/common/single-mask-editor.tsx:1](../apps/editor-ui/src/features/editor/control-item/common/single-mask-editor.tsx#L1), [apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx:1](../apps/editor-ui/src/features/editor/curves/graph/curve-tab.tsx#L1), [apps/editor-ui/src/features/editor/curves/use-curve-staging.ts:1](../apps/editor-ui/src/features/editor/curves/use-curve-staging.ts#L1), [apps/editor-ui/src/features/editor/panels/components/camera-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/camera-blur-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/directional-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/directional-blur-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx:1](../apps/editor-ui/src/features/editor/panels/components/effect-keyframe-control.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/extract-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/extract-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/gaussian-blur-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/gaussian-blur-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx:1](../apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/reduce-flicker-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/reduce-flicker-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx:1](../apps/editor-ui/src/features/editor/panels/components/selected-keyframe-detail.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/tint-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/tint-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/transform-section.tsx:1](../apps/editor-ui/src/features/editor/panels/components/transform-section.tsx#L1), [apps/editor-ui/src/features/editor/panels/components/unsharp-mask-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/components/unsharp-mask-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/effect-controls-panel.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-editor-strip.tsx#L1), [apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx:1](../apps/editor-ui/src/features/editor/panels/keyframe-panel.tsx#L1), [apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx:1](../apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx#L1)
- [apps/editor-ui/src/features/media-search/state/media-search-store.ts:1](../apps/editor-ui/src/features/media-search/state/media-search-store.ts#L1) — `useMediaSearchStore` (3 other files), `getMediaResultByRef` (2 other files), `getLatestMediaResults` (0 other files)
  - `useMediaSearchStore` references — [apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts:1](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts#L1), [apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts:1](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts#L1), [apps/editor-ui/src/features/media-search/components/MediaSearchPanel.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaSearchPanel.tsx#L1)
  - `getMediaResultByRef` references — [apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts:1](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_01.ts#L1), [apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts:1](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts#L1)
- [apps/editor-ui/src/features/media-search/state/media-sources-store.ts:1](../apps/editor-ui/src/features/media-search/state/media-sources-store.ts#L1) — `useMediaSourcesStore` (2 other files), `getMediaProviderKey` (0 other files)
  - `useMediaSourcesStore` references — [apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts:1](../apps/editor-ui/src/features/editor/ai/tools/media-search-tools/part_02.ts#L1), [apps/editor-ui/src/features/media-search/components/MediaSourcesDialog.tsx:1](../apps/editor-ui/src/features/media-search/components/MediaSourcesDialog.tsx#L1)
