# Variable-frame-rate export identity

**Defective for the tested H.264 VFR source.** The 25 fps timeline exported
50 frames in both RGBA8 fast and FP16 quality. In each export, 48 frames
identified a different source frame from the one due at the timeline time.
The independently exercised `StreamingVideoProvider` returned the same source
identities as the decoded export for all 50 requests. Its reported timestamps
advance by approximately 40.404 ms, while source intervals alternate 60 and
20 ms. The first demonstrated error is therefore at the streaming producer.

The [fixture and comparison](verify-vfr-export.py) generate 50 distinct tiled
frames, encode them with H.264, inspect source PTS with ffprobe and decode the
source independently. The expected frame is the latest source PTS at or before
each 40 ms timeline position. Nearest mean absolute RGB distance identifies
each returned or exported frame against the decoded source. The [log](vfr-export-boundaries.log)
records individual identities, timestamps and distances. The native probe and
export are separate executions with the same source and request grid. Identity
agreement does not prove byte equality or exclude independent downstream errors.
The minimum pairwise RGB distance between reference frames was 61.103 codes.
Both output files had the verified 40 ms PTS grid and reported H.264 YUVJ420P.

The [asset provider](../../rust/export/crates/decoder/src/asset_store.rs) opens
the streaming provider for video. Its [process](../../rust/export/crates/decoder/src/streaming/process.rs)
requests a rawvideo pipe without carrying source PTS and advances a synthetic
timestamp by a fixed frame duration. This explains why nominal frame indexing
cannot represent the observed VFR intervals. The [other VFR findings](VFR_IMPORT_FINDING.md)
cover import classification and the separate GStreamer paths.

Preserve decoded PTS and frame duration alongside pixel payloads, and select
the frame whose source interval contains the evaluated time. Define behavior
for gaps, duplicate timestamps, seeks and end-of-stream. Test sequential and
backward requests, proxy mapping, source trim and retiming against the same
independent PTS reference. Require both rendering profiles and the decoded
export to identify the due source frame. Measure composition and encoder input
separately before attributing any remaining discrepancy to those stages.

Reproduce with `python verify-vfr-export.py <export_profile.exe> <audit-test-executable>`.
The export harness and disposable native test build are described in
[source build](CURRENT_SOURCE_BUILD.md) and [import metadata](IMPORT_FORMAT_METADATA.md).
This fixture does not measure desktop presentation or prove all VFR codecs fail.

Add `--preview` to probe the GStreamer nonblocking canonical provider on the
first 12 positions of the same source. In the [recorded run](vfr-preview-export.log),
11 requests returned frames matching the expected source interval and the
initial request remained `NotReady` within the 250 ms polling budget.
Only one of those 11 identities matched the decoded export in either profile.
The preview probe is headless and does not establish what the monitor displayed.
GStreamer RGB conversion also differed from the independent FFmpeg reference
by roughly 6–7 mean absolute codes on the tested frames, so identity agreement
does not establish color parity.
