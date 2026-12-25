# OCTAVIUS — Media Capability Matrix

> **Status of every row: `UNVERIFIED`.**
> No capability row in this document has been promoted by an end-to-end
> measurement in this checkout. The rows below are the planned qualification
> targets emitted by `octavius_mds::registry::baseline_media_capability_registry()`
> and by the `octavius_mds_registry` command. Source-level dependencies,
> enum definitions or decoder names never promote a row; only an actual MDS
> end-to-end media probe (decode → convert → preview → export) may promote it.

## 1. Matrix

| Container | Codec | Profile | Resolution | Bit depth | Pixel format | Frame rate | Colour space | Decoder | Decoder output | Preview conversion | GPU format | Preview result | Export result | Precision | Status |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| MP4 | H.264 | High | 1920x1080 | 8-bit | yuv420p | CFR 30000/1001 | bt709 limited | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| MP4 | H.264 | Main | 1280x720 | 8-bit | yuv420p | CFR 30 | bt709 limited | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| MP4 | HEVC | Main10 | 3840x2160 | 10-bit | yuv420p10le | CFR 30 | bt2020 (HDR metadata unverified) | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| MOV | ProRes | 422 HQ | 1920x1080 | 10-bit | yuv422p10le | CFR 25 | bt709 | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| MOV | ProRes | 4444 | 1920x1080 | 12-bit | yuv444p12le | CFR 25 | bt709 | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| MKV | VP9 | Profile 0 | 1920x1080 | 8-bit | yuv420p | VFR | bt709 | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| WEBM | VP8 | n/a | 1280x720 | 8-bit | yuv420p | VFR | bt709 | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| MP4 | AV1 | Main | 1920x1080 | 10-bit | yuv420p10le | CFR 30 | bt2020 | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| WAV | PCM | s16le | n/a | 16-bit | pcm_s16le | 48kHz stereo | n/a | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |
| MP4 | AAC | LC | n/a | 16-bit | aac | 48kHz stereo | n/a | unverified | unverified | unverified | unverified | unverified | unverified | unverified | UNVERIFIED |

## 2. Column definitions

* **Decoder** — which decoder backend served the file in the measured run
  (e.g. FFmpeg, GStreamer, native), with version.
* **Decoder output** — actual decoded pixel format/bit depth observed at the
  decoder output boundary.
* **Preview conversion** — conversion path used to reach the preview surface
  (colour matrix, range, bit depth, dithering if any).
* **GPU format** — texture format actually allocated in the GPU path.
* **Preview result** — observed preview correctness (colour, range, geometry,
  orientation, frame pacing) with evidence reference.
* **Export result** — observed exported file correctness (codec/profile/level,
  pixel format, colour tags, duration, audio sync) with evidence reference.
* **Precision** — measured precision preservation (bit depth round-trip,
  banding/clipping checks) with evidence reference.
* **Status** — one of `VERIFIED_END_TO_END`, `VERIFIED_PARTIAL`, `DECODE_ONLY`,
  `PREVIEW_UNSUPPORTED`, `EXPORT_UNSUPPORTED`, `CONVERSION_REQUIRED`, `FAILED`,
  `UNVERIFIED`.

## 3. Promotion criteria

A row may move off `UNVERIFIED` only when an MDS session has recorded, for a
real sample file of that container/codec/profile:

1. decoder identification and decoder output format (trace + environment);
2. preview path evidence (frame identity through reader → ring → delivery →
   stream, plus visual-state/pixel evidence where applicable);
3. export path evidence (export job span, output probe of the exported file:
   codec/profile/pix_fmt/colour tags/duration/audio stream);
4. a written result with evidence paths in the session report.

Partial evidence promotes only to a partial status (`VERIFIED_PARTIAL`,
`DECODE_ONLY`, `CONVERSION_REQUIRED`, etc.), never to `VERIFIED_END_TO_END`.

## 4. Current state

* Matrix rows are registered and renderable; no qualification run has been
  executed against them yet.
* The MDS preview pipeline instrumentation can reconstruct frame identity and
  stage timing for a preview run (see `OCTAVIUS_PREVIEW_PIPELINE_QUALIFICATION.md`),
  and the export path records job lifecycle spans, but per-format colour
  conversion/precision probes are not yet emitted.
* No claim is made that any listed format previews, exports or preserves
  precision correctly until its row is promoted with evidence.
