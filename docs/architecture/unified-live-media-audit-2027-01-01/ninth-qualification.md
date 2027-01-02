# Ninth GStreamer qualification

## Decision

Keep the legacy reader as the production default. The GStreamer reader and its
Windows worker remain opt-in. Worker reuse improved substantially, and
continuous AAC timing improved on the tested files. Discontinuous AAC, independent
six-channel layouts, clean-machine deployment and real-media coverage remain
unqualified. Rust owns the reader and transport integration, CPAL owns device
output, and offline FFmpeg ownership is unchanged.

## AAC layouts and failure containment

Windows recorded the earlier worker access violation (0xC0000005) in
`MSAudDecMFT.dll`. This identifies the faulting module reported by Windows.
The underlying cause remains unconfirmed.

The experimental autoplug policy now rejects AAC-LC configurations with a
program configuration element when the candidate decoder is Media Foundation.
The tested native-encoder 6.0 and 5.1(side) files then returned errors without
terminating the worker. Stereo and ordinary 5.1 passed the tested seeks. The
Media Foundation encoder normalized the requested side layout to 5.1, so those
results do not qualify an independent side layout. The native-encoder 6.0 file
is still unsupported by this path. Negotiation warnings remain visible.

Evidence: [layout matrix](evidence/ninth/aac-layout/aac-matrix.json) and
[Windows event](evidence/ninth/windows-worker-errors.json).

## AAC timing

The Matroska reader reads the explicit track CodecDelay from bounded EBML
metadata. For the tested Media Foundation decoder it translates presentation
windows into the decoder timeline and translates the result back. It rejects
ambiguous delayed multi-audio tracks and nonzero delays with unqualified
decoders. A narrow decoded-frame boundary adjustment addresses millisecond
timestamp quantization for the tested 960/1024-frame AAC output. No universal
1024-sample delay is assumed.

The [final matrix](evidence/ninth/aac-delay-final/aac-delay-matrix.json) covers
18 generated cases using native and Media Foundation AAC, Matroska and M4A,
32/44.1/48 kHz, repeated seeks, late seeks and generated gaps. Continuous
Matroska windows matched the reference closely. At 44.1 kHz the continuous
native-encoder case retained a one-sample best offset in the reported checks.
Windows spanning the generated gap were rejected, including some preroll
windows. At 44.1 kHz, successful long seeks after a gap still showed roughly
21–22 samples of offset and poor target correlation. A successful return
therefore does not establish correct discontinuous playback. The earlier
[matrix](evidence/ninth/aac-delay/aac-delay-matrix.json) records the state
before the quantization adjustment.

The reference uses FFmpeg timestamp-aware resampling for qualification only.
The matrix also records packet metadata. It does not establish arbitrary
encoder priming, padding or discontinuity behavior. A reliable discontinuity
and sample-phase model is still required before promotion.

## Worker lifecycle and desktop results

The supervisor retains one mapping and one worker, bounds requests to one in
flight, signals cancellation through a Windows event and drains the matching
reply before reusing the mapping. It restarts on failure or timeout and keeps
generation fencing and the kill-on-close job. Debug metrics are opt-in.

One 90-second editing pair completed nine seeks and 17 volume edits per reader.
The worker started once, completed 234 requests and drained all 12 cancellations
without a discard. Its request median was 64.59 ms, with a 1,681.96 ms maximum.
The workload repeatedly seeks, so it does not establish 90 seconds of
uninterrupted playback.

| Sampled measure | Legacy | GStreamer worker |
| --- | ---: | ---: |
| Process-tree CPU | 200.19 s | 214.48 s |
| Peak tree private memory | 1,031 MB | 1,307 MB |
| Render underruns | 38 | 36 |
| Device underrun frames | 0 | 0 |
| Endpoint discontinuities / packets | 1 / 9,136 | 1 / 9,073 |

The worker accounted for about 33.6 sampled CPU-seconds, including 5.6 in the
first 15 seconds. Shell and WebView CPU are reported separately in the
[worker summary](evidence/ninth/desktop-worker/worker-summary.json). Sampling
can miss short-lived processes. Endpoint discontinuities do not by themselves
prove audible dropouts.

A separate in-process pair measured 206.31 / 187.66 CPU-seconds and 17 / 28
render underruns for legacy / GStreamer. Both had zero device underrun frames.
These independent single pairs do not isolate a causal performance delta.
Repeat alternating trials on representative machines and longer uninterrupted
sessions. See the [in-process summary](evidence/ninth/desktop-inprocess/worker-summary.json).

A controlled termination retry completed after one discard and a fresh worker
start. The first attempt timed out during project hydration and never reached
the worker. See the [successful retry](evidence/ninth/desktop-restart-retry/worker-summary.json)
and [initial runner log](evidence/ninth/desktop-restart/gstreamer-runner.log).

## Packaging and deployment

The curated runtime contains 38 plugins and 74 DLLs. Its static dependency
audit reported zero forbidden imports, unresolved imports and errors. An
unsigned NSIS candidate bundled the worker beside the shell. On this host,
the installed layout had no missing required files, the installed decoder
tests passed 7 regular and 4 ignored tests, and both desktop readers completed
the 30-second qualification. The installed worker started once and drained
one cancellation. Sampled modules showed the GStreamer libraries and plugins
under the temporary installation. Module sampling can miss short-lived loads.
The installed GStreamer run recorded 35 render underruns and 10 graph warnings;
the legacy run recorded 5 render underruns. Both reported zero device underrun
frames.

The host has a development GStreamer SDK and FFmpeg on PATH. The clean-machine
preflight therefore does not qualify clean deployment. No clean Windows VM
was available. The host install/uninstall test does not establish isolation
on a clean machine. See [installed evidence](evidence/ninth/installed-host/),
[preflight](evidence/ninth/clean-preflight/machine-preflight.json),
[runtime audit](evidence/ninth/runtime-audit.json) and
[bundle log](evidence/ninth/nsis-bundle.log).

## Remaining acceptance work

1. Resolve and verify sample alignment after Matroska discontinuities,
   including actual priming and end padding across independent files.
2. Qualify independently encoded six-channel layouts or explicitly retain
   rejection for unsupported configurations. Obtain a native stack trace if
   the failure recurs.
3. Run install, playback, module tracing and uninstall on a clean Windows
   machine without development media tools.
4. Repeat worker and in-process A/B workloads and long uninterrupted playback,
   measuring actual audio continuity, CPU, memory, drift and render underruns.
5. Add independently sourced, authorized real-media samples. The current
   generated fixtures do not substitute for that coverage.

Build and test logs are in [the ninth evidence folder](evidence/ninth/).
The raw desktop JSONL and app logs are in
[raw-desktop-traces.zip](evidence/ninth/raw-desktop-traces.zip). Extract them
into the ninth evidence folder before rerunning the summary scripts.
The temporary runtime and fixture directories were removed after qualification.
Recreate them with `tools/stage_gstreamer_clean_candidate.py` and
`tools/make_desktop_audio_fixture.py`. The NSIS configuration references the
temporary staging directory and a copy of the built worker in its `bin` folder.
The candidate is unsigned and remains a qualification artifact.
