# High-depth streaming delivery

## Verdict

**Defective for high-precision delivery through the tested streaming route.**
The native FP16 working path retained 877 distinct red values from the tagged
10-bit FFV1 ramp. A separately reconstructed GPU export boundary retained 255
RGBA8 red values. ProRes and HEVC wrote 10-bit YUV files, but the runtime
explicitly converts the working frame to RGBA8 before writing to the encoder.
The output pixel format alone cannot establish preservation of source precision.

## Matched evidence

The [fixture and comparison](verify-depth-delivery.py) generates three identical
1024×128 frames in limited-range BT.709 YUV444 10-bit FFV1. The [native
probe](verify-depth-delivery.rs) requests the quality profile and uses the same
snapshot for its boundary reconstruction and the real export. The reconstruction
is a separate render, not a capture of bytes from the encoder pipe. The source
and rendered grayscale ramp are static, and the decoded export is sampled at
frame zero. Actual encoder input is established by the runtime source contract.

| Boundary | Evidence |
| --- | --- |
| Source and canonical | 877 source luma codes and 877 native RGBA16 red values |
| Working | 877 distinct binary16 red values on this fixture |
| GPU export conversion | 255 distinct RGBA8 red values in the reconstructed boundary |
| ProRes 422 HQ | [Decoded](depth-delivery-prores.log) as `yuv422p10le`, reported `tv` |
| HEVC | [Decoded](depth-delivery.log) as `yuv420p10le`, reported `pc` |
| DNxHR | [Decoded](depth-delivery-limited.log) as `yuv422p`, reported `pc` |

The HEVC decoded red mean absolute error against the reconstructed byte boundary
was 0.454 on the 0–255 scale using full-range interpretation. DNxHR was 0.0 on
this grayscale fixture. These values measure agreement with the reduced
boundary, not with the original high-depth source. Codec rounding can create
additional YUV codes, so counts of decoded YUV codes do not prove precision
preservation. The comparison assumes BT.709 for the grayscale conversion.

The first demonstrated precision reduction is the streaming output conversion
in `rust/export/crates/runtime/src/pipeline.rs:815-820,913-917`. The stream writes
the resulting bytes at lines 931-959. The muxer declares raw `rgba` input in
`rust/export/crates/muxer/src/lib.rs:887-902`. This finding applies to the
tested streaming route. Image sequences and other export paths need separate
boundary checks.

## Range and configuration ownership

The ProRes file reports `tv`, while its ramp is close to full-range YUV.
Interpreting it as limited gave red MAE 9.499 against the byte boundary.
Interpreting it as full gave 0.498. The [isolated FFmpeg
test](verify-prores-range.py) and [log](prores-range.log) reproduce the
full-range payload with a `pc` request and `tv` reported by ffprobe. Requesting
`tv` produces nominal limited-range luma with the same decoder. This isolates
the range interpretation discrepancy from the GPU renderer. It does not establish
how every external player interprets the file.

## Chroma and matrix interpretation

The [color-patch delivery run](depth-delivery-patches.log) repeats the export
with eight tagged BT.709 YUV patches. The source is independently decoded and
checked byte-for-byte before the native run. The separate GPU reconstruction provides
the RGB reference. At patch centers, decoding the ProRes as full-range BT.601
gave mean absolute RGB error 0.958 and maximum 2 code values. Using full-range
BT.709 gave mean 3.167 and maximum 11. HEVC gave 0.833 and 2 with BT.601, versus
3.042 and 11 with BT.709. Neither file reported a color matrix in the probe.
The comparison does not establish a physical display's interpretation.

The [isolated matrix test](verify-export-matrix.py) and [result](export-matrix.log)
reproduce the ProRes numbers from raw RGB patches using the default FFmpeg
conversion. Explicit BT.709 scaling to limited range and a BT.709 matrix tag
gave mean 1.375 and maximum 3 under the matching interpretation. This places
the demonstrated matrix ambiguity in the encoder conversion and metadata
contract. The default export has no explicit matrix request. The existing
validator rejects an explicit output matrix as unqualified, as recorded in
[export controls](EXPORT_CONTROL_FINDING.md). Define the default output color
policy and support or reject explicit requests before starting work.

The [configuration probe](depth-config-range.log) shows that a requested
`Limited` range round-trips as `Full`. `ExportConfiguration::from_settings`
does not retain that setting and `to_settings` hardcodes `Full` in
`rust/export/crates/protocol/src/export_config.rs:260-345`. The canonical
muxer path also initializes its range to `Full` in
`rust/export/crates/muxer/src/lib.rs:430-435`. The matching native limited and
default ProRes outputs are consistent with that loss. The output range argument
is emitted in `rust/export/crates/muxer/src/profiles.rs:1353-1361`.

## Correction and acceptance

Extend the existing export frame contract and muxer input negotiation to carry
the required precision, transfer, range and alpha association. Choose an
encoder-compatible high-depth representation explicitly and convert once at
the delivery boundary. Retain the existing RGBA8 route for destinations that
request it. Carry the selected range through the canonical configuration and
verify actual sample values and metadata together. Reject unsupported
combinations before rendering. HDR delivery additionally requires a defined
reference white, gamut, transfer and metadata policy.

Gate on matched source, working, actual encoder-input and independently decoded
output captures. Test limited and full range, chroma, alpha, extended values,
lossless or declared lossy tolerances, mixed-source edits and physical playback
separately. The current probe does not qualify HDR mastering, camera RAW,
physical display or arbitrary color content.

Run `run-depth-delivery.ps1` from the repository root. Set
`OCTAVIUS_DEPTH_CODECS` to a comma-separated subset to isolate resource use.
The full run needs the debug artifacts and GPU described in [run evidence](RUN_EVIDENCE.md).
The initial [combined run](depth-delivery.log) encountered paging and child
process failures for some codecs. The successful isolated runs above used
two Tokio workers and released the reconstruction resources before export.
The range isolation script takes the pinned FFmpeg and ffprobe paths as arguments.
