# Footage, codecs and precision qualification

The [matched edit probe](EDIT_FORMAT_PARITY.md) compares transforms, brightness,
opacity keyframes, retiming, masks and dissolves on equivalent 8-, 10-, 12- and
16-bit video fixtures. The [codec edit probe](CODEC_EDIT_DELIVERY.md) compares
compressed sources with losslessly decoded controls and demonstrates rejection
of tagged RGB AVC on both rendering profiles.

The [streaming delivery finding](DEPTH_DELIVERY_FINDING.md) traces a 10-bit
source through FP16 and the RGBA8 encoder boundary. It also records a lost
range setting and an independently reproduced ProRes range discrepancy.

## Engineering requirement

The [bundled media inventory](PINNED_MEDIA_INVENTORY.md) distinguishes registered extensions, compiled demuxers and decoders from tested workflows.

The [held canonical frame finding](HELD_CANONICAL_FRAME_FINDING.md) records
full-timeline FP16 failures for both same-format 10-bit FFV1 and mixed
10-bit FFV1/ProRes sources. The RGBA8 mixed export completed.

The [RGB FFV1 rejection](dissolve-rgb-source-rejection.log) records an additional source-matrix failure at export frame zero. The paired [dissolve export](CPU_DISSOLVE_COMPOSITION.md) uses tagged YUV444 FFV1 and succeeds in producing a file, with a measured color discrepancy at the transition.

Qualify every supported footage family through the same editing contracts used
for RGB8. The required result is correct interpretation and an explicit output
conversion for the requested destination. Different codecs and sample formats
can require different decoders and transforms. An accepted file, a 16-bit
container, or an FP16 working texture alone does not prove fidelity.

Keep these dimensions separate in the capability record.

* Codec and profile identify compressed data, such as H.264 High 4:4:4,
  HEVC Main 10 or ProRes 4444. A container such as MOV or MXF is separate.
* Pixel layout identifies RGB/BGR, planar or packed YCbCr, chroma sampling,
  alpha, component depth and integer versus floating point. RGB16 UNORM and
  RGBA16F are different representations.
* Color interpretation includes transfer, primaries, matrix, range, chroma
  siting, alpha association and HDR metadata. Camera RAW also requires
  demosaic and camera-specific interpretation where supported.
* Resolution, frame timing, orientation and sample aspect ratio remain
  independent. A valid precision result at 1080p does not qualify 4K.

## Demonstrated boundaries

| Fixture | Producer and transport | Result |
| --- | --- | --- |
| RGB8 PNG ramp | In-process image provider | 256 distinct red values, RGBA8. Expected for this fixture. |
| RGB16 PNG ramp | Same image provider | 1,024 input values become 256 at open. The provider reports no qualified canonical precision; FP16 execution rejects it. |
| 10-bit YUV FFV1 | Streaming FFmpeg provider | Legacy RGBA8 has 256 red values. Canonical RGBA16 has 877, matching the number of distinct source luma codes. This count alone does not establish color accuracy. |
| Linear float32 ramp | Canonical color conversion | 1,024 distinct input values remain distinct in FP16 for this range. The sRGB RGBA8 conversion has 51 levels. |
| Linear values −0.25, 0.5, 2.0 | Canonical color conversion | FP16 retains all three values. SDR RGBA8 yields red 0, 188, 255. The conversion clips values outside 0–1. |

The [full-depth working probe](verify-full-depth-working.rs) and
[result](full-depth-working.log) convert all 65,536 linear RGBA16 code values
through the native working conversion. They yield 7,169 distinct binary16
values, with maximum absolute linear error 0.000244141. Only 7,169 values
round-trip to the original 16-bit integer code. This is a property of binary16
precision on this ramp. FP16 can represent extended range while losing integer
code distinctions. Preserve source samples, define processing tolerances, and
qualify higher-precision paths where exact 16-bit round trips are required.

## Live fast-path precision boundary

**Defective on the tested H.264 High 10 fixture.** The GStreamer preview provider selects RGBA16 caps
for source depths above eight bits. Its queue copies rows using the negotiated
bytes per pixel. The fast preview route calls `is_usable_frame`, whose
payload validator requires exactly four bytes per pixel. An intact RGBA16
payload has eight bytes per pixel and fails that check. The fast route returns
`HoldLast` on this condition. The shell cache holds 30 times and falls back
on the next call. The generic RGBA8 profile produced an opaque black frame
in the controlled run. The FP16 quality route produced a reference-like
frame. HEVC Main 10, ProRes 4444 and FFV1 10-bit reproduced the black output.
The 16-bit FFV1 fixture crashed during GStreamer decoding. HEVC hardware
selection also produced a separate teardown crash.
See the [high-depth preview qualification](HIGH_DEPTH_LIVE_PREVIEW.md) for
matched evidence, limits and correction gates.

