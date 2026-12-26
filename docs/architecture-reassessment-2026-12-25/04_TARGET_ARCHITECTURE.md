# Target architecture

All interfaces below are proposals. Existing owners remain authoritative until a qualified migration replaces a specific contract. No implementation has been performed.

## Planes and ownership

```mermaid
flowchart TB
 subgraph C[Editing control plane]
  UI[React interaction drafts and controls] --> F[Typed command bridge]
  F --> S[Native Store and history]
  S --> CD[Committed change descriptor]
 end
 subgraph R[Runtime coordination plane]
  CD --> TR[Timeline Runtime and immutable revision views]
  TR --> DE[Dependency-aware evaluation service]
  TR --> AP[Audio plan coordinator]
  T[Transport and playback clock] --> VP[Live preview coordinator]
  DE --> VP
  B[OAMR pressure governor] --> AD[Noncritical admission adapter]
  AD -. noncritical preparation .-> VP
  AD -. background permits .-> BG[Background jobs]
 end
 subgraph X[Specialized execution plane]
  VP --> RE[Render pipeline and GPU executor]
  BG --> BA[Bake and analysis workers]
  AP --> AW[Audio preparation and refill]
  AW --> DC[Device callback]
  RE --> DL[Ring and delivery]
  DL --> UI
 end
 S --> EX[Export frozen snapshot]
 EX --> BG
 DC -. timing samples .-> T
```

The Store owns committed edits and undo. Timeline Runtime owns indexed immutable timeline views and change expansion, with evaluation owning time-sampled dependency results. Transport owns play intent and clocks. The preview coordinator chooses useful frames, the GPU executor owns submissions and resources, and the audio engine owns device timing and prepared samples. OAMR owns policy and tracked pressure. The adapter admits work at noncritical boundaries. Domain workers retain their queues and execution rules.

## Structural changes and contracts

