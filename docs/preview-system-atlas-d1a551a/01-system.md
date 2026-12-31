# 01 System and connections

## 1. Whole application boundary

```mermaid
flowchart TD
 UI[Editor controls and panel layout] -->|Tauri commands| T[Native transport and project state]
 UI -->|bounds, visibility, guide geometry| W[Native surface host]
 T --> C[Playback clock]
 C -->|desired frame key| S[Latest target scheduler]
 T -->|paused still request| ST[Still acquisition]
 S --> R[Live render worker]
 ST --> R2[Still render context]
 T --> SNAP[Project snapshot and provider slots]
 SNAP --> R
 SNAP --> R2
 R --> E[Scene evaluation and renderer]
 R2 --> E2[Scene evaluation and renderer]
 E --> D[Frame providers]
 E2 --> D
 D --> G[GStreamer video or image provider]
 E --> GPU[GPU render output]
 E2 --> GPU
 GPU --> RING[Bounded live frame ring]
 RING --> P[Delivery and identity checks]
 P --> W
 W -->|swapchain present| OS[Windows compositor]
 OS --> SCREEN[Physical monitor]
 P --> TAP[Last accepted program frame]
 TAP --> INSPECT[Scopes and eyedropper]
 T --> A[Audio session]
 A --> DEV[Audio device callback]
 DEV -->|valid clock observation| C
```

The arrows from still rendering to the GPU share rendering infrastructure, while still requests have their own scheduling and cancellation. A still can present directly through the native gate. The tap retains the accepted program image without editor guides. Windows composition and physical scanout occur after the application present call.

Sources [transport](../../apps/desktop/src-tauri/src/state/transport.rs), [clock](../../apps/desktop/src-tauri/src/playback_clock.rs), [live worker](../../apps/desktop/src-tauri/src/preview_loop/render.rs), [still command](../../apps/desktop/src-tauri/src/commands/preview.rs#L560), [delivery](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs).

## 2. UI and native control

```mermaid
sequenceDiagram
 participant U as Editor UI
 participant B as Tauri bridge
 participant T as Transport
 participant C as Clock
 participant R as Render worker
 participant W as Native surface
 U->>B: play, pause, seek or step
 B->>T: Apply transport transition
 T-->>B: PlaybackTransport
 B-->>U: Reconcile transport state
 C->>T: Read playing state and clock
 C->>R: Publish desired frame key
 U->>B: Surface bounds and visibility
 B->>W: Reconcile child HWND and swapchain
 R->>W: Deliver validated GPU frame
 W-->>T: Native presentation result
```

The UI uses [transport driver](../../apps/editor-ui/src/features/editor/player/native-transport-driver.ts), [scrub controller](../../apps/editor-ui/src/features/editor/player/native-preview-scrub.ts) and [surface host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts). The native command boundary is [playback](../../apps/desktop/src-tauri/src/commands/playback.rs) and [surface commands](../../apps/desktop/src-tauri/src/preview_surface/commands.rs). Responses and events synchronize state. Frame pixels do not travel in the transport response.

## 3. Project and clip dependencies

```mermaid
flowchart LR
 P[Project and ProjectState] -->|revision and project epoch| S[RenderSnapshot]
 A[Project-owned asset paths] --> V[Provider slots]
 V --> S
 F[Font store] --> S
 S --> I[Active clip interval index]
 I --> M[Source time and keyframes]
 M --> D[Provider cursor per clip use]
 M --> E[Transforms, effects, masks and transitions]
 D --> R[Renderer]
 E --> R
 R --> O[Program texture]
```

The snapshot builder resolves assets and can serve a same-project previous snapshot during rebuilding. Source identity and cursor identity differ when the same file is used at multiple positions. See [snapshot](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs), [builder](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs), [slots](../../apps/desktop/src-tauri/src/media_providers/slots.rs), [source time](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs).

## 4. Distinct output paths

```mermaid
flowchart TD
 E[Scene evaluation and rendering] --> L[Live output]
 E --> S[Paused still]
 E --> X[Private export inspection]
 L --> R[Live ring and delivery]
 R --> N[Native swapchain]
 S --> G[Still generation and presentation gate]
 G --> N
 X --> Q[Private CPU output or encoding]
 N --> A[Accepted frame tap]
 A --> I[Inspection readback on demand]
 E -.-> C[Separate pre-render cache service]
 C -.->|eligible cached still| S
```

Solid arrows show output categories. The dashed cache path is conditional on request mode. [Still execution](../../apps/desktop/src-tauri/src/state/render.rs) and [preview cache service](../../apps/desktop/src-tauri/src/preview_render/service.rs) have different ownership. Export can share decoder, scene and GPU code while requiring ordered complete output. A successful Preview does not establish export parity.
