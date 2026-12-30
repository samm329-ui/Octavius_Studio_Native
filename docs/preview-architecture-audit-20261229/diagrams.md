# Diagrams and event lifecycles

Arrows show source-level calls, data or control, not measured execution. Dashed branches denote conditional or separate paths. References and contracts appear in [contracts](contracts.md).

## 1. Architecture

```mermaid
flowchart LR
 UI[Editor transport and scrub] -->|Tauri invoke| IPC[Native commands]
 IPC --> T[Transport and generation]
 T --> C[Playback clock]
 C --> K[Desired frame key]
 K --> R[Live render worker]
 IPC --> S[Scheduled still]
 R --> A[Project snapshot]
 S --> A
 A --> P[Provider slots]
 P --> G[GStreamer video / image provider]
 G --> E[Scene evaluation and render]
 A --> E
 E --> Q[Live delivery ring]
 Q --> D[Delivery worker]
 S --> N[Native surface]
 D --> N
 N --> W[Win32 swapchain]
 W --> M[Desktop compositor and display]
 N --> V[Accepted state and inspection tap]
 T --> AU[Audio session]
 AU --> C
 AU --> DEV[Device callback]
 IPC -.-> X[Private export inspection]
 X --> E
```

## 2. Frame processing

```mermaid
flowchart TD
 A[Timeline time and project epoch] --> B[Snapshot and active clips]
 B --> C[Resolve source time per clip]
 C --> D[Provider cursor and frame]
 D --> E[Pixel interpretation and conversion]
 E --> F[Transforms, effects, transitions, compositing]
 F --> G[RenderedFrame texture and optional CPU payload]
 G --> H{Current and admitted?}
 H -->|No| I[Discard or cancel]
 H -->|Yes live| J[Ring and delivery decision]
 H -->|Yes still| K[Still presentation gate]
 J --> L[Native surface blit and overlay]
 K --> L
 L --> M[Present return]
 M --> N[Monitor state and tap]
 M -.-> O[Desktop composition, unverified]
```

## 3. API dependencies

```mermaid
flowchart LR
 A[native-transport-driver] --> B[octavius_playback_*]
 C[native-preview-scrub] --> D[octavius_render_frame]
 B --> E[state/transport]
 D --> F[render_scheduler]
 E --> G[playback_clock]
 F --> H[state/render]
 G --> I[preview_loop/render]
 H --> J[ensure_snapshot_with_budget]
 I --> J
 J --> K[MediaProviderCache]
 K --> L[FrameProvider]
 H --> M[render_frame_cancellable]
 I --> M
 M --> N[PreviewRenderContext]
 N --> O[renderer and GPU executor]
 O --> P[SurfacePresenter]
```

## 4. Threads and synchronization

```mermaid
sequenceDiagram
 participant UI as WebView UI
 participant IPC as Tauri command
 participant Clock as Playback clock
 participant Render as Render worker
 participant Gst as GStreamer reader
 participant Deliver as Delivery worker
 participant GPU as GPU queue / surface
 UI->>IPC: transport or still request
 IPC->>Clock: update transport / wake
 Clock->>Render: publish desired key
 Render->>Gst: request or nonblocking peek
 Gst-->>Render: queued frame or not ready
 Render->>Deliver: bounded ring publication
 Deliver->>GPU: acquire, blit, submit, present
 GPU-->>Deliver: present result
 Note over Render,Deliver: epoch and revision checks at boundaries
 Note over GPU: Queue completion and physical scanout differ
```

## 5. Ownership

```mermaid
flowchart LR
 A[Gst sample] -->|copy with stride handling| B[Owned VideoFrame]
 B --> C[CanonicalFrame or renderer input]
 C --> D[GPU upload and render targets]
 D -->|Arc texture plus device generation| E[RenderedFrame]
 E --> F[Ring slot and GPU permit]
 F --> G[Delivery holds frame]
 G --> H[Surface samples texture]
 G --> I[Tap retains accepted frame]
 F -->|release slot| J[Permit retirement after queue completion]
 H --> K[Swapchain image]
```

## 6. Scheduling

```mermaid
flowchart TD
 A[Clock latest desired key] --> B{GPU permit available?}
 B -->|No| C[Defer, resample latest target]
 B -->|Yes| D[Render or cancel]
 D --> E[Publish to bounded ring]
 E --> F[Take newest, coalesce older]
 F --> G{Identity and deadline valid?}
 G -->|No| H[Drop or hold previous]
 G -->|Yes| I[Native present]
 I --> J[Release and update state on success]
 C --> A
 H --> A
```

## 7. GPU and presentation

```mermaid
sequenceDiagram
 participant R as Renderer
 participant Q as GPU queue
 participant S as SurfacePresenter
 participant W as Win32 compositor
 R->>Q: upload and scene passes
 R-->>S: Arc texture, device generation
 S->>S: validate and acquire surface texture
 S->>Q: blit plus editor overlay, submit
 S->>W: present swapchain image
 S-->>R: PresentResult via delivery
 Note over Q,W: Queue completion does not prove scanout
```

## 8. Playback, seek and recovery

