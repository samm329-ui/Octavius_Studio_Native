# Variable frame rate classification

The [export identity test](VFR_EXPORT_FINDING.md) also traces an H.264 VFR
fixture through the native streaming provider and two export profiles.

The [import trace](vfr-import.log) compares independently decoded frame
timestamps with the registered native import, save and load commands. All
fixtures are 50-frame FFV1 files at 128 × 72. Both ffprobe rate fields report
25/1 for each file.

| Fixture | Distinct PTS intervals | Imported and persisted VFR flag |
| --- | --- | --- |
| CFR | 40 ms | false |
| Alternating | 20, 60 ms | false |
| Irregular | 25, 40, 55 ms | false |

The first incorrect boundary is `media_probe.rs::extract_metadata`.
It sets `vfr` when average and nominal rates differ by more than 1%. Equal
reported rates conceal the variable timestamps in these files. The native
import and project persistence preserve the false result.

The flag is a heuristic. Record whether timing is verified, variable or
unknown. Where exact frame selection matters, use stream time bases and
measured presentation timestamps. Bound any import scan and preserve the
original timestamps for later decode. Test seek and export on the same
fixtures before concluding which downstream frames are selected.

## Streaming delivery

The [frame delivery trace](vfr-frame-delivery.log) compares native RGBA pixels
with 50 distinct independently decoded frames. All sampled delivered pixels
match a reference exactly. Six of 12 requests select a different frame from
the source interval containing the requested time. Ten reported timestamps
differ from the matched source frame's PTS. At 25 ms, for example, the
provider returns the frame whose source PTS is 60 ms and labels it 40 ms.

The isolated FFmpeg command matching the streaming rawvideo arguments
duplicates source frame 1 in its output sequence. The provider assigns each
raw frame a timestamp by incrementing a fixed frame duration, and its cache
index rounds requested time using average FPS. Rawvideo carries no PTS.
Changing the import flag alone cannot fix the delivery contract.

Preserve decoded PTS through the streaming transport and select the frame
whose presentation interval contains the request. Qualify cold and warm
seeks, cache keys, repeated requests and end-of-stream against the same
reference. A passthrough cadence alone still needs timestamp transport.
## GStreamer provider

The [GStreamer run](vfr-gstreamer-delivery.log) and [repeat](vfr-gstreamer-repeat.log)
use the same source and request sequence through its blocking provider API.
Both runs returned five errors in 12 requests, including four read timeouts
and one seek failure. At 80 ms the returned frame matched source PTS 60 ms
most closely, while the expected interval begins at 80 ms. Successful
frames differ in RGB values from the FFmpeg reference by about 4.6 mean
absolute 8-bit codes, so identity here uses nearest-frame comparison.

The [warmed reorder](vfr-gstreamer-warmed-reorder.log) requests 0, 80, then
65 ms. The 80 ms result matches source PTS 80. The 65 ms request then returns
the same 80 ms frame. In the original order, 65 ms returned PTS 60 and 80 ms
returned that same frame. Both requests round to the same 25 fps memo key.
The observed order dependence agrees with `memo_get` returning the entry
without checking its source interval.

The [held-frame test](vfr-gstreamer-held.log) requests 0 then 25 ms and
reproduces a timeout. Both times belong to source frame 0. The blocking
queue path disallows held-frame reuse, and the next frame is due at 60 ms.
Diagnostics show a full buffer and no additional consumption during the
timeout. Verify the exact held interval before permitting reuse.

The [diagnostic run](vfr-gstreamer-diagnostics.log) records queue counters and
last-produced/consumed timestamps. Buffer PTS, segment mapping and seek state
were not captured together. The Program Monitor's nonblocking path, GPU
composition, actual display and export require separate captures.

The [nonblocking canonical probe](vfr-gstreamer-live.log) primes the provider
and polls each request for up to 250 ms. Ten of 12 requests returned the
expected source interval. The initial 0 ms and final backward 40 ms requests
remained `NotReady` within that budget. Several later requests returned the
same source frame for a valid held interval. This probe does not run the
Program Monitor scheduler or measure the displayed frame age.

An exploratory 38/42 ms fixture also exposed a sub-picosecond difference
between a floating-point duration and its JSON round trip (2001.9999999999998
versus 2002.0 ms). The audit's exact equality check rejected it. This does not
establish a meaningful timing defect. The recorded VFR cases use exact
durations and complete the save/load test.

Run `verify-vfr-import.py <audit-test-executable>` using the build described
in [import metadata](IMPORT_FORMAT_METADATA.md).
Run `verify-vfr-frames.py <audit-test-executable>` for the streaming comparison.
Add `--gstreamer` to test the blocking GStreamer provider.
Add `--reorder` for the warmed 0/80/65 ms sequence or `--times 0,25` for the
held-frame case.
Add `--live` to exercise nonblocking canonical fetches with GStreamer.
