# Scalar scene and export source-time comparison

The [native comparison](verify-scene-retime-parity.rs) calls the playback
`clip_time_context`, the full `evaluate_scene` and evaluation
`resolve_source_time` on equivalent clip fields. [Recorded results](scene-retime-parity.log) use a timeline
start of 5000 ms, source trim 1000–3000 ms and timeline position 5250 ms.

| Case | Scalar helper | Evaluated scene | Export evaluator |
| --- | ---: | ---: | ---: |
| Normal | 1250 ms | 1250 ms | 1250 ms |
| Double speed | 1500 ms | 1500 ms | 1500 ms |
| Reverse | 1250 ms | 2750 ms | 2750 ms |
| Double speed and reverse | 1500 ms | 2500 ms | 2500 ms |

The scalar helper ignores the reverse flag. Its documented scope excludes
keyed speed ramps. The full scene evaluation matched the export evaluator
in all four cases. Repository search found the scalar helper used by
`active_clips_at`, with no production callers of that function in the
searched Rust sources. The helper disagreement therefore does not establish
a visible preview defect. Check callers before changing it.

Use the same evaluated source position and endpoint policy at each active
consumer. Verify source PTS and pixels for reverse, variable speed,
transitions and trim boundaries before qualifying preview/export parity.

The probe links existing debug artifacts. The matching snapshot, protocol
and evaluation artifacts were `5636c4a14f07cd87`,
`f35a6f0e2dfc1916` and `26a38f9b40c713a7` respectively. These artifacts
have no source-build attestation. Current source independently shows the
scalar helper's forward-only calculation and the evaluator's reverse
mapping.

The composition build additionally links
`libner_decoder-308eea59d5c97c0c.rlib` to match the playback artifact's
provider trait. Pass the generated 320×180 FFV1 test source as the probe's
first argument to enable decode and composition captures.

## Animated speed ramp

The same probe evaluates an ease-in-out speed ramp from 0% to 100%
over 1000 ms in the full scene. Independent Simpson integration of
cubic-bezier(0.42, 0, 0.58, 1) supplies the reference.

| Timeline | Scene source | Reference source | Error |
| --- | ---: | ---: | ---: |
| 250 ms | 125.000 ms | 10.579 ms | 114.421 ms |
| 500 ms | 250.000 ms | 85.625 ms | 164.375 ms |
| 750 ms | 375.000 ms | 260.579 ms | 114.421 ms |
| 1000 ms | 500.000 ms | 500.000 ms | 0.000 ms |

The full scene reproduces the interior discrepancy described in
[time-remap analysis](TIME_REMAP_FINDING.md). The first demonstrated
incorrect value is the evaluated source position.

The [decoded-frame trace](scene-ramp-decode.log) passes both the scene
position and independently integrated reference to fresh warmed GStreamer
providers using the same generated FFV1 source. At timeline 500 ms,
the scene requests 250 ms and receives PTS 233 ms. The reference requests
85.625 ms and receives PTS 67 ms. The payload hashes differ. At the
1000 ms endpoint both requests return PTS 500 ms and identical hashes.
The provider's earlier-frame selection contributes a separate discrepancy.

The [composition trace](scene-ramp-composition.log) additionally renders
the full scene through `render_monitor_with_providers` at 320 × 180.
At timeline 500 ms its RGBA output matched the unanimated scene rendered
at the erroneous 250 ms source position byte for byte. The independently
integrated 85.625 ms reference produced a different output, with mean
absolute RGBA difference 11.3152. Each render used a fresh warmed provider.
This identifies the source-time evaluation as the first demonstrated
divergence for this fixture. It does not establish the live GPU preview,
physical display or encoded export result.

## Encoded export

The [native export probe](verify-ramp-export.rs) and
[decoded comparison](verify-ramp-export.py) render three 30-frame MP4s.
At frame 15, the ramp export matched the static 250 ms source-time export
with RGBA MAE 0. The independently integrated 85.625 ms reference export
differed by 11.6537. See [the run](ramp-export.log).
This tests the RGBA8 export profile on one generated source. The comparison
does not qualify other codecs, profiles or HDR delivery.

## Split and move

The [split trace](scene-ramp-split.log) splits the same ramp at 500 ms,
moves the tail to 1200 ms and reopens a JSON round trip. At the equivalent
original 750 ms position, the scene source time changes from 375 ms to
750 ms and stays at 750 ms after reopening. The tail trim begins at
500 ms and its keyframe bag contains only the original endpoint at
tail-local 500 ms. The single remaining key does not preserve the
original speed curve.

The native split reducer computes the source boundary using the scalar
clip rate and partitions authored keys. Its source comments identify
keyframed-speed splitting as a gap. Preserve integrated source boundaries
and the surviving curve segments, including interpolation handles.
Compare equivalent positions before and after split, move and reopen.
The original ramp also has the independent integration defect above.
The pre-split values are useful for edit invariance, with the independently
integrated curve remaining the correctness reference.

The [composed split trace](scene-ramp-split-composition.log) renders the
original at 750 ms and the moved tail at 1450 ms. The RGBA mean absolute
difference is 14.9597. The reopened tail matches the edited frame exactly
in this run. Physical presentation remains unverified.

The [split export trace](ramp-split-export.log) also encodes the native
reducer's serialized split result. The export adapter copies the two
clips' display ranges, trims and keyframe bags into an export snapshot.
Decoded original frame 23 and moved-tail frame 44 represent equivalent
clip-local positions. Their RGBA MAE was 14.3684 in this run. The adapter
uses the same source and transform for both pieces.
