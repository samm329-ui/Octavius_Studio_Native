# 03 CPU processing

## 10. Asset and provider construction

```mermaid
sequenceDiagram
 participant B as Snapshot builder
 participant C as Provider cache
 participant F as Provider factory
 participant G as GStreamer provider
 participant R as Decoder reader
 B->>C: Resolve project asset and cursor key
 alt Reusable provider
   C-->>B: Shared provider
 else Cold provider
   C->>F: Open project-owned source
   F->>G: Probe metadata and create provider
   G-->>B: Provider handle
   G->>R: Create window and reader as needed
 end
```

[slots.rs](../../apps/desktop/src-tauri/src/media_providers/slots.rs) selects GStreamer for video and a separate image provider for still images. FFmpeg probing supplies metadata, while other FFmpeg and audio decoding uses belong to their own paths. The video factory does not establish a second native presentation transport. Provider handles can be shared while separate cursor keys isolate conflicting uses of one asset.

## 11. Decode and frame selection

```mermaid
flowchart TD
 A[Source time and cursor] --> B{Live nonblocking?}
 B -->|yes| C[Try provider frame]
 B -->|no| D[Blocking still acquisition]
 C --> E{Frame ready and valid?}
 D --> E
 E -->|yes| F[Packed CPU frame]
 E -->|no| G[Record miss or error]
 G --> H{Last good available?}
 H -->|yes| I[Hold clip texture]
 H -->|no| J[Transparent placeholder]
 I --> K[Live completeness check]
 J --> K
 F --> L[Upload or texture handling]
```

[GPU media path](../../rust/export/crates/gpu/src/executor/media.rs#L6) uses `try_get_frame_for` in live mode and `get_frame` in blocking mode. A live miss can return a cached clip texture or a transparent texture. The live worker checks coverage and can hold the previous complete program frame. Missing providers and invalid payloads have distinct error handling. Legitimately black or flat pixels are not classified as synthetic solely by their color.

[GStreamer](../../rust/export/crates/decoder/src/gstreamer_provider.rs) builds a filesrc/decodebin pipeline, negotiates video conversion, pulls appsink samples and copies rows into owned buffers. Audio pads are discarded by this video pipeline. Window epochs and segment epochs prevent reuse across obsolete seeks. The held slot permits a frame to cover more than one requested timeline position.

## 12. Source-time mapping and scene evaluation

```mermaid
flowchart LR
 T[Timeline time] --> I[Active clip intervals]
 I --> K[Keyframes and transitions]
 K --> S[Trim, rate, remap, reverse]
 S --> D[Source request]
 K --> P[Transform, opacity, masks, effects]
 D --> F[Decoded frame]
 F --> R[Render graph]
 P --> R
```

[resolve_source_time](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs#L58) accounts for transition display boundaries, trim and time remapping. For a clip beginning at 10 s with a 2 s source trim and unit rate, 11 s maps to 3 s source time. Reverse and animated remap change that calculation. Scene fps is taken from the snapshot, while transport keys use the rational transport rate.

[PreviewRenderContext](../../rust/engine/crates/octavius-playback/src/scene/context.rs) reuses scene state and an interval index. [Scene rendering](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs) builds renderer inputs. Per-frame evaluation, decode waits, CPU composition and GPU command encoding have different costs.

## 13. Decoder worker and memory

```mermaid
flowchart TD
 G[GStreamer reader thread] --> A[Appsink up to 2 buffers]
 A --> C[Copy decoded rows]
 C --> Q[Window queue]
 Q -->|matching epoch and time| H[Held frame]
 H --> P[Provider caller]
 Q -->|obsolete or consumed| D[Release frame]
 P --> U[GPU upload]
 S[Seek or reposition] --> E[New window or segment epoch]
 E --> G
 E --> Q
```

The provider has at most four concurrent windows under its adaptive limit. A queue nominally holds eight frames. The 16-bit queue depth is reduced against a 64 MiB budget with a minimum of one frame. Appsink, held frames, memo entries and GPU textures are additional allocations. The still memo has its own 64 MiB budget.

The reader may block on appsink or queue backpressure. A still request polls with cancellation checks and a 5 s read timeout. Native preroll or seek calls can outlast a cooperative cancellation checkpoint. Cold live acquisition is primed off the render loop. The live render worker uses a nonblocking peek.

## 14. CPU ownership and copies

```mermaid
flowchart LR
 A[Codec-owned sample] -->|row copy| B[Owned frame Vec]
 B --> C[Queue or held slot]
 C -->|selected frame clone| D[Caller-owned bytes]
 D --> E{Upload row aligned?}
 E -->|yes| F[Queue write_texture]
 E -->|no| G[CPU padded scratch]
 G --> F
 F --> H[GPU texture]
```

The held-frame path checks and clones the same entry while holding its lock. Cloning owned pixel vectors can copy an entire frame. The current code includes optional held-clone accounting. It excludes the appsink row copy and memo copies. [Provider implementation](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L158) and [upload helper](../../rust/export/crates/gpu/src/executor/passes.rs#L108) show the allocation boundaries.

RGBA8 scratch retention is capped at 32 MiB normally, 8 MiB under elevated pressure, and zero under critical pressure. Oversized uploads use temporary storage. Resource-pressure accounting can report allocation failure. The helper can skip upload on allocation failure, so valid dimensions alone do not prove correct GPU content.

## 15. Failure and cancellation

```mermaid
flowchart TD
 R[Request] --> C{Still current?}
 C -->|no| X[Release or cancel]
 C -->|yes| D[Acquire source]
 D --> Q{Ready and valid?}
 Q -->|no| H[Hold or report miss]
 Q -->|yes| U[Render]
 U --> F{Generation and revision current?}
 F -->|no| X
 F -->|yes| P[Publish]
```

Cancellation is checked at multiple boundaries. A native call already in progress or GPU work already submitted can continue after supersession. The render worker and delivery path check identity again. A missing frame can appear as a frozen previous image even when the clock advances. See [live worker](../../apps/desktop/src-tauri/src/preview_loop/render.rs) and [still acquisition](../../apps/desktop/src-tauri/src/state/still_acquisition.rs).