| Change | Existing owner and exact files / symbols | Limitation and proposed contract | Benefit, dependencies and risks | Verification and rollback |
|---|---|---|---|---|
| T1 Interaction lifecycle | UI `timeline/timeline-drag-session.ts::flush`, `timeline-trim-handler.ts`, `bridge/dispatch-facade.ts::createEditorDispatcher`, `engine/effect-param-coalescer.ts`, `store/use-keyframe-store.ts::syncToEngine` | Draft and native commit have separate queues. Define gesture ID, coalesced draft, ordered final command, cancel and authoritative reconciliation. Preserve discrete commands and text composition. | Responsive drag, effects, keyframes and subtitles. Depends on native fencing. Risk lost final values or IME edits. | Compare final projection, native state and undo on cancel, failure and reorder. Switch to current facade and batch path. |
| T2 Timeline Runtime | `rust/engine/crates/octavius-app/src/dispatch.rs::Store::dispatch`, `changed_slices.rs::changed_slices`, `dispatch_fenced.rs`, `rust/export/crates/evaluation/src/interval_index.rs` and `lib.rs::index_for` | Store slices and revision-wide index reuse lack time ranges. Extend the existing TimelineIntervalIndex and index_for with revision-bound views, stable clip IDs, source mapping, track order and versioned change descriptors. Keep one derived index owner. Update old/new occupancy and affected tracks. Unknown edits rebuild. | Avoid full index work for local edits. Requires command coverage, linked edits and snapshot identity. Risk stale intervals. | Property-test against full rebuild for trims, moves, transitions and undo. Fall back to whole revision rebuild. |
| T3 Dependency evaluation | `evaluation/src/lib.rs::evaluate_indexed`, `keyframe_eval.rs`, `word_resolve.rs`, `preview_pipeline/snapshot.rs::build_snapshot_with_registry` | Snapshot-wide invalidation repeats work. Add dependency-aware evaluation by time and immutable inputs, expand transition, routing, adjustment and global dependencies. Split topology, parameters and text layout identity. | Less repeated evaluation and shaping. Depends on T2 and explicit dependency rules. Risk under-invalidation. | Compare with full evaluation and pixels for random edits and animated text. Disable incremental results on any uncertain dependency. |
| T4 Cache contracts | `octavius-preview-cache/src/{deps,key,canonical,store}.rs`, `preview_pipeline/ring.rs`, `preview_render/{reader,worker}.rs`, `media_providers/cache.rs`, `audio/src/lib.rs::decode_audio_range` | Local caches use different validity rules. Define typed content keys, ownership, size, invalidation, pin/release and commit checks per owner. Preserve source-coordinate decode reuse and separate cursor state. | Fewer duplicate decodes and stale hits. Depends on T2/T3. Risk key omissions and duplicate retention. | Mutate each key field, compare cold output and corrupt disk artifacts. Bypass new reuse and retain existing caches. |
| T5 Preview execution | `preview_loop/render.rs::render_worker_main`, `preview_pipeline/scheduler.rs::FrameScheduler`, `state/render_scheduler.rs`, `renderer/src/pipeline.rs::RenderPipeline::graph_for`, `gpu/src/executor/core.rs::execute_to_textures` | Independent bounded workers can compete. Keep latest-frame, still and bake schedulers. Coordinate admission at safe boundaries, bound lookahead and preserve texture residency where compatible. | Lower input-to-present tail and fewer copies. Depends on GPU completion and T4. Risk starvation or stale presentation. | Compare latency, pixels and fence behavior with concurrent jobs. Restore existing scheduling and readback path. |
| T6a Audio analysis and waveform | `commands/audio.rs::octavius_audio_waveform_peaks`, `octavius_audio_waveform_prepare`, `WaveformCache`, `audio/src/analysis/mod.rs::decode_range_to_waveform`, `waveform.rs::slice_and_merge`, `AudioMixer::decode_audio_range` and UI waveform mapping | Combined-channel in-memory peaks lack a persistent contract. Add canonical source windows, per-channel multiresolution peaks and a separate versioned disk store. Compare automatic and test-only forced decoder output. | Correct reusable waveform display. Requires source fingerprints and stream selection. Risk stale peaks or channel loss. | Independent synthetic fixtures, backend comparison, reopen and zoom tests. Retain current automatic decoder and memory-only path as fallback. |
| T6b Playback clock and PCM | `octavius-playback/src/audio_session.rs::render_worker_main`, `prepare_audio_window`, `fill_f32`, `commands/audio.rs::octavius_audio_session_create`, `state/transport.rs`, `playback_clock.rs::drift_action` | Map consumed output frames to media time by epoch. Separate dry, rendered, windowed, scratch and ring ownership. Extend bounded processing only with explicit effect context. Protect callback and refill from blocking. | Stable sync and bounded residency. Requires device and DSP parity evidence. Risk discontinuities and stale installs. | Loopback, drift, seek races, PCM parity and memory tests. Restore prior session route with readiness gates. |
| T7 Resource coordination | `protocol/src/resource_pressure.rs::request_memory_admission` and `enforce_pressure_policy`, `resource_governor.rs` | Admission can synchronously reclaim globally. Provide nonblocking local reservations for protected work, background admission on noncritical threads, and governor-owned reclamation. Account separately for CPU, GPU and child processes. | Reduces priority inversion. Depends on owner accounting and completion signals. Risk false denial or memory pressure. | Inject pressure during callback, refill, preview and export; assert no global reclaim or blocking on critical paths. Disable adapter and retain owner-local bounds. |
| T8a Export alignment | `runtime/src/pipeline.rs::run_export_job`, `runtime/src/provider_map.rs::build_provider_map`, `commands/export.rs::spawn_export_worker` | Align evaluation on frozen snapshots while retaining independent cursors and output sinks. | Consistent output. Depends on T3 and T5. Risk timing and color changes. | Compare PCM, pixels, cancellation and output promotion. Restore prior caller route. |
| T8b Shell and panels | `layout/editor-areas.tsx`, `panel-visibility-context.tsx`, `browser/host/facade.rs` | Subscribe panel-only work while visible. Preserve explicit jobs, tabs and disabled features. | Lower idle overhead. Depends on measured panel cost. Risk losing shared state. | Test reopen and browser restoration. Restore prior subscriptions. |

## Timeline Runtime and evaluation

