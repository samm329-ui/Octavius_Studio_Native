# 11 GPU ABI and resource details

## 32 Uniform memory layout

```mermaid
flowchart LR
 R[Rust repr C MaskUniformParams] -->|bytemuck bytes| B[Uniform buffer]
 B -->|binding| W[WGSL MaskParams]
 W --> M[Coverage calculation]
 M --> O[Masked output]
```

[MaskUniformParams](../../rust/export/crates/gpu/src/shaders/composite.rs#L540) is a C-layout structure shared with the WGSL mask shader. It is 80 bytes in the declared layout. The code documents offsets and has layout tests. The values are 32-bit floats, including selectors represented as floats.

| Byte offset | Field | Meaning |
|---:|---|---|
| 0, 4 | center | Normalized center x and y |
| 8, 12 | half_size | Normalized half width and height |
| 16, 20 | shape, inverted | Geometry type and inversion |
| 24, 28 | feather_norm, corner_radius | Edge softness and corner radius |
| 32, 36 | opacity, point_count | Strength and polygon vertex count |
| 40, 44 | expansion_norm, combine | Expansion and stack operation |
| 48, 52 | is_first, matte_mode | Stack seed and matte source |
| 56, 60, 64 | matte_alpha, matte_w, matte_h | Matte interpretation and size |
| 68 | premultiply | Consumer convention for the RGBA8 path |
| 72, 76 | padding | Uniform alignment |

Changing field order or scalar type changes the shader ABI. CPU representation, GPU binding layout and shader declarations must agree. The FP16 mask shader scales premultiplied color and alpha by coverage.

## 33 Pixel arithmetic

```mermaid
flowchart TD
 S[Sample source texture] --> A[Source alpha times opacity]
 D[Sample destination texture] --> B[Blend mode]
 S --> B
 A --> C[Output alpha]
 D --> C
 B --> R[Weighted RGB]
 C --> R
 R --> T[Write render target]
```

For the straight-alpha composite shader, `a_out = a_s + a_d × (1 − a_s)`. For a general blend mode, the RGB numerator combines the blended overlap, uncovered source and uncovered destination. Division by output alpha produces straight RGB when meaningful. The FP16 path has separate premultiplied arithmetic. The exact branches, including dissolve and nonseparable modes, are in [composite shader](../../rust/export/crates/gpu/src/shaders/composite.rs) and [FP16 shaders](../../rust/export/crates/gpu/src/shaders/fp16.rs).

For ordinary source-over, a half-transparent red over opaque blue yields linear RGB approximately `(0.5, 0, 0.5)` and alpha 1. An sRGB attachment encodes the linear values for storage. The example assumes linear-light blending and excludes other effects. Different shader branches can explicitly apply transfer functions.

## 34 Texture reuse and allocation

```mermaid
flowchart TD
 A[Request target size and format] --> F{Pool fence complete?}
 F -->|yes| K{Matching pooled texture?}
 F -->|no| N[Allocate target]
 K -->|yes and sole owner| R[Reuse target]
 K -->|no| N
 N --> G[Execute graph]
 R --> G
 G --> O{Other owners remain?}
 O -->|yes| L[Retain through references]
 O -->|no| B{Pool budget permits?}
 B -->|yes| P[Return to pool]
 B -->|no| D[Release]
```

[Render target creation](../../rust/export/crates/gpu/src/executor/passes.rs#L28) clamps dimensions to device limits. [Executor](../../rust/export/crates/gpu/src/executor/core.rs#L498) checks pool fences, ownership, per-size and total limits, and resource pressure. Integrated adapters use a smaller pool budget. A retained last-good texture is not available for reuse until other owners release it.

The executor estimates frame VRAM and uses a reservation lease with a bounded wait. The estimate is not a measurement of all driver allocations. A denied reservation can fail the frame after reclaiming local caches. See [VRAM admission](../../rust/export/crates/gpu/src/executor/core.rs#L235) and [resource accounting](../../rust/export/crates/protocol/src/vram.rs).

## 35 GPU command and synchronization boundaries

```mermaid
sequenceDiagram
 participant C as CPU executor
 participant Q as GPU queue
 participant G as GPU
 participant T as Texture owners
 C->>Q: Write texture and submit commands
 C->>T: Publish Arc texture
 Q->>G: Execute queued work
 G-->>Q: Work completes
 Q-->>C: Completion callback on polling
 C->>T: Release permit or reuse eligible resources
```

The CPU can hold a texture reference before GPU execution completes. Queue ordering, device ownership and resource lifetime provide the synchronization. GPU timestamp queries require adapter support. A CPU-side `submit` duration measures submission overhead. Queue completion is a different observation and can include work already queued. Neither measures physical scanout.
