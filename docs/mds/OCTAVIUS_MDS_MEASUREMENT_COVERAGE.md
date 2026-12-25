# OCTAVIUS MDS — Measurement Coverage
This document is the honest coverage statement for all 44 architecture
regions from `docs/master-system-reconstruction-2026-12-24/data/system-model.json`.
Statuses reflect the measurement points actually present in this checkout; a
region being named here is not a claim of complete coverage. The same data is
emitted machine-readably by `octavius_mds_registry` and written to
`subsystem_registry.json` in every session directory.
## Status legend
- **IMPLEMENTED** — measurement points exist on the real path, are emitted into a session, and are covered by tests.
- **PARTIAL** — at least one real measurement point exists, but important stages/events in the region are not instrumented (see blind spots).
- **MISSING** — region named but no measurement point registered.
- **NOT_MEASURABLE** — cannot be measured without changing behaviour or adding readbacks.
- **NOT_APPLICABLE** — no runtime behaviour to measure.
## Summary
Total regions: **44** — IMPLEMENTED: **5**, PARTIAL: **39**, MISSING: **0**, NOT_MEASURABLE: **0**, NOT_APPLICABLE: **0**.
| # | Region ID | Layer | Name | Status |
|---|---|---|---|---|
| 1 | `ui-shell` | 0 | Application shell: menus, toolbar, dialogs, shortcuts | **PARTIAL** |
| 2 | `ui-panels` | 0 | Panels and inspectors | **PARTIAL** |
| 3 | `ui-timeline` | 0 | Timeline and editing interactions | **PARTIAL** |
| 4 | `ui-player` | 0 | Program monitor and overlays | **PARTIAL** |
| 5 | `fe-state` | 1 | Frontend state: EngineStore, reducer, selectors, history | **PARTIAL** |
| 6 | `fe-bridge` | 1 | Native bridge: dispatch facade, invoke, events, revision mirror | **IMPLEMENTED** |
| 7 | `fe-ai` | 1 | Agent X frontend: runtime, tools, gateway client, UI | **PARTIAL** |
| 8 | `ipc` | 2 | Tauri IPC surface: commands, events, channels | **IMPLEMENTED** |
| 9 | `sh-runtime` | 3 | Tauri shell runtime: AppState, command domains, workers | **IMPLEMENTED** |
| 10 | `sh-preview` | 3 | Native preview pipeline: clock, scheduler, ring, snapshot, render worker | **PARTIAL** |
| 11 | `sh-delivery` | 3 | Presentation and delivery: FrameStream, sidecar, monitor state, surface | **IMPLEMENTED** |
| 12 | `sh-preview-cache` | 3 | Persistent preview artifact cache: bake and reader workers | **PARTIAL** |
| 13 | `sh-browser` | 3 | Embedded Chromium browser and CDP perception | **PARTIAL** |
| 14 | `sh-ai-gateway` | 3 | Rust AI gateway: providers, credentials, streaming | **PARTIAL** |
| 15 | `eng-core` | 4 | octavius-core: model, commands, reducer, history, registries | **PARTIAL** |
| 16 | `eng-app` | 4 | octavius-app: Store, dispatch, persistence, media ops, interchange | **PARTIAL** |
| 17 | `eng-format` | 4 | octavius-format: project file and recovery journal | **PARTIAL** |
| 18 | `eng-media` | 4 | octavius-media: asset registry and source resolution | **PARTIAL** |
| 19 | `eng-preview-cache` | 4 | octavius-preview-cache: segment store, manifest, queue | **PARTIAL** |
| 20 | `pb-engine` | 5 | octavius-playback: transport, frame cache, fast path, scene | **PARTIAL** |
| 21 | `pb-audio` | 5 | Audio engine: AudioSession, PcmRing, mixer, racks, cpal | **PARTIAL** |
| 22 | `me-decode` | 5 | Media decode: ner-decoder providers, ffmpeg, GStreamer | **PARTIAL** |
| 23 | `me-providers` | 5 | Shell media providers: cache, resolution, slots | **PARTIAL** |
| 24 | `me-ingest` | 5 | Media ingestion: probe, hash, asset store, thumbnails, waveforms | **PARTIAL** |
| 25 | `ev-core` | 6 | Timeline evaluation: SceneIR, clip/effect/keyframe/transition eval | **PARTIAL** |
| 26 | `rd-cpu` | 6 | CPU renderer: text, grading, effects, transitions | **PARTIAL** |
| 27 | `gpu-exec` | 6 | GPU executor: wgpu device, passes, shaders, readback | **PARTIAL** |
| 28 | `rg-graph` | 6 | Render graph, canonical frames, color, curves, snapshot | **PARTIAL** |
| 29 | `ex-runtime` | 7 | Export runtime: service, pipeline, providers, validation | **PARTIAL** |
| 30 | `ex-audio` | 7 | Export audio: mixer, racks, loudness, analysis | **PARTIAL** |
| 31 | `ex-encode` | 7 | Encoding and muxing: encoder seam, ffmpeg muxer | **PARTIAL** |
| 32 | `ex-preflight` | 7 | Preflight and capability registries | **PARTIAL** |
| 33 | `rs-oamr` | 8 | OAMR resource pressure authority | **IMPLEMENTED** |
| 34 | `rs-caches` | 8 | Caches and budgets: frame, matte, GPU pool, readback, audio | **PARTIAL** |
| 35 | `ai-captions` | 9 | Captions and transcription pipeline | **PARTIAL** |
| 36 | `ai-clipping` | 9 | Clipping pipeline: candidates, ranking, stories, render | **PARTIAL** |
| 37 | `ai-mask` | 9 | Mask intelligence: SAM2 segmentation, mattes, cache | **PARTIAL** |
| 38 | `ai-rotoscope` | 9 | Rotoscope: MediaPipe browser worker and matte staging | **PARTIAL** |
| 39 | `vcs` | 10 | Version control subsystem | **PARTIAL** |
| 40 | `persist` | 10 | Project persistence and recovery | **PARTIAL** |
| 41 | `fs` | 10 | Filesystem, staging and external processes | **PARTIAL** |
| 42 | `tech-ext` | 11 | External technologies and subprocesses | **PARTIAL** |
| 43 | `build-tooling` | 11 | Build, packaging, CI and verification tooling | **PARTIAL** |
| 44 | `connector` | 11 | FCP7 interchange connector | **PARTIAL** |