```mermaid
flowchart LR
 S[Store committed revision] --> C[Change descriptor old and new ranges]
 C --> I[Timeline Runtime interval and source mapping]
 I --> D[Dependency expansion]
 D --> E[Evaluation at rational time]
 E --> R[Render graph]
 E --> A[Audio routing and automation plan]
 I --> F[Full rebuild on unknown change]
 F --> D
```

Descriptors include revision, command identity, affected IDs, old and new time ranges, track order, source mapping and change kind. The runtime publishes immutable views. Dependencies expand through overlaps, transitions, linked clips, adjustment layers, text and audio routing. Keyframe influence extends between adjacent keys and through interpolation boundaries. Global changes use conservative invalidation. A bounded full rebuild remains available.

## Cache contracts

```mermaid
flowchart TD
 C[Committed change] --> I[Interval index and dependency versions]
 I --> E[Evaluation cache]
 E --> P[Composited frame and artifact keys]
 S[Source identity and source time] --> M[Decoder owner and source cache]
 M --> R[Render graph]
 E --> R
 R --> G[GPU allocations and submission fences]
 G --> P
 P --> D[Presentation identity gate]
```

Each owner defines key fields, invalidation, maximum retained bytes, pinning, eviction and metrics. A clip move can reuse source pixels at the same source time while invalidating composition at both positions. Trim and retime alter mapping. Effects and text invalidate evaluated output over their influence range. Font and layout changes invalidate shaping; color-only changes can retain metrics where proven. Source replacement invalidates decoded data and all dependent outputs. Artifact keys include profile and content, and presentation generations reject late work. GPU allocation reuse requires matching properties and completed submissions. Device loss invalidates GPU resources. No shared mutable cursor or universal cache is required.

## Preview, export and scheduling

```mermaid
flowchart LR
 T[Transport] --> P[Live preview latest useful frame]
 P --> R[Render executor]
 S[Still scheduler] --> R
 B[Bake worker] --> R
 E[Export worker frozen snapshot] --> R
 R --> L[Live ring and delivery]
 B --> K[Persistent artifact store]
 K --> V[Validated artifact reader]
 V --> L
 E --> O[Encoder and muxer]
 A[Noncritical admission] -. permits .-> S
 A -. permits .-> B
 A -. permits .-> E
```

The render executor denotes a shared rendering contract with independently owned execution contexts where needed. Live preview drops superseded requests. Still work keeps its bounded priority queue. Bake uses chunk cancellation. Export owns rational frame order and backpressure. Admission bounds scarce resources without deciding domain ordering. A submitted export retains its frozen snapshot and compatible independent decode cursors.

## Protected audio and video

```mermaid
flowchart LR
 P[Noncritical preparation] --> M[Preallocated audio windows and ring]
 M --> W[Deadline audio refill]
 W --> Q[Prepared output ring]
 Q --> D[Device callback]
 A[Background admission and reclamation] -. reserve ahead .-> P
 A -. reserve ahead .-> V[Preview preparation]
 V --> R[Deadline-aware video worker]
 R --> L[Latest valid frame]
 D -. clock samples .-> T[Transport]
 T --> R
```

No callback or deadline-critical refill/video path may wait for admission, invoke global reclamation, perform blocking I/O or acquire global policy locks. Reserve ahead on noncritical workers. Critical paths use bounded local nonblocking checks and preallocated buffers, with explicit silence/underrun or last-valid-frame fallback when capacity is unavailable. Report pressure asynchronously. Governor reclamation runs outside critical paths and outside owner locks. Existing synchronous admission can invoke reclaimers and therefore must never be called from these paths. Tracked OAMR bytes do not bound total RAM or VRAM.

## Panel execution

```mermaid
flowchart LR
 U[Panel visibility and user intent] --> S[Subscription lifecycle]
 S --> P[Panel-specific bounded workers]
 P --> V[Visible view]
 U --> J[Explicit background job]
 J --> O[Persistent job result]
 O --> V
```

Visibility stops panel-only polling and expensive analysis when no consumer remains. Keep user-initiated jobs, source monitor state, browser tabs and project state alive as appropriate. Preserve disabled VCS, non-edit workspace shells and speculative priming gates. No feature activation is part of this design.


