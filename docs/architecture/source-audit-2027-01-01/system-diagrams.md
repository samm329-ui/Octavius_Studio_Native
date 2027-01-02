# System diagrams

## 1. Desktop system boundary

```mermaid
flowchart TB
  U[Editor user] --> UI[React / TypeScript editor]
  UI --> F[Dispatch facade and native clients]
  F -->|Tauri invoke, commands and DTOs| H[Tauri Rust host]
  H --> S[octavius-app Store: project, revision, history]
  S --> R[octavius-core reducer and model]
  H -->|project-changed: revision and slices| UI
  H -->|project envelope on refresh| F
  H --> T[Transport and playback clock]
  T --> A[Native audio session and device]
  T --> W[Preview render worker]
  S --> P[Revisioned render snapshot]
  P --> W
  W --> E[Evaluation and renderer]
  E --> D[Media frame providers]
  E --> G[GPU or CPU raster path]
  G --> N[Native program surface when active]
  N --> OS[Win32 child surface]
  UI -->|layout bounds and visibility| N
  H --> X[Export queue and job]
  S -->|frozen project| X
  X --> V[Export evaluation and rendering]
  V --> D
  X --> AM[Offline audio mix]
  V --> M[Encoder and muxer]
  AM --> M
  M --> O[Validated output files]
  X -->|progress and completion| UI
  H --> VCS[Version store and project persistence]
  H --> AI[AI, caption, clipping, media and browser services]
  AI -.->|tool result or edit request| UI
```

The renderer and decoder crates are shared building blocks. This drawing does not imply that an export job consumes the live preview's frame buffers or that every AI tool executes in Rust. The native surface is conditional on platform, attachment and successful presentation. See the separate source-monitor path below.

## 2. Editing, acknowledgement and history

```mermaid
sequenceDiagram
  participant P as Panel or timeline
  participant F as Dispatch facade
  participant C as Native content router
  participant H as Tauri dispatch_fenced
  participant S as Store and reducer
  participant M as Revision mirror
  P->>F: EditorCommand / gesture batch
  F->>C: Route content command
  C->>H: transaction ID, expected fence, command
  H->>S: Validate and dispatch under store lock
  S->>S: Reduce, update history and revision
  S-->>H: Receipt and fence
  H-->>C: Applied / no-op / rejection
  H-->>M: project-changed if revision advanced
  M->>H: Request project envelope or changed slices
  H-->>M: Native projection
  M-->>P: Refresh UI projection
  Note over C,H: On uncertain response, look up transaction status and resync
```

Presentation-only commands can stay local. The facade distinguishes command classes and supports optimistic presentation and reconciliation. Undo and redo use dedicated native history commands. Gesture batches and scoped edits have separate boundaries.

## 3. Live program playback and presentation

```mermaid
flowchart LR
  UI[Transport controls] --> IPC[play / pause / seek]
  IPC --> T[Native transport state]
  T --> C[Playback clock]
  A[Audio session / device clock when ready] --> C
  C -->|tick and anchor events| UI
  C --> W[Render worker and scheduler]
  S[Revisioned project snapshot] --> W
  W --> R[PreviewRenderContext]
  R --> E[EvaluationEngine]
  E --> F[EvaluatedFrame]
  F --> RP[RenderPipeline]
  RP --> MP[FrameProvider / media decode]
  RP --> GPU[GPU texture or CPU pixels]
  GPU --> B[Preview delivery ring]
  B --> V[Identity and deadline checks]
  V -->|GPU texture, active surface| N[Native swapchain presenter]
  N --> D[Display]
  UI -->|bounds, visibility, mask interaction| N
  V -.->|no native presentation| DROP[Skip or drop live frame]
```

The live delivery code does not automatically route a missed native presentation through a browser frame stream. GPU availability, texture production and surface activation matter. Audio clock mastery is conditional. The clock and worker are separate from the project reducer.

## 4. Stills, source monitor and alternate delivery

```mermaid
flowchart TB
  UI[Monitor UI] --> C[Preview / source commands]
  C --> S[Scheduled still or source decoding]
  S --> R[Native render or frame provider]
  R -->|program still, native surface available| N[Native presenter]
  R -.->|explicit snapshot or export inspection| PNG[Encoded still / readback]
  S -.->|source or alternate canvas attachment| CH[Tauri channel stream]
  CH -.->|frame validation and upload| W[WebGPU canvas]
  W --> UI
  UI -->|ack / fetched / detach| CH
```

The program surface, source monitor and WebGPU canvas are not interchangeable. The source monitor imports the canvas component. Registered stream commands alone do not establish that live program playback uses them. The current live delivery path has no automatic browser fallback on a native presentation miss.