## Per-region detail

### `ui-shell` — Application shell: menus, toolbar, dialogs, shortcuts

- **Status:** PARTIAL (layer 0)
- **Measurement type:** event + trace
- **Collection method:** TS MDS client batched to octavius_mds_record_events
- **Event frequency:** interaction-driven
- **Sampling policy:** all profiles (user_interaction kept in baseline)
- **Measurement points:** global user-interaction listeners; preset chain event; error/unhandledrejection capture
- **Data emitted:** interaction kind; preset identity; trace_id
- **Blind spots:** individual menu item handler durations not yet wrapped; React commit duration only via opt-in hook

### `ui-panels` — Panels and inspectors

- **Status:** PARTIAL (layer 0)
- **Measurement type:** event + counter
- **Collection method:** TS MDS client
- **Event frequency:** control-change
- **Sampling policy:** active/deep
- **Measurement points:** preset selection chain (withMdsOperation); selective preset-card visual-state snapshot
- **Data emitted:** preset id; effective params hash; render counts
- **Blind spots:** most panel components not individually instrumented; style recalculation not measured

### `ui-timeline` — Timeline and editing interactions

- **Status:** PARTIAL (layer 0)
- **Measurement type:** trace + event
- **Collection method:** TS dispatch facade + existing octavius_timeline_metrics
- **Event frequency:** command-driven
- **Sampling policy:** active/deep
- **Measurement points:** dispatchEditorCommand command span; timeline metrics (existing)
- **Data emitted:** command type; duration; revision
- **Blind spots:** drag session sub-steps not individually timed

### `ui-player` — Program monitor and overlays

- **Status:** PARTIAL (layer 0)
- **Measurement type:** snapshot + event
- **Collection method:** mds-visual.ts on snapshot request
- **Event frequency:** on-demand
- **Sampling policy:** snapshot + visual_state
- **Measurement points:** selective DOM/computed-style visual snapshot; IPC delivery timing
- **Data emitted:** geometry; computed styles; text metrics
- **Blind spots:** continuous canvas frame capture not enabled (no GPU readbacks)

### `fe-state` — Frontend state: EngineStore, reducer, selectors, history