## Workload policy

Runtime coordination classifies intent, tracks cancellation and lifecycle, and requests capacity at noncritical boundaries. It does not decode, render or execute DSP. Admission grants bounded resources. Each domain scheduler decides execution order within its own constraints.

| Work | Scheduling and deadline | Admission, cancellation and coalescing |
|---|---|---|
| Immediate interaction | UI event and animation frame budget | Local draft only. Coalesce pointer and scalar changes, preserve final value and text composition. |
| Committed edit and evaluation | Ordered commands with bounded update work | Preserve command order and undo units. Cancel obsolete derived work after commit. |
| Playback audio and video | Audio deadlines first, video uses frame deadlines | Reserve ahead. Local nonblocking checks only on critical paths. Drop obsolete video, report underruns. |
| Near-future preparation | Bounded lookahead by time and bytes | Noncritical permits, cancel on seek or revision change. |
| Visible panels | Demand-driven and capped | Coalesce requests by visible range and identity. Stop on last subscriber. |
| User-requested background work | Fair bounded chunks with progress | Noncritical permits, cancellation at safe boundaries. Preserve export order and explicit jobs. |
| Optional analysis | Lowest priority | Defer or suspend under pressure, cancel when no consumer remains. |

## Logical cache hierarchy

L0 holds active drafts and transient working state. L1 holds immediate timeline, playback and preview working sets. L2 holds immutable decoded media and reusable evaluation results. L3 holds GPU allocations and processing resources. L4 holds persistent artifacts. These are logical layers and each owner retains storage and eviction authority.

| Owner | Reuse key and invalidation | Budget and eviction contract |
|---|---|---|
| Timeline Runtime | Snapshot identity, track and clip topology, source mapping | Bound retained revision views, release when readers finish. Rebuild on unknown changes. |
| Evaluation and effect graph | Topology identity, parameter versions, time and dependency fingerprint | Bound working sets by bytes and recency. Retain topology on compatible scalar edits, invalidate affected node results. |
| Media decoder | Source fingerprint, stream, source time, decode format and quality | Owner-local bounded immutable data cache. Cursor state remains independent. Release on source replacement or pressure. |
| Preview frame cache | Composition dependency fingerprint, time, raster and profile | Bound bytes and evict least useful frames. Presentation generation gates delivery separately. |
| Text layout and raster | Text, font identity, style metrics, bounds, shaping and raster profile | Measure current reuse first. Bound retained layouts and rasters separately. Release on font or metric changes. |
| Waveform | Asset identity, channel, time range and resolution | Retain bounded envelopes in owner LRU. Cancel superseded requests and evict under pressure. |
| GPU executor | Device, format, size, usage and completed submission | Pool allocations within owner budget. Release only after completion. Device loss clears device-owned entries. |
| Persistent preview | Canonical content key, chunk, dimensions and profile | Disk owner validates on read and commit. Enforce disk budget and evict stale or least-used artifacts. |

Budgets and exact eviction thresholds require measurement. Reuse of an allocation does not imply valid pixels. Keep content identity separate from request generation and cancellation.

## Independent decoder lifetimes

```mermaid
flowchart TD
 S[Shared source identity] --> P[Preview cursor planner]
 S --> E[Export cursor planner]
 P --> PD[Preview decoder instance]
 E --> ED[Export decoder instance]
 PD --> C[Immutable decoded data when compatible]
 ED --> C
 C --> V[Evaluation and render consumers]
 PD --> V
 ED --> V
```

The shared identity and immutable data contract do not imply shared seek position. Preview can scrub while export advances sequentially. Reuse requires identical source, stream and decode configuration. Keep independent instances when positions conflict.


## File and symbol index

The following repository-relative locations disambiguate the shorter locators in the contract table. Proposed new owners are derived services and do not yet exist.

