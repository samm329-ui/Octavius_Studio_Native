# Octavius Studio frontend/backend connection assessment

## Scope and evidence

This document consolidates the connection inventory and suitability assessment from the investigation. It covers the React/TypeScript editor, the Tauri desktop shell, Rust handlers, native media processing and the alternative frontend transports identified in source.

The assessment is static. No running-session timings, physical audio/display measurements, builds, benchmarks, downloads or test suites were used to establish these findings. A registered handler or a TypeScript client is evidence of source-level wiring, not proof that a user can reach it or that the operation succeeds end to end. Individual effect algorithms and every possible command payload were not independently qualified.

## Executive summary

Tauri command IPC is the main desktop control path. Native events carry notifications, raw binary channels carry preview pixels, the asset protocol serves permitted local files, and native audio processing keeps continuous samples outside the WebView. Separate WebSocket, HTTP and browser-worker paths also exist.

The transport choices generally fit their workloads. The strongest source-level concerns involve export completion subscriptions, clipping job admission and cleanup, caption progress correlation, and audio control success when no session exists. Preview delivery, resource retention and synchronization still require runtime qualification.

### Classification

| Code | Meaning |
|---|---|
| C | Correct and appropriate for the inspected communication contract |
| E | Correct but potentially inefficient |
| L | Functionally plausible with lifecycle risks |
| I | Incorrect implementation or completion semantics |
| M | Incomplete implementation |
| U | Unavailable under specified configuration conditions |
| R | Cannot be established by static inspection |

Speed descriptions below concern expected transfer overhead and workload shape. They are not measured latency or throughput figures. Native processing, queue waiting and transport time are separate costs.

## 1. Transport inventory

| Mechanism | Producer and receiver | Rules and suitability |
|---|---|---|
| Tauri command IPC | TypeScript `invokeNative` to Rust command, result to a Promise | Structured request/response. Suitable for small controls and bounded results. Native handlers deserialize and validate according to their own contracts. C/L |
| Tauri events | Rust `app.emit` to registered JS callback | Push notifications. The event bridge registers asynchronously, unwraps `payload` and unregisters on disposal. Delivery is not a durable job record. C/L |
| Tauri binary channel | Rust `FrameStream` to WebView callback | Raw ORPV header and RGBA pixels. Context, generation, revision and sequence fence frames. In-flight byte accounting and fetched/upload acknowledgements limit pressure. E/L |
| Native GPU surface | Rust renderer to native presenter and HWND | Bounds/visibility/attachment commands coordinate the native surface with the UI. Active presentation can bypass the WebView readback path. Configuration and successful presenter initialization matter. L/R |
| Asset protocol | Native file path converted to asset URL, consumed by WebView | File access is subject to Tauri asset scope and CSP. URL conversion alone does not prove access. C/U |
| Base64 IPC | JS blob or Rust image/audio bytes encoded into strings | Additional encoding, decoding, allocation and expansion. Useful for occasional data; expensive for large repeated payloads. E |
| Local WebSocket | WebView to separate loopback runtime | Connection and protocol handshake precede job messages. Requires a listening compatible runtime and a permitted origin. L/U |
| HTTP fetch | Frontend to a matching HTTP handler | Requires a server implementing the requested route. A relative URL alone does not establish desktop availability. L/U/M |
| Worker messaging | UI to browser worker via `postMessage` | Transferable ImageBitmaps and result buffers can move ownership across the worker boundary. This is frontend-local. C/L |

## 2. Connection lifecycle and suitability matrix

