# GStreamer live audio reader qualification

## Decision

Keep the legacy reader as the default. The GStreamer reader remains available through `OCTAVIUS_LIVE_AUDIO_READER=gstreamer`. Do not start the CPAL replacement or remove legacy decoding on the strength of these results.

## Coverage and findings

- Eight focused `ner-decoder` tests passed, including the optional fixture tests. They cover PCM, AAC seek comparison, stereo MP3/FLAC, 5.1 channel ordering, video-only and audio/video containers, concurrent seeks, cancellation, and a denied parser.
- Multiple audio streams are deliberately rejected. The test checks unspecified, zero and nonzero selections. It does not establish support for selecting among streams.
- Four ranges from existing repository media matched format and sample count against the legacy reader. The files and zero-offset RMS errors are recorded in [reader-comparisons.jsonl](evidence/reader-comparisons.jsonl).
- Generated AAC-LC M4A fixtures at 44.1 kHz mono and 48 kHz stereo matched sample counts at four positions each. Raw 32 kHz ADTS failed with a missing approved decoder at all four positions. The error identifies the missing decoder and asks the operator to check the approved plugins. See [generated AAC results](evidence/generated-aac-qualification.jsonl). This corpus does not replace diverse production recordings and encoders.
- The Windows SDK static PE import audit inspected 43 DLLs reachable from the 16 installed allowlisted plugin families. It found no forbidden imports, unresolved imports or parser errors. `faad` was absent. A separate [loaded-module snapshot](evidence/reader-loaded-modules.jsonl) for one AAC read contained no libav DLLs. See [PE import report](evidence/gstreamer-audio-pe-imports.json). These observations cover the installed SDK, not the packaged application or every dynamically loaded codec.

## Session tests

With the GStreamer reader enabled, the real-window publication/edit ordering test and the long-window reconstruction test passed. The rapid-seek test failed once at the first-window readiness assertion, then passed on five reruns, one with diagnostics enabled. The [last three repeats](evidence/rapid-seek-repeat.jsonl) passed. The legacy rapid-seek test passed. The cause of the first failure is unconfirmed, and the rapid-seek reliability gate remains open. These tests exercise session preparation and fencing with WAV fixtures, without physical audio output.

## Measured preparation

The [benchmark records](evidence/reader-benchmark-clean.jsonl) use `verify/parity/media/clip663.mp4`, a 663-second mono AAC file. Each value below is the median of three fresh processes, using the unoptimized development build. Wall time covers the decode call, including reader initialization. CPU time includes the Windows job's child processes, including legacy FFmpeg. Peak working set covers the example process only and excludes child processes. These are isolated decode measurements, not desktop playback or prepared-window latency.

| Requested range | Reader | Wall ms | CPU ms | Process peak MiB |
| --- | --- | ---: | ---: | ---: |
| 1 s | Legacy | 1458 | 2609 | 28.8 |
| 1 s | GStreamer | 1215 | 2031 | 139.4 |
| 30 s at 600 s | Legacy | 2165 | 3578 | 39.6 |
| 30 s at 600 s | GStreamer | 1544 | 2766 | 138.8 |
| 120 s at 300 s | Legacy | 2007 | 3547 | 72.6 |
| 120 s at 300 s | GStreamer | 2327 | 4219 | 138.0 |
| Full 663 s | Legacy | 3312 | 5891 | 271.9 |
| Full 663 s | GStreamer | 3031 | 6516 | 239.1 |

All four ranges matched sample counts and formats. The GStreamer path was faster for some ranges and slower for the 120-second range. Its process working set was higher for short windows. These results do not establish a general CPU or memory improvement. A release-build, multi-clip desktop benchmark must include total process-tree memory, cache behavior and audio-device metrics.

## Reproduction

Run the focused tests with the staged GStreamer runtime and FFmpeg available.

```powershell
$env:OCTAVIUS_TEST_FFMPEG = (Get-Command ffmpeg).Source
cargo test --offline --locked --manifest-path rust/export/Cargo.toml -p ner-decoder --lib gstreamer_audio::tests -- --include-ignored --nocapture
cargo build --offline --locked --manifest-path rust/export/Cargo.toml -p ner-audio --example live_reader_qualify
```

The `live_reader_qualify` example compares decoded samples or measures a single backend. The Python runner starts fresh processes for each trial and accepts repeated `--case FILE START_MS END_MS` arguments. Use `--generate-aac` for the generated fixture sweep. Set `--exe` to the built example and `--runtime` to the GStreamer SDK/runtime root.

```powershell
python tools/run_live_audio_qualification.py --exe <example.exe> --runtime <gst-root> --output <results.jsonl> --generate-aac --trials 1
python tools/audit_gstreamer_audio_dependencies.py --runtime <gst-root> --output <imports.json>
```

The dependency audit requires `gst-inspect-1.0.exe` in the runtime's `bin` directory. It traverses normal and RVA-based delay imports and stops at Windows system DLLs. Runtime-loaded dependencies and other delay-import formats require separate inspection.

## Remaining gates

Qualify raw ADTS and a representative AAC corpus, implement and test deterministic multistream selection, investigate intermittent rapid-seek readiness, audit the actual packaged runtime and observe its loaded modules, and complete desktop device, drift, underrun and recovery testing.