| Contract | Existing implementation |
|---|---|
| T1 | `apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts::flush`, `apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts`, `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts::createEditorDispatcher`, `apps/editor-ui/src/features/editor/bridge/command-mailbox.ts`, `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts::syncToEngine`, `apps/editor-ui/src/features/editor/engine/effect-param-coalescer.ts`, `apps/editor-ui/src/features/editor/captions/caption-timeline.ts::buildCaptionClips`, `apps/editor-ui/src/features/editor/panels/components/text-section.tsx`, `apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx::updateProp` |
| T2 | `rust/engine/crates/octavius-app/src/dispatch.rs::Store::dispatch`, `rust/engine/crates/octavius-app/src/changed_slices.rs::changed_slices`, `rust/engine/crates/octavius-app/src/dispatch_fenced.rs`, `rust/export/crates/evaluation/src/interval_index.rs::TimelineIntervalIndex`, `rust/export/crates/evaluation/src/lib.rs::index_for` |
| T3 | `rust/export/crates/evaluation/src/lib.rs::evaluate_indexed`, `rust/export/crates/evaluation/src/keyframe_eval.rs`, `rust/export/crates/evaluation/src/word_resolve.rs`, `apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs::build_snapshot_with_registry` |
| T4 | `rust/engine/crates/octavius-preview-cache/src/deps.rs`, `rust/engine/crates/octavius-preview-cache/src/key.rs`, `rust/engine/crates/octavius-preview-cache/src/store.rs::CachePolicy`, `apps/desktop/src-tauri/src/preview_pipeline/ring.rs`, `apps/desktop/src-tauri/src/preview_render/reader.rs`, `apps/desktop/src-tauri/src/preview_render/worker.rs`, `apps/desktop/src-tauri/src/media_providers/cache.rs`, `rust/export/crates/audio/src/lib.rs::AudioMixer::decode_audio_range` |
| T5 | `apps/desktop/src-tauri/src/preview_loop/render.rs::render_worker_main`, `apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs::FrameScheduler`, `apps/desktop/src-tauri/src/state/render_scheduler.rs`, `rust/export/crates/renderer/src/pipeline.rs::RenderPipeline::graph_for`, `rust/export/crates/gpu/src/executor/core.rs::execute_to_textures`, `rust/export/crates/gpu/src/readback_ring.rs`, `apps/desktop/src-tauri/src/frame_stream.rs` |
| T6a | `apps/desktop/src-tauri/src/commands/audio.rs::octavius_audio_waveform_peaks`, `octavius_audio_waveform_prepare`, `WaveformCache`, `rust/export/crates/audio/src/analysis/mod.rs::decode_range_to_waveform`, `rust/export/crates/audio/src/analysis/waveform.rs::slice_and_merge`, `rust/export/crates/audio/src/lib.rs::AudioMixer::decode_audio_range`, `rust/export/crates/decoder/src/audio_provider.rs::decode_audio_range_via_ffmpeg`, `apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx`, `apps/editor-ui/src/features/editor/timeline/items/waveform-envelope.ts`, `apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts` |
| T6b | `rust/engine/crates/octavius-playback/src/audio_session.rs::prepare_audio_window`, `render_clip`, `render_worker_main`, `fill_f32`, `apps/desktop/src-tauri/src/commands/audio.rs::octavius_audio_session_create`, `apps/desktop/src-tauri/src/state/transport.rs`, `apps/desktop/src-tauri/src/playback_clock.rs::drift_action`, `apps/editor-ui/src/features/editor/player/native-audio-driver.ts`, `apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts` |
| T7 | `rust/export/crates/protocol/src/resource_pressure.rs::request_memory_admission` and `enforce_pressure_policy`, `apps/desktop/src-tauri/src/resource_governor.rs`, `apps/desktop/src-tauri/src/resource_telemetry.rs` |
| T8a | `rust/export/crates/runtime/src/pipeline.rs::run_export_job`, `rust/export/crates/runtime/src/provider_map.rs::build_provider_map`, `rust/export/crates/runtime/src/job.rs`, `apps/desktop/src-tauri/src/commands/export.rs::spawn_export_worker` |
| T8b | `apps/editor-ui/src/features/editor/layout/editor-areas.tsx`, `apps/editor-ui/src/features/editor/panel-visibility-context.tsx`, `apps/desktop/src-tauri/src/browser/host/facade.rs` |


