# Export size and codec controls

## Mounted controls and native wire

The [mounted run](export-panel-native-color-wire.log) uses the real video,
rendering, audio and colour panels with an isolated configuration controller.
The production `startArgsFromConfig` builds the wire payload. A native
[probe](verify-mounted-export-wire.rs) deserializes its configuration and
calls the native validator and muxer. This path does not start an export.

Selecting H.265 retains `High` and `4.2` in the native encoder arguments.
Selecting 16-bit float working precision preserves
`rgba16_float_quality` through validation. The muxer still emits
`yuv420p10le` for this H.265 choice. The working format and the encoder
pixel format are separate contracts, and this result does not establish
10-bit source-to-output fidelity.

Selecting MOV, PCM and 24-bit audio produces `pcm_s16le` in the native
arguments. Entering an explicit BT.709 matrix reaches the native validator,
which rejects the request because the output colour transform is unverified.
The muxer reports invalid configuration for that request.

Run `run-panel-harness.ps1 -ExportControls` from the repository root.
The test uses the cached native artifacts identified by the runner.

## Custom resolution

**Defective** From a preset size, selecting Custom in the export video panel
does not expose the width and height inputs. In
`export-workspace/video-panel.tsx`, `setResolution` returns immediately
for `custom`. The inputs render only when the current dimensions do not
match a preset. The [mounted control trace](export-panel-controls.log)
starts at 1920×1080 and observes the same selected preset and absent inputs
after selecting Custom. The harness uses the real panel with an isolated
configuration controller. It does not test desktop export submission.

Introduce an explicit editing mode for custom dimensions, or otherwise
make the existing fields reachable. Preserve the canonical dimensions and
the aspect lock behavior. Test switching both ways and submitting the
resulting dimensions to the native exporter.

## Codec profile carry-over

**Defective** The same mounted panel starts with H.264 profile `High` and
level `4.2`. Selecting H.265 changes only the codec, leaving those values
in the configuration. The UI offers free-text profile and level fields.
`export-client.ts::startArgsFromConfig` carries the configuration through.
The native muxer copies the fields into `EncodeOptions`, and
`rate_control.rs::codec_args` emits them as encoder arguments.

The [native muxer probe](export-profile-carry.log) accepted the configuration
and resolved `libx265 -profile:v High -level 4.2`. The bundled FFmpeg
rejected `High` as an unknown x265 profile. The matched `main10` control
completed. The FFmpeg test uses one 64×64 frame and limits encoder threads.
It isolates the profile argument, and does not certify a complete HEVC export.

## Precision and colour requests

The native probe also verifies that explicit 10-bit depth, `yuv420p10le`,
HDR and an explicit BT.709 matrix are rejected by configuration validation.
The resolved H.265 encoder arguments can still select a 10-bit pixel format
by codec default. That does not establish a 10-bit rendering or delivery
contract. The UI reads optional capability fields for these controls, while
the inspected native capability snapshot does not emit the corresponding
pixel-format, depth, colour-space or HDR-codec lists. Free-text colour fields
remain available when those lists are absent.

Trace the selected setting through configuration validation, render format,
encoder input and final decoded samples. Publish only combinations the
current pipeline can honor and give a clear reason for rejection.

Run `run-panel-harness.ps1 -ExportControls`,
`run-export-profile-carry.ps1` and `run-export-profile-ffmpeg.ps1` from the
repository root. The last script expects the bundled FFmpeg to include
libx265. The [recorded encoder error](export-profile-ffmpeg.log) and
[control result](export-profile-main10-control.log) are also retained.

Resolve codec-dependent profile, level, pixel format and bit depth together
when changing codec or container. Validate the combination against the
selected encoder before starting a job. Preserve explicit user settings when
compatible and show the reason when a choice is reset. Test the resulting
wire configuration and independently probe the encoded file.

## PCM depth

**Defective** The same native muxer probe requests PCM at 16, 24 and 32 bits
in MOV. All three resolve to `-c:a pcm_s16le -ar 48000 -ac 2`.
The requested depth is not reflected in the encoder arguments.

The [sample verification](verify-export-pcm-depth.py) encodes a stereo
24-bit WAV using the native arguments and probes the resulting MOV.
The [observed result](export-pcm-depth.log) is 16-bit PCM with 9,574 of
9,600 channel samples different from the source. The 24-bit control
preserves all samples. This isolates the encoder argument contract.
It does not test the complete desktop export or audio device.

Resolve PCM depth and sample format together with the container and encoder.
Reject unsupported combinations before starting export. Verify with a
non-quantized test signal and inspect the decoded sample format and values.
