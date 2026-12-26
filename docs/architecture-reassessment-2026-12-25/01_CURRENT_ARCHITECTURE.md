# Current architecture

## Current execution boundaries

```mermaid
flowchart TD
 U[React editor] --> F[Dispatch facade and local projection]
 F --> S[Native Store and history]
 S --> E[Revision event]
 E --> U
 S --> N[Snapshot invalidation and rebuilder]
 N --> L[Live preview worker]
 C[Playback clock] --> L
 L --> R[Preview ring]
 B[Persistent bake worker] --> K[Artifact store]
 K --> J[Validated artifact reader]
 J --> R
 R --> D[Delivery worker]
 D --> V[ORPV canvas]
 U --> T[Still render scheduler]
 T --> I[Still response]
 U --> H[Audio driver and session command]
 H --> A[Audio session preparation]
 S --> A
 A --> W[Audio render worker]
 W --> O[Device callback]
 O -. timing .-> C
 U --> X[Export command and frozen snapshot]
 S --> X
 X --> M[Export render and mux]
```

The still response is separate from live delivery. The artifact reader can publish validated frames into the preview ring. OAMR supplies pressure policy through participating owners.

## Ownership and execution map

| Domain | Owner and execution | Boundary and retained data | Source evidence |
|---|---|---|---|
| Editor UI | React/Next UI owns interaction drafts, panel visibility, selection presentation and optimistic projection. Desktop Rust owns committed project state. Browser-only fallback retains local history. | Facade applies local command first, then routes native dispatch, native decline may require rehydration. | `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts` createEditorDispatcher, `native-authority.ts` isNativeAuthority, `engine/engine-core.ts` |
| Project and history | `Store` in `rust/engine/crates/octavius-app/src/dispatch.rs` owns project, history, revision and audio revision. Reducer applies commands. Clip edits use deltas when supported, others can clone the project for history. | Tauri `AppState.store` mutex, fenced dispatch uses epoch/revision, transaction receipts (bounded to 256) and identity mappings. Batch close can report whole-project changes. | `rust/engine/crates/octavius-app/src/{dispatch,dispatch_fenced,changed_slices}.rs`, `apps/desktop/src-tauri/src/commands/dispatch.rs` |
| Timeline | React timeline owns pointer handling, geometry, drag/trim drafts and scroll. Gesture flushes use animation frames, committed commands are mirrored to native in a batch. | Local projection is immediate, native batching is ordered and recovery rehydrates on failure. Independent UI and native queues exist. | `apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts` useTimelineDragSession, mirrorGestureToNativeWithDeps, `timeline-trim-handler.ts`, `bridge/command-mailbox.ts` |
| Animation and effects | UI keyframe store and controls dispatch tracks and effect changes. EffectParamCoalescer bounds pending keys and flushes at frame cadence. Native evaluation samples animation and constructs frame state. | Audio parameter synchronization has its own bounded keyed queue and session updates. Pixel changes still invalidate render state. | `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts`, `engine/effect-param-coalescer.ts`, `bridge/audio-param-sync.ts`, `rust/export/crates/evaluation/src/{lib,keyframe_eval}.rs` |
| Captions and text | Caption generation is an offline native job, editing updates project content. Rendering uses text IR, layout/shaping and font stores. Word animation is evaluated per frame. | Model download is explicit, font resolution and text raster backend are build dependent. | `apps/desktop/src-tauri/src/commands/captions.rs`, `rust/engine/crates/octavius-captions`, `rust/export/crates/evaluation/src/{text_render_ir,typography_eval,word_animation,word_resolve}.rs`, `rust/export/crates/renderer/src` |
| Transport | PlaybackEngine clock advances playhead while playing, Store mirrors transport. Native clock publishes desired preview frame, reconciles audio drift and manages bounded preroll. | Separate transport, store, playback and audio locks, 8 ms clock cadence, up to 500 ms preroll. | `apps/desktop/src-tauri/src/{playback_clock,state/transport,state/core}.rs` |
| Live preview | Render worker reads desired index, serves immutable snapshot, warms media, evaluates/renders, consults frame cache and publishes to ring. Delivery worker selects and gates frames. | Snapshot rebuilder can serve stale while rebuilding. Generation/revision gates protect publication. ORPV binary channel to canvas is default, opt-in Win32 surface can fall back. | `apps/desktop/src-tauri/src/preview_loop/{render,delivery,warmer_and_rebuilder}.rs`, `preview_pipeline/{scheduler,snapshot,ring}.rs`, `frame_stream.rs`, `preview_surface/mod.rs` |
| Paused preview | Still requests use bounded `state/render_scheduler.rs` with playback/interactive/background priorities and cooperative cancellation checkpoints. | PNG/base64 still response is distinct from live ORPV delivery. Seek generations and content revisions govern freshness. | `apps/desktop/src-tauri/src/commands/preview.rs`, `state/render_scheduler.rs`, `apps/editor-ui/src/features/editor/bridge/native-preview-render-client.ts` is the separate persistent-cache client |
| Persistent preview | Bake worker renders and validates chunks to the artifact store, reader publishes validated frames into the same preview ring. Status flusher coalesces UI updates. | Content key and profile identify reusable artifacts, publication is restamped with current presentation identity. Reader owns bounded ahead buffering. | `apps/desktop/src-tauri/src/preview_render/{service,worker,reader,resolver,keydiff,status}.rs`, `rust/engine/crates/octavius-preview-cache/src` |
| Media | Asset registry selects preview/proxy sources. MediaProviderCache maps clip routes to physical decoder cursors, opens outside the project lock and backs off failed opens. FrameProvider is the common read contract. | Preview has GStreamer and streaming providers, export builds its own cursor slots and uses sequential fetch. Cursor sharing is restricted for overlapping source positions. | `apps/desktop/src-tauri/src/media_providers/cache.rs`, `rust/export/crates/decoder/src/{gstreamer_provider,decoder_policy,streaming/provider}.rs`, `rust/export/crates/runtime/src/provider_map.rs` |
| Audio | Native AudioSession owns per-clip PCM/racks, preparation workers, ring and device output, transport gates readiness and fences asynchronous transitions. Source monitor has its own session with one audible owner. | cpal callback drains prepared samples, preparation and live parameter updates are outside the callback. Legacy sink remains feature dependent. Waveform work uses separate windowed decode/cache. | `rust/engine/crates/octavius-playback/src/audio_session.rs`, `apps/desktop/src-tauri/src/commands/{audio,source_audio}.rs`, `state/transport.rs`, `apps/editor-ui/src/features/editor/player/native-audio-driver.ts` |
| Rendering | EvaluationEngine evaluates project at time, with cached interval index, renderer builds/executes processing graph on CPU or wgpu. GPU executor owns textures, pools and readback. | FP16 quality and RGBA8 delivery are separate contracts. Effects, transitions, text, grading and masks participate in evaluated output. | `rust/export/crates/evaluation/src/lib.rs` evaluate_indexed, `rust/export/crates/gpu/src/executor/core.rs` execute_to_textures, `rust/export/crates/renderer/src` |
| Export | Shell queue starts worker and calls `ner_runtime::run_export_job`. Runtime preflights, prepares providers/audio, evaluates and renders frames, streams to FFmpeg, validates and promotes output. | Snapshot is isolated from live edits, cancellation token at boundaries, temporary output protects previous destination. Image sequences have separate cleanup rules. | `apps/desktop/src-tauri/src/commands/export.rs` spawn_export_worker, `rust/export/crates/runtime/src/{service,pipeline,provider_map,job}.rs`, `rust/export/crates/muxer/src` |
| Resource policy | `ner_protocol::resource_pressure` owns tracked counters, tiers and admission decisions, shell resource governor samples machine headroom every 500 ms and triggers reclaim on transitions or every 4 s under pressure. | Owner-local eviction where required, registered reclaimers for safe callbacks. Admission is advisory unless caller honors outcome, essential allocations can exceed ceiling. | `rust/export/crates/protocol/src/resource_pressure.rs`, `apps/desktop/src-tauri/src/resource_governor.rs`, `resource_telemetry.rs` |
| Persistence and optional features | Versioned project format and recovery own disk state. VCS library and history UI exist with shell kill switch off. Offline clipping, Audio Lab, captioning, mask intelligence and browser rotoscope are specialized jobs. | Keep project compatibility, local assets and gated capabilities. Connector handles FCP7 interchange. | `rust/engine/crates/{octavius-format,octavius-vcs,octavius-clipping,octavius-audio-lab-core}`, `apps/desktop/src-tauri/src/state/core.rs` VCS_ENABLED, `connector/src` |
| Browser and AI | Tauri hosts the editor in WebView2 on Windows. BrowserHost launches a separate Chromium runtime, controls it via CDP and hosts its window. Agent orchestration is in UI, native gateway handles provider traffic. | Chromium serves interactive browsing/research and has independent process/profile lifecycle. It is demand-created via browser host, with UI-thread window work. | `apps/desktop/src-tauri/src/browser/{host/facade,chromium_host/process,dispatch}.rs`, `apps/desktop/src-tauri/src/ai`, `apps/editor-ui/src/features/editor/ai`, `apps/desktop/src-tauri/tauri.conf.json` |