## Editing parity requirement

The [extended delivery probe](EXTENDED_FOOTAGE_DELIVERY.md) adds RGB8 AVC,
YCbCr8 AVC, VP9 10-bit, AV1 10-bit and ProRes 422 HQ. It records source
frame identity and backward-seek failures. A native scene probe also checks
split, move and JSON reopen source times and decoded hashes. The
[composed codec probe](CODEC_EDIT_DELIVERY.md) compares six compressed
formats to lossless controls and records the RGB AVC rejection. Full workflow
and color correctness remain open.

Every supported source representation must enter the same authoritative editing
contracts for import, source monitoring, trim, split, retime, transforms, effects,
transitions, masks, compositing, timeline preview, save/reopen and export.
Codec-specific decoding and explicit color conversion may differ. Preserve
source identity, timing, precision, alpha and color metadata through those
boundaries. An unsupported combination must report its limitation before a
destructive conversion or export. Proxy and SDR preview conversions must be
identified and must not silently become the export source.

For each qualified codec/profile and pixel layout, run the same edit fixture
against an RGB8 reference and the higher-depth source. Compare matched frames
in a declared common space using format-specific tolerances. Inspect source,
decoded, working, composed, encoder-input and independently decoded output,
including alpha edges, negative and above-white values where applicable.
Check saved source identity and edit parameters after reopen. Test mixed-format
timelines and preview/export parity separately. Until those gates pass, the
smoke results below establish only the stated boundary.

### Floating-point EXR with extended values and alpha

The [EXR fixture](verify-exr-extended.py) writes uncompressed half and
float scanlines containing alternating RGBA patches
`(-0.25, 0.5, 2, 0.25)` and `(2, -0.25, 0.5, 0.5)`.
The pinned FFmpeg decodes each file in its native pixel format with
byte-identical samples. The [native probe](verify-exr-extended.rs)
returns RGBA8 with `canonical_source_bits=None` for both. The first
two pixels become `(0,128,255,64)` and `(255,0,128,128)`.
See the [verified log](exr-extended-verified.log).

The first demonstrated loss is at the native still provider output.
The image-crate branch calls `to_rgba8` at open and the FFmpeg fallback
also requests RGBA8. This probe does not distinguish which branch ran.
The separate FP16 working conversion test cannot recover the clipped
source values. Preserve floating-point samples and alpha association
through still decoding before qualifying an HDR or float workflow.

Run the fixture with the pinned FFmpeg, ffprobe and the compiled probe.
Link the probe against the decoder artifact as described in Reproduction.
The initial fixture attempts used FFmpeg's EXR encoder and encountered
alpha conversion, so their results do not establish source fidelity.
The verified fixture writes the EXR samples directly.

The [image/video probe](verify-footage-precision.rs), [fixture generator](verify-footage-precision.py)
and [working-format probe](verify-working-precision.rs) exercise the real
source APIs. The image probe also calls the legacy canonical method directly.
Its RGBA8 result does not imply FP16 qualification.

The [still sweep](sweep-still-precision.py) also generated TIFF RGB48,
DPX RGB48, DPX 10-bit and 12-bit planar RGB, and float EXR from the 16-bit
ramp. FFprobe confirmed each encoded pixel format. All five native image
requests returned RGBA8 with 256 distinct red values and unqualified source
precision. The probe did not record whether each file used the in-process
decoder or FFmpeg fallback. The EXR fixture contains the converted ramp and
does not test extended values. The separate working-format probe covers those.
Run the sweep with the pinned FFmpeg, ffprobe and compiled image probe paths.
The Radiance RGBE HDR fixture returned RGBA8 with 255 distinct red values
and unqualified source precision. Its RGBE encoding also changes the source
representation. Extended HDR display and tone mapping remain unverified.

### Codec smoke sweep

The [sweep](sweep-footage-codecs.py) uses generated 1024×32 three-frame
fixtures and the current-source streaming provider. [Observed log](footage-codec-sweep.log)
contains the per-file ffprobe metadata and provider result.

