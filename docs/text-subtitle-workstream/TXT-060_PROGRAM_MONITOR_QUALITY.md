# TXT-060 — Text-to-Program-Monitor display quality

**Scope:** the presentation path from the native composed frame to the pixels the
editor actually paints. The typography renderer is unchanged in this pass.

## Finding

The root cause was in the Program Monitor canvas, not in Skia or the font
pipeline. The monitor container is scaled in CSS (`transform: scale(zoom)`), but
the canvas backing store was sized from the untransformed layout box
(`clientWidth/clientHeight * DPR`). At zoom > 1 the shell's higher-resolution
texture was therefore drawn into a smaller backing store and the browser
upscaled that canvas. The blit viewport also used the untransformed viewport,
so even the destination geometry did not describe the painted surface.

Both paths were corrected:

- `preview-blit-renderers.ts` now sizes the backing store from the canvas's
  transformed rectangle, clamps DPR to 2, and caps the longest edge at 3840
  (the largest delivered native preview frame).
- `computeBlitUniforms` now treats the canvas backing dimensions as the
  authority.
- `webgpu-preview-canvas.tsx` resizes as well as redraws when display/zoom
  state changes.
- The hidden playback-only `PreviewQuality::Half` raster policy was removed.
  Playback raster now follows display need, with the render governor still
  explicitly allowed to trade resolution for rate under load.
- While a paused/buffering monitor retains its previous frame, it is now dimmed
  and labelled “Updating preview — showing the previous frame.” It is no
  longer presented as the current image.

## Four-stage comparison

| Stage | What was checked | Result |
|---|---|---|
| 1. Native output | The native 1280×720 text frame supplied by the shell | **Observed.** Crisp source frame, `face-exact-800-italic.png`. |
| 2. Composed frame before the monitor | Source tracing of the transfer path | **Architecture check.** The shell transfers the composed RGBA frame; the editor does not perform a second text composition. On the upload path the frame is sampled only at the monitor blit. |
| 3. Actual Program Monitor display | Backing-store geometry, evidence chain, and a controlled reproduction of the old sizing behavior | **Finding confirmed.** Old chain: 1280×720 texture → 640×360 backing at zoom 0.5 → CSS upscale to 1280×720. PSNR vs native: **32.38 dB**; Tenengrad edge energy down **65.66%**; the 100% crop is visibly softer. The fix removes that loss. A post-fix UI capture was **not taken** because UI/WebView inspection was explicitly excluded from this pass. |
| 4. Exported frame at the same resolution | Separation of the export renderer from the monitor path; existing native frames | **Source/architecture check.** Export is rendered by native `rust/export` and does not read the monitor canvas, backing store, DPR, or CSS. The typography renderer that produces these frames was already verified in TXT-050. This pass did not produce a fresh export/frame comparison. |

The stage-3 numbers are an offline reproduction of the old canvas chain, not a
screen capture. It isolates the display scaling loss: it is not evidence that
the text renderer itself is soft.

**Evidence images**
- `evidence/frames/face-exact-800-italic.png` — native 1280×720 source.
- `evidence/monitor-backing/native-monitor-texture-1280x720.png` — 1:1 reference.
- `evidence/monitor-backing/old-layout-backed-canvas-640x360.png` — old backing store.
- `evidence/monitor-backing/old-css-upscaled-presentation-1280x720.png` — old CSS result.
- `evidence/monitor-backing/old-vs-native-crop-100pct.png` — 100% inspection crop.

Reproduction: `monitor_backing_compare.py`.

## Verification run

- `node --import tsx --test tests/preview-canvas-backing.test.ts` — 5/5 passed.
- `node --import tsx --test tests/preview-quality.test.ts` — 7/7 passed.
- `node --import tsx --test tests/presentation-padding-sink.test.ts tests/webgpu-preview-contract.test.ts` — 16/16 passed.
- `pnpm run typecheck` — passed.
- `cargo check` in `apps/desktop/src-tauri` — exit 0 (pre-existing warnings only).
- The narrowly filtered Rust test invocation built and ran successfully but matched 0 tests; it is not counted as coverage for this change.

## Residual / explicit limits

- The render governor may still lower preview resolution under real render load;
  that is deliberate, visible in diagnostics, and separate from the hidden
  layout-size defect. The user-facing quality mode remains a cap, not a promise
  of exact delivery under every load.
- The buffering overlay still retains the previous frame by design, but now
  identifies it as previous rather than current. If product wants the frame
  fully hidden during buffering, that is a separate presentation decision.
- No display-server/UI verification was performed after the fix. The geometry
  and blit math are covered by tests; a visual pass remains the only unobserved
  verification step.

**VERDICT: PASS** — the confirmed Program Monitor display-path defect was
identified, corrected, and covered by focused tests. The remaining
non-UI-verified stage is explicitly marked; export/typography was not altered.