- **Status:** PARTIAL (layer 1)
- **Measurement type:** event
- **Collection method:** TS dispatch facade
- **Event frequency:** command-driven
- **Sampling policy:** active/deep
- **Measurement points:** command dispatch event with before/after revision
- **Data emitted:** command type; revision; duration
- **Blind spots:** individual reducer cases not timed; selector recomputation not counted

### `fe-bridge` — Native bridge: dispatch facade, invoke, events, revision mirror

- **Status:** IMPLEMENTED (layer 1)
- **Measurement type:** trace + event
- **Collection method:** TS wrapper + batched flush
- **Event frequency:** per IPC call
- **Sampling policy:** active/deep
- **Measurement points:** IPC round-trip timing; payload size estimate; timeout/error outcome; trace context
- **Data emitted:** command name; round-trip ms; payload bytes; outcome
- **Blind spots:** serialization vs transfer split is not separable in WebView

### `fe-ai` — Agent X frontend: runtime, tools, gateway client, UI

- **Status:** PARTIAL (layer 1)
- **Measurement type:** event
- **Collection method:** existing ai-trace (not duplicated)
- **Event frequency:** AI step
- **Sampling policy:** active/deep
- **Measurement points:** existing AI trace + error capture
- **Data emitted:** step events if bridged
- **Blind spots:** AI gateway spans not bridged into MDS session yet

### `ipc` — Tauri IPC surface: commands, events, channels

- **Status:** IMPLEMENTED (layer 2)
- **Measurement type:** trace
- **Collection method:** Rust span + TS IPC event
- **Event frequency:** per command
- **Sampling policy:** active/deep
- **Measurement points:** octavius_dispatch command span; frontend trace handoff (mds_trace_id/mds_parent_span_id); frontend invoke round-trip
- **Data emitted:** wire type; duration; revision before/after; outcome; payload bytes
- **Blind spots:** Tauri internal serialization cost not isolated; non-dispatch commands only covered by frontend timing

### `sh-runtime` — Tauri shell runtime: AppState, command domains, workers

- **Status:** IMPLEMENTED (layer 3)
- **Measurement type:** trace + metric
- **Collection method:** mds.rs + collector thread
- **Event frequency:** command + adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** MDS session/commands; dispatch span; export/mask command spans; ResourceProbe samples
- **Data emitted:** resource samples; activity state; command outcomes
- **Blind spots:** per-command spans not yet added to every domain

### `sh-preview` — Native preview pipeline: clock, scheduler, ring, snapshot, render worker

- **Status:** PARTIAL (layer 3)
- **Measurement type:** trace + frame_stage
- **Collection method:** guarded mds hooks in existing paths
- **Event frequency:** per frame (active/deep)
- **Sampling policy:** active/deep
- **Measurement points:** ring publish frame_stage; reader queue entry/exit; delivery take; existing preview_perf/preview_diag
- **Data emitted:** frame_index; generation; revision; desired; queue wait
- **Blind spots:** scheduler tick internals not instrumented; render worker stage timings remain in preview_perf

### `sh-delivery` — Presentation and delivery: FrameStream, sidecar, monitor state, surface

- **Status:** IMPLEMENTED (layer 3)
- **Measurement type:** frame_stage
- **Collection method:** guarded mds hooks
- **Event frequency:** per frame (active/deep)
- **Sampling policy:** active/deep
- **Measurement points:** frame_stream send frame_stage; presentation ack frame_stage; delivery take
- **Data emitted:** sequence; payload bytes; inflight bytes; ack outcome
- **Blind spots:** OS-level swapchain presentation not directly observable

### `sh-preview-cache` — Persistent preview artifact cache: bake and reader workers

- **Status:** PARTIAL (layer 3)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** reader_decode/reader_publish/reader_decode_error frame_stage events; frame_cache snapshot via probe
- **Data emitted:** cache retained/budget when available
- **Blind spots:** bake worker queue depth not yet emitted

### `sh-browser` — Embedded Chromium browser and CDP perception

- **Status:** PARTIAL (layer 3)
- **Measurement type:** event
- **Collection method:** MDS recorder
- **Event frequency:** lifecycle
- **Sampling policy:** baseline/active
- **Measurement points:** error/lifecycle events via MDS
- **Data emitted:** command errors if recorded
- **Blind spots:** CDP latency not instrumented

