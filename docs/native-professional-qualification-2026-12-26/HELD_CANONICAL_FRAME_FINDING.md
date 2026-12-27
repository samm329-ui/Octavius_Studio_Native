# Held source frames in the high-precision export path

**Defective** The FP16 export fails on a held source frame in the tested
transition. This is a decoder request/response contract failure. The mixed
codecs and dimensions are not necessary to reproduce it.

## Matched evidence

| Fixture | Result |
| --- | --- |
| 8-bit FFV1 YUV444 pair, 64×36, FP16 working profile | 96 GPU frames complete. [Log](dissolve-quality-full.log) |
| 10-bit FFV1 YUV444 pair, 64×36, FP16 working profile | Export fails at frame 45 with a canonical stream timeout. [Log](dissolve-tenbit-quality.log) |
| 10-bit FFV1 64×36 plus 10-bit ProRes HQ YUV422 128×72, FP16 | Full export fails at frame 45 on two runs. [First](dissolve-mixed-quality.log) and [second](dissolve-mixed-quality-retry.log) |
| Same mixed sources, RGBA8 working profile | 96 GPU frames complete. [Log](dissolve-mixed.log) |
| Same mixed sources, FP16, frame 45 alone | One GPU frame completes. The separate dissolve composition defect remains. [Log](dissolve-mixed-quality-single.log) |

The full runs use 24 fps and a centered 500 ms transition at 2,000 ms.
The mixed input's tagged matrix is BT.709 limited range. The logged
primaries and transfer are unknown. Output is H.264, so a successful run
does not qualify high-precision delivery.

## First divergence

The evaluator requests source time 1,500 ms for consecutive frames 42–44.
The source-time freeze guard in
`evaluation/src/clip_eval/source_time.rs` holds the incoming clip at its
trim in-point before its display start. Repeated requests must return the
same source frame.

The [isolated decoder trace](dissolve-mixed-decode.log) uses a time-varying
ProRes source and the actual evaluated requests. A fresh provider at
1,500 ms returns first-pixel bytes `[221,71,27,0,12,255,255,255]`.
The reused provider returns the same bytes on frame 42, then
`[243,73,0,0,207,254,255,255]` on frame 43, and times out on frame 44.
The descriptor PTS values are synthetic stream timestamps. The differing
pixel bytes independently demonstrate the incorrect second result.

`decoder/src/streaming/canonical.rs` consumes a queued frame for each
canonical request. Its tolerance permits the next frame at up to one frame
after the target. It does not retain a response for an identical request.
The shared coverage test in `streaming/windows.rs` can still consider the
stream covered after that advance. Once the queued frame lies beyond the
accepted range, the wait expires after the five-second deadline in
`streaming/types.rs`. The high-bit-depth route uses this dedicated stream
through `streaming/provider.rs`; the 8-bit path uses a different route.
The isolated trace fails at frame 44, while the complete export reports
frame 45. The exact difference in request counts through the render graph
has not been intercepted.

## Smallest correction to qualify

Give the canonical stream an explicit held-frame or equivalent
same-request reuse contract. Preserve the requested source identity,
timestamp, precision, color and alpha, and invalidate reuse on a real seek
or source change. Verify repeated, forward, backward, fractional-frame,
end-of-stream and cancellation requests against fresh-provider references.
Keep the byte budget and release behavior explicit. Then compare full
FP16 mixed and same-format exports at matched frames, including transitions.
Do not silently downgrade the working profile.

Run `run-dissolve-export.ps1 -Mixed -DecodeOnly` for the isolated trace.
It currently exits nonzero when the timeout occurs. Use `-TenBit -Quality`
or `-Mixed -Quality` for the failing complete exports. The scripts link the
debug artifacts described in [current-source build evidence](CURRENT_SOURCE_BUILD.md).
The isolated trace covers the provider boundary. Physical preview and
release behavior remain unverified.
