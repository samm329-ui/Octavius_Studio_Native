# Native transform geometry

The [geometry probe](verify-transform-geometry.rs) renders a red 60 × 40
rectangle at (100, 50) on a black 320 × 180 source. It compares the
evaluated transforms and the bounding box of red pixels in native monitor
RGBA output. [Results](transform-geometry.log) use a fresh GStreamer
provider for each case.

| Transform | Expected inclusive bounds | Observed |
| --- | --- | --- |
| Identity | (100,50)–(159,89) | (100,50)–(159,89) |
| Translate (40,−20) | (140,30)–(199,69) | (140,30)–(199,69) |
| Scale 0.5 | (130,70)–(159,89) | (130,70)–(159,89) |
| Combined | (170,50)–(199,69) | (170,50)–(199,69) |
| Horizontal flip | (160,50)–(219,89) | (159,50)–(218,89) |
| Rotate 90° | (160,30)–(199,89) | (159,30)–(198,89) |

Expected bounds use a centered continuous rectangle and pixel-center
sampling. Translation and scaling match. Flip and rotation shift the
measured red bounds one pixel left relative to that convention. Establish
the product's pixel-center and filtering contract before classifying the
offset as a defect. Capture the decoded source and inverse sampling
coordinates to isolate the first divergence. The threshold can affect
filtered edges.

This checks native monitor composition. It leaves GPU live presentation,
encoded output, noncentral anchors, fractional rotation and mixed
resolution sources unqualified. The probe links the same debug playback
and decoder artifacts as [the scene comparison](SCENE_RETIME_PARITY.md).

## Horizontal flip sampling

The probe compares the entire flipped RGBA frame against the identity
frame reversed around the pixel grid. The conventional mapping
`source_x = 319 - output_x` has MAE 0.11427. The observed frame matches
`source_x = 318 - output_x` with MAE 0 over the overlapping region.

The CPU compositor in `timeline/composite/media.rs` maps destination
pixel centers using `dx + 0.5`, then flips with `src_w - 1 - sx`.
The bilinear sampler in `transform.rs` interprets coordinates as texel
centers at `i + 0.5`. The flip therefore mixes coordinate conventions.
The demonstrated divergence occurs at inverse source sampling. Check
`src_w - sx` and the corresponding vertical expression against the GPU
shader, crop boundaries and fractional transforms before changing them.
The rotation discrepancy needs its own inverse-map trace.

## Rotation sampling

The rotation output matches the identity frame under the inverse mapping
`source_x = 70 + output_y`, `source_y = 248 - output_x` with MAE 0
over the overlapping region. The continuous pixel-center reference uses
`249 - output_x` for source Y and differs by one pixel.

The [AABB calculation](verify-geometry-origins.py) reproduces an origin
of 69.99999999999999 for the 90° case. The [recorded calculation](geometry-origins.log)
truncates to 69. The CPU compositor places pixels with `org_x as i64`
in `timeline/composite/media.rs`. This is consistent with the observed
left shift. Capture the actual runtime origin to confirm that boundary
before selecting a correction. Test negative origins and fractional
angles as well as exact right angles.

## Export renderer comparison

The [export renderer probe](verify-geometry-renderer.rs) reports GPU
execution for all six cases. The [capture](geometry-renderer.log) shows
the same one-pixel horizontal flip offset. Its shifted reference matches
exactly. Rotation produces the expected bounds (160,30)–(199,89),
while the native monitor render produced (159,30)–(198,89).

The rotation difference is demonstrated between the two render routes.
The export probe captures pre-encoder RGBA. It does not establish live
GPU presentation or decoded MP4 parity. The reported backend covers the
render pipeline, and individual shader selection still needs tracing.

## Tagged 10-bit source and working profiles

The [depth geometry probe](verify-geometry-depth.py) generates a BT.709
YUV 4:4:4 10-bit FFV1 source and renders the same six transforms through
both RGBA8 fast and RGBA16-float quality profiles. The
[capture](geometry-depth.log) reports GPU execution for all cases.
Translation, scaling and their combination have the same measured bounds
in both profiles. Both flipped outputs match the one-pixel-shifted reversed
identity over the tested overlap with zero mean absolute error. Both
rotation outputs have bounds (160,30)–(199,89).

The comparison reads the export RGBA8 boundary, including for the quality
profile. It establishes a shared geometric discrepancy at that boundary.
It does not establish preservation of 10-bit source values, FP16 intermediate
precision, or actual device presentation. Capture the decoded texture and
pre-conversion FP16 resource to locate any additional precision loss.
The pipeline-level GPU label does not identify the individual shader or
prove where within the graph the sampling offset originated.

### Shared GPU sampling expression

The GPU transform executor in
`rust/export/crates/gpu/src/executor/transform.rs` builds both working
formats with `shaders::TRANSFORM_FRAGMENT`. The FP16 graph dispatch in
`executor/fp16.rs` calls the same `render_transform` entry point.
The shader in `gpu/src/shaders/common.rs` computes continuous source
coordinates, then flips with `source_size.x - 1.0 - src.x` before dividing
by source size for normalized texture sampling. At unit scale the first
pixel center has source coordinate 0.5. This expression maps it to 318.5
for a 320-pixel source, which is the center of texel 318. The expected
mirrored center is 319.5. This explains the measured shared GPU offset
for this fixture. The CPU media compositor uses the same expression.

Validate the continuous-coordinate convention against crop, fractional
scale, negative scale and both flip axes before applying a correction.
A regression should compare asymmetric pixel patterns at the native
texture boundary for both profiles and verify exported decoded frames.

### Vertical and combined flips

The [axis sweep](geometry-depth-axes.log) adds vertical and combined flips
to the tagged 10-bit fixture. Both working profiles report GPU execution.
Against the reversed identity, vertical flip has zero error when reference
rows are shifted by one, and the combined flip has zero error when both
reference axes are shifted by one. The unshifted comparisons differ.
The shared shader has the same minus-one expression for both axes.
Add independent horizontal, vertical and combined asymmetric fixtures to
the acceptance gate. Comparisons cover the overlapping interior and the
RGBA8 export boundary only.