### `sh-ai-gateway` — Rust AI gateway: providers, credentials, streaming

- **Status:** PARTIAL (layer 3)
- **Measurement type:** event
- **Collection method:** MDS recorder
- **Event frequency:** request
- **Sampling policy:** active/deep
- **Measurement points:** command errors/lifecycle
- **Data emitted:** outcome
- **Blind spots:** provider streaming latency not yet spanned

### `eng-core` — octavius-core: model, commands, reducer, history, registries

- **Status:** PARTIAL (layer 4)
- **Measurement type:** trace
- **Collection method:** shell dispatch span
- **Event frequency:** per command
- **Sampling policy:** active/deep
- **Measurement points:** octavius_dispatch span (shell boundary); revision before/after
- **Data emitted:** revision delta; command duration
- **Blind spots:** reducer case internals not timed

### `eng-app` — octavius-app: Store, dispatch, persistence, media ops, interchange

- **Status:** PARTIAL (layer 4)
- **Measurement type:** trace
- **Collection method:** shell dispatch span
- **Event frequency:** per command
- **Sampling policy:** active/deep
- **Measurement points:** dispatch span; probe caches/resources
- **Data emitted:** duration; revision
- **Blind spots:** history cloning cost not isolated

### `eng-format` — octavius-format: project file and recovery journal

- **Status:** PARTIAL (layer 4)
- **Measurement type:** event
- **Collection method:** MDS recorder
- **Event frequency:** save/load
- **Sampling policy:** baseline/active
- **Measurement points:** lifecycle/error events
- **Data emitted:** save/reopen durations when wrapped
- **Blind spots:** serialization timing not yet wrapped

### `eng-media` — octavius-media: asset registry and source resolution

- **Status:** PARTIAL (layer 4)
- **Measurement type:** trace + metric
- **Collection method:** dispatch span + probe
- **Event frequency:** command-driven
- **Sampling policy:** active/deep
- **Measurement points:** command spans + resource probe
- **Data emitted:** duration
- **Blind spots:** asset resolution cost not isolated

### `eng-preview-cache` — octavius-preview-cache: segment store, manifest, queue

- **Status:** PARTIAL (layer 4)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** cache stats via probe when exposed
- **Data emitted:** retained bytes if exposed
- **Blind spots:** segment store counters not yet wired

### `pb-engine` — octavius-playback: transport, frame cache, fast path, scene

- **Status:** PARTIAL (layer 5)
- **Measurement type:** event + metric
- **Collection method:** MDS activity + frame hooks
- **Event frequency:** tick/frame
- **Sampling policy:** active/deep
- **Measurement points:** runtime work activity (playback lease); frame pipeline events
- **Data emitted:** playback active windows; frame pacing via frames
- **Blind spots:** per-tick transport cost not spanned

### `pb-audio` — Audio engine: AudioSession, PcmRing, mixer, racks, cpal

- **Status:** PARTIAL (layer 5)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** resource probe (audio session if exposed)
- **Data emitted:** audio subsystem bytes
- **Blind spots:** underruns/A-V drift not yet instrumented in MDS

### `me-decode` — Media decode: ner-decoder providers, ffmpeg, GStreamer

- **Status:** PARTIAL (layer 5)
- **Measurement type:** metric + frame_stage
- **Collection method:** ResourceProbe + reader hooks
- **Event frequency:** adaptive sample / per frame
- **Sampling policy:** active/deep
- **Measurement points:** existing preview_perf decoder counters; frame pipeline reader events
- **Data emitted:** decoder opens/closes/delivered counters; frame stages
- **Blind spots:** decode request vs queue wait not separated per frame yet

### `me-providers` — Shell media providers: cache, resolution, slots

- **Status:** PARTIAL (layer 5)
- **Measurement type:** metric
- **Collection method:** existing metrics + probe
- **Event frequency:** on demand
- **Sampling policy:** active/deep
- **Measurement points:** existing slot/timeline metrics (reusable); dispatch spans
- **Data emitted:** slot ops; timeline stage metrics
- **Blind spots:** not yet merged into MDS session events

### `me-ingest` — Media ingestion: probe, hash, asset store, thumbnails, waveforms