## Edit to preview

1. Pointer movement enters timeline drag/trim handlers. The drag session computes snapping and updates the local projection on animation frames. On commit, native commands are sent in a batch, and failures request cancellation and hydration.
2. Tauri dispatch validates and locks the store, applies the reducer, captures changed slices and revision, then releases the lock. Render-relevant slices call `note_preview_content_edit`. View-only changes avoid a render rebuild. Native emits `octavius://project-changed` when revision changes.
3. The revision mirror ignores older revisions, forwards slices and refreshes history. No debounce is present on this listener. The audio revision is separate from content revision in the current working tree.
4. Snapshot rebuilding obtains project state and resolves providers and fonts. Render worker uses immutable snapshots, including stale-while-revalidate. Frame cache identity and generation/revision checks protect reuse and publication.
5. The playback clock publishes a desired frame. Render worker calls `render_frame_fast`. Ring and delivery coalesce frames. ORPV carries identity and RGBA8 pixels through Tauri. The canvas validates, coalesces and uploads to WebGPU or WebGL2. Fetch/ack accounting bounds outstanding payloads. Native surface is opt-in and falls back on failure.
6. A paused seek can use a separately scheduled still path. A persistent preview reader may supply a validated cached frame. These paths have different lifecycle and latency contracts.

## Audio path

