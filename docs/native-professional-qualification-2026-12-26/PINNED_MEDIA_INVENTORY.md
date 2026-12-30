# Bundled media capability inventory

The [inventory](pinned-media-inventory.json) records the current extension registry and the bundled FFmpeg 9.0.2 demuxers and decoders. The [generator](inventory-pinned-media.py) records the binary SHA-256 and runs the bundled executable. It found 43 video, 35 audio and 66 image extension entries, 371 demuxer names and 542 decoder names. Some extension tables overlap. Extension entries and FFmpeg components are separate capability signals.

| Family | Bundled build evidence | Qualification |
| --- | --- | --- |
| AVC, HEVC, AV1, VVC | Named decoders present | AVC, HEVC and AV1 have narrow [decode fixtures](FOOTAGE_PRECISION_QUALIFICATION.md). VVC workflow remains unverified. |
| ProRes, ProRes RAW, CineForm, APV | Named decoders present | ProRes 422 and 4444 smoke fixtures exist. RAW, CineForm and APV need actual representative files and color checks. |
| MXF, R3D, Cine | Demuxers listed | Container recognition does not establish camera codec, metadata, debayer or editing support. No camera file was tested. |
| BRAW | No named demuxer in this build and no registry entry | Treat as unqualified. The registry routes unknown files to sniffing or fallback, which does not supply a camera SDK. |
| DPX, EXR, TIFF | Named image decoders listed | Native still probes showed precision loss on the tested image-provider route. The [precision report](FOOTAGE_PRECISION_QUALIFICATION.md) records the measured formats. |
| FFV1 RGB | Decoder listed | [Export test](CPU_DISSOLVE_COMPOSITION.md) rejects the tested RGB `gbr` matrix tag. Tagged YUV FFV1 produced an export. |

Hardware decoder names in the binary inventory do not establish device support or actual use. A demuxer can expose multiple codec profiles. Qualify each required combination of container, codec, profile, pixel layout, bit depth, color, alpha, frame rate and output route against matched frames. Camera RAW needs camera-specific decoding and metadata verification. The inventory does not certify every listed extension.

The [registry source](../../rust/export/crates/decoder/src/formats.rs) explicitly gives recognized extensions priority over magic-byte sniffing. The [native classification probe](media-classification.log) passed the same WAV bytes under three names. `.wav` classified as audio by extension, `.mp4` as video by extension, and `.bin` as audio by magic. Run `run-media-classification.ps1` to reproduce it. Unknown extensions reach sniffing and then a video fallback. This checks classification only. The import and decode behavior for misleading filenames remains unverified.
