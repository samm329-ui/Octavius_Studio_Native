# Footage editing coverage ledger

The [alpha composition probe](ALPHA_COMPOSITION_FINDING.md) qualifies a
five-band RGBA8 PNG through CPU composition and RGBA8 export. It demonstrates
alpha loss in the FP16 canonical path, also reproduced with QTRLE video.
The paired ProRes 4444 run passes
sampled alpha composition and transparent ProRes delivery in both profiles.
Other alpha-bearing formats and associations remain unqualified.

This ledger applies the same editing acceptance gates to every representation.
A partial result covers only the named fixture and boundary. No row certifies
a whole codec family. The [precision report](FOOTAGE_PRECISION_QUALIFICATION.md)
defines the required source, working and delivery contracts.

| Source fixture | Decode or import evidence | Edit and reopen evidence | Preview and export evidence | Outstanding qualification |
| --- | --- | --- | --- | --- |
| RGB8 AVC | Canonical frame comparison | Split, move and JSON reopen source time and hash | Tagged RGB rejected in fast and quality composition | RGB identity handling, then composed delivery |
| YCbCr8 AVC | Canonical frame comparison | Split and move traced, reopened frame identity varied | Composed ProRes delivery matches lossless control | Seek stability and independent color correctness |
| H.264 High 10 | Canonical decode and seek probes | Split, move and JSON reopen tested | FP16 readbacks showed frame identity differences | Cold seeks, exact frame selection and encoded delivery |
| HEVC Main 10 | Canonical decode and seek probes | Split, move and JSON reopen tested with software decoding | Composed ProRes delivery matches lossless control; other FP16 readbacks showed frame identity differences | Hardware route, cold seeks and independent color correctness |
| VP9 10-bit | Canonical decode smoke | Split, move and JSON reopen retained an early frame | Composed ProRes delivery matches lossless control | Exact frame selection and independent color correctness |
| AV1 10-bit | Canonical decode smoke | Split, move and JSON reopen retained an early frame | Composed ProRes delivery matches lossless control | Exact frame selection and independent color correctness |
| ProRes 422 HQ | Canonical frame comparison | Split, move and JSON reopen hashes matched | Composed ProRes delivery matches lossless control | Seek stability and independent color correctness |
| ProRes 4444 | Canonical decode smoke with opaque alpha | Split, move and JSON reopen tested | Opaque composed ProRes delivery matches lossless control | Nonopaque alpha for this composed fixture and independent color correctness |
| FFV1 YUV444 10-bit | Tagged decode and color patch tests | Split, move and JSON reopen tested | FP16 frame identity and mixed timeline failure observed | Cold seek, exact frame selection and mixed delivery |
| FFV1 RGB16 planar | Classification and matrix rejection observed | Blocked at tested decode route | No valid end-to-end result | RGB identity matrix and authoritative format descriptors |
| RGB8 PNG | Image provider ramp test | Unverified | Unverified | Full editing and output contract |
| RGB16 PNG and TIFF | Image provider reduced ramp to 8-bit | Unverified after precision loss | FP16 rejects unqualified source precision | Preserve integer samples at import and test editing |
| DPX 10/12/16 | Image provider returned 8-bit ramp | Unverified after precision loss | Unverified | Packing, transfer, precision and editing |
| Half and float EXR | Native provider clipped extended values | Unverified after clipping | Unverified | Float samples, alpha association and extended range |
| Radiance RGBE | Image provider returned RGBA8 | Unverified | Unverified | HDR interpretation, tone mapping and delivery |
| Camera RAW and log | No representative camera fixture qualified | Unverified | Unverified | Supported SDK, debayer, metadata and color transforms |

Evidence includes [extended footage delivery](EXTENDED_FOOTAGE_DELIVERY.md),
[composed codec delivery](CODEC_EDIT_DELIVERY.md),
[matched editing and delivery across 8-, 10-, 12- and 16-bit video](EDIT_FORMAT_PARITY.md),
[high-depth streaming delivery](DEPTH_DELIVERY_FINDING.md),
[high-depth edits](HIGH_DEPTH_EDIT_PARITY.md), [live high-depth preview](HIGH_DEPTH_LIVE_PREVIEW.md),
[mixed footage](HELD_CANONICAL_FRAME_FINDING.md) and
[geometry across working profiles](TRANSFORM_GEOMETRY.md).

## Acceptance for each supported combination

1. Record container, codec and profile, pixel layout, sample depth and type,
   chroma, alpha, color tags, dimensions, aspect ratio and frame timing.
2. Compare identical source positions at import, decode, working texture,
   composition, encoder input and independently decoded delivery. Record
   actual backend and conversion at each boundary.
3. Apply the same trim, split, move, retime, transform, effect, transition,
   mask and composite operations used for the RGB8 reference. Compare the
   expected source identity and output in a declared common color space.
4. Verify source monitor, program preview and export independently. Save and
   reopen the project and compare parameters and matched frames. Include
   mixed-format timelines, cold seeks, VFR and alpha edges where applicable.
5. Define tolerances for lossy codecs and deliberate conversions. Preserve
   extended values where supported and report unsupported combinations before
   destructive conversion. Test physical presentation separately.