Session creation resolves project media and prepares clip windows outside the device callback. The render worker mixes prepared audio and runs racks. Cpal drains a ring. Transport uses readiness gates, seek and transition tokens. Audio clock samples can trim video or trigger reseek. Current working-tree changes distinguish structural audio revisions from live parameters, and add structural edit handling and waveform windows. Verify both structural replacement and parameter delivery under concurrent seeks before relying on the behavior. Waveform analysis must remain independent of the output callback.

## Concurrency and limits

There is no single general-purpose execution scheduler. The clock, preview render and delivery workers, still scheduler, snapshot rebuilder, cache bake/reader, audio preparation and render workers, import/extraction lanes and export worker each govern a different scope. Resource pressure shares signals, not all scheduling decisions. `AppState` coordinates many mutex-protected owners. Treat lock order and callback reentrancy as explicit constraints.

OAMR currently enumerates 14 tracked categories in `SubsystemMemory`, with explicit registered or exempt policies. Defaults are 512/768 MiB soft/hard tracked ceilings. The hard ceiling scales to physical RAM/10, bounded by the default and 2 GiB. System pressure uses available physical memory and commit headroom, with rise/fall dwell of 2/4 samples. This does not cap total process RAM or GPU VRAM. Inspect per-call-site admission handling, including `let _ =` for essential ring publication.

## Scope of evidence

The previous reconstruction provides broad inventory for auxiliary panels, jobs, build tooling and integrations. Its counts and measured numbers can drift. The current source already differs in pressure accounting and audio revision handling. No end-to-end latency or hardware utilization is inferred from static code.

## V2 execution detail

### Interactive editing and authority

Pointer events enter timeline drag or trim handlers. Snapping, linked selection and local projection run on animation frames. Gesture finalization sends ordered commands through the native batch bridge, with cancellation and hydration on failure. Other controls use the dispatch facade. Native Store reduction and history remain authoritative in desktop mode. Browser-only mode retains its local owner. A revision event reaches the UI mirror, which also refreshes history. The audio watermark is separate.

Keyframe controls use `use-keyframe-store.ts::syncToEngine` and `mirrorKeyframeOp`. Effect drags use `effect-param-coalescer.ts` and `effect-drag.ts` to retain the latest value per parameter and flush on frame or commit. The separate audio parameter bridge has sequence fencing and bounded in-flight work. Native dispatch classifies changed slices and audio structure. Render-relevant changes invalidate the preview snapshot and frame identity. A rebuild projects project state and resolves providers and fonts. Evaluation samples keyframes, effects and text at frame time. Text and caption controls edit project clips, while caption import maps source times to timeline times. Offline transcription remains a separate job.

