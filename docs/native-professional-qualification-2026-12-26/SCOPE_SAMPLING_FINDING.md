# Vectorscope sampling omits the bottom of wide frames

The [mounted presentation and source-selection test](SCOPE_PANEL_PRESENTATION.md)
also checks paused layout changes, resize and the DOM fallback.

**Defective for the tested 320×144 frame.** The [probe](verify-scope-sampling.mjs)
calls the actual `computeScopes` function with black in the top 128 rows and
red in the bottom 16. The [result](scope-sampling.log) contains 5,120 red pixels
in the histogram and zero red vectors among 8,192 samples. Red occupies 11.1% of
the input. The source frame fits the scope capture width, so the downscale
function would return it unchanged.

The first demonstrated divergence is the vectorscope sampling step in
`panels/video-scopes/compute-scopes.ts:214-215,261-270`. It uses
`floor(pixelCount / 8192)` as the stride and stops at 8,192 samples. For this
frame the stride is 5, and the last sampled pixel lies in row 127. Histogram
and waveform computation continue through the full input.

Use a bounded sampling scheme distributed across the entire image. Test
top/bottom and left/right bands, different aspect ratios, small images and
periodic patterns that can alias with a fixed stride. Preserve the existing
sample budget. Compare against a full-frame reference and declare the expected
sampling tolerance. The probe establishes computation behavior. Actual canvas
capture, frame identity, color management and display remain unverified.

Run from `apps/editor-ui` with `node --import tsx` and the probe path. The
current assertion pins the defect and should be replaced with an acceptance
assertion when the owning implementation is corrected.