## Evaluation dependency contract

| Layer | Inputs and output | Reuse and invalidation |
|---|---|---|
| Project topology | Committed clips, tracks, links and effects | Store owns edits. Timeline Runtime derives immutable views. |
| Timeline structure | Intervals, ordering and clip-to-source mapping | Update old and new ranges. Expand links, transitions and time remapping. |
| Processing topology | Effect order, transitions, masks, grading and routing | Reuse graph structure for compatible parameter changes. Rebuild affected edges when topology changes. |
| Evaluated parameters | Keyframe interpolation, text styling and time-dependent values | Key by input versions and time. Expand keyframe influence and global dependencies. |
| Render intermediates | Source samples, effect output, text raster and composites | Reuse only matching dependency fingerprints and processing profiles. Preserve unaffected inputs. |
| Presentation | Rendered frame, requested time, generation and content revision | Validate current identity at publication. Reject stale results without discarding valid content keys. |

When a brightness value changes, retain compatible source decodes, graph topology and unrelated text layout. Recompute the affected node and downstream composite for its influence range. A new effect, transition or time warp can change topology and source mapping. Expand dependencies or rebuild conservatively. Color management, fonts, global adjustments and routing can affect broad ranges. Compare against full evaluation before enabling reuse.

## Resource pressure and failure behavior

OAMR tracks selected allocations and can invoke reclaim synchronously during admission. Move admission and reclamation to noncritical preparation or governor work. Never call global admission from the device callback, deadline-critical refill or a protected video deadline. Submitted GPU work remains owned by its executor until completion. Local reservations are acquired ahead of use and released on cancellation or completion.

When actual process or GPU pressure exceeds the tracked budget, stop optional admissions, reduce lookahead and ask owners to release unpinned caches on safe threads. Preserve active audio and in-flight GPU resources. If capacity remains insufficient, defer background work, reduce preview quality only under the existing quality policy, or report a recoverable failure. Use explicit counters for shared ownership and external process allocations. Avoid promising a hard system-wide ceiling from advisory tracked accounting.



## V2.1 audio analysis and waveform runtime

The waveform runtime owns analysis requests, peak storage and source-range validity. It never requires a playback session or device callback. The existing audio session remains responsible for PCM preparation, mixing and device output. The audio plan coordinator supplies structural dependencies and revision identity.

```mermaid
flowchart LR
 S[Original source and selected stream] --> D[Canonical decode window]
 D --> A[Per-channel peak analysis]
 A --> M[Memory peak LRU]
 A --> P[Persistent waveform store]
 P --> M
 M --> Q[Resolution selection and range slicing]
 Q --> U[Timeline source mapping and drawing]
 D --> B[Playback preparation]
 B --> R[Audio session and refill]
 R --> C[Device callback]
```

### Decode and analysis contract

Extend the existing decoded-audio output where practical. A decoded window carries source content fingerprint, selected stream index, source start sample frame, sample rate, channel layout and interleaved float PCM. A sample frame contains one sample per channel. Record actual decoded bounds and discontinuities. Decoder backend and fallback reason are diagnostic metadata. Resolve stream selection explicitly for both backends.

Preserve automatic Symphonia-first selection with FFmpeg fallback. Add a test-only Auto, SymphoniaOnly and FfmpegOnly policy to the existing selection boundary. Compare the same source and stream before analysis. Record requested and actual frame ranges, frame count, sample rate, layout, peak, RMS, continuity, errors and duration. Lossy decoders may require documented tolerances. Diagnose decoder differences before changing analysis or UI behavior.

Peak analysis computes per-channel minimum, maximum and energy-weighted RMS on a stable source sample grid. Build coarser levels by merging adjacent fine buckets with their frame counts. Define partial-bucket behavior and retain exact range metadata. A combined display can be derived from channel peaks without losing channel identity. Zoom selects the closest available level. Only a genuinely finer source request may require additional analysis.

### Waveform cache contract

