# Eleventh GStreamer qualification

## Decision

Keep the legacy reader as the production default. GStreamer remains opt-in.
The diagnostic desktop and worker built successfully, and the existing NSIS
candidate was left unchanged. Clean deployment and independent multichannel
media remain unqualified. The desktop results do not establish performance
equivalence or a cause for preview starvation.

## Scope and deployment

The clean-machine preflight rejected this development host because the
GStreamer SDK and FFmpeg on PATH were detected. No clean Windows VM or
Sandbox launcher was available. No installer or uninstaller was run in this
cycle. The installed-host results from the tenth cycle remain separate.

The existing candidate SHA-256 is
`84CCF36219159C766AFF625C8B1E8DE116B88FC604DA4BFAD819513AB0C54830`.
The [preflight](evidence/eleventh/clean-preflight/machine-preflight.json) records
the detected tools. The [runtime manifest](evidence/eleventh/runtime-manifest.json)
contains 38 plugins and 74 DLLs. Static staging does not prove installed
runtime isolation.

Run the existing candidate with `--clean-machine --bundled-worker` on a clean
Windows machine. Verify installation, worker discovery, decoder tests, playback,
loaded modules and uninstall. Preserve the candidate hash for that test.

## Desktop playback

Each pair used a 90-second active-edit workload with nine seeks and 17 volume
edits per reader. Pair 1 ran legacy first and pair 2 ran GStreamer first.
The diagnostic shell used the same generated project and runtime in all runs.
CPU is sampled process-tree CPU time and memory is peak private bytes in
decimal MB. Preview underruns count composite starvation. Device underrun
frames are a separate counter.

| Run | Legacy CPU s | Worker CPU s | Legacy / worker peak MB | Legacy / worker preview underruns | Device underrun frames |
| --- | ---: | ---: | ---: | ---: | ---: |
| Traced, legacy first | 190.06 | 221.45 | 1,337 / 1,097 | 11 / 38 | 0 / 0 |
| Traced, worker first | 185.17 | 201.23 | 1,148 / 1,116 | 5 / 8 | 0 / 0 |
| Control, legacy first | 188.70 | 252.02 | 1,104 / 1,351 | 7 / 39 | 0 / 0 |
| Control, worker first | 206.59 | 223.20 | 1,366 / 1,088 | 42 / 25 | 0 / 0 |

The control disabled the new pipeline trace. Existing preview diagnostics,
worker metrics and endpoint observation remained enabled. Each endpoint
capture reported one discontinuity flag per reader per run. Those flags alone
do not establish audible dropout. Each worker run reused one worker, and all
reported cancellation signals were drained.

### Correlated trace

Opt-in `OCTAVIUS_PIPELINE_TRACE=1` records Windows QPC timestamps for request
submission, acceptance, decode start and end, shared-memory publication,
receipt, window publication and adoption. Preview diagnostics record render
scheduling, successful render return and native presentation observations.
Per-process JSONL files prevent host/worker log interleaving. The trace uses
synchronous file writes and can perturb timing. Preview diagnostic writes use
the existing bounded queue. No device callback is instrumented.

| GStreamer measurement | Traced pair 1 | Traced pair 2 |
| --- | ---: | ---: |
| Decode p50 / p95 | 43.7 / 143.5 ms | 39.5 / 129.2 ms |
| Shared-memory write p50 / p95 | 23.1 / 101.0 ms | 21.7 / 92.2 ms |
| Publish to receive p50 / p95 | 0.54 / 2.16 ms | 0.54 / 1.73 ms |
| Window publication to adoption p50 / p95 | 0.92 / 2.28 ms | 0.92 / 1.82 ms |
| Render schedule to return p95 | 19.6 ms | 12.7 ms |
| Time with traced decode active | 17.8% | 18.0% |
| Underrun events during decode | 36 / 38 | 0 / 8 |
| Underrun bursts, 100 ms grouping | 4 | 4 |

One 35-frame burst lasted approximately 1.26 seconds and overlapped a
2.59-second decode of the first audio window. The burst started about 817 ms
after that decode began. The second run had no overlapping underruns. The
observations are clustered in bursts and cannot be treated as independent
samples. They do not establish that the worker caused starvation. Cancellation
and decode failures are recorded separately from successful publication, and
resource pressure was not sampled on the same QPC timeline.

