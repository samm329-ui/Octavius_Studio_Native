# Matched editing across 8-, 10-, 12- and 16-bit video

The [native probe](verify-edit-format-parity.rs) applies the same transform,
brightness effect, opacity keyframes, playback-rate change, rectangle mask and between-clip
dissolve to matched 8-, 10-, 12- and 16-bit BT.709 FFV1 video. The [fixture](verify-edit-format-parity.py) verifies
each lossless source frame byte-for-byte. Both working profiles ran on the GPU.
The [result](edit-format-parity.log) records evaluated source times and pixel
comparisons at the RGBA8 readback boundary.

| Edit | RGBA8 fast cross-depth MAE | FP16 quality cross-depth MAE |
| --- | --- | --- |
| Base | 0 | 0.256 |
| Transform | 0 | 0.150 |
| Brightness | 0 | 0 |
| Opacity keyframes | 0 | 0.287 |
| Half speed | 0 | 0.256 |
| Rectangle mask | 0 | 0.075 |
| Dissolve | 0 | 0.301 |
| Mixed-depth dissolve | 0 | 0.260 |

The maximum cross-depth difference was one byte code in the quality profile.
Transform, brightness, opacity and the rectangle mask changed the output in all source depths.
The evaluated source time changed from 500 ms to 250 ms for half speed. The
source is static, so equal pixels cannot establish correct moving-frame selection.
The dissolve evaluated both layers at opacity 0.5. Cross-depth agreement does not
establish correct dissolve composition. The [dissolve finding](CPU_DISSOLVE_COMPOSITION.md)
documents attenuation on a separate reference fixture.
The mixed case swaps the incoming and outgoing source depths between comparisons.

Each higher-depth fixture uses the same code values as the 8-bit fixture scaled
by the corresponding power of two. The reported metrics were identical for
10-, 12- and 16-bit comparisons. This establishes comparable editing on matched
spatial content. It does not
establish preservation of extra source precision, RGB8 or RGB16 stills, arbitrary
chroma and alpha, moving transitions, tracked mattes, live preview or delivery.
The [streaming delivery finding](DEPTH_DELIVERY_FINDING.md) identifies precision
loss at the encoder boundary. The [high-depth edit trace](HIGH_DEPTH_EDIT_PARITY.md)
separately demonstrates cold-seek and frame-identity problems on moving sources.

Run `run-depth-delivery.ps1 -EditParity` from the repository root. The probe
uses separate native provider maps for the cases. Compare source timestamps and
actual decoded frames on moving fixtures before extending this result.

## Composed delivery

The [delivery run](edit-delivery.log) applies transform, brightness, opacity
keyframes, half speed, a rectangle mask and a dissolve in one snapshot. It
exports the frame at timeline 500 ms through the native FP16 quality pipeline
to ProRes 422 HQ. The outgoing source is 8, 10, 12 or 16 bit. The incoming
source uses the paired 8/10-bit representation. All four exports completed.

Decoded RGB matched the separately reconstructed GPU boundary with mean
absolute error 0.702–0.703 on the byte scale. Comparing the decoded 8-bit-source
export with each higher-depth-source export gave RGBA MAE 0.280 and maximum
difference 4. This comparison interprets the output as full-range BT.601.
The files report `tv` and omit the matrix, as described in the
[delivery finding](DEPTH_DELIVERY_FINDING.md). This test establishes agreement
under that explicit interpretation and leaves standards-compliant tagging open.

Run `run-depth-delivery.ps1 -EditDelivery` to reproduce. The reconstruction
is separate from the actual encoder pipe. The single static frame does not
qualify motion, full-precision delivery, a whole codec family or live playback.

## Moving source identity

The [motion run](edit-delivery-motion-identity.log) uses 30 distinct frames per
source and verifies the lossless source bytes. It repeats the composed export
at all four depths. A separate wrapper captures the native canonical frames
used for the reconstructed GPU boundary. Independently decoded reference frames
match those captures exactly in RGB. At the outgoing request of 250 ms, the
matching source is frame 8, whose container PTS is 267 ms. At the incoming
request of 0 ms, the match is frame 0. The outgoing request lies halfway between
the nominal PTS of frames 7 and 8 at 30 fps. The canonical descriptor reports
250 ms for the returned outgoing frame, so it does not independently establish
the source PTS. The pixel comparison supplies that identity for this fixture.

The independently decoded ProRes output differs from the separate reconstruction
by RGB MAE 0.844–0.869 on the byte scale. Cross-depth decoded RGBA MAE is 0.542,
with maximum difference 4 under the explicit full-range BT.601 interpretation.
The actual export's internal provider frames and encoder input were not captured.
This does not establish source-frame selection for arbitrary rates, variable
frame rate, seeking, live playback or an exact-frame request. The earlier
[high-depth trace](HIGH_DEPTH_EDIT_PARITY.md) records failures in those areas.

Run `OCTAVIUS_EDIT_MOTION=1` in the environment with
`run-depth-delivery.ps1 -EditDelivery` to reproduce.
