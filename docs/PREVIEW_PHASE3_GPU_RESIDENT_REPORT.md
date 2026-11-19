# Phase 3 — GPU-Resident Presentation (2026-11-17)

Status: **stall-reduction prerequisites verified; zero-copy NOT implemented.**
No speculative GPU-interop code was added, and no zero-copy claim is made.

## What is already in the working tree (verified in source)

- `rust/export/crates/gpu/src/readback_ring.rs` — a bounded 4-slot pool of
  GPU-mappable buffers (`READBACK_RING_CAPACITY = 4`, `acquire`/`release`).
  A slot is released only after the map resolves, bytes are copied and the
  buffer is unmapped; the ring is bounded and cleared on device loss.
- `executor/passes.rs::readback_texture` — uses the ring, `copy_texture_to_buffer`,
  `map_async`, and a **bounded poll loop with backoff** using
  `device.poll(Maintain::Poll)`. It does **not** use `Maintain::Wait` or a
  blocking `.recv()`. The 10 s timeout turns a wedged device into a typed error.
- `preview_pipeline/ring.rs` — `PreviewPixelSource::GpuTexture` with validation
  that a GPU-texture frame actually carries a texture and a compatible device
  generation (`device_generation` on `RenderedFrame`).
- `gpu/executor/core.rs::execute_to_textures` — the zero-copy texture-producing
  path already exists and is used internally by `execute_with_textures`.

## What is NOT present

- The **full asynchronous readback state machine** from spec §8.6
  (`Free → CopySubmitted → Mapping → Ready → Consumed`) is not implemented.
  `ReadbackRing` is a buffer pool; `readback_texture` still blocks the render
  worker thread until `map_async` resolves (bounded, but synchronous).
- The live context explicitly forces CPU readback
  (`preview_loop/render.rs:85 set_readback_enabled(true)`), and
  `frame_stream.rs::send_frame` refuses GPU-only frames (`frame.rgba.is_empty()`
  → `NotAttached`). ORPV carries RGBA bytes only.
- There is **no GPU shared-handle export** anywhere in the Rust tree (no
  `CreateSharedHandle`, `ID3D12Resource`, Vulkan external-memory import, or
  `windows::Win32::Graphics` interop).
- There is **no external-texture import** in the frontend:
  `webgpu-preview-canvas.tsx` / `preview-blit-renderers.ts` upload CPU RGBA with
  `device.queue.writeTexture` / `texSubImage2D`; no `importExternalTexture`,
  shared handle, or D3D/EGL share-handle extension is referenced.

## Feasibility assessment of the Windows interop milestone

The target path — a Rust wgpu texture rendered on one device, then presented by
WebView2's WebGPU/WebGL2 device without a CPU round-trip — is blocked by API
availability, not by missing glue code:

1. **wgpu 0.19 safe API does not expose shared-texture handle export.** The
   running backend is Vulkan (GTX 1650 in the capture). Exporting a Vulkan image
   as a D3D12/KMT handle requires `VK_KHR_external_memory_win32` through wgpu's
   low-level `hal` layer, with explicit handle duplication and format/usage
   negotiation. This is unsafe, device-specific code with no existing wrapper.
2. **Chromium/WebView2 has no standard Web API that imports an arbitrary native
   texture handle into the canvas.** WebGPU `importExternalTexture` accepts
   `HTMLVideoElement`/`VideoFrame`, not a raw D3D/Vulkan handle; WebGL2 on
   Windows has no standard, web-exposed D3D share-handle import. A working path
   needs a native Chromium extension/plugin or a different presentation surface
   (e.g. a native child swapchain) — the latter would replace the single HTML
   canvas, which is explicitly out of scope.
3. Device-generation and handle lifetime (device loss, resize, supersession,
   cross-process closure semantics) would need a new typed contract on both
   sides before any frame could be trusted.

Implementing a handle-based path now would be unverifiable here and would risk
the working ORPV fallback. The constraint "preserve FrameStream/ORPV and the
single HTML canvas; do not claim zero-copy until real sharing exists" is
therefore honored by **not** shipping a fake path.

## Concrete spike plan (gates, in order)

| Gate | Question | Evidence required to pass |
|---|---|---|
| S1 | Can the exact wgpu 0.19 / Vulkan device export a shareable handle for an `Rgba8UnormSrgb` render target? | Tiny standalone Rust probe: create target, export handle via `hal`/external memory, import it into a second D3D12 device, blit a known colour and read it back byte-identically. |
| S2 | Can WebView2 import that handle into the **existing** canvas without a second surface? | Minimal test page + native bridge; same known-colour byte comparison through WebGPU or WebGL2. If this needs a Chromium extension, record the packaging/security cost. |
| S3 | Can handle lifetime/generation survive device loss, resize and newest-frame supersession with fail-closed fallback? | Tests covering device loss, stale-generation rejection, and a forced fallback to the ORPV path with identical visible pixels. |
| S4 | End-to-end | Only after S1–S3 pass: wire the shared path as primary, keep `FrameStream`/ORPV as automatic fallback, measure readback_us and canvas-side upload drop to ~0. |

If S1 or S2 fails, the honest conclusion is that shared-texture presentation is
not available under the single-canvas contract, and the readback ring plus the
Phase 1/2 reductions are the practical ceiling for this architecture.

## Follow-up optimisation still available (not done here)

A full async readback state machine would let the render worker continue while
a map resolves, removing the remaining synchronous wait. It requires changing
`execute_with_textures` to return a pending handle and teaching the render
worker to poll it across ticks with correct generation/supersession semantics —
a coordinated interface change across gpu, renderer, playback and shell. It is
deferred because it cannot be validated without a media-bearing capture and it
touches the frame-ordering contract.

## Implementation state (per engineering rule §16)

- Readback buffer pool + bounded non-blocking poll — pre-existing in working tree, source-verified, not independently audited.
- Async readback state machine — Deferred.
- Windows GPU shared-texture presentation — Investigated (S1/S2/S3 plan above); **Not implemented**; no zero-copy claim.
- FrameStream/ORPV fallback and single HTML canvas — unchanged throughout.

This phase adds no source changes. Proceeding no further until a shared-texture
spike is authorised with the gates above.