| Codec and representation | Observed canonical result | Qualification |
| --- | --- | --- |
| AVC 10-bit 4:4:4 | RGBA16, 877 red levels | Decoder smoke pass |
| HEVC 10-bit 4:4:4 | RGBA16, 877 | Decoder smoke pass |
| ProRes 422 10-bit | RGBA16, 877 | Decoder smoke pass |
| ProRes 4444, decoder reports 12-bit YUVA | RGBA16, 950 | Smoke only. The fixture has opaque alpha. |
| VP9 10-bit 4:4:4 | RGBA16, 877 | Decoder smoke pass |
| AV1 10-bit 4:4:4 | RGBA16, 877 | Decoder smoke pass |
| FFV1 RGB16 planar | Source reported as 8-bit, canonical decode rejected unsupported matrix tag `gbr` | Defective classification and unsupported RGB matrix interpretation |
| Float EXR still | Image provider returns RGBA8, precision unqualified | Defective for preserving float source values |

The generated codecs are not all lossless. Distinct-value counts can include
codec changes and cannot prove pixel equivalence. The sweep covers a narrow
grayscale fixture and one provider route. Camera files, hardware decoding,
alpha, chroma, color transforms and production playback remain unqualified.

The [sampling sweep](sweep-video-sampling.py) and [observed log](video-sampling.log)
extend decode smoke coverage to limited-range BT.709 4:2:0 AVC 10-bit,
HEVC Main 10 and 12-bit HEVC, 4:2:2 ProRes HQ and 16-bit 4:4:4 YUV FFV1.
The canonical path returned RGBA16 with 877, 877, 1,024, 877 and 1,024
distinct red values respectively. The legacy path returned at most 256.
The source contains 1,024 horizontal ramp samples. These grayscale counts
do not establish chroma accuracy, color accuracy or full 16-bit fidelity.

### Tagged HDR transfer and working units

The [HDR fixture](verify-hdr-transfer.py) verifies the BT.2020 and PQ/HLG
tags with ffprobe and checks lossless 10-bit source bytes. The [native
trace](hdr-transfer.log) captures canonical RGBA16 and FP16 at PTS 0.
At nominal white, PQ yields 96.375 in the canonical working path and HLG
yields 0.9790. Both reflect the previously measured 65,283/65,535 encoded
white boundary. These values preserve an extended range for the tested PQ
path. They do not qualify HDR display or export.

The [contract comparison](compare-hdr-transform-contracts.rs) and its
[results](hdr-contract-comparison.log) expose distinct units and transfer
semantics. At signal 0.75, the canonical channel function yields PQ 9.8338
and HLG 0.2650. The HDR `InputTransform` yields 4.8442 and 1.00075
respectively. `color/src/lib.rs:270-280` uses a 100-nit PQ normalization and
HLG inverse OETF. `color/src/transform.rs:25,40-46,194-225` uses a 203-nit
reference white and applies the HLG display transform. The canonical frame
is declared linear Rec.709, while the HDR transform uses a different working
gamut. Establish the intended luminance and gamut contract at each caller
before consolidating these paths. The comparison alone does not establish a
visible defect in a configured HDR sequence. Verify saturated patches, tone
mapping, HDR metadata and the final display/encoded output separately.

### Matched BT.709 color patches

The [matrix probe](verify-bt709-matrix.py) uses a lossless tagged 10-bit
4:4:4 FFV1 frame at time zero. Its decoded YUV bytes matched the generated
source. The [native dump](dump-canonical-frame.rs) matched a direct FFmpeg
RGBA64 conversion byte for byte. The descriptor reported full-range BT.709.
Against an independent BT.709 matrix calculation, the four color patches
differed by up to 243 codes in 16-bit RGB. Nominal black was 0 and nominal
white was 65,283, against 65,535 for full-range white. Normalizing by that
measured white reduced the four patch differences to at most one code.
Explicit BT.709 matrix/range scale settings and the tested accurate-rounding
flags produced the same bytes on this fixture.
The actual canonical-to-working conversion yielded linear FP16 white
0.9912109375 in each RGB channel on the same frame, with alpha 1.0.

The optional [GStreamer dump](dump-gstreamer-canonical.rs) compares the same
12-frame fixture at PTS 0 through still and live fetch. Their full payloads
matched each other. Both differed from the FFmpeg canonical payload by up to
357 of 65,535 codes across the frame. GStreamer white was
`(65535, 65490, 65535)` and black was `(92, 0, 83)` on these patches.
The provider routes therefore need an agreed tolerance and matched tests
before claiming preview/export color parity. These captures stop before GPU
composition and display.