Keys include content fingerprint, selected stream, source sample rate and layout, source sample range, algorithm version, bucket width and channel or downmix policy. The memory LRU retains compact peaks. A dedicated persistent waveform store writes versioned, validated peak chunks atomically under a disk budget. Do not use the video preview store. Reopen reads valid chunks before scheduling decode. Split, trim and zoom reuse source-relative chunks. Source replacement invalidates dependent entries. Cancel obsolete work and reject late commits whose identity no longer matches. Evict unpinned entries by owner policy and report retained and disk bytes.

The UI chooses resolution from viewport scale, maps clip source coordinates to timeline coordinates, and draws cached peaks. Reverse and time remapping require explicit mapping. Preserve absolute amplitude across splits. The analysis owner may schedule background completion under noncritical admission, with visible tiles ahead of idle precompute.

## V2.1 audio clock and PCM preparation

The session reports callback-consumed output frames, output rate, playback rate, media-time anchor and transport/session epoch. Distinguish consumed frames from hardware presentation time. Estimate output latency where available and verify with device loopback. The clock coordinator maps valid samples to media time and drives video while audio is the valid master. Use monotonic time when no audible master exists. Bound correction, reject stale epochs and handle pause, seek, rate change, loop and device replacement explicitly. Track initial offset separately from drift. Proposed steady-state gate is ±20 ms, subject to device qualification.

Session installation checks project, audio structure revision and transport epoch. Live parameter updates remain separately sequenced. A newer seek, edit or project switch prevents an older preparation result from installing. The callback consumes preallocated samples without blocking admission, I/O or global reclamation. Deadline-critical refill has the same protection.

| PCM owner | Contract |
|---|---|
| Whole-clip dry PCM | Retain only where processing requires it. Account bytes separately and admit before allocation. |
| Whole-clip rendered PCM | Track independently of dry data and release on replacement or session retirement. |
| Windowed dry and rendered PCM | Preserve the existing 5-second eligible path and 250 ms padding. Budget both under the separate retained-window budget. Extend rate and automation support only with correct source mapping and state. |
| Process-global decoded PCM | Preserve the separate 128 MiB LRU and its pressure policy. A cache hit does not grant session ownership. |
| Scratch and resampling | Bound transient allocations and account decode, conversion, DSP history and lookahead separately. |
| Playback ring | Preallocate and bound output storage. Release after the device and worker stop using it. |

Classify effects by finite context, resumable state or genuinely whole-clip dependence. Windowed processing carries required history, lookahead and checkpoints. Preserve fades and automation in clip coordinates. Compare window output against whole-clip reference, especially at boundaries. If an operation cannot be windowed correctly, use explicitly admitted whole-clip processing or report an actionable capacity failure. Never silently drop effects or raise budgets to hide unbounded residency.

### Existing owners and verification

T6a extends `apps/desktop/src-tauri/src/commands/audio.rs::octavius_audio_waveform_peaks`, `octavius_audio_waveform_prepare` and `WaveformCache`, `rust/export/crates/audio/src/analysis/mod.rs::decode_range_to_waveform`, `analysis/waveform.rs::waveform_level_interleaved` and `slice_and_merge`, `rust/export/crates/audio/src/lib.rs::AudioMixer::decode_audio_range`, `rust/export/crates/decoder/src/audio_provider.rs::decode_audio_range_via_ffmpeg`, and UI `audio-waveform.tsx`, `waveform-envelope.ts` and `native-waveform-client.ts`. Preserve current automatic fallback and memory cache while adding validated persistent storage. Test independent known peaks, channel selection and reopen. Disable new persistence and use current memory path on failure.

T6b extends `rust/engine/crates/octavius-playback/src/audio_session.rs::prepare_audio_window`, `render_clip`, `fill_f32`, `apps/desktop/src-tauri/src/commands/audio.rs::octavius_audio_session_create`, `state/transport.rs`, `playback_clock.rs::drift_action`, `player/native-audio-driver.ts` and `bridge/audio-param-sync.ts`. Dependencies include device timing and DSP state contracts. Risks include discontinuities, stale installs and extra residency. Verify loopback, PCM parity, seek races and memory bounds. Retain the prior session path behind a reversible switch.

