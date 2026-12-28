# Stage A passive overlays

## Implementation

The editor continues to own guide configuration and project-space geometry. The native presentation pass consumes lines, rectangles and circles derived from the same guide geometry used by the editor. It draws them after the program blit into the swapchain target. The source texture and analysis tap are unchanged. Updates are coalesced to one in-flight IPC request. A paused update requests a fresh native still.

The passive path includes the monitor grid, thirds, center, composition guides, safe zones, and aspect masks and borders. Custom image overlays and interactive tools retain their existing ownership gate. Stage B has not been implemented. Aspect text labels are not drawn by the native pass.

## Evidence

- TypeScript typecheck passed.
- Three frontend geometry tests passed, covering thirds, zoom-scaled strokes, aspect framing, safe zones and bounded grid density.
- Three native overlay tests passed, including an offscreen GPU render and pixel readback test. The readback is confined to the test.
- The desktop shell built successfully with the final diagnostic changes.
- In the native desktop run, enabling Rule of Thirds did not request that the native window be hidden. The window visibility trace recorded the earlier hide while the newly added clip was selected, followed by a show after deselection.
- The final run recorded `presented` for frame index 0 at 640 × 360 and Win32 visibility `true`. The trace does not identify that frame as the imported test image. See `STAGE_A_NATIVE_TRACE.jsonl`.

## Qualification remains open

The desktop capture remained black for the generated color-bars video and static PNG. The video also produced native seek/decode errors. The trace recorded a successful presentation before media insertion, which does not establish that the test image was presented. A successful offscreen GPU test does not establish physical display. Window visibility, swapchain success, physical pixels and capture correctness remain separate observations.

Zoom, DPI, resizing, frame continuity and all passive guide combinations still require a visible native program image and desktop verification. RGB16/FP16 format support remains a separate investigation. Stage B is gated on Stage A verification.