```mermaid
flowchart TD
  P[Pointer and keyboard] --> G[Timeline drafts and control coalescers]
  G --> F[Dispatch facade and ordered gesture batch]
  F --> S[Native Store and history]
  S --> E[Revision event and UI mirror]
  S --> C[Changed slices and audio structure classification]
  C --> V[Snapshot invalidation and frame fences]
  V --> B[Snapshot rebuilder]
  B --> R[Preview evaluation and render]
  R --> D[Ring and delivery]
  D --> U[ORPV canvas]
  C --> Q[Audio revision mirror and driver]
  Q --> A[Session command or live parameter sync]
  A --> W[Audio render worker]
  W --> O[Device callback]
  O -. clock samples .-> T[Transport and playback clock]
  T --> R
```

### Actual audio decoding

Playback resolves original or selected media paths in `commands/audio.rs::octavius_audio_session_create`. `audio_session.rs::prepare_audio_window` and `render_clip` prepare/mix PCM off the device callback. Eligible static-rate long clips use bounded windows with padding; other cases can fall back to whole-clip preparation. The mixer `AudioMixer::prepare_dry_clip` calls `decode_audio_range` in `rust/export/crates/audio/src/lib.rs`. Symphonia is attempted in-process, with FFmpeg fallback through `ner_decoder::decode_audio_range_via_ffmpeg`. Whole-file decoding has a separate `decode_audio_file` path and decoded-audio cache. The streaming `SourceReader::open` path likewise tries Symphonia then an FFmpeg pipe. The fallback transports float PCM over stdout, not a required on-disk WAV. Track selection can read embedded audio directly from a video container. Codec and seek behavior depend on the backend.

| WAV use | Owner and condition |
|---|---|
| Explicit extraction | `commands/media.rs::octavius_extract_audio` writes a named audio WAV when extraction is requested. It is not a prerequisite for normal playback. |
| Caption transcription | `commands/captions.rs` creates a temporary `audio.wav` for the caption pipeline and cleans its scratch directory. |
| Waveform compatibility | `commands/audio.rs::octavius_audio_waveform_bytes` reads stored media or encodes a bounded PCM16 WAV in memory for the legacy byte response. Peak-window commands return envelopes. |
| Export | `runtime/src/pipeline.rs::run_export_job` prepares audio for muxing; inspect its temporary audio output and mux conditions when qualifying the export profile. This is separate from playback decoding. |

The source establishes available paths, including a test for embedded video audio in `rust/export/crates/audio/tests/audio_mixer_test.rs`. It does not establish which decoder a particular codec used in a running session. Capture backend selection and file creation during qualification.

## Cache ownership and dependency map

| Owner and implementation | Identity and retained data | Invalidation and dependency |
|---|---|---|
| UI timeline projection and geometry, timeline handlers | Local draft, clip IDs and geometry | Pointer and zoom change display geometry. Commit reconciles native identity. Drafts do not establish pixel validity. |
| Evaluation `index_for` and `TimelineIntervalIndex` | Snapshot revision and occupied intervals | Clip placement, trim, visibility and time mapping require a new index identity. Release trusts revision, debug checks structural signature. |
| Preview snapshot and fast plan, `preview_pipeline/snapshot.rs` and `render.rs` | Project projection, providers, fonts, snapshot revision and raster size | Content edits invalidate snapshot/plan; stale rebuilding can continue temporarily. Plan validity follows snapshot and raster identity. |
| Preview media `media_providers/cache.rs` | Source identity and physical cursor routes | Source/proxy changes reopen routes. Seek and overlap require compatible cursor positions. Timeline movement alone need not invalidate decoded source pixels. |
| Decoder and audio caches, `decoder/src` and `audio/src/lib.rs` | Backend-local frames or PCM, source identity and decode parameters | Changed source, stream, range or decode settings invalidate reuse. Separate cursor lifetimes protect concurrent consumers. |
| Audio session and waveform owner | Session clip windows/PCM and rack state; waveform LRU keyed by asset metadata and resolution/window | Structural audio revisions replace session state; live parameters update separately. Waveform cache invalidates on media identity, independent of playback. |
| Live frame cache, ring and transport | Content revision, frame index, raster and presentation generation | Content edits fence pixels, seeks fence requests. Reject stale publication. Ring and ORPV hold bounded delivery references. |
| Persistent preview `octavius-preview-cache` | Canonical dependency content key, profile and chunk | Relevant content or profile changes invalidate affected artifacts. Reader revalidates and stamps current presentation identity. |
| GPU executor and canvas | Texture/pool allocation properties, submission lifetime, upload mailbox | Reuse allocations only after safe completion. Pixel content validity follows frame identity. Device loss and format/size changes invalidate resources. |

