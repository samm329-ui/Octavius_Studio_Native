# Rendering, color and fallback contracts

## Current-source GPU evidence

The [renderer parity log](native-render-parity-tests.log) records two executed
CPU/GPU parity gates for brightness, grayscale, invert, dissolve and wipe.
The sampled output differed by at most one 8-bit code. The
[profile log](native-render-profile-tests.log) records nine tests, including
FP16 frame production and explicit RGBA8 preview/export boundaries. The
FP16 test reported NVIDIA GeForce GTX 1650 as a discrete GPU. These small
headless fixtures establish the tested paths on this host. They do not cover
all effects, device loss, sustained playback or monitor output. Some tests
return early when a GPU is unavailable, so inspect their diagnostics on each
host before treating a passing count as GPU evidence.
The [matte parity run](native-matte-parity-tests.log) passed four CPU/GPU
mask and refinement tests without a skip diagnostic. The feather test allows
a 12-code residual, while the expansion and hard-mask comparisons are exact.

**Confirmed** `rust/export/crates/render-graph/src/validate.rs:106-169` checks graph format and alpha/color contract, duplicate IDs, output and port references, and numeric values. A valid graph establishes structure, not pixel equivalence. `builder.rs:83` excludes audio-only clips from visual construction.

**Confirmed** `renderer/src/pipeline.rs:301-415` chooses per-frame CPU routing for CPU-only transitions and effects, time interpolation, frame blending and supported input LUTs in the RGBA8 path. The FP16 profile has a separate rejection policy for unsupported features and supports temporal blending. The explicit CPU-only list in `protocol/src/effect_backends.rs` includes temporal effects and glyph burn-ins. A generic shader with a similar name cannot reproduce a donor kernel with different parameters.

| Route | Interpretation | Qualification |
| --- | --- | --- |
| GPU texture execution | `gpu/src/executor/core.rs:204-230` exposes execution without CPU readback. | Partial. Texture execution alone does not prove native presentation or zero-copy delivery. Trace the selected presenter and device generation. |
| GPU readback | `renderer/src/pipeline.rs:782-793` explicitly converts a delivered GPU frame to RGBA8 bytes. `gpu/src/executor/core.rs:659-677` distinguishes working formats. | Confirmed mechanism. Measure readback wait and browser upload separately. RGBA8 delivery cannot establish FP16 pixel precision. |
| CPU compositor | `renderer/src/pipeline.rs:1626` and feature routing above. | Legitimate for unsupported operations in the fast profile. Record feature and frame range, output quality and cost. Do not silently downgrade a quality-profile request. |
| Hardware decode | `decoder/src/decoder_policy.rs:1-29,187-214` uses a crash marker and operator policy for GStreamer H.264. FFmpeg has separate overrides in `decoder/src/ffmpeg.rs:1054-1065`. | Partial. Selection policies are distinct. A GPU adapter does not imply hardware decoding. Record actual factory and failure reason for each provider. |

**Confirmed** `color/src/source.rs:326-415` keeps source tags, conversion record and decoded pixel interpretation separate. Missing or unsupported transfer and primaries can be assumed sRGB and Rec.709, with assumption flags. The backend-converted path describes full-range RGB8 transport, preserving tagged transfer and primaries rather than claiming a gamut conversion. `color/src/transform.rs:33-68,194-250,287-332` contains distinct transfer, input and output operations.

**Partial** Source comments describe measurements for pinned FFmpeg and GStreamer versions. They cannot establish every decoder, tag combination or output profile on the current host. Trace source tags through the selected provider, graph working format, output transform and encoded metadata. Compare independent color bars, grayscale ramps, out-of-gamut patches, alpha edges and 10-bit gradients in preview and decoded export. Report assumptions explicitly when source tags are absent.

The [matched BT.709 patch probe](FOOTAGE_PRECISION_QUALIFICATION.md#matched-bt709-color-patches)
locates a full-range white scaling discrepancy at FFmpeg conversion on one
10-bit 4:4:4 fixture. Native canonical bytes matched direct FFmpeg output.
Qualify other formats and actual presentation before changing normalization.

**Confirmed** `state/preview_matte.rs:1-14,44-70` associates preview matte providers with a project and set/version signature. Forced replacement handles changed staged files under the same signature. Export creates a provider from submitted project references. The intended common provider contract reduces divergence.

**Partial** Provider identity does not establish temporal tracking quality, edge accuracy or correct frame lookup after trim and retime. Test a moving edge with superseded tracking jobs, stale versions and a project switch. Check preview and decoded export at the same source times. `commands/mask_intel.rs:218-263,477-560` has cancellation ownership and supersession checks, which should be preserved.
