# AAC decoder priming and analysis wire contract

The [native audio suite](native-audio-tests.log) passed 149 tests, failed two
and ignored one. The failures have different meanings.

## Analysis version assertion

The wire-format test expects `analysisVersion` 1. The producer sets it from
`ANALYSIS_VERSION`, currently 2, in `audio/src/analysis/mod.rs`. The camelCase
field was present. The TypeScript client declares a numeric version. This
failure demonstrates a stale test expectation. It does not establish that the
analysis drawer is broken. Check the versioned payload and cache invalidation
contract before updating the assertion.

## Compressed audio origin

The selected-stream test reports matching stream ordinals, sample rates and
lengths, but different zero-crossing counts for the same AAC range. A second
fixture uses seeded broadband noise in two AAC streams to disambiguate the
periodic tone. The [native dump](dump-audio-decoder-stages.rs),
[comparison](compare-audio-decoder-stages.py) and [priming trace](trace-aac-priming.py)
record the evidence in the [noise comparison](audio-decoder-noise-stages.log)
and [direct decode trace](aac-priming-trace.log).

For both streams, native FFmpeg matches direct FFmpeg exactly in the tested
middle window. Native Symphonia matches direct FFmpeg after a 1,024-sample
offset with RMS error below 0.000002. The file's first AAC packet carries
`skip_samples=1024` and PTS −1024 in ffprobe. Symphonia's range and its own
full-decode slice agree exactly, while the FFmpeg range differs from its own
full-decode slice by RMS 0.0853 and 0.0867 for these noise streams. Range
seeking therefore needs a separate qualification from initial priming.

The [packet probe](trace-symphonia-packets.rs) reports a first packet at
timestamp 0 with zero trim and 1,024 decoded frames, both with gapless enabled
and disabled. The codec parameters report no delay or padding. The
[packet log](symphonia-packet-trace.log) locates the earliest observed
disagreement in the container metadata exposed by this demuxer. This does not
establish how every MP4 edit list is handled.

Using the bundled FFmpeg 9.0.2 executable, the direct command with the native
pre-input seek and timestamp filter matches native range output exactly.
Direct output-side seeking matches the full-decode slice exactly. The observed
range divergence is therefore reproducible in the selected FFmpeg command
sequence. The exact timestamp/filter interaction needs further tracing.

The first demonstrated divergence is at the native decoded-PCM boundary.
The Symphonia path uses default format options and appends decoded packets
against packet timestamps in `audio/src/lib.rs:2922-3059`. The FFmpeg path
seeks before input and applies the timestamp filter in
`decoder/src/audio_provider.rs:320-347`. The exact internal cause of the
FFmpeg range discrepancy and the demuxer/decoder responsibility for Symphonia
priming remain unverified. Capture packet timestamps, skip metadata, decoded
samples and filter output for full and seeked reads before choosing a fix.
Avoid a hard-coded 1,024-sample offset. Test multiple codecs, containers,
sample rates, seek positions and both streams against an independent reference.
Physical device output and presentation remain unverified.

The [PowerShell runner](run-aac-priming-trace.ps1) builds both probes and
generates a fresh fixture with the supplied pinned FFmpeg executable.
The [reproduction run](aac-reproduction-run.log) completed successfully on
the recorded Windows development graph. Supply matching library names when
rebuilding against a different source revision.

The fixture uses 44.1 kHz mono white noise, seeds 42 and 73, duration 0.5 s,
encoded with FFmpeg AAC into M4A. The native requests cover 0–500 ms and
100–300 ms. The dump helper takes the media path and an existing output
directory. Run the Python comparisons with that directory and the same FFmpeg
executable. Record the exact source build and artifact identity for each run.
