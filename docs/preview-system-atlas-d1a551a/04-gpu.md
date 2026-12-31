# 04 GPU processing

## 16. Device and texture ownership

```mermaid
flowchart LR
 D[Shared GPU device and queue] --> E[Render graph executor]
 E --> M[Media textures]
 E --> P[Intermediate render targets]
 P --> O[Program texture Arc]
 O --> R[Preview ring or still]
 R --> S[Surface presenter]
 O --> T[Inspection tap]
 D --> S
```

[GPU executor](../../rust/export/crates/gpu/src/executor/core.rs) owns render resources on a shared device. [Canonical GPU frame](../../rust/export/crates/gpu/src/canonical.rs) associates the texture with a device generation and descriptor. References keep the resource alive. The presenter rejects a mismatched generation. A texture can remain retained by the tap after the ring releases its slot.

## 17. Upload and render passes

```mermaid
flowchart TD
 F[Validated source pixels] --> U[Upload to media texture]
 U --> T[Transform or crop]
 T --> M[Mask and effect passes as required]
 M --> C[Composite active layers]
 C --> G[Grading or transitions as required]
 G --> O[Output texture]
 O --> Q[Queue submission]
 Q --> X[GPU execution]
```

This is a dependency sketch. Actual pass ordering follows the evaluated render graph and node dependencies. Some nodes need no pass, and transitions or multiple layers can require additional targets. [Graph execution](../../rust/export/crates/gpu/src/executor/core.rs#L293), [media](../../rust/export/crates/gpu/src/executor/media.rs#L477), [compositing](../../rust/export/crates/gpu/src/executor/composite.rs), [effects](../../rust/export/crates/gpu/src/executor/effects/mod.rs), [transitions](../../rust/export/crates/gpu/src/executor/transitions.rs) and [FP16](../../rust/export/crates/gpu/src/executor/fp16.rs) implement the branches.

The CPU creates bind groups, uniforms and command encoders. GPU shaders sample textures and write render targets. Upload time on the CPU does not include all GPU execution time. The executor can reuse pooled textures when its fence permits. Reuse depends on dimensions, format and usage. Device limits can clamp requested sizes.

## 18. Shader arithmetic

```mermaid
flowchart LR
 S[Source sample] --> B[Blend function]
 D[Destination sample] --> B
 S --> A[Alpha and opacity]
 D --> A
 B --> C[Weighted RGB]
 A --> C
 C --> O[Output RGBA]
```

The [composite shader](../../rust/export/crates/gpu/src/shaders/composite.rs) samples source and destination and computes blend modes. In the straight-alpha path, output alpha is `a_s + a_d × (1 − a_s)`, with source alpha incorporating opacity. RGB contributions are divided by output alpha where appropriate. The FP16 path uses linear premultiplied values and corresponding shader variants. sRGB texture sampling and sRGB attachment writes perform transfer conversion in the GPU API. Individual effects and grading shaders may use explicit transfer functions. Follow the actual shader for each effect.

The dissolve hash uses integer operations, shifts and a 24-bit mask. Shader arithmetic is distinct from packed CPU bytes. A texture sampled as floating point is not a byte vector in shader code. Shader and target precision affect rounding.

## 19. GPU profile selection

```mermaid
flowchart TD
 P[RenderingProfile] --> F{Fast or quality?}
 F -->|Rgba8Fast default| A[RGBA8 sRGB straight]
 F -->|Rgba16FloatQuality| B[RGBA16F linear premultiplied]
 A --> C[Profile-specific render graph]
 B --> C
 C --> D[Native display conversion]
```

[RenderingProfile](../../rust/export/crates/protocol/src/rendering_profile.rs) drives [WorkingFormat](../../rust/export/crates/render-graph/src/types.rs). The quality path requires adapter support and uses separate FP16 passes. Fast is the default. Selecting a high precision profile cannot restore detail already lost upstream. The display swapchain has its own format.

## 20. Submission and native presentation

```mermaid
sequenceDiagram
 participant R as Render executor
 participant Q as GPU queue
 participant P as Surface presenter
 participant W as Win32 child
 participant O as Windows compositor
 R->>Q: Submit scene commands
 R-->>P: Program texture and device generation
 P->>P: Validate device and acquire surface image
 P->>Q: Submit blit and native guides
 P->>W: SurfaceTexture present
 W-->>O: Window content
 O-->>O: Compose when visible
 P-->>R: Presented or skipped or error
```

[Surface presenter](../../rust/export/crates/gpu/src/surface.rs#L311) obtains the current surface texture. Timeout skips; outdated configuration is resized and retried; loss reports a typed error. It binds the source view, draws a fullscreen quad and draws overlay geometry into the swapchain attachment. The [blit shader](../../rust/export/crates/gpu/src/surface/blit.rs) unpremultiplies FP16 and applies sRGB encoding explicitly for a UNORM target when needed. An sRGB attachment performs its own encoding.

The overlay is separate from the program texture used by scopes and export. [Overlay renderer](../../rust/export/crates/gpu/src/surface/overlay.rs) consumes geometry supplied by the editor. Native present success is an API result. OS composition and physical display are separate.

## 21. GPU completion and measurement

```mermaid
flowchart TD
 C[CPU encode] --> S[Queue submit returns]
 S --> G[GPU executes queued work]
 G --> F[Queue completion callback]
 S --> P[Present call]
 P --> O[OS composition and scanout]
 G -.-> T[Optional GPU timestamp readback]
```

[GPU flight permits](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs) limit outstanding live work to three by default. Completion is observed through queue callbacks and device polling. The native blit pass can sample GPU timestamps when supported and admitted by a bounded diagnostic permit. Its timestamps cover the blit and overlay pass. They exclude scene rendering and upload. Queue callback latency includes scheduling and prior work. Neither is a physical display timestamp.

The optional swapchain readback copies a render attachment before present for qualification when supported. It is bounded and can perturb performance. It never supplies the Program Monitor through a fallback transport.
