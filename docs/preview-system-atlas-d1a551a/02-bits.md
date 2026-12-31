# 02 Bits and frame representations

## 5. Representation boundaries

```mermaid
flowchart LR
 F[Compressed file packets] --> D[GStreamer demux and codec]
 D --> Y[Decoded video planes or decoder surface]
 Y --> C[Negotiated conversion and scaling]
 C --> S[Appsink sample]
 S -->|row copy and PTS| V[Owned VideoFrame bytes]
 V --> U[GPU upload]
 U --> T[RGBA8 sRGB texture]
 V -.->|explicit quality conversion| H[Linear premultiplied FP16]
 H --> G[FP16 GPU texture]
 T --> P[Program composite]
 G --> P
 P --> B[Display blit and overlay]
 B --> W[Swapchain image]
```

The codec determines the compressed layout. GStreamer negotiates its output caps, and the provider copies samples into owned bytes. A D3D11 conversion branch may upload and download before the renderer uploads to wgpu. Zero-copy hardware decode into the final swapchain is not established by this code.

Sources [GStreamer](../../rust/export/crates/decoder/src/gstreamer_provider.rs), [frame types](../../rust/export/crates/decoder/src/types.rs), [GPU media upload](../../rust/export/crates/gpu/src/executor/media.rs), [profile](../../rust/export/crates/protocol/src/rendering_profile.rs).

## 6. Packed pixels

```mermaid
flowchart TD
 R[RGBA8 pixel: 4 bytes] --> R0[byte 0 R]
 R --> R1[byte 1 G]
 R --> R2[byte 2 B]
 R --> R3[byte 3 A]
 H[RGBA16F pixel: 8 bytes] --> H0[bytes 0–1 R half]
 H --> H1[bytes 2–3 G half]
 H --> H2[bytes 4–5 B half]
 H --> H3[bytes 6–7 A half]
```

| Format | Bits per channel | Bytes per pixel | Interpretation |
|---|---:|---:|---|
| RGBA8 | 8 | 4 | Unsigned normalized components. Standard GPU texture is sRGB, straight alpha. |
| BGRA8 | 8 | 4 | Blue and red are exchanged in memory. Supported by the canonical descriptor. |
| RGBA16 | 16 | 8 | Little-endian unsigned integers, normalized using metadata. |
| RGBA16F | 16 | 8 | Little-endian IEEE binary16. Quality working profile uses linear premultiplied values. |
| RGBA32F | 32 | 16 | Little-endian IEEE float components, representable at canonical boundaries. |

[Canonical frame](../../rust/export/crates/color/src/frame.rs#L49) carries format, stride, dimensions, alpha, color, optional timestamp, frame ID and source metadata. A format being representable does not mean all codecs or all render paths support it. The legacy `VideoFrame` contract validates RGBA8 byte count. High-depth canonical acquisition uses separate paths.

For an RGBA8 packed frame, byte offset is `y × stride + 4 × x`. For packed RGBA16F it is `y × stride + 8 × x`. A tight stride is width times bytes per pixel. The descriptor validates sizes and can describe padded rows.

## 7. Floating point and transfer

```mermaid
flowchart LR
 A[Encoded integer channel] --> B[Normalize range]
 B --> C[Decode transfer to linear]
 C --> D[Apply alpha convention]
 D --> E[Pack binary16]
 E --> F[Linear FP16 working frame]
 F --> G[Unpremultiply for display]
 G --> H[sRGB encode at attachment or shader]
```

The canonical conversion code handles channel order, range, transfer and alpha. For 8-bit full range, channel `255` normalizes to 1.0. For limited RGB range, the code uses `(v − 16) / 219` at 8 bits and scales the constants for wider integer storage. This is a packed RGB conversion, distinct from upstream YUV matrix conversion.

Binary16 has one sign bit, five exponent bits and ten mantissa bits. For example `0x3c00` represents 1.0 and `0x3800` represents 0.5. [f32_to_f16 and f16_to_f32](../../rust/export/crates/color/src/frame.rs#L805) implement bit conversion. The opaque conversion path also uses lookup tables and an AVX2 implementation when available. Float precision, transfer conversion and clipping can change values.

## 8. Row alignment and memory

```mermaid
flowchart LR
 A[CPU packed rows] --> B{Row width divisible by 256?}
 B -->|yes| C[Write packed bytes]
 B -->|no| D[Copy rows to padded scratch]
 D --> E[Write padded layout]
 C --> F[GPU texture]
 E --> F
```

[write_texture_aligned](../../rust/export/crates/gpu/src/executor/passes.rs#L108) uses 4 bytes per pixel for this upload helper. At width 1920 the row is 7680 bytes and already aligned. At width 1919 it is 7676 bytes and the padded row is 7680 bytes. The helper retains bounded scratch according to resource-pressure tier and uses a temporary allocation for oversized requests. The 256-byte rule here is the implementation's chosen upload layout. Buffer-to-texture and readback paths have their own API alignment requirements.

| Frame size | RGBA8 payload | RGBA16F payload |
|---|---:|---:|
| 1920 × 1080 | 8,294,400 bytes | 16,588,800 bytes |
| 3840 × 2160 | 33,177,600 bytes | 66,355,200 bytes |

These are packed payload sizes. Decoder queues, copies, GPU intermediates, swapchain images and retained references add to the total. Driver allocation and residency can differ.

## 9. Time and identity are separate

```mermaid
flowchart TD
 T[Timeline milliseconds] --> K[Rational frame index]
 T --> M[Clip display and trim mapping]
 M --> S[Source milliseconds]
 S --> P[Decoder PTS and coverage]
 K --> I[Generation, revision and project epoch]
 I --> R[Ring sequence and slot]
 P --> O[Rendered pixels]
 R --> A[Presentation identity]
 O --> A
 A --> V[Native present result]
```

[PreviewFrameKey](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L359) holds frame index and dimensions. [Ring descriptor](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L101) adds generation, revision, project epoch, sequence, slot and monotonic receipt time. Source PTS is not the timeline frame number. Decode order, packet DTS and presentation order can differ. The shell's descriptor does not carry every codec packet DTS. Monotonic receipt age is used for deadlines, not subtracted from media PTS.