### 2.1 Program preview and source monitor

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Program attach | JS registers callback and invokes `octavius_preview_attach_stream` with a channel ID. Rust installs the channel and returns context, generation, revision and timebase. A still render is spawned after attachment. | C/L |
| Source attach | `octavius_source_attach_stream` installs a separate source stream and context. Source controls include open, play, pause, seek, step and close. | C/L |
| Frame delivery | Rust admits a frame against the byte budget, allocates a message, writes the ORPV header, copies pixels and sends `InvokeResponseBody::Raw`. JS parses and checks frame identity. | E |
| Canvas presentation | The frontend offers admitted frames to a latest-wins mailbox, rechecks authority on delivery and uploads using WebGPU or WebGL2. Older pending frames can be superseded. | C/L |
| Fetched acknowledgement | JS invokes the matching `*_fetched` command with context ID and sequence after parsing. Rust releases accounting through that sequence for the current context. The frontend suppresses invocation failures. | L |
| Upload acknowledgement | After upload submission, JS invokes `*_ack`. Program acknowledgement checks the native presentation domain and sidecar state. A successful upload call is not proof of physical display. | L |
| Detach | Context-aware detach prevents an older mount from detaching a newer attachment when a context ID is supplied. JS clears the mailbox, callbacks and renderer on unmount. | C/L |
| Readback and stills | `octavius_preview_readback` returns base64 RGBA; `octavius_render_frame` returns base64 PNG. These are request/response paths with encoding costs. | E |
| Native surface | UI sends attach, bounds and visibility updates. Rust creates the HWND and presenter when enabled and available. Recovery and WebView fallback depend on runtime state. | L/R |
| Scopes | `octavius_compute_scopes` requests native image analysis and returns scope data. Processing cost can exceed command transfer cost. | C/E |
| Preview render jobs | `octavius_preview_render_*` controls generation, status, cancellation and clearing. Job completion and cache ownership remain separate from request acceptance. | L |

The frame path is native decode and evaluation, GPU composition, frame stream, raw channel, JS validation, latest-frame mailbox, GPU upload, acknowledgement and cleanup. The source stream has its own attachment and acknowledgement state.

The ORPV v2 header is 72 bytes and includes magic/version, dimensions, flags, context kind, context ID, generation, revision, sequence, timestamp and frame index. `parseFrame` checks the header, dimensions and available pixel bytes. Version 1 is parsed for diagnostics and is not painted by the shown handler.

`FrameStream` uses a 64 MiB soft in-flight accounting limit, 256 MiB hard accounting limit, 64 MiB cumulative forgiveness budget and a 500 ms age threshold. These limits govern this accounting layer. They do not bound all GPU textures, readback buffers, channel storage or application memory. A failed channel send detaches the stream; allocation failure returns `NotAttached` after recording pressure, which can obscure the distinction in outcome reporting.

Raw pixel payload examples are calculated, not measured.

| Resolution | RGBA8 per frame | 30 frames/s | 60 frames/s |
|---|---:|---:|---:|
| 1280 × 720 | 3.69 MB | 111 MB/s | 221 MB/s |
| 1920 × 1080 | 8.29 MB | 249 MB/s | 498 MB/s |
| 3840 × 2160 | 33.18 MB | 995 MB/s | 1,991 MB/s |

Native surface configuration defaults to enabled in `enabled_for` when `OCTAVIUS_NATIVE_PREVIEW_SURFACE` is unset. Values `0`, `false`, `off` and `no` disable it. Actual activation requires successful attachment, geometry and presenter initialization. The render loop checks `active_for` when choosing readback, and delivery can call `present`.

Source evidence