A move changes old and new occupancy, overlapping transitions and compositing order. Trim and time remapping also change source-time mapping. Track, keyframe, effect and text edits affect evaluated dependencies over their influence ranges. Expand through linked clips, transitions, adjustment layers, audio routing and global effects. If expansion is uncertain, invalidate conservatively. Decode reuse depends on source coordinates and decode settings, while pixel and artifact reuse depends on the evaluated composition. GPU allocation reuse never authorizes reuse of stale pixels.



### Execution planes in the current system

The editing control plane is the UI draft, command bridge and authoritative Store. Runtime coordination is distributed across transport, preview scheduling, snapshot rebuilding, session installation and job lifecycle owners. Specialized execution is performed by media decoders, evaluation and rendering, audio workers, GPU execution and export. OAMR provides pressure and admission policy to participating owners. Its synchronous admission can trigger reclamation, so it is unsuitable for deadline-critical execution.

### Cache inventory and present limits

| Cache or working set | Owner and consumers | Budget, reuse and eviction |
|---|---|---|
| Timeline interval index | `rust/export/crates/evaluation/src/lib.rs::index_for` and `interval_index.rs`, evaluation | Revision-bound lookup. Retained index is replaced on revision change. No independent byte budget established in this review. |
| Effect graph and parameter state | `rust/export/crates/renderer/src/pipeline.rs::RenderPipeline::graph_for` and preview fast plan in `preview_pipeline/render.rs`, render executor | Graph and fast-plan reuse follow implementation-specific identities. No general cross-frame effect-result cache or independent byte limit established. Trace rebuilds before expanding reuse. |
| Text layout and raster | Evaluation text IR and word resolution, renderer font and text backends | Font stores can be reused across snapshot construction. Shaping and raster cache hit rates and bounds are unverified. Backend and feature dependent. |
| Video decode and cursors | `apps/desktop/src-tauri/src/media_providers/cache.rs`, decoder providers, export provider map | Clip routes and backend-local state reuse compatible source positions. Separate export cursors. Owner-specific bounds and backend eviction require instrumentation. |
| PCM decode | `rust/export/crates/audio/src/lib.rs::DecodedAudioCache`, mixer | 128 MiB retained-byte LRU, reduced targets under pressure. Source path and file metadata identify data. Whole-file cache and range decoding have different lifetimes. |
| Audio session | `rust/engine/crates/octavius-playback/src/audio_session.rs`, preparation and refill | Session windows and clip cache serve playback. Default window budget is 96 MiB for eligible clips. Whole-clip fallbacks and ring storage require separate accounting. Release on session retirement. |
| Waveform | `apps/desktop/src-tauri/src/commands/audio.rs::WaveformCache`, timeline | Byte-budgeted LRU with a machine-dependent budget. Asset metadata and resolution identify envelopes. Window requests can reuse fine full-asset peaks. |
| Preview and delivery | `apps/desktop/src-tauri/src/preview_pipeline/ring.rs`, `frame_stream.rs`, canvas | Ring capacity capped at eight, with revision/generation fencing. Transport tracks outstanding bytes and uses pressure policy. Canvas retains latest useful frame. Release on replacement or acknowledgement. |
| GPU resources | `rust/export/crates/gpu/src/executor/core.rs`, executor | Size-bucket texture pools with pressure-adjusted budget and count limits. Reuse after safe completion. Allocation shape and valid rendered content have separate identities. Readback ring has its own lifecycle. |
| Persistent artifacts | `rust/engine/crates/octavius-preview-cache/src/store.rs::CachePolicy`, bake and reader | Disk byte policy, eviction before insertion and canonical dependency keys. Reader validates profile and content before publication. |


### Text update connection