- **Status:** PARTIAL (layer 5)
- **Measurement type:** trace
- **Collection method:** dispatch span
- **Event frequency:** import
- **Sampling policy:** active/deep
- **Measurement points:** command spans; existing preview_perf import sample
- **Data emitted:** import duration
- **Blind spots:** hash/thumbnail sub-stages not isolated

### `ev-core` — Timeline evaluation: SceneIR, clip/effect/keyframe/transition eval

- **Status:** PARTIAL (layer 6)
- **Measurement type:** metric
- **Collection method:** ResourceProbe (preview_perf summary)
- **Event frequency:** adaptive sample
- **Sampling policy:** active/deep
- **Measurement points:** existing preview_perf stage timings
- **Data emitted:** per-stage stats from preview_perf
- **Blind spots:** per-clip evaluation not individually spanned

### `rd-cpu` — CPU renderer: text, grading, effects, transitions

- **Status:** PARTIAL (layer 6)
- **Measurement type:** metric + frame_stage
- **Collection method:** ResourceProbe + ring hook
- **Event frequency:** adaptive / per frame
- **Sampling policy:** active/deep
- **Measurement points:** existing preview_perf stages; ring publish frame_stage
- **Data emitted:** render stage timings
- **Blind spots:** text layout/raster timing not individually spanned

### `gpu-exec` — GPU executor: wgpu device, passes, shaders, readback

- **Status:** PARTIAL (layer 6)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** GPU engine utilization + VRAM via resource probe; texture format bytes via OAMR
- **Data emitted:** gpu engine %; dedicated/shared VRAM
- **Blind spots:** submission count / texture lifetime events not yet emitted; no added readbacks

### `rg-graph` — Render graph, canonical frames, color, curves, snapshot

- **Status:** PARTIAL (layer 6)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive
- **Sampling policy:** active/deep
- **Measurement points:** existing preview_perf + ring publish
- **Data emitted:** stage timings
- **Blind spots:** color-conversion precision events not yet instrumented

### `ex-runtime` — Export runtime: service, pipeline, providers, validation

- **Status:** PARTIAL (layer 7)
- **Measurement type:** trace + event
- **Collection method:** MDS hooks in commands/export.rs
- **Event frequency:** per export job
- **Sampling policy:** active/deep
- **Measurement points:** export start/cancel spans + runtime work lease; export job lifecycle events
- **Data emitted:** job id; outcome; duration
- **Blind spots:** per-frame encoder throughput not yet emitted

### `ex-audio` — Export audio: mixer, racks, loudness, analysis

- **Status:** PARTIAL (layer 7)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** active/deep
- **Measurement points:** resource probe
- **Data emitted:** audio bytes
- **Blind spots:** mixer duration per job not yet spanned

### `ex-encode` — Encoding and muxing: encoder seam, ffmpeg muxer

- **Status:** PARTIAL (layer 7)
- **Measurement type:** trace + metric
- **Collection method:** MDS export hook + probe children
- **Event frequency:** job + adaptive
- **Sampling policy:** active/deep
- **Measurement points:** export job span; child process sampling (ffmpeg)
- **Data emitted:** encode job duration; ffmpeg child cpu/rss
- **Blind spots:** per-frame encode throughput not yet emitted

### `ex-preflight` — Preflight and capability registries

- **Status:** PARTIAL (layer 7)
- **Measurement type:** trace
- **Collection method:** export hook
- **Event frequency:** per export
- **Sampling policy:** active/deep
- **Measurement points:** export command span
- **Data emitted:** preflight duration
- **Blind spots:** individual checks not timed

### `rs-oamr` — OAMR resource pressure authority

- **Status:** IMPLEMENTED (layer 8)
- **Measurement type:** metric
- **Collection method:** ResourceProbe (direct protocol calls)
- **Event frequency:** adaptive (2s/500ms/200ms)
- **Sampling policy:** baseline/active/deep
- **Measurement points:** resource sample oamr totals + subsystem bytes + pressure tier + reclaims
- **Data emitted:** oamr_total_bytes; subsystem bytes; pressure tier/level; reclaims; admission rejections
- **Blind spots:** allocation-site backtraces not captured

### `rs-caches` — Caches and budgets: frame, matte, GPU pool, readback, audio