## 5. Offline export

```mermaid
flowchart TB
  UI[Export workspace] --> C[octavius_export_start]
  C --> Q[Queue and frozen project snapshot]
  Q --> P[Preflight, admission and settings]
  P --> S[project_to_state and audio snapshot]
  S --> E[EvaluationEngine per frame]
  E --> R[RenderPipeline]
  R --> D[Media providers and matte provider]
  R --> G[GPU or CPU render]
  S --> A[Offline audio mixer]
  G --> B[Pixel format boundary]
  B --> M[Streaming encoder / muxer or image sequence]
  A --> M
  M --> V[Validate and publish output]
  V --> J[Job settlement]
  J -->|export-progress / export-done| UI
```

Export uses the native export runtime with a job-local snapshot, evaluation and renderer. It does not play the timeline to record it. Output format, device support, preflight and cancellation can change the path or reject the job.

## 6. Version history and persistence

```mermaid
flowchart LR
  UI[History and project UI] --> C[Tauri project and VCS commands]
  C --> S[Current Store]
  S --> H[Undo / redo history]
  C --> V[octavius-vcs engine]
  V --> F[Versioned project data on disk]
  C --> P[Persistence operations and project files]
  V -->|restore or branch switch| C
  C -->|replace after fence checks| S
  C -->|vcs-changed / project-changed| UI
  UI -.->|historical preview request| C
  C -.->|isolated historical project| HP[Historical preview or export]
```

Undo history and persistent version history are distinct systems. Historical preview can restrict editing and use an isolated project, rather than mutating the current project for each preview frame.

## 7. Frame evaluation and rasterization

```mermaid
flowchart TB
  P[Core Project] --> S[project_to_state]
  S --> C[ProjectState in render snapshot]
  T[FrameContext: time, fps, canvas, fonts] --> E
  C --> E[EvaluationEngine]
  E --> I[Revision-indexed candidate selection when used]
  I --> CE[Clip evaluation]
  E -.->|unindexed path| CE
  CE --> K[Keyframes, effects and typography]
  K --> TR[Transition evaluation]
  TR --> F[EvaluatedFrame]
  F --> RS[Preview raster scaling when applicable]
  RS --> R[RenderPipeline]
  F -->|export frame| R
  R --> PR[Provider key and source time]
  PR --> D[FrameProvider]
  D --> R
  R --> B[Backend selection]
  B --> GPU[GPU graph]
  B --> CPU[CPU renderer when supported]
  GPU --> O[RenderedFrame]
  CPU --> O
  O -->|live texture| N[Native presenter]
  O -->|export pixel conversion| M[Encoder]
```

The indexed and unindexed paths share clip evaluation. The preview context can reuse the evaluator and renderer. Frame-specific feature checks can force CPU execution or reject an unsupported quality profile. The frame provider is called by the rendering path, and can decode, cache or fail. Preview scaling is applied to evaluated geometry before raster allocation.

## 8. Audio device and offline mix

```mermaid
flowchart LR
  P[Project audio structure] --> S[project_to_audio_snapshot]
  S --> L[AudioSession preparation]
  L --> B[Prepared clip windows]
  B --> FX[Clip and track DSP]
  FX --> Q[PCM output buffer]
  Q --> D[Native device sink]
  D --> C[Device clock when ready]
  C --> T[Playback clock]
  T --> V[Video frame scheduling]
  S --> A[Offline AudioMixer]
  A --> W[Bounded mix windows]
  W --> F[Temporary PCM file]
  F --> M[Export muxer]
```

The two paths share project semantics and processing components but have different scheduling and output lifetimes. Live updates can use audio session parameter commands. Export renders a frozen job snapshot and does not use the device clock.

## 9. Matte and typography data

```mermaid
flowchart TB
  UI[Text, subtitle and mask controls] --> C[Semantic commands]
  C --> R[Core reducers and validation]
  R --> P[Project clip data and keyframes]
  P --> S[Scene projection]
  S --> E[Frame evaluation]
  F[Font metadata and cached font files] --> FS[Renderer font store]
  FS --> E
  FS --> T[Text rasterization]
  E --> T
  P --> MR[Matte references]
  MR --> MP[Preview or export matte provider]
  MP --> REND[Renderer compositing]
  E --> REND
  T --> REND
```

Mask tracking and staging produce or reference matte data through separate commands. A matte provider supplies frames during rendering. Font discovery and font availability can affect output, so shared evaluation does not by itself prove identical typography on every machine.