`panels/components/text-section.tsx` retokenizes edited caption text with `retokenizeCaptionText` and sends text, words and line breaks through property updates. `panels/subtitle-edit-panel.tsx::updateProp` and `dispatchToAll` build patches using `updateDetails`, with a separate transform path. The Text properties panel directs caption editing to the Subtitle tab. This update can change word timing and layout as well as visible text. Preserve these relationships when coalescing edits.


### Discrete timeline operations

The razor path in timeline/timeline-clip-interactions.ts dispatches splitClip. timeline/timeline-ripple-actions.ts plans ripple deletion and dispatches rippleDelete. timeline/timeline-overwrite.ts plans affected neighbors and linked clips for a drop. timeline/source-insert.ts handles insertion and downstream shifts. These operations enter the same native authority through the command bridge, but their affected ranges differ. A ripple can shift all downstream clips, while a split changes identity and boundary behavior. The proposed Timeline Runtime expands each command according to its semantics and falls back to a full rebuild when coverage is uncertain.

## V2.1 audio analysis and playback detail

### Current waveform path

1. `apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx` requests source-time tiles through `bridge/native-waveform-client.ts` in the native shell. The browser fallback uses a separate media-utils path. `waveform-envelope.ts::sampleWaveformTiles` maps the source trim window to display columns, including reverse, using absolute amplitude. Fixed 10-second tiles support reuse across split and trim.
2. `apps/desktop/src-tauri/src/commands/audio.rs::octavius_audio_waveform_peaks` resolves the source and uses canonical path, size and modification time with window and resolution identity. `WaveformCache` owns a byte-bounded in-memory LRU. A miss launches a blocking worker and generation-based cancellation checks for the same window. Different windows can run independently.
3. `rust/export/crates/audio/src/analysis/mod.rs::decode_range_to_waveform` calls `AudioMixer::decode_audio_range` in bounded chunks of up to 32 seconds. It accounts for the decoder's actual start, drops leading overlap and folds interleaved samples into peaks. `waveform_level_interleaved` currently combines channels into one min/max envelope. This does not preserve separate left/right peaks.
4. The shell caches a fine level at 256 buckets per second and uses `slice_and_merge` to serve requested resolution. Bucket boundaries can overlap the fine buckets when slicing. `octavius_audio_waveform_prepare` optionally fills a whole-asset fine envelope if it fits the memory budget. The current precompute has no cancellation predicate beyond `|| false`. The source includes a pyramid helper, but this path retains a fine level and merges on demand. Persistent peak storage has not been established.
5. The UI samples the returned source tiles into columns. Fixed source coordinates and absolute amplitude avoid split-dependent rescaling. Validate source mapping, channel handling, partial buckets and zoom behavior with independent fixtures.

```mermaid
flowchart LR
 UI[Timeline viewport] --> C[Native waveform client]
 C --> W[Waveform peaks command]
 W --> L[Memory LRU]
 W --> D[Decode range on miss]
 D --> A[Interleaved peak analysis]
 A --> L
 L --> M[Merge fine buckets]
 M --> C
 C --> R[Source to timeline mapping and draw]
 P[Optional whole asset preparation] --> D
```

### Decoder and PCM ownership

The in-process path probes and demultiplexes the container with Symphonia, selects an audio track and returns PCM with source timing. On failure, the range decoder invokes `ner_decoder::decode_audio_range_via_ffmpeg`. FFmpeg seeks and emits raw float PCM to stdout. Its current command uses FFmpeg stream selection, which must be compared with the Symphonia selected track for multistream inputs. No failing source was decoded during this review, so the active backend and cause of the reported waveform issue remain unknown.

The process-global decoded-audio LRU has a 128 MiB retained-byte budget. Range reads do not imply a whole-file cache hit. The session retains clip-local dry and rendered PCM for live processing. Eligible long static rate-1 clips use 5-second windows with 250 ms padding and a default 96 MiB retained-window budget. Short clips and clips disqualified by rate, keyframes or range effects use whole-clip preparation. Whole-clip slots, temporary decode buffers, resampling and mixing scratch, and the device ring are outside that window budget. The 96 MiB and 128 MiB budgets cover different owners and cannot be combined into a total memory ceiling.

The callback advances `consumed_source_x256` using consumed output frames and playback rate. `playback_clock.rs` samples audio position against the monotonic video anchor, trims the anchor for trusted small drift and can reseek or recover for larger or missing samples. The master flag is cleared when a sample is not valid. Callback consumption is not a hardware presentation timestamp. Device latency and loopback require separate measurement.