```mermaid
sequenceDiagram
 participant UI
 participant T as Transport
 participant A as Audio session
 participant C as Clock
 participant R as Render / delivery
 UI->>T: play
 T->>A: readiness and arm
 T->>C: preroll or start
 C->>R: desired frame
 UI->>T: seek
 T->>A: reseek or park until ready
 T->>C: rebase and advance generation
 C->>R: new desired key
 R-->>R: reject obsolete work
 A-->>T: readiness
 T->>C: resume audio following when ready
```

## 9. Cancellation and recovery

```mermaid
flowchart TD
 A[New request or project replacement] --> B[Advance identity / signal cancellation]
 B --> C[Old worker checks token at checkpoints]
 C -->|Observed| D[Return superseded and release]
 C -->|Still inside blocking operation| E[Wait for operation to return]
 E --> C
 F[Surface loss or invalid texture] --> G[Mark failed / hide as appropriate]
 G --> H[Bounded recovery when due]
 H --> I[Recreate native presenter if possible]
 I -->|Failure| G
```

## 10. Preview and export

```mermaid
flowchart LR
 P[Project and media] --> E[Shared evaluation and rendering components]
 E --> V[Interactive preview]
 E --> X[Export runtime]
 V --> R[Latest useful frame, bounded ring]
 R --> S[Native swapchain]
 X --> F[Sequential required frames]
 F --> C[Encoder and muxer]
 I[Export inspection request] --> T[Private still epoch]
 T --> E
 T -.-> O[Inspection response]
```

## 11. Resource map

```mermaid
flowchart LR
 G[GStreamer windows] --> A[CPU decoded queues and memos]
 A --> B[CPU conversion / upload]
 B --> C[GPU scene textures and passes]
 C --> D[Ring and retained tap references]
 D --> E[Swapchain blit]
 F[Audio preparation] --> H[PCM ring]
 H --> I[Device callback]
 J[Resource accounting] -.-> G
 J -.-> C
 J -.-> D
```

## 12. Failure evidence

```mermaid
flowchart LR
 A[Asset resolution] -->|typed refusal| B[Decoder]
 B -->|miss, timeout, PTS| C[Renderer]
 C -->|cancel, error, no texture| D[Ring]
 D -->|stale, late, dropped| E[Surface]
 E -->|skipped, lost, presented| F[Window compositor]
 F -->|physical observation required| G[Visible image]
 A -.-> H[Diagnostics]
 B -.-> H
 C -.-> H
 D -.-> H
 E -.-> H
```

## Event matrix

| Event | Source-level sequence and boundaries |
|---|---|
| Open project | Project replacement retires preview, changes store epoch and invalidates snapshot. Rebuilder resolves assets and publishes only for the current epoch. |
| Load media | Import/probe records project assets. Snapshot provider cache resolves the project-owned path, allocates or reuses a cursor slot and opens GStreamer or an image provider. |
| Initial display | Surface host attaches and sets bounds/visibility. A still or live request renders after snapshot readiness. The child is shown according to native presentation state. |
| Play | UI invokes play. Transport checks readiness, arms preroll, starts clock/audio when appropriate and publishes desired keys. Preroll has a bounded forced-start route. |
| Continuous playback | Clock updates desired frame. Worker renders the newest target, obtains a GPU permit, publishes to ring and delivery presents or holds/drops. Audio clock reconciliation is conditional on valid samples. |
| Pause | Transport pauses/parks audio and invalidates relevant live work. Paused refresh requests an exact still when needed. |
| Step | Native step command computes adjacent frame time using the transport rate and seeks. Still scheduling handles the requested frame. |
| Scrub | UI seek session and scrubber coalesce requests. Native seek changes transport and still request allocates an epoch. Superseded work checks cancellation before publication. |
| Rapid seek | New requests cancel/replace older work. Blocking decoder operations may continue until a checkpoint. Current generation and project epoch must still match at presentation. |
| Clip crossing | Scene active intervals and source-time mapping change. Cursor slots avoid conflicting simultaneous use of a source; transition inputs may require separate cursors. |
| Split, trim, retime | Render-relevant project revisions invalidate snapshots. New clip intervals, trim and time remap change source requests. This audit leaves Timeline editing untouched. |
| Resolution change | Surface host updates bounds in device pixels. Preview configuration changes desired key and raster policy; already-open decoder caps can persist until a new window is opened. |
| Effect change | Revision invalidation triggers snapshot rebuild. Evaluation applies the current effect/keyframe values, and stale results are rejected at publication. |
| Project replacement | Store epoch changes even for reopening the same file. Snapshot publication, still and live presentation recheck ownership. |
| Decoder failure | Provider records failure or not-ready state. Window reposition/rebuild is bounded by provider rules. The monitor may hold a prior image or report failure. |
| GPU loss | Device generation and surface errors fence old textures. Surface recovery is attempted when due; failure remains visible through status and logs. |
| Surface resize | Native HWND bounds and swapchain extent are updated; resize reconfigures the surface. Active and visible flags are reconciled separately. |
| Minimize / restore | Visibility intent and native window geometry control child visibility. A successful earlier present alone cannot prove current visibility. |
| Snapshot / export inspection | Tap retains accepted program frame for inspection. Export workspace requests use a private still epoch and separate gate, avoiding program presentation. |
| Shutdown | Cancellation wakes workers, ring waits exit, slots and permits release, decoder readers shut down and presenter drops before HWND destruction. |

These sequences describe source paths. Timing and OS behavior require runtime qualification.
