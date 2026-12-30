# High-depth live preview qualification

**Defective on the tested H.264 High 10 fixture.** The native fast path
rejects the provider's RGBA16 payload. The generic RGBA8 profile then produces
an opaque black frame on the tested CPU route. The generic FP16 quality route
produces a visible frame close to the independently decoded reference.

## Matched evidence

The [native probe](verify-mixed-device-workload.rs) uses a 640×360,
30 fps H.264 High 10 source, one fullscreen clip and a matched canvas.
The [recorded run](preview-high-depth-reference-direct.log) reports
10-bit source precision and a 1,843,200-byte non-synthetic frame. RGBA8
validation expects 921,600 bytes. The fast path held for 30 calls and
fell back on call 31. No fast frame was presented.

| Generic profile | Observed backend | Output | Mean absolute RGBA difference from FFmpeg reference |
| --- | --- | --- | ---: |
| RGBA8 fast | CPU | Every pixel opaque black | 94.314 |
| RGBA16 float quality | GPU | Nonblack image | 1.065 |

The comparison uses frame zero and an independently decoded RGBA8 reference.
It measures the shell's delivered pixels. It does not establish FP16 working
precision or physical display fidelity. Color conversion can contribute to
the remaining difference.

## First demonstrated boundaries

1. GStreamer returns a non-synthetic RGBA16 frame for the 10-bit source.
2. `render_fast` uses the RGBA8-only `is_usable_frame` check. The byte
   count fails validation and the fast cache holds until it drops the plan.
3. The generic RGBA8 run reports the CPU backend and returns opaque black.
   Source inspection shows `timeline/clips.rs` rejects the same payload
   before the renderer bridge. The shell's skipped-source list is empty
   because the provider exists. The quality route accepts the canonical
   precision-aware frame and produced the reference-like output.

The controlled test calls the fast renderer directly. It does not measure
desktop hold duration, worker scheduling or actual presentation.

## Codec comparison

The [expanded sweep](preview-high-depth-codec-sweep-reference.log) uses
matched 640×360, 30 fps fixtures. The source and the independently decoded
reference are generated for each codec. All four returned 16-bit RGBA
transport and produced 30 fast-path holds followed by fallback. The generic
RGBA8 profile returned opaque black for all four.

| Source | FP16 quality output RGBA8 mean absolute difference | Process result |
| --- | ---: | --- |
| H.264 High 10 | 1.065 | Exit 0 |
| HEVC Main 10 | 0.994 | Access violation after writing outputs |
| ProRes 4444, 12-bit decoded | 0.052 | Exit 0 |
| FFV1 YUV444 10-bit | 0.048 | Exit 0 |

The HEVC output comparison uses the files written before the process failed.
The 16-bit FFV1 source failed before a frame was returned. The generated
ProRes source has opaque alpha, so this does not qualify transparent footage.

### HEVC teardown

The [instrumented repeats](preview-hevc-drop-repeat.log) failed four of four
times during `drop(generic_media)`, after both render contexts and snapshots
had been dropped. Windows reported 0xC0000005. The
[factory trace](preview-hevc-gst-factory.log) selected `d3d12h265dec`.
The exact faulting native instruction remains unknown.

The [first rank override](preview-hevc-software-repeat.log) still selected
a hardware decoder, `d3d12h265device1dec`, and cannot establish a software
comparison. A second override selected `nvh265dec`, which also remained
hardware. With those factories and the other observed hardware factories
disabled, the [verified comparison](preview-hevc-software-verified.log)
selected `avdec_h265` and completed three of three runs. The RGBA8 black
output remained. The FP16 delivered frame differed from the reference by
1.020 mean absolute RGBA codes.

This is evidence of a decoder-selection-dependent teardown failure on this
host. It does not identify a specific driver or GStreamer defect. The test
holds separate preview caches and uses explicit drop ordering. Qualify the
production lifetime and collect a native crash stack before changing the
default decoder policy.

## Separate 16-bit decoder failure

The 16-bit YUV FFV1 fixture decodes all 60 frames with the pinned FFmpeg.
The native preview child exited with Windows status 0xC0000409 while
starting the GStreamer decode. The [independent GStreamer boundary
probe](gstreamer-depth-boundaries.log) reproduces the crash with
`matroskademux ! avdec_ffv1 ! fakesink`. Demux alone succeeds. The failure
also occurs before a converter or RGBA caps filter is added. The same
GStreamer tests succeed on the 10-bit FFV1 fixture. GStreamer reports an
unknown video format during the crash. The exact native faulting instruction
and the behavior of other builds remain unverified.

## Correction and acceptance

Use typed pixel formats at the fast-path and generic admission boundaries.
Route high-depth frames through an explicitly qualified conversion or
precision-aware renderer. Reject unsupported combinations with a visible
reason. Capture the actual failure reason in the preview result when a clip
cannot paint. Validate source, decoded, working and delivered pixels at the
same frame under each profile.

Qualify the FFV1 decoder on 16-bit inputs in an isolated process before
admitting the route. Investigate the native decoder negotiation and format
mapping with a crash stack. Preserve the source and report unsupported
combinations until a precision-preserving route passes.

Run `python docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py --fenced --low-memory --preview-high-depth`
from the repository root. The command exits nonzero for the crashing fixture.
Run `python docs/native-professional-qualification-2026-12-26/verify-gstreamer-depth-boundaries.py`
to isolate the native CLI boundaries.
