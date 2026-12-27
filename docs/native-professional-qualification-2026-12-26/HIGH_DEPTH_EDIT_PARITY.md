# High-depth edit and reopen parity

## Method

The [native frame-identity run](preview-depth-edit-frame-identity.log) uses the
production snapshot builder, native reducer, GPU FP16 quality renderer and
project JSON serialization. It splits a clip at 1000 ms and moves the tail
to 1200 ms. The same source frame is requested at timeline 1500 ms before
the edit and 1700 ms after it. The tail retains source trim 1000–2000 ms.
Independent FFmpeg decoding supplies the reference at source frame 45 of
60, at 30 fps and 640 × 360. A sampled comparison also searches every
reference frame for the closest match. Zero-time outputs are compared to
frame 0 separately.

Each render constructs a fresh media cache. The cold request goes directly
to 1500 ms. The warmed requests first render 0 ms in the same context and
cache. After and reopened requests also warm their own caches. HEVC hardware
factories were disabled for this run to avoid the separately observed
[teardown crash](HIGH_DEPTH_LIVE_PREVIEW.md). Outputs are RGBA8 readbacks of
the FP16 working path. The generated ProRes alpha is opaque.

## Observations

All four cold requests failed with `Failed to seek` during canonical frame
acquisition. Frame 0 rendered successfully. Warming allowed the subsequent
requests to return GPU output. This is a diagnostic condition, and does not
establish that cold scrubbing works.

| Source | Closest before / after / reopened source frame | Before–after RGBA MAE | After–reopened RGBA MAE |
| --- | --- | ---: | ---: |
| H.264 High 10 | 44 / 44 / 45 | 0 | 3.356159 |
| HEVC Main 10, software decoder | 44 / 44 / 45 | 0 | 3.309665 |
| ProRes 4444, decoded 12-bit | 45 / 45 / 45 | 0 | 0 |
| FFV1 YUV444 10-bit | 44 / 44 / 44 | 0 | 0 |

Frame 45 is the expected reference. The closest-frame search uses every
eighth row and column. Full-frame RGBA MAE against frame 45 was 4.173354
for H.264 before/after and 1.171297 reopened, 4.125008 and 1.154666 for
HEVC, 0.050290 for ProRes, and 3.496213 for FFV1. In the identity run all
three FFV1 results matched frame 44 most closely. Output can vary between runs.

## Boundary and correction

The reducer produced the expected tail placement and source trim. The cold
failure is surfaced at canonical acquisition. The new-window seek in
`build_window_path` uses `seek_simple` after a bounded state wait, and its
error propagates through the FP16 renderer. The exact GStreamer state and
native reason at rejection were not captured. The warm output comparison
establishes a delivered frame identity discrepancy. It does not yet establish
whether the first incorrect PTS originated in decoding, queue selection or
evaluation. A warmed render matching itself across an edit is insufficient
when both outputs refer to the wrong frame.

The [direct native provider trace](preview-depth-provider-all.log) narrows
this further. At a 1500 ms request, after warming at 0 ms, the returned
canonical timestamps were 1500 ms for H.264 and ProRes, 1466.667 ms for
HEVC and 1467 ms for FFV1. The latter two already differ at canonical
acquisition, before GPU composition. The queue in
`gstreamer_provider.rs::take_for_inner` accepts the newest buffered frame
at or before the target, retaining frames within a full-frame age bound.
The blocking still caller can therefore accept a prior frame before the
due frame arrives. Instrument the queue and segment timestamps to confirm
the precise scheduling for each occurrence. H.264 and ProRes require
separate evaluated-time traces when their rendered output differs from
the direct provider result.

The [render-provider trace](preview-depth-render-provider-trace.log)
wraps the production provider in the test harness. For H.264 and FFV1 the
renderer requested exactly 1500 ms before and after the move and reopen.
The returned timestamps varied between 1466.667/1467 ms and 1500 ms.
The rendered pixels matched the returned frame identity. This locates the
observed one-frame discrepancy at or before canonical delivery for those
requests. The wrapper preserves the production provider's decoding logic.

For exact stills, establish the frame's validity interval using the next PTS
or a trustworthy frame duration, with explicit end-of-stream and VFR
handling. Keep the live nonblocking fallback policy separately defined.

The [isolated GStreamer seek matrix](gstreamer-cold-seek.log) narrows the
failure. A video-only pipeline with an additional unlinked fakesink rejects
a pipeline-wide seek in all four tested sink/preroll combinations. Seeking
the video appsink succeeds in all four. Without the extra sink, the pipeline
seek succeeds. The production builder adds a fakesink for audio and links it
only when an audio pad appears. The [native H.264 comparison](preview-depth-edit-audio-track.log)
with a generated audio track also accepts the cold request. Its returned
frame still matched 44 most closely before the edit, while after and reopened
matched 45. This supports an unlinked-sink contribution to the cold failure.
The exact native event propagation has yet to be captured.

Investigate seeking the linked video path or excluding an unlinked sink from
the seek, while preserving shared A/V seek semantics where audio is present.
Verify both source types and the returned PTS before adopting a change.
The isolated matrix establishes seek acceptance only, not pixel identity.

Capture requested timeline time, evaluated source time, seek result and state,
buffer PTS and segment time, selected queue PTS, canonical frame identity and
readback identity on the same request. Define the exact frame-selection
policy and test timestamp rounding at fractional rates. Require cold and warm
scrubs, split/move, undo/redo and reopened projects to select the same source
frame. Repeat through the actual desktop interaction and export routes.
The JSON round trip here does not exercise the native save/open commands or
physical display.

## Reproduction

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --preview-depth-edit`.
For the recorded HEVC comparison set `GST_PLUGIN_FEATURE_RANK` to
`d3d12h265device1dec:NONE,d3d12h265dec:NONE,d3d11h265dec:NONE,nvh265dec:NONE`.
The script requires NumPy for sampled frame matching. A successful process exit
means the diagnostic ran. It does not certify frame identity or cold seeks.
Run `python docs/native-professional-qualification-2026-12-26/verify-gstreamer-cold-seek.py`
for the isolated seek matrix. Set `OCTAVIUS_AUDIT_PRECISION_AUDIO=1` and
`OCTAVIUS_AUDIT_PRECISION_FILTER=h264-10` for the audio-track comparison.
