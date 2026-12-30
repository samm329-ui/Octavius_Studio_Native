# Compressed footage through a composed edit

The [codec run](codec-edit-delivery.log) compares each compressed source with
an independently decoded, losslessly re-encoded FFV1 control. The source and
control decode to identical native-format sample bytes. Each uses the same
transform, brightness, opacity keyframes, half speed, rectangle mask and dissolve
as the [depth test](EDIT_FORMAT_PARITY.md). The native quality renderer captures
both canonical inputs and a reconstructed GPU output. A separate native export
writes one ProRes 422 HQ frame, which is decoded independently.

| Source | Canonical RGB comparison | Decoded delivery comparison |
| --- | --- | --- |
| H.264 YCbCr 8-bit 4:2:0 | MAE 0 for both clips | MAE 0 |
| HEVC Main 10, 4:2:0 | MAE 0 for both clips | MAE 0 |
| VP9 Profile 3, 10-bit 4:4:4 | MAE 0 for both clips | MAE 0 |
| AV1 Main, 10-bit 4:2:0 | MAE 0 for both clips | MAE 0 |
| ProRes HQ, 10-bit 4:2:2 | MAE 0 for both clips | MAE 0 |
| ProRes 4444, decoded 12-bit 4:4:4 | MAE 0 for both clips | MAE 0 |
| H.264 RGB 8-bit, High 4:4:4 Predictive | Rejected with source matrix `gbr` | No output |

The RGB AVC fixture reports full range and `gbr` in FFprobe. The quality
path rejects it as `unsupported high-precision source matrix tag: gbr`
before the reconstructed frame. The [fast-path run](codec-edit-rgb8-fast.log)
also rejects it as `unsupported source matrix tag: gbr`. These failures
occur before the export in the probe. The source is valid and its decoded
samples match the FFV1 control. The probe does not establish whether other
RGB-tagged inputs take the same route.

The source color parser models YCbCr matrices only in
`rust/export/crates/color/src/lib.rs::Matrix` and
`source.rs::parse_matrix_token`. The decoder guards reject the unsupported
tag in `decoder/src/video_provider.rs::ensure_supported_high_precision_color`
and `decoder/src/frame.rs::video_frame_for_renderer`.
Add an explicit RGB identity interpretation tied to the probed pixel layout.
Record the actual backend conversion as RGB identity when appropriate,
preserve range, transfer and primaries, and reject contradictory metadata.
Keep rejection for genuinely unsupported YCbCr matrices. Verify the fast
and quality routes with the same RGB AVC and RGB FFV1 fixtures, then compare
canonical samples, composed frames and independently decoded delivery.
Numeric matrix code 0 needs contextual handling because the shared
`is_unspecified_token` currently treats `0` as unspecified.

The six successful comparisons establish equality to the losslessly decoded
control for the tested inputs. Both routes can share a defect. They do not
establish color accuracy against the original scene, correct dissolve math,
exact frame selection, full-depth export, alpha, HDR, sustained playback,
or physical presentation. The reconstructed output is separate from the
actual encoder input. ProRes 4444 here has no alpha plane.

Run `run-depth-delivery.ps1 -CodecDelivery` from the repository root.
The script returns failure if any case is unqualified. Set
`OCTAVIUS_CODEC_CASE=avc-rgb8` and `OCTAVIUS_EDIT_PROFILE=fast`
to reproduce the fast-path rejection.
