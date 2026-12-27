# Alpha lost at the canonical decoder boundary

**Defective for the tested RGBA8 PNG in the FP16 quality route.** The
[fixture](verify-alpha-composition.py) places a red image with five alpha
bands over an opaque blue image. Both sources are 100×50. The
[CPU monitor probe](verify-alpha-composition.rs) matches linear-light
source-over at all five bands. Its [log](alpha-composition.log) is independent
of the export reconstruction.

The [export probe](verify-alpha-export.rs) records the same source pixels,
canonical descriptor, working alpha and GPU pre-encoder pixels. It then runs
the native export pipeline and independently decodes the H.264 output.
The [result](alpha-export.log) covers both working profiles.

| Source alpha | Reference RGB | RGBA8 decoded RGB | FP16 decoded RGB |
| --- | --- | --- | --- |
| 0 | 0, 0, 255 | 0, 0, 254 | 254, 0, 0 |
| 64 | 137, 0, 224 | 136, 0, 221 | 254, 0, 0 |
| 128 | 188, 0, 187 | 187, 1, 186 | 254, 0, 0 |
| 192 | 225, 0, 136 | 224, 0, 134 | 254, 0, 0 |
| 255 | 255, 0, 0 | 254, 0, 0 | 254, 0, 0 |

The decoded legacy frame retains alpha values 0, 64, 128, 192 and 255.
The default canonical conversion labels the frame `Opaque` while retaining
the bytes. `decoder/src/frame.rs::video_frame_into_canonical_with_color`
uses `DECODER_TRANSPORT_ALPHA`, currently `Opaque`. The working conversion
therefore produces alpha 1.0 (`0x3c00` in binary16) for every band. The GPU
reconstruction already shows solid red before encoding. The encoded file
matches that output within the codec tolerance. The first demonstrated
incorrect boundary is the canonical descriptor.

The paired [ProRes 4444 video run](alpha-video-export.log) uses the same
bands encoded as tagged YUVA444 10-bit. Its canonical RGBA16 descriptor is
`Straight`, and the working alpha varies by band. Both profiles produce
decoded H.264 within three code values of the PNG-based reference. This
qualifies the tested video composition at the sampled bands, not alpha
delivery or every ProRes decoder route. The video encoding introduces small
sample differences. Run `run-alpha-composition.ps1 -Video` to reproduce it.

The [QuickTime Animation QTRLE run](alpha-qtrle-export.log) supplies the same
bands as lossless 8-bit ARGB video. Its canonical RGBA8 frame also carries
the `Opaque` descriptor. The FP16 output loses transparency, while RGBA8
matches the reference within codec tolerance. Run the script with `-Qtrle`.
The observed distinction follows the canonical delivery path in these
fixtures. Other 8-bit alpha codecs need independent verification.

The [transparent delivery run](alpha-delivery.log) uses the ProRes 4444
source over an explicitly transparent background and exports ProRes 4444
MOV. Independent RGBA decoding retained the sampled alpha bands in both
profiles, with at most two 8-bit code values of difference from the original
PNG bands. The output also retained the red channel in nonzero-alpha bands.
Run `run-alpha-composition.ps1 -Delivery` to reproduce this case. The check
does not establish arbitrary alpha association or full-range fidelity.

Preserve the provider's actual alpha semantics at the canonical conversion
boundary. Distinguish opaque, straight and premultiplied sources. Retain
opaque behavior for sources proven to lack alpha. Qualify the same fixture
through canonical conversion, working conversion, CPU/GPU composition,
preview and independently decoded delivery. Add nonzero RGB under zero
alpha, partially transparent edges and premultiplied sources. Test ProRes
4444 and other supported alpha-bearing codecs independently.

The GPU pre-encoder capture is reconstructed alongside the export using the
same snapshot and source. It is not an interception of the export job's
buffer. The output comparison independently confirms the failure. The
runtime rlib matches the [current-source desktop build](CURRENT_SOURCE_BUILD.md).
The CPU monitor probe uses the linked development playback library. Physical
presentation and packaged release behavior remain unverified.
Run `run-alpha-composition.ps1` from the repository root to reproduce the
current behavior. The export probe asserts the observed FP16 failure, so
update that expectation when qualifying a correction.