The measured scale difference first appears in the FFmpeg conversion on this
fixture. The wrapper passes its bytes through unchanged. Check the conversion
and the declared full-range normalization contract across formats and backends
before choosing a correction. This result does not establish a general scaling
factor for other pixel layouts, HDR or GPU paths. Compare preview and export
on the same patches and define acceptable conversion tolerances.
The separate [alpha probe](verify-alpha-precision.rs) and
[fixture generator](verify-alpha-precision.py) found 256 alpha levels for
the RGB16 PNG and 1,024 for the ProRes 4444 ramp. The latter reached
0–65,520 in its RGBA16 transport. This checks alpha range and levels at
decode, including the endpoint, and leaves compositing and delivery open.
The [pinned FFmpeg inventory](ffmpeg-capability-inventory.json) records
advertised decoders, encoders, containers, pixel formats and acceleration
interfaces with the executable hash. Generate it with
[`inventory-ffmpeg-capabilities.py`](inventory-ffmpeg-capabilities.py).
Advertisement establishes availability in that build, and each product
workflow still requires its own test.

### Program Monitor provider

The desktop preview selects GStreamer for video. A separate
[headless probe](verify-gstreamer-precision.py) calls the
[production provider](verify-gstreamer-precision.rs) through its still and
live APIs. The [log](gstreamer-precision.log) records AVC 10-bit and
ProRes 4444 results. Both still requests returned RGBA16. With 12-frame
sources, the named live peek also returned RGBA16 after approximately
20–21 ms on this run.

**Defective at the isolated priming boundary for three-frame sources.**
Both 100 ms sources returned `NotReady` for five seconds with zero live
windows after `prime_for_consumer`. The same call succeeds on the 400 ms
fixtures. `gstreamer_provider.rs:2650-2661` skips priming at or beyond
`max(duration − 3 frame durations, 0)`, covering the entire short source.
The FP16 live executor holds its last frame or clears the target on
`NotReady`. The actual desktop scheduling and displayed result for these
short clips remain unverified. Inspect the separate still path and tail
scheduling before changing the window policy. Test cold starts, seeks,
transitions and short clips in both profiles.

### Matched export

The [bounded export probe](verify-export-precision.py) ran the current-source
development export example on the same three-frame H.264 10-bit 4:4:4 ramp,
with RGBA8 and FP16 working profiles. Both jobs completed and ffprobe reported
H.264 `yuvj420p` full range. Decoded luma had 256 and 255 distinct codes
respectively. This is a lossy output check and cannot establish renderer
equivalence. The example also reported an audio warning for the video-only
source. Audio was outside this precision test. The source fixture was made
with the PATH FFmpeg, and the native runtime resolves its own pinned tools.
The probe sampled process-tree peaks of 231.5 and 245.2 MiB. These single
small runs do not establish a speed ranking.

Source inspection establishes the 8-bit boundary independently.
`runtime/src/pipeline.rs:818,915-959` converts FP16 output to RGBA8 before
stream writes. `muxer/src/lib.rs:1136-1142` declares RGBA8 input for image
sequences. A 10-bit encoder pixel format cannot recover the discarded values.
`protocol/src/export_config.rs:235-250` rejects explicit non-8-bit and HDR
requests, while `muxer/src/profiles.rs:126-182` lists default 10-bit
formats for several codecs. Verify effective settings and validation for
each entry point before claiming 10-bit output support.

### Mixed-format timeline export

The [native mixed-timeline harness](verify-mixed-footage-export.rs) and
[fixture runner](verify-mixed-footage-export.py) exercise six frames each of
8-bit H.264, 10-bit 4:4:4 FFV1 and RGB16 PNG on one track. The [mixed run](mixed-footage-export.log)
completed 18 frames in the RGBA8 profile. The FP16 profile rejected frame 12,
the first RGB16 still frame, because its provider cannot deliver a qualified
precision frame. The [video-only run](video-mixed-export.log) completed both
profiles for the first two sources. Both outputs were H.264 `yuvj420p`.

