# OCTAVIUS — Colour and Precision Qualification

Status: **framework only; no colour-science or precision qualification has
been executed in this checkout.** No claim is made that any codec/bit-depth/
colour-space combination preserves colour or precision end to end.

## 1. Scope

Qualification covers, for each row of `OCTAVIUS_MEDIA_CAPABILITY_MATRIX.md`:

* colour matrix and range handling (e.g. bt709 limited vs full, bt2020/HDR
  metadata) from decode → conversion → GPU texture → preview → export;
* bit-depth handling (8-bit, 10-bit, 12-bit sources; dithering/rounding;
  banding and clipping);
* alpha handling where applicable (premultiplied vs straight alpha, matte
  compositing);
* pixel format conversions (yuv420p/yuv422p10le/yuv444p12le/rgb10/rgba8 etc.)
  and where precision is lost.

## 2. What MDS can provide today

| Evidence | Mechanism | Status |
|---|---|---|
| Visual-state record (geometry, computed style, text layout, render metadata) | `mds-visual.ts` + `octavius_mds_record_visual_state` | Implemented |
| Expected vs actual visual comparison (`background`, `foreground`, opacity, text hash, line count, overflow, clipping) | Rust `evaluate_visual_record` + analysis `VISUAL MISMATCH` | Implemented |
| Pixel statistics of an RGBA region (mean RGBA, alpha ratios, background detection, sampling stride) | Rust `analyze_rgba_region` (pipeline) and bounded 2D-canvas `analyzeRgbaRegionTs` | Implemented |
| Colour-space / pixel-format / precision metadata at decoder, GPU texture and export output | **Not yet emitted** — requires per-stage media probes | Missing |
| Per-format colour round-trip numeric comparison (source vs preview vs export) | **Not yet implemented** | Missing |
| GPU shader/pass-level colour inspection | Not measurable without extra GPU readbacks, which MDS deliberately does not add | Not measurable |

## 3. Rules for conclusions

1. A CSS-only visual record (`render.source = "dom_computed_style"`, no pixel
   evidence) **cannot** prove a colour or GPU defect. It can only report the
   declared/computed style state.
2. A screenshot or pixel statistics alone cannot prove a colour-space defect
   without the stage metadata (source colour tags, conversion path, texture
   format, export tags).
3. Pixel evidence comes only from actual RGBA buffers: Rust preview pipeline
   buffers or bounded 2D-canvas `getImageData` (max 65 536 samples per region).
4. Differences below the documented comparison thresholds are not reported as
   mismatches; absence of a reported mismatch is not proof of colour accuracy.

## 4. Qualification procedure (when media probes exist)

For each matrix row:

1. Record a session in `active` profile and import the sample file.
2. Capture visual-state records with pixel regions at preview (and expected
   properties where known).
3. Export the clip and probe the exported file's codec, profile, pixel format,
   colour primaries/transfer/matrix/range and bit depth.
4. Compare source → decoder output → GPU texture → preview → export metadata
   and measured pixel values; record numeric deltas.
5. Promote the matrix row only per the promotion criteria in
   `OCTAVIUS_MEDIA_CAPABILITY_MATRIX.md`.

## 5. Current state

* Visual-state capture, evaluation and analysis are implemented and tested
  (synthetic/unit level).
* Stage colour metadata and numeric round-trip probes do not exist yet.
* Result: **NOT YET QUALIFIED** — every colour/precision row remains
  `UNVERIFIED`.