- **Status:** PARTIAL (layer 8)
- **Measurement type:** metric + event
- **Collection method:** ResourceProbe + hooks
- **Event frequency:** adaptive sample / per frame
- **Sampling policy:** active/deep
- **Measurement points:** matte cache snapshot via probe; ring publish records; frame_stream inflight bytes
- **Data emitted:** matte retained/budget/accounting; ring publish log; inflight bytes
- **Blind spots:** frame/GPU pool/readback cache counters not all exposed

### `ai-captions` — Captions and transcription pipeline

- **Status:** PARTIAL (layer 9)
- **Measurement type:** event + trace
- **Collection method:** TS preset hook + dispatch span
- **Event frequency:** control-change
- **Sampling policy:** active/deep
- **Measurement points:** preset chain event; command spans
- **Data emitted:** preset id; target clips; command duration
- **Blind spots:** transcription provider timing not yet spanned

### `ai-clipping` — Clipping pipeline: candidates, ranking, stories, render

- **Status:** PARTIAL (layer 9)
- **Measurement type:** trace
- **Collection method:** dispatch span
- **Event frequency:** command-driven
- **Sampling policy:** active/deep
- **Measurement points:** command spans
- **Data emitted:** duration; outcome
- **Blind spots:** render subprocess lifecycle already bounded but not spanned in MDS yet

### `ai-mask` — Mask intelligence: SAM2 segmentation, mattes, cache

- **Status:** PARTIAL (layer 9)
- **Measurement type:** trace + metric
- **Collection method:** MDS hooks in commands/mask_intel.rs
- **Event frequency:** per request
- **Sampling policy:** active/deep
- **Measurement points:** mask command spans; runtime work lease; matte cache probe
- **Data emitted:** duration; cancelled/superseded outcome; cache stats
- **Blind spots:** inference pre/post-processing split not yet emitted

### `ai-rotoscope` — Rotoscope: MediaPipe browser worker and matte staging

- **Status:** PARTIAL (layer 9)
- **Measurement type:** trace
- **Collection method:** dispatch span
- **Event frequency:** staging
- **Sampling policy:** active/deep
- **Measurement points:** dispatch spans; matte cache probe
- **Data emitted:** duration
- **Blind spots:** browser worker timing not instrumented

### `vcs` — Version control subsystem

- **Status:** PARTIAL (layer 10)
- **Measurement type:** trace
- **Collection method:** dispatch span
- **Event frequency:** command-driven
- **Sampling policy:** active/deep
- **Measurement points:** dispatch spans
- **Data emitted:** duration
- **Blind spots:** individual vcs operations not spanned

### `persist` — Project persistence and recovery

- **Status:** PARTIAL (layer 10)
- **Measurement type:** trace
- **Collection method:** dispatch span
- **Event frequency:** save/load
- **Sampling policy:** active/deep
- **Measurement points:** dispatch spans; persistence runtime work activity
- **Data emitted:** duration; outcome
- **Blind spots:** serialized bytes not yet emitted per save

### `fs` — Filesystem, staging and external processes

- **Status:** PARTIAL (layer 10)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** resource probe children + session artifacts
- **Data emitted:** child process cpu/rss; session artifact bytes
- **Blind spots:** per-file read/write latency not instrumented

### `tech-ext` — External technologies and subprocesses

- **Status:** PARTIAL (layer 11)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** child process sampling (existing resource_telemetry); system telemetry
- **Data emitted:** child pid/name/rss/cpu; gpu engines
- **Blind spots:** GStreamer internal queues not observable without GStreamer tracing

### `build-tooling` — Build, packaging, CI and verification tooling

- **Status:** PARTIAL (layer 11)
- **Measurement type:** metric
- **Collection method:** ResourceProbe
- **Event frequency:** adaptive sample
- **Sampling policy:** baseline/active/deep
- **Measurement points:** system telemetry children list (dev processes)
- **Data emitted:** process list rss/cpu
- **Blind spots:** compilation/reload events not yet captured in session timeline

### `connector` — FCP7 interchange connector

- **Status:** PARTIAL (layer 11)
- **Measurement type:** trace
- **Collection method:** dispatch span
- **Event frequency:** command-driven
- **Sampling policy:** active/deep
- **Measurement points:** command spans
- **Data emitted:** duration
- **Blind spots:** writer stages not isolated