The decoded RGB24 comparison confirms the expected source at sampled frame
positions for these patterns, with mean absolute RGB errors between 0.90 and
1.36 code values for the video-only runs. This comparison uses an 8-bit
reference and cannot establish preservation of source precision. The mixed
RGBA8 run similarly cannot establish 16-bit fidelity. The separate precision
probe identifies the still provider's quantization. Compare matched high-depth
frames before and after composition and use an output profile capable of
retaining the requested precision for future acceptance.

The current-source runtime rlib hash is recorded in
[current-source build evidence](CURRENT_SOURCE_BUILD.md). The harness uses the
matching Windows debug dependency graph and the bundled FFmpeg. It exercises
offline export, with preview and physical display still unverified.
The [PowerShell runner](run-mixed-footage-export.ps1) links the recorded
dependency artifacts and generates disposable fixtures. Rebuild and update its
artifact names for a different checkout.

### ProRes RAW export profile

**Defective at the mux profile boundary.** The requested ProRes RAW profile
generates `prores_ks -profile:v 4` with `-pix_fmt rgba`. The
[native profile probe](verify-prores-raw-profile.rs) used the current shell
dependency graph. The [FFmpeg probe](verify-prores-raw-profile.py) executed
those arguments with the pinned build. FFmpeg selected `yuva444p10le`
as its encoder input and produced codec `prores`, profile `4444`,
tag `ap4h`, pixel format `yuva444p12le`. The requested RAW output was
never produced. The test covers the generated mux arguments and encoder
with a synthetic input. The [native capability probe](verify-export-capability-menu.rs)
and [UI helper probe](verify-export-capability-menu.ts) also found that the
pinned build reports `prores_raw` as `prores_ks`, includes it for MOV, and
`legalCodecs("mov", ...)` includes it. This checks the menu eligibility
helper, with the mounted UI and full export still unverified.

Remove or reject the RAW output choice until a genuine encoder and its
required input contract are qualified. Keep RAW input decoding and RAW
encoding as separate capabilities. Validate the final codec and profile
against the request before promoting an output file.

### Output profile sweep

The [profile probe](verify-codec-output-profiles.rs) and
[sweep](sweep-codec-output-profiles.py) ran generated mux arguments against
the pinned FFmpeg on one synthetic frame per requested codec. The
[results](codec-output-profile-results.json) contain the actual ffprobe
identities, arguments and diagnostics for 26 choices. 25 commands completed.
This establishes encoder smoke coverage for the selected container and test
geometry. It does not qualify full exports, source precision or audio.
Image sequence exports have a separate streaming command path.

| Requested profile | Observed encoder output |
| --- | --- |
| ProRes 422 | Proxy, tag `apco` |
| ProRes 422 LT | LT, tag `apcs` |
| ProRes 422 HQ | Standard, tag `apcn` |
| ProRes 4444 / XQ | 4444 / XQ as requested |
| ProRes RAW | 4444, tag `ap4h` |
| DNxHD | Encoder failed at 1920×1080, 25 fps with the generated arguments |

The 422 and HQ mappings in `muxer/src/profiles.rs:1192-1198` select
profile 0 and 2. The emitted files establish the mismatch. The DNxHD
failure was isolated further by the [bitrate diagnostic](verify-dnxhd-bitrate.py).
With the same 1080p25 geometry, an explicit 185M bitrate produced DNxHD
with a reported bitrate of 183,500,800 bit/s. This diagnostic override
identifies a candidate missing parameter. Qualify the supported rate,
geometry and bitrate combinations before changing the profile contract.
The EXR smoke output used a float container fed by an 8-bit test source.
Its storage format does not establish float source fidelity.

## Root causes and ownership

* **P0, still precision.** `decoder/src/image_provider.rs:36-75,276-291`
  converts decoded images to RGBA8 at open and records higher depths as
  unqualified. The first loss occurs before the renderer. Retain the actual
  decoded samples and color metadata in the image provider. Keep the legacy
  preview conversion explicit. Test 16-bit PNG, TIFF, DPX and float EXR
  independently, including alpha, negative and above-white values.
* **P0, source format identification.** `decoder/src/ffmpeg.rs:836-846`
  omits planar RGB prefixes such as `gbrp`. The depth helper at
  `decoder/src/types.rs:436-448` defaults unrecognized strings to 8.
  Packed `rgb48le`, `rgba64le` and `gbrpf32le` also classify as 8
  when passed directly to that helper. The FFV1 sweep demonstrates the
  parser-to-provider failure and explicit `gbr` matrix rejection. Resolve
  pixel layouts from authoritative format descriptors, represent unknown
  precision explicitly, and handle RGB identity matrices correctly.
  Qualify all provider routes before changing fallback selection.