Render matches use generation, revision and frame index and may be ambiguous
when frames repeat. Presentation measures the native present call, not display
scanout. A small number of requests did not complete before shutdown. Inspect
the burst context and unmatched counts in the linked pipeline summaries.

### Next investigation

Prioritize the long burst and the shared-memory write tail. Capture scheduler
and GPU timing plus memory pressure on the same clock, then compare matched
runs with worker decoding and publication separately controlled. Check whether
the long decode and preview delay share CPU, I/O or GPU contention. Repeat
untraced trials on representative hardware before changing the default reader.
Keep the existing Rust media ownership, CPAL output, transport clock and
offline FFmpeg path.

## Local media

The two repository parity MP4 files contain mono AAC at 44.1 and 48 kHz.
All 10 requested windows returned PCM. Target-position correlation was at
least 0.999656 against the timestamp-adjusted reference. The longer file
showed near-equivalent alternative correlation peaks up to 218 samples away.
These are tonal signals, so the peak search does not prove unique alignment.
The files' original recording provenance is unverified and they contain no
six-channel layout or packet gaps above 2 ms.

Provide authorized original AAC 5.1, 5.1(side), hexagonal and timestamp-gapped
Matroska files for independent qualification. Preserve the original files and
channel layouts. Unsupported cases must reject safely. The existing generated
matrix remains evidence for its explicitly supported subset only.

See [local media results](evidence/eleventh/repository-media/original-media.json)
and the [raw versus adjusted reference check](evidence/eleventh/repository-media/reference-check.json).

## Large-file indexing

Generated AAC was remuxed into one-hour and four-hour Matroska files on local
storage. Three new worker processes per file performed a first request and
four subsequent seeks.

| File | Size | Process-cold first request | Subsequent requests |
| --- | ---: | ---: | ---: |
| 1 hour | 59.9 MB | 1.24–1.87 s | 6.6–32.3 ms |
| 4 hours | 239.7 MB | 1.54–1.57 s | 8.2–34.6 ms |

All 30 requests succeeded. First-request time includes worker and pipeline
initialization and indexing. The OS file cache was not flushed. These results
do not establish physical cold-storage performance or behavior on slower
drives. The test logs also contain an external plugin-loader warning, including
with both scanner environment variables set. Its cause remains unresolved.

See [index results](evidence/eleventh/index-scaling/index-scaling.json) and
[worker log](evidence/eleventh/index-scaling/worker.log).

## Evidence and reproduction

* [Traced pair 1](evidence/eleventh/desktop-correlated/trial-01/pipeline-summary.json)
  and [traced pair 2](evidence/eleventh/desktop-correlated/trial-02/pipeline-summary.json)
* [Control pair 1](evidence/eleventh/desktop-control/trial-01/summary.json)
  and [control pair 2](evidence/eleventh/desktop-control/trial-02/summary.json)
* [Raw desktop traces](evidence/eleventh/raw-desktop-traces.zip) and
  [SHA-256 manifest](evidence/eleventh/raw-desktop-traces-manifest.json).
  Extract into `evidence/eleventh` before rerunning the summary scripts.
  `desktop-traced` and `desktop-pipeline` are preliminary runs with interleaved
  stderr records. Use `desktop-correlated` for the final correlation.
* [Shell build](evidence/eleventh/build-shell.log) and
  [worker build](evidence/eleventh/build-worker.log) completed.
  The analyzer unit test passed.

Use `tools/make_desktop_audio_fixture.py --matroska-gaps` to regenerate the
fixture in an empty directory. Run `tools/run_desktop_audio_qualification.py`
with `--seconds 90 --trials 2 --active-edits --verify-loopback --quiet-diagnostics`
and the diagnostic shell, worker, staged runtime and project paths. Set
`OCTAVIUS_PIPELINE_TRACE=1` for traced trials. Leave it unset for controls.
Run `tools/analyze_media_pipeline_trace.py` against each extracted trial folder
with `--output` pointing to a summary file.

The local-media and index scripts are
`tools/qualify_original_audio_media.py` and
`tools/qualify_audio_index_scaling.py`. Their reference decoding and fixture
generation use FFmpeg for qualification only. The production reader and
ownership boundaries were unchanged.