- [FrameStream](../../apps/desktop/src-tauri/src/frame_stream.rs#L197) — attachment 197–258, accounting 279–451, send 518–605.
- [Program stream commands](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L29) — 29–92, 100–212.
- [Source stream commands](../../apps/desktop/src-tauri/src/commands/source_stream.rs#L70) — 70–145.
- [Source monitor commands](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L29) — open, transport, seek and close through line 411.
- [Preview canvas](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L154) — parse 154–194, upload 343–462, receive/attach 466–538, cleanup 590–614.
- [GPU blit](../../apps/editor-ui/src/features/editor/player/preview-blit-renderers.ts#L192) — WebGPU writes/submission and WebGL upload at 505–512.
- [Readback handlers](../../apps/desktop/src-tauri/src/commands/preview.rs#L630) and [client](../../apps/editor-ui/src/features/editor/bridge/native-readback-client.ts#L164).
- [Surface configuration and attachment](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L27), [UI host](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L102), [render selection](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L138), [delivery](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L437).

### 2.2 Editing commands and mailbox

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Local editing | The facade snapshots a command and dispatches locally for immediate UI feedback. UI-only commands stop before native IPC. | C |
| Native dispatch | The content router sends `octavius_dispatch` or `octavius_dispatch_fenced`. Rust validates settings and deserializes `EditorCommand`. | C/L |
| Fenced transaction | Transaction ID and expected epoch/revision accompany the command. Rust returns a receipt and fence. Uncertain outcomes can trigger status lookup and envelope resynchronization. | C/L |
| Mailbox | Critical, normal and keyed interactive operations are scheduled with dependency and barrier checks. The drain awaits each selected operation. | E |
| Gesture updates | Same-key pending interactive updates can be superseded. Frame-aligned scheduling reduces redundant parameter updates. | C |
| Undo/redo and batches | Native history operations and batch begin/end/cancel use ordering and critical queue capacity. | C/L |
| Snap and track selection | Native `octavius_snap_*` and `octavius_track_forward_selection` exchange compact selection or snapping data. | C |
| Clipboard and effects | `octavius_clipboard_*` and `octavius_effect_*` operate on native clipboard/effect state. Target identity matters across project switches. | L |
| Keyframes, masks and shapes | Structured native commands add, update, move or remove editing objects. Payload cost depends on geometry and automation size. | C/L |

The command route is UI interaction, local projection, routing eligibility, transaction creation, mailbox, Tauri invocation, Rust validation and mutation, receipt, then reconciliation when needed. The mailbox defaults to 256 interactive slots, 512 normal commands and 128 critical commands. It rejects saturation, coalesces matching interactive keys and discards stale context-epoch work. Critical operations and conflicting scopes constrain overtaking.

Sequential draining can cause head-of-line waiting. Its ordering rules serve real dependencies; source inspection cannot show how much serialization is unnecessary in a particular workload. A command timeout races the original Promise and does not cancel Rust work. The default bound is 60 seconds, with per-call overrides and a non-positive value disabling the bound.

Source evidence

- [Dispatch facade](../../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts#L250) — 250–380.
- [Content router](../../apps/editor-ui/src/features/editor/bridge/native-content-driver.ts#L414) — 414–485, fenced dispatch 501–606, batch and control routes through 790.
- [Command mailbox](../../apps/editor-ui/src/features/editor/bridge/command-mailbox.ts#L85) — 85–403, frame scheduler 403–455.
- [Native invoke](../../apps/editor-ui/src/features/editor/bridge/native-invoke.ts#L55) — 55–104.
- [Rust dispatch](../../apps/desktop/src-tauri/src/commands/dispatch.rs#L164) — 164–224, fenced validation 920–963.
- [Error envelope](../../apps/desktop/src-tauri/src/error_envelope.rs#L7), [snapping](../../apps/desktop/src-tauri/src/commands/snap.rs#L96), [track forwarding](../../apps/desktop/src-tauri/src/commands/track_forward.rs#L21).

### 2.3 Project state, persistence and version control

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Project read/envelope | Native project JSON and revision/epoch fence are returned to the UI. Full snapshots can be large. | E |
| Revision event | `octavius://project-changed` carries revision, changed slices and audio revision. The mirror ignores non-advancing revisions. | C/L |
| Hydration | `LOAD_PROJECT` updates the local store, clears local history, hydrates keyframes, synchronizes clock state and marks audio stale. History refresh and matte staging follow. | L |
| Project switching | The switch generation and barrier block guarded outgoing-project commands. Persistence operations use the shared mailbox for ordering. | C/L |
| Save/load/new | Native persistence commands perform disk and project lifecycle work. Timeout recovery depends on the operation. | L |
| Projection transactions | Tracks target, generation, draft revision and accepted receipt. Reconciliation waits for active transactions and rejects stale generations. | C/L |
| VCS | Native commands support versions, branches, restore, recovery and history; `vcs-changed` triggers refresh. | L |
| Historical preview | VCS preview begin/frame/end and separate preview authority guard live editing. | L |

Rust owns authoritative project state in the native-authority path. The UI maintains an optimistic projection. Project replacement changes the epoch, increments the revision and clears history, clipboards, receipts and approvals. The revision counter advances across replacement in the inspected store implementation.

Source evidence

- [Persistence client](../../apps/editor-ui/src/features/editor/bridge/native-persistence-client.ts#L182) — 182–235.
- [Switch barrier](../../apps/editor-ui/src/features/editor/bridge/project-switch.ts#L39) — 39–60.
- [Revision mirror](../../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts#L155) — 155–181.
- [Project event producer](../../apps/desktop/src-tauri/src/models.rs#L214) — 214–245.
- [Native store replacement](../../rust/engine/crates/octavius-app/src/dispatch.rs#L710) — 710–761.
- [Hydration](../../apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts#L43) — 43–79, decline reconciliation 116–137.
- [Projection transactions](../../apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts#L42) — 42–135.
- [Project handlers](../../apps/desktop/src-tauri/src/commands/project.rs#L281), [VCS client](../../apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts#L255), [VCS handlers](../../apps/desktop/src-tauri/src/commands/vcs.rs#L131).

### 2.4 Playback and audio

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Transport controls | Play, pause, stop, seek, frame step, rate and loop use native commands and transport results. Seek completion alone does not prove a frame is displayed. | C/L |
| Playback notifications | Native clock emits `playback-tick`, `playback-anchor` and `playback-ended`. UI listeners update transport state. | C/L |
| Source monitor controls | Separate source session ID and native source open/play/pause/seek/step/close commands. | L |
| Audio session create | Rust resolves media, prepares on a blocking worker and checks session epoch, project ID and audio revision before installation. Current transport/preroll determines the starting cursor. | C/L |
| Audio play/pause/seek | Native session commands use a transport gate. Play and seek can return `Ok(())` when the session slot is empty. | I |
| Audio follow-transport | The frontend avoids separately issuing play/pause/seek when native transport drives audio. Session preparation uses bounded retries and cooldown. | C/L |
| Volume, pan, effects, keyframes | Small native parameter commands update the session; frontend scheduling coalesces interactive updates. Reprocessing may be expensive. | C/E |
| Audio status and device | Session stats report readiness, buffering and underruns. Device commands list/select output devices. | C/L |
| Waveforms | Peak requests return reduced data. WAV-byte requests encode base64 for the frontend. Preparation and caches are native. | C/E |
| Analysis and audio lab | Native commands request analysis or processing/application results. Workload depends on source length and options. | E/L |
| Session disposal | Native epoch advances and the session is removed/disposed. | C |

Audio control sends intent and parameters. Native processing and the output device carry the continuous audio samples. Device output, buffer readiness and audio/video synchronization remain unverified.

Source evidence

- [Playback commands](../../apps/desktop/src-tauri/src/commands/playback.rs#L150) — 150–300; [clock events](../../apps/desktop/src-tauri/src/playback_clock.rs#L723) — 723–790.
- [Audio driver](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts#L100) — 100–160, 221–312; [transport client](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L324) — 324–550.
- [Session creation](../../apps/desktop/src-tauri/src/commands/audio.rs#L271) — 271–370; controls 421–485; disposal 784–795.
- [Native transport coordination](../../apps/desktop/src-tauri/src/state/transport.rs#L126), [parameter sync](../../apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts#L94) — 94–400.
- [Waveform client](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L119) — 119–160; [waveform encoding](../../apps/desktop/src-tauri/src/commands/audio.rs#L1298) — 1298–1344.
- [Analysis client](../../apps/editor-ui/src/features/editor/bridge/native-audio-analysis-client.ts#L176), [audio lab client](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L96), [lab handlers](../../apps/desktop/src-tauri/src/commands/audio_lab.rs#L211), [output selection](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L9).

### 2.5 Media import and file access

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Pick/import/probe | Native dialog returns a path or cancellation. Rust probes/imports the file and returns metadata. | C/L |
| Relink | Native preparation receives a replacement path and expected project epoch. | L |
| Extract audio | Native processing returns an imported audio asset. Cancellation and processing time depend on the operation. | L |
| Blob ingestion | Start returns an upload ID. JS slices 1 MiB chunks, base64-encodes and awaits each append. Rust decodes, checks the ID and total size, and writes to staging. | E |
| Finish/abort | Finish finalizes and imports on a blocking worker. Abort removes the staging entry and attempts file deletion. | L |
| Asset URL | `nativeFileUrl` uses injected conversion when available and otherwise constructs a platform-specific URL. Tauri scope restricts file access. | C/U |

The blob client rejects more than 2 GiB. The native chunk path checks the accumulated limit and rejects invalid base64 and unknown IDs. On frontend failure the client attempts abort. A finish already executing can outlive a frontend timeout, so the caller may not know whether registration occurred. Abort file deletion errors are ignored.

Source evidence

- [Media client](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L153) — 153–215.
- [Blob client](../../apps/editor-ui/src/features/editor/bridge/native-ingest.ts#L26) — 26–109.
- [Media handlers](../../apps/desktop/src-tauri/src/commands/media.rs#L646) — import/relink/cancel 646–790; staging 827–904; finish 909–1007.
- [Asset URL conversion](../../apps/editor-ui/src/features/editor/bridge/native-asset-url.ts#L67) — 67–103; [desktop scope and CSP](../../apps/desktop/src-tauri/tauri.conf.json#L22) — 22–35.

### 2.6 Export and alternative runtime

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Submit | `octavius_export_start` receives format, dimensions, rational frame rate and work-area bounds. Rust validates settings and freezes a project snapshot. | C/L |
| Progress | Rust emits job-tagged progress; frontend filters by job ID. Progress is informational. | C |
| Completion | Frontend awaits the start response before registering `export-done`. The worker may emit before registration finishes. | I |
| Status and cancellation | Native status is available. Cancel requests signal the job and its cancellation token. Cancellation is cooperative and acceptance does not mean work has stopped. | L |
| Save and cleanup | Native save copies a generated artifact. The worker removes request/token entries and records terminal state. | L |
| Legacy WebSocket | Export and interchange clients connect to a loopback runtime, perform a handshake and exchange job/progress messages. | U/L |
| Local HTTP runtime endpoints | Legacy export/import clients also use HTTP for runtime operations such as checking or importing assets. A separately running compatible runtime is required. | U/L |

The desktop export selector defaults to `tauri-ipc`, with a local-storage override `octavius.exportBackend`. The legacy default URL uses `127.0.0.1:9876`. The detection path has a 2-second connect timeout and 5-second handshake timeout. The shown desktop CSP does not explicitly allow `ws://127.0.0.1:9876`; an applicable origin/policy would need to permit it. Availability of the separate server was not tested.

Source evidence

- [Tauri export adapter](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L104) — 104–219.
- [Native export](../../apps/desktop/src-tauri/src/commands/export.rs#L879) — start 879–925, snapshot/queue 1139–1199, worker 1204–1466, cancel/status/save 1480–1526.
- [Export watchdog](../../apps/desktop/src-tauri/src/commands/export_watchdog.rs#L77).
- [Runtime selector and probe](../../apps/editor-ui/src/features/editor/hooks/use-native-runtime.ts#L57) — 57–172, export routing after 172; [URL constants](../../apps/editor-ui/src/features/editor/render/shared/protocol.ts#L167).
- [Legacy export](../../apps/editor-ui/src/features/editor/render/native-export-adapter/part_02.ts#L150), [interchange client](../../apps/editor-ui/src/features/editor/interchange/runtime-client.ts#L142), [runtime server](../../rust/export/crates/runtime/src/server.rs#L22).

### 2.7 Captions, clipping, masks and AI

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Caption model status/import/download | Native commands exchange profile, role and job IDs. Model events report progress; cancellation signals the matching token. | C/L |
| Caption generation | Native worker extracts audio, runs the pipeline, validates layers and returns a result. Generation disables the generic IPC timeout. Token/temp-file guards clean up. | C/L |
| Caption progress | Broadcast payload has stage, percent and phase without job ID. UI applies every event to its progress display. | I |
| Caption placement | UI maps source times through clip trim/speed to timeline positions. Project changes during work require careful identity handling. | L |
| Clipping | Start validates source, duration and mapping, registers a job/token and launches a worker. Progress/done events and status/results commands serve the UI. | I/L |
| Clip cancel/import | Cancellation sets an atomic flag checked by the worker. Import applies selected results to native state. | L |
| Mask segmentation/refinement | Native commands accept structured inputs and return processed mask data. Processing and image payload size may dominate. | E/L |
| Mask tracking | Request ID, cancellation flag, progress events and final result. Supersession and owner-checked cleanup guard overlapping requests. | C/L |
| Matte staging | Begin/append/finish/abort and preview sync transfer and stage matte data. Cleanup and project identity span multiple calls. | L |
| Browser rotoscope worker | UI transfers ImageBitmaps in batches; worker returns messages and transferable alpha buffers. Cancel/dispose use worker messages. This route is frontend-local. | C/L |
| AI configuration/generation | Native gateway validates requests, resolves provider/credentials and returns results. Provider latency and availability are external. | C/L |
| AI streaming | Frontend registers a channel and invokes with stream ID. Rust sends incremental events, then returns. Frontend allows a bounded quiet period for late channel events and can synthesize a terminal event. | L |
| AI cancel/discovery/test | Native commands address stream cancellation or provider queries. Send errors are discarded at the shown streaming send boundary. | L |
| Voice generation | UI fetches `/api/generate-voice`. No matching local route was found in the inspected application source. | M/U |

Source evidence

- [Caption client](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L99) — 99–168; [caption worker](../../apps/desktop/src-tauri/src/commands/captions.rs#L219) — 219–335; [progress DTO](../../apps/desktop/src-tauri/src/commands/captions_dto.rs#L39) — 39–45; [UI consumer](../../apps/editor-ui/src/features/editor/timeline/header.tsx#L248) — 248–282.
- [Clipping client](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L147) — 147–201; [handler](../../apps/desktop/src-tauri/src/commands/clipping.rs#L111) — 111–260; [worker](../../apps/desktop/src-tauri/src/commands/clipping_worker.rs#L37); [DTOs](../../apps/desktop/src-tauri/src/commands/clipping_dto.rs#L30).
- [Mask client](../../apps/editor-ui/src/features/editor/bridge/native-mask-tracking-client.ts#L101), [mask handlers](../../apps/desktop/src-tauri/src/commands/mask_intel.rs#L273) — 273–317, 339–694; [matte staging](../../apps/desktop/src-tauri/src/commands/mattes.rs#L372) — 372–425.
- [Worker client](../../apps/editor-ui/src/features/editor/rotoscope/browser/worker-client.ts#L80) — 80–94, 189, 246–263; [worker receiver](../../apps/editor-ui/src/features/editor/rotoscope/browser/rotoscope.worker.ts#L40) — 40–159.
- [AI gateway client](../../apps/editor-ui/src/features/editor/ai/gateway/gateway-client/part_02.ts#L103) — 103–185; [native stream](../../apps/desktop/src-tauri/src/ai/gateway/stream.rs#L14) — 14–47; [AI commands](../../apps/desktop/src-tauri/src/commands/ai_cmd.rs#L10).
- [Voice HTTP caller](../../apps/editor-ui/src/features/editor/menu-item/ai-voice-add.ts#L79) — 79–110.

### 2.8 Diagnostics, browser and utility routes

| Connection | Lifecycle and rules | Assessment |
|---|---|---|
| Cache | Native stats, clear, capacity, invalidation and tier queries use commands. | C |
| Preview diagnostics | Native snapshot/readback/performance commands return diagnostic state. Readbacks can be large. | C/E |
| System/resource telemetry | Native commands start/stop recording and return summaries or exports. | L |
| Timeline/media metrics | Native counter queries, recording and reset commands. Frequent calls add IPC traffic. | C/E |
| MDS events | Frontend estimates payload size, queues events, serializes batches and invokes `octavius_mds_record_events`. Queue overflow and failed batches count as dropped. | C/L |
| MDS status/clock | Clock synchronization and status requests run periodically; visible-page checks gate status polling. | C |
| Browser agent/host | Native commands control browser sessions, actions, bounds and visibility. Browser events return session state and downloads. | L |
| Browser research/media search | Native jobs search, acquire and fetch media; external network and browser lifecycle affect completion. | L |
| Web HTTP alternatives | Frontend fetches `/api/media-search`, `/api/research/download` and other paths in web-oriented callers. Desktop availability requires a matching server. | U/R |

MDS has a 1,024-event queue, 256-event batches, a 300 ms flush debounce and a 4,000 ms status poll. Failed batches are counted as dropped and trigger backoff. These are source constants, not observed traffic rates.

Source evidence

- [Cache commands](../../apps/desktop/src-tauri/src/commands/cache.rs#L34), [performance client](../../apps/editor-ui/src/features/editor/bridge/preview-perf-transport.ts#L363), [system commands](../../apps/desktop/src-tauri/src/commands/system.rs#L57).
- [MDS client](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L113) — constants 113–117, queue/flush 297–374, IPC tracking 634–664, status 850–860; [native MDS](../../apps/desktop/src-tauri/src/mds.rs).
- [Browser media handlers](../../apps/desktop/src-tauri/src/commands/browser_cmd/media.rs#L47), [browser control](../../apps/desktop/src-tauri/src/commands/browser_cmd/control.rs#L7), [web media search caller](../../apps/editor-ui/src/features/media-search/components/MediaSourcesDialog.tsx#L58), [web download caller](../../apps/editor-ui/src/features/media-search/components/MediaResultCard.tsx#L56).

## 3. Confirmed source-level defects and failure paths

These findings establish a code path or missing contract. Their frequency and impact in a running installation are unmeasured.

### 3.1 Export completion subscription race

`tryTauriExport` awaits `octavius_export_start` before installing `export-progress` and `export-done` listeners. Rust can spawn its worker before returning the job ID, and the worker emits the terminal event independently. The event bridge also installs listeners asynchronously. A sufficiently early completion or failure can precede the subscription. The adapter has no status-recovery path for a missed terminal event and can leave its Promise pending.

Evidence [adapter 139–210](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L139), [queue 1184–1199](../../apps/desktop/src-tauri/src/commands/export.rs#L1184), [terminal emit 1455–1463](../../apps/desktop/src-tauri/src/commands/export.rs#L1455), [event registration 182–204](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L182).

### 3.2 Export listener registration failure

`listenNativeEvent` returns an unsubscribe function before the native listen Promise settles. On failure it calls the optional `onError` callback. The export adapter supplies no callback and tests the returned function for truthiness. A registration failure can therefore leave the adapter waiting for an event it cannot receive.

Evidence [event bridge 154–212](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts#L154), [adapter 169–210](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L169).

### 3.3 Caption progress lacks correlation

`GenerateProgress` has no job ID. The worker broadcasts it, and the timeline consumer applies every event to the displayed progress. Separate generation jobs have IDs for cancellation, but concurrent progress cannot be attributed to its producer. Whether ordinary UI usage overlaps jobs remains unverified.

Evidence [DTO 39–45](../../apps/desktop/src-tauri/src/commands/captions_dto.rs#L39), [producer 294–301](../../apps/desktop/src-tauri/src/commands/captions.rs#L294), [consumer 251–255](../../apps/editor-ui/src/features/editor/timeline/header.tsx#L251).

### 3.4 Clipping worker launch failure leaves state behind

`octavius_clipping_start` inserts the queued job and cancellation flag before `Builder::spawn`. A spawn error returns through `map_err(...)?`; the cleanup inside the worker never runs. The abandoned queued record can block another request for the same clip.

Evidence [admission and insertion 152–167](../../apps/desktop/src-tauri/src/commands/clipping.rs#L152), [spawn and cleanup 173–234](../../apps/desktop/src-tauri/src/commands/clipping.rs#L173).

### 3.5 Clipping duplicate admission race

The duplicate check and insertion use separate lock acquisitions. Two concurrent starts can both pass the check before either inserts. The intended one-active-job-per-clip rule is therefore not atomic.

Evidence [check and insertion 152–167](../../apps/desktop/src-tauri/src/commands/clipping.rs#L152).

### 3.6 Audio success without a session

`octavius_audio_session_play` and `octavius_audio_session_seek` conditionally operate on the session slot and return `Ok(())` when it is empty. The frontend's dispatch helper treats a resolved Promise as successful dispatch. This can conceal an unapplied operation. Pause has the same no-session behavior, which can be a reasonable idempotent contract. This finding does not establish the cause of any observed audio silence.

Evidence [play 421–452](../../apps/desktop/src-tauri/src/commands/audio.rs#L421), [seek 469–484](../../apps/desktop/src-tauri/src/commands/audio.rs#L469), [frontend dispatch 248–255](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts#L248).

### 3.7 AI stream receiver loss

The native stream send closure discards `on_event.send(event)` errors. A failed send does not directly propagate to the provider loop. Whether work continues after receiver loss depends on cancellation and provider behavior. This is a confirmed missing error-propagation path with an unverified runtime consequence.

Evidence [stream handler 38–47](../../apps/desktop/src-tauri/src/ai/gateway/stream.rs#L38).

### 3.8 Voice generation endpoint

`generateAiVoiceAudio` posts to `/api/generate-voice`. No matching local route implementation was found in the inspected application source. It requires a separately supplied handler to work. The HTTP response was not tested.

Evidence [caller 79–110](../../apps/editor-ui/src/features/editor/menu-item/ai-voice-add.ts#L79).

## 4. Risks and incomplete evidence

| Risk | Source evidence | What remains unknown |
|---|---|---|
| Preview pressure | [Admission 413–451](../../apps/desktop/src-tauri/src/frame_stream.rs#L413), [send 518–605](../../apps/desktop/src-tauri/src/frame_stream.rs#L518) | Total memory across textures, readback, IPC and WebView; actual backpressure frequency. |
| Presentation semantics | [Upload 379–390](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L379), [blit 192](../../apps/editor-ui/src/features/editor/player/preview-blit-renderers.ts#L192) | GPU submission and rAF do not prove physical display. |
| Lost fetched acknowledgements | [Receive 466–496](../../apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx#L466) | Whether failures or rejected frames exhaust accounting and whether delivery recovers. |
| Queue waiting | [Drain 361–392](../../apps/editor-ui/src/features/editor/bridge/command-mailbox.ts#L361) | Actual queue depth, dependency contention and latency. |
| Timeout ambiguity | [Invoke 79–104](../../apps/editor-ui/src/features/editor/bridge/native-invoke.ts#L79) | Which native operations finish after a timeout and whether callers reconcile. |
| Project hydration | [Hydration 61–79](../../apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts#L61) | Large-project serialization time, UI stalls and peak memory. |
| Audio preparation | [Install checks 324–370](../../apps/desktop/src-tauri/src/commands/audio.rs#L324) | Device output, ready windows after cuts/seeks, underruns and A/V drift. |
| Import finish | [Finish 964–1007](../../apps/desktop/src-tauri/src/commands/media.rs#L964) | Whether a timed-out finish registers an asset after the UI reports failure. |
| Native surface | [Render selection 138](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L138), [surface host 102](../../apps/editor-ui/src/features/editor/player/native-preview-surface-host.ts#L102) | Actual activation, device loss recovery and correct mode switching. |
| Diagnostics loss | [MDS flush 346–374](../../apps/editor-ui/src/features/editor/bridge/mds-client.ts#L346) | Whether dropped events obscure incidents under overload. |

## 5. Workload suitability and priorities

Small commands, push notifications, native audio processing, path-based import, bounded binary channels, revision fences, frame coalescing and batched telemetry have a sound fit. Base64 readbacks and blob ingestion carry additional costs; their suitability depends on frequency and size. Full project snapshots and serialized mailbox operations have legitimate consistency roles and need workload evidence before performance changes are justified.

| Priority | Issue | Reason |
|---|---|---|
| P0 | Export completion subscription and listener error handling | The UI can wait indefinitely after a completed job. |
| P1 | Audio play/seek no-session success | Acknowledgement can conceal an unapplied control. |
| P1 | Clipping launch rollback and atomic admission | Failed launches can orphan jobs; concurrent starts can bypass deduplication. |
| P1 | Caption progress job identity | Concurrent progress cannot be attributed. |
| P2 | AI channel send error propagation | Receiver loss is not directly propagated. |
| P2 | Voice endpoint availability | Local caller has no matching handler in the inspected source. |
| Investigate | Preview, audio, queue and hydration resource behavior | Runtime evidence is needed before attributing latency or memory pressure. |

Priorities reflect potential user impact and source confidence. They do not establish incident frequency. No replacement of Tauri, events, WebSockets or native rendering is justified by these findings alone.

## 6. Runtime questions

### Preview and resources

1. What are production, delivery, upload and physical display rates and latencies?
2. How often are frames stale, rejected or blocked by in-flight accounting?
3. Is the native presenter active, and does switching between native and WebView presentation preserve the correct frame?
4. Does RAM/GPU memory stabilize during sustained playback, repeated seeks and project switches?
5. Does total memory accounting match operating-system observations?

### Editing and state

6. What are the queue depth, queue wait and native execution times during rapid edits?
7. How often are transactions rejected or reconciled, and does the UI ever show an unaccepted state?
8. How long does hydration take for large projects? Do all switch entry points use the guarded transition?

### Audio and jobs

9. Does physical audio start when the session reports ready, including after cuts, seeks and switches?
10. What causes underruns and A/V drift? Can the session disappear between intent and control execution?
11. How often do export completion races or listener failures occur? Does cancellation stop encoding, mixing and muxing and reclaim temporary outputs?
12. Do normal UI actions overlap caption jobs or clipping starts? Are orphaned jobs observed?
13. Does background AI work interfere with interactive playback? Are worker resources released promptly?

### Other routes

14. Is the legacy runtime listening and permitted by the actual WebView policy?
15. Which HTTP handlers are served in the packaged application?
16. Are diagnostic events dropped during the incidents under investigation?

## 7. Evidence limits

Source-level presence and registration do not prove runtime reachability. TypeScript generic types do not provide runtime validation by themselves. Rust deserialization and explicit checks vary by handler. A successful IPC response proves only the completion semantics implemented by that handler. Native GPU submission, an event emission and cancellation acceptance each require separate observation to establish the final user-visible outcome.

This assessment covers the discovered connection families and important failure paths. It does not certify every individual command variant, native algorithm or deployed configuration.

The subsequent [connection corrections](CONNECTION_CORRECTIONS.md) record implemented lifecycle changes, verification and remaining limits.