* **P0 for high-precision delivery, capability gap.** The export stream
  boundary is RGBA8 even with FP16 working pixels. Preserve precision through
  a typed encoder input contract for supported destinations, with explicit
  transfer, matrix, range, chroma and alpha conversion. Reject unsupported
  combinations and make requested SDR conversion explicit. The SDR delivery
  conversion clips extended values. HDR tone mapping and mastering metadata
  require their own specified policy.
* **P1, backend and feature coverage.** FP16 rejects CPU-only effects,
  transitions and input LUTs in `renderer/src/pipeline.rs`. This is an
  explicit limitation. Qualify feature parity or expose the limitation.
  Hardware decode availability is codec, profile, device and driver
  dependent. Record the selected route and fallback reason.

## Qualification matrix

The following is the required coverage plan. Entries marked unverified have
no full end-to-end pass in this audit. Enumerate installed decoder and encoder
capabilities per build and record actual fixture results per combination.

| Input family | Representations and cases | Current evidence |
| --- | --- | --- |
| H.264, HEVC, VP9, AV1 | 8/10/12-bit where supported, 4:2:0/4:2:2/4:4:4, long GOP, VFR, full and limited range | 10-bit 4:4:4 decode smoke for each; other profiles and end-to-end unverified |
| ProRes, DNx, CineForm, broadcast MPEG | 8/10/12-bit, 4:2:2/4:4:4, alpha where present, MXF/MOV variants | ProRes 422 and 4444 decode smoke; others unverified |
| FFV1, uncompressed, RGB video | Packed/planar RGB, 8/10/16-bit integer, alpha, channel order and stride | FFV1 planar RGB16 failure; packed formats require qualification |
| PNG, TIFF, DPX, EXR, HDR stills and sequences | RGB/RGBA 8/16 integer, half/float, alpha, extended values and sequence timing | PNG8/16, TIFF16, DPX10/12/16, EXR float and RGBE HDR tested at image provider. High precision is unqualified. Other cases unverified. |
| Camera RAW and log | BRAW, R3D, camera-specific formats, debayer, white balance, ISO, gamut and log transforms | Unverified. Registry explicitly notes BRAW lacks a demuxer in the referenced build. Require actual camera fixtures and SDK/backend evidence. |
| HDR and wide gamut | PQ, HLG, Rec.2020, P3, camera log, missing or conflicting tags, mastering metadata | Conversion and metadata contracts inspected; end-to-end HDR delivery unsupported by config validation |
| Output | SDR H.264, HEVC/AV1 10-bit, ProRes 422/4444, DNx, image sequences, alpha and HDR where supported | H.264 8-bit matched export; other precision-preserving deliveries unverified |

For each supported combination, capture the same frame at source decode,
canonical conversion, GPU or CPU processing, composition, encoder input and
independent final decode. Record source and output identities, exact PTS,
dimensions, stride, format, transfer, primaries, range, alpha, backend, copies,
timing and errors. Compare in a common declared color space at matched
timestamps and geometry. Use ramps, saturated patches, alpha edges, motion,
crop/zoom, effects and transitions. Set tolerances by codec and transform.
Exercise source monitor, program preview and export separately, including
mixed footage and concurrent work. Capture actual display output separately
where required. Reject unsupported combinations with a clear reason.

## Reproduction

Build the current desktop dependency graph as recorded in
[Current-source build evidence](CURRENT_SOURCE_BUILD.md). On the recorded
Windows target, link `verify-footage-precision.rs` with
`libner_decoder-9edcab8713b29789.rlib` using the GStreamer SDK library and
DLL paths. Link `verify-working-precision.rs` with
`libner_color-72c1a44f8412ebe7.rlib`. Artifact names depend on the build.
Run the Python fixture scripts with the compiled probe, and pass the pinned
FFmpeg and ffprobe paths to the codec sweep. The export probe accepts the
compiled `export_profile` executable. All fixtures use temporary files.

The [high-depth edit and reopen probe](HIGH_DEPTH_EDIT_PARITY.md) records
cold-seek failures and delivered frame-identity differences across edits.

The [footage editing coverage ledger](FOOTAGE_EDIT_COVERAGE.md) records
fixture-specific decode, editing and delivery evidence alongside the
remaining common acceptance gates.
