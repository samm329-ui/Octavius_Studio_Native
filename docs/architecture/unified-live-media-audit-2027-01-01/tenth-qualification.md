# Tenth GStreamer qualification

## Decision

Keep the legacy reader as the production default. The experimental Matroska
AAC path now reconstructs separate sample grids across tested timestamp gaps.
Supported channel mappings and explicit rejection passed the generated layout
tests. Desktop performance remains variable, with higher composite underrun
counts in both editing pairs. Clean Windows deployment is still unverified.

Rust continues to own media state and decoding, CPAL owns output, the transport
owns the clock, and offline FFmpeg is unchanged. The worker remains opt-in.

## Matroska AAC timing

The reader indexes Matroska block timestamps and AAC-LC frame sizes, recording
an anchor for each continuous run. A seek resolves against the appropriate
run. Known gaps are filled with silence within the requested window. The
explicit CodecDelay is converted to a sample count before applying the
presentation boundary. Unsupported timing structures are rejected.

The index is bounded to 2,000,000 cluster elements and 4,096 runs and cached
for up to 16 files per process. It requires a single AAC-LC audio track with
an indexed sample rate and unlaced blocks. Overlaps, unsupported timestamp
transforms and AAC discard padding are rejected. Indexing is cancellable.
These restrictions leave other valid Matroska variants unqualified.

The [final matrix](evidence/tenth/timeline-final/timeline-matrix.json) covers
12 generated cases, two encoders, 32/44.1/48 kHz, continuous audio and three
gaps. All 156 windows passed the stated reference tolerances. Of 138 non-silent
windows, all had zero best local sample offset. Minimum target correlation
was 0.99973. The remaining 18 windows were silent. The reference uses
timestamp-aware FFmpeg resampling for qualification only. Packet PTS/DTS,
explicit CodecDelay and codec-private data are recorded alongside the
[decoder timestamp trace](evidence/tenth/timeline-final/worker-trace.log).
The earlier [matrix](evidence/tenth/timeline/timeline-matrix.json) exposed
the one-sample 44.1 kHz boundary difference corrected in the final build.

On a generated one-hour file the index scan took 173 ms for audio only and
295 ms with interleaved video. First requests took about 1.8 s including
process and pipeline startup. Subsequent requests took roughly 15–32 ms.
These are single development-host observations before the final boundary
rounding change. See [audio](evidence/tenth/hour-index.json) and
[audio/video](evidence/tenth/hour-av-index.json) results. Larger files and
other storage devices can take longer.

## Six-channel layouts

The [layout matrix](evidence/tenth/layouts/aac-matrix.json) checks repeated
seeks, per-channel identity and correlation, and worker generation stability.
Native AAC 5.1 and stereo mapped correctly. Native hexagonal 6.0 and the
tested program-config side fixture were explicitly rejected, with the same
worker retained. The Media Foundation encoder normalized requested side and
6.0 layouts to 5.1, so those outputs qualify only as 5.1. No independent
side-layout decoding claim is made.

## Desktop measurements

The two 90-second editing pairs each used nine seeks and 17 volume edits per
reader. The first pair ran legacy first and the second ran GStreamer first.
CPU is sampled process-tree CPU time. Desktop runs preceded the final
sub-sample boundary adjustment. Memory is peak private bytes expressed
in decimal MB. Render underruns are composite preview frame starvation.

| Pair | Legacy CPU | Worker CPU | Legacy / worker peak MB | Legacy / worker render underruns |
| --- | ---: | ---: | ---: | ---: |
| Legacy first | 158.27 s | 199.75 s | 1,328 / 1,233 | 12 / 197 |
| Worker first | 206.19 s | 198.42 s | 1,321 / 1,337 | 17 / 31 |

Both readers reported zero device underrun frames in both pairs. Each worker
run started one worker and signalled 12 and 7 cancellations respectively.
11 and 6 were drained before shutdown. The sampled endpoint captures contain
discontinuity flags in both readers, so they do not establish audible
dropouts. A separate [in-process pair](evidence/tenth/desktop-inprocess/summary.json)
measured 199.80 / 173.39 CPU-seconds and 23 / 52 render underruns for
legacy / GStreamer. These runs do not isolate the cause of preview starvation.

The [150-second continuous run](evidence/tenth/desktop-continuous/summary.json)
crossed the generated gaps and reached approximately 150–151 seconds.
Legacy / worker CPU was 251.08 / 275.14 seconds, peak private memory was
1,329 / 1,479 MB, and render underruns were 5 / 3. Both reported zero device
underrun frames. GStreamer recorded ten presentation-proxy samples over
100 ms, versus zero for legacy. More repeated trials are needed.

## Deployment

The unsigned NSIS candidate bundles the worker beside the shell. The host
qualification uses executable-relative worker discovery and checks installed
layout, decoder tests, playback and sampled modules. The final host run
passed all 11 decoder tests and completed both 30-second playback runs.
The worker started once. GStreamer logged seven graph warnings and 12
composite underruns versus four for legacy. Both reported zero device
underrun frames. See [final host results](evidence/tenth/installed-final/).
The curated stage
contains 38 plugins and 74 DLLs. The audio dependency audit reported zero
forbidden imports, unresolved imports or errors.

The local candidate is
`D:\octavius-tauri-target\debug\bundle\nsis\Octavius Studio_0.1.0_x64-setup.exe`.
Its SHA-256 is
`84CCF36219159C766AFF625C8B1E8DE116B88FC604DA4BFAD819513AB0C54830`.

The [clean preflight](evidence/tenth/clean-preflight/machine-preflight.json)
rejected this host because the development SDK and FFmpeg on PATH are present.
No Windows VM or Sandbox launcher was available. A clean installation,
playback, loaded-module and uninstall run remains required. The host result
does not qualify clean deployment.

## Remaining gates

1. Run the candidate with `--clean-machine --bundled-worker` on a clean
   Windows machine with no SDK or FFmpeg on PATH. Supply the project and
   qualification tools at paths valid on that machine.
2. Add authorized independent real-media files, especially distinct six-channel
   layouts and Matroska timing variants. Keep unsupported cases explicit.
3. Repeat desktop trials on representative hardware and investigate composite
   preview starvation and presentation spikes before promotion.
4. Measure first-open indexing on larger media and slower storage.

Evidence is in [the tenth evidence folder](evidence/tenth/).
Extract [raw-desktop-traces.zip](evidence/tenth/raw-desktop-traces.zip) into
that folder to rerun the desktop summary scripts.
