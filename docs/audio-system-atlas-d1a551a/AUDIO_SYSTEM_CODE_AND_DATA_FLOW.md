# Octavius Studio audio system atlas

**Source baseline** `d1a551a1063434d064548e0b35a6bbc1dde548d0` on `production-readiness`  
**Inspection** 30 December 2026, 13:32 IST (UTC+05:30)  
**Scope** Desktop audio transport, preparation, decoding, DSP, device output, media extraction, analysis and export connections.  
**Method** Static source inspection and historical qualification observations supplied in this conversation. No build, test, desktop playback or hardware measurement was run for this document.

This atlas describes the checked-out source. It does not claim that every path has been exercised on a device. The working tree had no tracked changes at inspection and contained pre-existing untracked files, including the preview atlas and media fixtures. Those files were left intact. Only this documentation was added.

## Reading the diagrams

Arrows indicate data or control flow, not necessarily a thread or process boundary. Dashed arrows indicate control, diagnostics or conditional paths. A source reference identifies the implementation to inspect. Runtime status is listed separately from source behavior. Mermaid diagrams can be rendered in Markdown viewers that support Mermaid.

## 1. System map

```mermaid
flowchart TD
  UI[Editor transport and audio controls] -->|Tauri commands| TC[Desktop transport and audio commands]
  PM[Project media and project snapshot] -->|asset references and clip metadata| TC
  TL[Timeline placement and source mapping] -->|seek, edits, revision| TC
  TC --> SS[Program AudioSession]
  SS --> PW[Preparation worker]
  PW --> DP[Decoder and resampler]
  DP --> PCM[Prepared clip PCM]
  PCM --> MIX[Render worker and mixer]
  MIX --> R[Bounded PCM ring]
  R --> CB[CPAL device callback]
  CB --> OS[OS audio endpoint]
  OS --> HW[Physical output]
  CB -. source clock and stats .-> TC
  TC -. playhead, buffering and command results .-> UI
  TC -. clock and transport state .-> VP[Video preview scheduling]
  PM --> EX[Optional audio extraction]
  EX --> AS[New audio asset]
  AS --> PM
  PM --> WF[Waveform / analysis jobs]
  PM --> EXP[Offline export snapshot]
  EXP --> EM[Offline audio mix and encode]
```

The program session is the live playback owner. The source monitor has a separate session path. Waveform and analysis requests produce UI data and export produces offline output. Their use of shared decode and audio libraries does not mean they consume the live output ring.

## 2. Source map and ownership

Paths are relative to the repository root. Source names are also search anchors when line numbers move.

| Area | Source | Responsibility |
| --- | --- | --- |
| UI bridge | [native-audio-transport.ts](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts) | Typed native command client, session lifecycle, parameters, stats and taps |
| UI ownership | [audio-session-owner.ts](../../apps/editor-ui/src/features/editor/bridge/audio-session-owner.ts) and [native-audio-driver.ts](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts) | Session creation, structural changes and playback driver |
| IPC | [native-event-bridge.ts](../../apps/editor-ui/src/features/editor/bridge/native-event-bridge.ts) | Native invocation and frontend bridge |
| Desktop commands | [audio.rs](../../apps/desktop/src-tauri/src/commands/audio.rs) | Resolve media, validate sessions, play, pause, seek, stats, waveform and analysis |
| Transport | [transport.rs](../../apps/desktop/src-tauri/src/state/transport.rs), [playback_clock.rs](../../apps/desktop/src-tauri/src/playback_clock.rs) | Readiness follow-up and clock reconciliation |
| State and registration | [core.rs](../../apps/desktop/src-tauri/src/state/core.rs), [app.rs](../../apps/desktop/src-tauri/src/app.rs) | Shared state and command registration |
| Live engine | [audio_session.rs](../../rust/engine/crates/octavius-playback/src/audio_session.rs) | Scheduling, readiness, mixing, ring and device stream |
| Ring and device conversion | [pcm_ring.rs](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs), [device_resampler.rs](../../rust/engine/crates/octavius-playback/src/device_resampler.rs) | Bounded sample transfer and device-rate adaptation |
| Snapshot | [audio_export.rs](../../rust/engine/crates/octavius-playback/src/audio_export.rs) | Project-to-audio snapshot mapping |
| Decode | [audio_provider.rs](../../rust/export/crates/decoder/src/audio_provider.rs) | Source selection, range decoding, persistent FFmpeg and cancellation |
| DSP | [audio lib.rs](../../rust/export/crates/audio/src/lib.rs), [rack](../../rust/export/crates/audio/src/rack) | Resampling, effects, mixing and offline render |
| Other audio UI | [source_audio.rs](../../apps/desktop/src-tauri/src/commands/source_audio.rs), [audio_output.rs](../../apps/desktop/src-tauri/src/commands/audio_output.rs) | Source monitor and device selection |
| Media and analysis | [media.rs](../../apps/desktop/src-tauri/src/commands/media.rs), [waveform_store.rs](../../apps/desktop/src-tauri/src/commands/waveform_store.rs), [native-waveform-client.ts](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts) | Extraction, waveform caching and requests |
| Observability | [audio_trace.rs](../../rust/engine/crates/octavius-playback/src/audio_trace.rs), [audio_stage_trace.rs](../../rust/export/crates/decoder/src/audio_stage_trace.rs), [audio_session_probe.rs](../../rust/engine/crates/octavius-playback/src/audio_session_probe.rs) | Bounded traces and probes |
| Export | [pipeline.rs](../../rust/export/crates/runtime/src/pipeline.rs), [job.rs](../../rust/export/crates/runtime/src/job.rs) | Offline streaming audio render |

## 3. Control plane from UI to native

```mermaid
sequenceDiagram
  participant UI as Editor UI
  participant B as Native audio bridge
  participant C as Tauri audio command
  participant S as Desktop state
  participant A as AudioSession
  UI->>B: Install or update project session
  B->>C: session_create
  C->>S: Resolve media and capture ownership
  C->>A: Create on blocking worker
  A-->>C: Session with preparation state
  C->>S: Validate project and audio revision
  C->>S: Install current session
  C->>A: Prepare output asynchronously
  C-->>B: Session information or error
  UI->>B: Play / pause / seek
  B->>C: Session command
  C->>S: Check owner and transport state
  S->>A: Apply valid transition
  A-->>C: Armed or buffering / status
  C-->>B: Command result
  B-->>UI: Driver state and polling results
```

The bridge calls `octavius_audio_session_create`, `..._play`, `..._pause`, `..._seek`, `..._playhead`, `..._is_active`, `..._is_playing`, `..._stats`, `..._prep_stats` and `..._dispose`. Full names and payload construction are in the bridge. Seek uses `timeMs` in milliseconds. Session play returns `armed` or `buffering`. Pause has distinct paused/already-paused/no-session results. These responses do not certify sound at the endpoint.

Live controls also send clip volume, pan, keyframes, range effects, track/clip effect parameters and master volume. Parameter ownership tokens protect updates from an obsolete UI session. Structural changes can require a new snapshot. See `audio-session-owner.ts` and the validation functions in `audio.rs`.

Session creation resolves project media references and creates the session via blocking work off the UI thread. Installation is fenced by current project/session ownership and audio revision. It prepares the output device asynchronously. A late creation must not replace a newer project session. The transport gate coordinates installation and state changes.

## 4. Project, timeline and source-time mapping

```mermaid
flowchart LR
  Asset[Project media ID and path] --> Resolve[Resolve project-scoped path]
  Clip[Clip timeline start/end, trim, speed] --> Snap[Audio snapshot]
  Track[Track mute, solo, volume, pan, effects] --> Snap
  Resolve --> Snap
  Snap --> Slot[Per-clip preparation slot]
  Slot --> Map[Timeline frame to source interval]
  Map --> Dec[Decode requested source range]
  Dec --> Render[Clip processing and PCM]
  Render --> Mix[Place at timeline frame in mix]
```

The audio snapshot preserves timeline placement, source trims, playback-rate mapping, clip and track identities, effects and automation. The session timeline uses 48,000 Hz stereo. Frame indices here mean audio sample frames, each containing one sample per channel. Source frame indices at the decoder's native rate are a different coordinate system.

For a simple constant-speed clip, source time is approximately trim-in plus elapsed clip time multiplied by clip speed. The implementation handles supported mapping and fallback cases rather than assuming all clips are 1×. Window padding must be clipped against real source bounds. Retiming, automation and range processing can require whole-clip preparation instead of independent windows.

Track eligibility considers mute, solo and audio-track visibility. Video visibility alone does not mean embedded audio is muted. Audio stream selection uses clip metadata including `audioStreamOrdinal`. Zero static gain can still contribute when automation or processing changes output. Eligibility is more than testing one volume value.

## 5. Embedded audio and extracted assets

```mermaid
flowchart TD
  V[Imported video asset] --> Meta[Media metadata and stream ordinal]
  Meta --> Live[Live audio snapshot]
  Live --> P[AudioProvider range decode]
  P --> LivePCM[Prepared live PCM]
  V --> Extract[Explicit extract-audio command]
  Extract --> WAV[WAV asset on disk]
  WAV --> Import[Project media registration]
  Import --> P2[Decode independent audio asset]
  V --> Wave[Waveform or analysis request]
  Wave --> Peaks[Peak/analysis result and cache]
  V --> Offline[Export snapshot]
  Offline --> OffDec[Offline source decode]
```

Embedded audio can be decoded from the original video without first creating a WAV. Explicit extraction in `media.rs` materializes a WAV as a separate job with deduplication, timeout and output handling. The imported WAV is a different asset reference. Do not confuse extraction with a live session's prepared window.

Waveform work can read the asset independently, compute peaks and return compact data. Cache keys incorporate file identity information and stream selection. Disk caching is managed by `waveform_store.rs`. Timeline waveform requests can be sliced from cached data. Analysis and waveform work do not imply that the playback window is ready. Export also decodes through audio libraries on its own schedule. There is no source-level guarantee that all consumers share one decoded PCM allocation.


## 6. Decoder selection and FFmpeg lifecycle

```mermaid
flowchart TD
  W[Requested source range] --> P[AudioProvider]
  P --> S[Symphonia supported path]
  P --> F[FFmpeg path when selected]
  F --> Pool[Persistent decoder pool]
  Pool --> Reuse[Reuse compatible forward position]
  Pool --> New[Retire incompatible decoder and spawn]
  New --> Child[FFmpeg input and selected audio stream]
  Reuse --> Pipe[PCM stdout]
  Child --> Pipe
  Pipe --> Check[Cancellation and complete-frame validation]
  S --> Check
  Check -->|complete| Res[Resample and prepare]
  Check -->|cancelled or incomplete| Fail[Reject window]
```

`audio_provider.rs` contains codec routing, probe caching and FFmpeg process lifecycle. Selection depends on the source and supported path. FFmpeg is an external process in the relevant path; its CPU use and scheduling are separate from application threads. A selected audio stream is mapped by ordinal.

The persistent decoder retains forward output and limited history for compatible ranges. A backward or incompatible request can require a new process. FFmpeg emits little-endian float PCM (`f32le`). The provider checks that the requested number of complete frames was obtained. First bytes alone do not establish a complete, correctly positioned window.

The pool mutex protects ownership metadata and publication. Shutdown, waiting for a child, spawning, and dropping displaced or rejected decoders occur outside the shared lock. Ownership tokens prevent a late spawn from replacing a newer request. Cancellation-aware pipe reads check buffered bytes and OS pipe readiness before reading. Windows uses `PeekNamedPipe` and the Unix path uses polling. This allows cancellation checks even when the child produces no bytes. A partial window is not valid.

Process startup and exit can still be slow. Pool isolation and cancellable reads address distinct blocking boundaries. They do not establish the cause of all first-PCM delays.

## 7. Preparation, ownership and live handoff

```mermaid
stateDiagram-v2
  [*] --> Pending
  Pending --> Preparing: worker claims job
  Preparing --> Ready: complete and ownership valid
  Preparing --> Rejected: cancelled or revision stale
  Ready --> Adopted: current position and session valid
  Adopted --> Playing: play_at and callback priming
  Playing --> Parked: seek or invalidation
  Parked --> Pending: current destination needs work
  Rejected --> Pending: newer valid request
```

`audio_session.rs` maintains one preparation worker, clip slots, queued jobs, seek ownership and ready PCM. A window is nominally 240,000 session frames, or five seconds. The preparation range includes up to 250 ms of padding where applicable. The windowed path is selected by size and eligibility, with whole-clip fallbacks for cases that cannot safely be prepared independently. The code defines a 16 MiB estimated threshold for windowing and a default 96 MiB retained-window budget. Whole-clip synchronous preparation has a separate 48 MiB estimate. These are accounting limits and estimates, not a process RSS guarantee.

The latest seek has a serial and anchor. Repeated identical pending anchors can coalesce. Clip revision, seek serial and ready window state are checked before prepared PCM is considered current. A project replacement creates a different session ownership boundary. The live position can advance while preparation runs, so the window needed at handoff can differ from the original anchor.

```mermaid
flowchart TD
  Seek[Accepted seek and ownership serial] --> Anchor[Pin required seek work]
  Clock[Advancing transport position] --> Hint[Bounded handoff estimate]
  Samples[Prior and recent preparation durations] --> Hint
  Anchor --> Q[Single preparation worker]
  Hint --> Q
  Q --> V{Current serial and clip revision?}
  V -->|no| Drop[Reject obsolete result]
  V -->|yes| Ready[Retain ready window]
  Ready --> Live{Actual live position covered?}
  Live -->|no| Q
  Live -->|yes| Arm[Publish positioned plan and play_at]
```

The live-handoff policy uses recent bounded latency samples and priors to rank candidate windows. Clock samples older than 250 ms cannot forecast, and forecast advancement is capped at two windows. Multiple overlapping clips can require independent windows. Forecasting is a scheduling hint. Readiness and publication must use the actual live position and current ownership. A future window must not play early. If no suitable window covers the live position, audio remains parked.

Important functions include `predicted_handoff_frame`, `select_live_handoff`, `prep_job_rank`, `prep_worker_main`, `audio_ready_at_ms` and `play_at`. Readiness across overlapping slots is checked by `audio_slots_ready_at_detail`. A prepared segment carries revision and seek serial. The pending whole-clip fallback also carries a preparation revision fence.

## 8. Transport, re-arm and video synchronization

```mermaid
sequenceDiagram
  participant T as Transport
  participant A as AudioSession
  participant W as Preparation worker
  participant C as Device callback
  participant V as Video clock
  T->>A: Seek / request preparation
  A->>A: Validate current destination
  alt destination not ready
    A-->>T: Buffering
    T->>V: Continue transport under current clock policy
    A->>W: Prepare current and handoff windows
    C-->>C: Emit silence while parked
    W-->>A: Valid ready PCM
    T->>A: Re-evaluate live readiness
  end
  T->>A: play_at(actual live position)
  A->>C: Positioned ring generation
  C-->>T: Audio clock and playback statistics
  T->>V: Reconcile using clock policy
```

`transport.rs` owns readiness follow-up and the decision to arm or reseek. It avoids republishing the same pending positioned plan unnecessarily. `playback_clock.rs` advances transport and reconciles against audio when the audio clock is eligible as master. Audio may be parked while video advances. The clock policy includes drift handling and may request a correction.

A successful readiness check is not a device submission. It precedes plan adoption, ring priming, callback consumption and OS delivery. Pause and seek change the session plan/generation. Old samples must not be interpreted as belonging to the new generation. Project replacement and clip revision changes invalidate stale preparation.

## 9. CPU processing and sample representation

```mermaid
flowchart LR
  Bytes[Compressed source packets] --> Dec[CPU codec decode]
  Dec --> Float[Interleaved float PCM]
  Float --> Rate[Sample-rate conversion]
  Rate --> Clip[Clip effects, fades, gain and pan]
  Clip --> Track[Track and master processing]
  Track --> Block[128-frame mix blocks]
  Block --> Ring[Atomic PCM ring]
  Ring --> Dev[Optional device-rate conversion]
  Dev --> Out[Device sample format and channel layout]
```

The internal session format is stereo float at 48 kHz. One frame contains two `f32` samples, ordinarily 8 bytes of sample payload. The bit representation in the ring uses `f32::to_bits` / `from_bits` through atomic 32-bit storage. This preserves sample bits across the handoff. A separate per-frame rate tag represents playback rate in fixed-point units of 1/256. Frame counters and generation state coordinate access.

```mermaid
flowchart TD
  F[One 48 kHz stereo frame] --> L[Left f32: 32 bits]
  F --> R[Right f32: 32 bits]
  F --> Q[Rate tag: integer x256]
  L --> AL[AtomicU32 sample bits]
  R --> AR[AtomicU32 sample bits]
  AL --> Slot[Ring frame slot]
  AR --> Slot
  Q --> Slot
  Prod[Producer writes payload] -. release publication .-> Slot
  Slot -. acquire observation .-> Cons[Consumer reads published frame]
```

The default ring has 64 blocks of 128 frames, giving 8,192 frames or about 170.7 ms at 48 kHz. A block spans approximately 2.67 ms of media time. That is not the device callback period. The ring does not overwrite unread data. Acquire/release index publication protects the payload handoff, while sample bit loads and stores use lower-cost ordering. Flushes and generation changes fence discontinuities.

The audio library integrates decoding, sample-rate conversion and effect processing. Resampling uses the existing sinc path where required. Clip processing and timeline mixing run outside the real-time device callback. Live-safe parameter processing can update the running mix; processing that requires rendered clip replacement is prepared off the callback path. Revision fences and replacement handoff prevent old renders from silently taking ownership. Inspect `audio_chain.rs` and the audio crate's rack and automation modules for effect ordering and parameter semantics.

A 5-second stereo float window alone contains 480,000 samples or 1,920,000 bytes before padding, temporary arrays, effects and accounting. This is a payload calculation, not measured allocation traffic. Resampling can require channel deinterleaving and reinterleaving. Device conversion is a separate stage from source-rate conversion.


## 10. Device output and callback gates

```mermaid
sequenceDiagram
  participant W as Render worker
  participant R as PCM ring
  participant C as CPAL callback
  participant D as OS device
  W->>R: Write samples and rate tags
  C->>C: Evaluate playing / generation / priming
  alt parked or invalid or priming
    C->>D: Silence
    Note over C,R: No advancing source consumption
  else ready
    C->>R: Consume current frames
    R-->>C: Float samples and rate tags
    C->>C: Convert device rate / format / channels if needed
    C->>D: Fill device output buffer
    C->>C: Update source clock and counters
  end
```

The CPAL stream is built on its owning thread. The selected device prefers a supported configuration near 48 kHz and stereo, with actual device channel count used for output stride. The code first requests a fixed 512-frame buffer and falls back to the device configuration if needed. Device sample types include floating point and signed or unsigned integer formats. Conversion uses CPAL sample traits. When device rate differs, `DeviceResampler` supplies a bounded polyphase conversion path.

The callback gate distinguishes not playing, consumer-generation mismatch and priming. Silence under a gate does not consume advancing source frames. Priming is based on the device's requested frames and available bounded ring capacity. Actual shortages after the gate are separately counted. Repeated underrun handling can park playback. Callback duration and budget diagnostics must be interpreted against the actual device buffer size and rate.

The output stream can be prepared before Play. A running device may receive silence while the session is parked. This reduces device-start delay without authorizing stale audio. Device errors are recorded in device status and the output owner handles stream lifecycle. Preferred-device selection and restart are in `audio_output.rs`.

**Boundary limitation** CPAL callback completion means the application supplied a device buffer. It does not prove WASAPI endpoint playback, speaker audibility or physical A/V alignment. Those require loopback or external observation. A zero underrun count can coexist with intentional silence while parked.

## 11. Mixing and effects ownership

```mermaid
flowchart TD
  A[Clip A prepared PCM] --> MA[Map clip A to timeline]
  B[Clip B prepared PCM] --> MB[Map clip B to timeline]
  MA --> Sum[Mix active voices]
  MB --> Sum
  Params[Live parameter snapshots and automation] --> Sum
  Sum --> Track[Track / bus processing as supported]
  Track --> Master[Master gain and output]
  Master --> Ring[Ring producer]
```

Overlapping clips are independently mapped and mixed. Static clip and track settings are captured in the snapshot. Parameter changes can travel through the live control bridge; more expensive changes can trigger background re-rendering and fenced replacement. Prepared clip data uses shared ownership where appropriate. Not every effect can execute live, and not every whole-clip process is window-equivalent.

Relevant UI commands include `octavius_audio_session_set_effect_param`, `..._set_clip_volume`, `..._set_volume`, `..._set_clip_keyframes`, `..._set_clip_pan`, `..._set_track_effect_param` and `..._set_clip_range_effects`. The session also exposes mix and track taps and clip preview. These return data for meters or UI analysis. Taps are not recordings of physical speakers.

## 12. Source monitor, waveform and audio lab

```mermaid
flowchart LR
  SourceUI[Source monitor] --> SC[Source audio commands]
  SC --> SS[Source-specific AudioSession]
  SS --> Out[Native audio output]
  Program[Program transport] -. ownership arbitration .-> SC
  WaveUI[Timeline waveform viewport] --> WC[Waveform commands]
  WC --> Cache{Cache hit?}
  Cache -->|yes| Peaks[Return peak slice]
  Cache -->|no| Decode[Decode and aggregate]
  Decode --> Store[Store cache]
  Store --> Peaks
  Peaks --> WaveUI
  Lab[Audio Lab] --> LabCmd[Lab and analysis commands]
  LabCmd --> Files[Extracted or source audio]
  Files --> Analyze[Analysis / processing]
```

The source monitor can create a source-oriented audio session rather than using the program mix. Transport policy arbitrates audible ownership. Source seeking and reverse behavior are not identical to program playback. Check `source_audio.rs` before assuming that both sessions may play simultaneously.

Waveform commands include `octavius_audio_waveform_peaks` and `octavius_audio_waveform_prepare`. They return peak data, not a continuous PCM stream. File fingerprint, stream and requested window affect caching. Cancelled or stale UI work must not replace a newer viewport result. Analysis uses `octavius_audio_analyze` and related frontend clients. Audio Lab has its own command path and may materialize or process files. None of these operations establishes that live playback has adopted the same PCM.

## 13. Offline export

```mermaid
flowchart TD
  Project[Export snapshot] --> Runtime[Export runtime job / pipeline]
  Runtime --> Mix[AudioMixer render_audio_streaming]
  Mix --> Decode[Decode source ranges]
  Decode --> DSP[Apply supported effects and mix]
  DSP --> Chunks[Offline PCM chunks]
  Chunks --> Encode[Export audio encoding and mux]
  Mix -. accounting and cancellation .-> Runtime
```

The export runtime calls `AudioMixer::render_audio_streaming` in `pipeline.rs` and `job.rs`. The audio crate also exposes `render_audio` for a whole result. Streaming limits the need to retain the full output at once, while export can use its own rate and channel settings. Offline work must render required frames and cannot use preview's parked-silence behavior as a shortcut. Shared DSP code supports parity testing, but preview and export have distinct scheduling, device conversion and output paths. Numerical PCM parity does not prove physical A/V synchronization.

## 14. Return connections and diagnostics

| Return | Producer | Consumer and meaning |
| --- | --- | --- |
| Command result | Tauri command | UI bridge receives success, error or armed/buffering status |
| Playhead | Session clock or transport clock | Driver and transport reconciliation; milliseconds at IPC boundary |
| Activity and playing | Session state | UI driver and transport state queries |
| Session stats | Ring, callback and session counters | UI diagnostics and buffering indicators |
| Preparation stats | Preparation worker | UI pending/ready work and resource-accounting diagnostics |
| Meter/tap | Mixer or session tap | UI meters or analysis displays |
| Waveform peaks | Waveform job/cache | Timeline rendering |
| Device error | CPAL error handler and output state | Native device lifecycle and diagnostics |
| Trace records | Bounded diagnostic paths | Offline investigation |

The native bridge primarily uses command responses and state queries for these operations. Do not assume a dedicated frontend event exists for each callback or PCM block. Inspect `native-audio-transport.ts` and `native-event-bridge.ts` for actual invocation wiring. The trace is separate from normal IPC and must not introduce blocking I/O into the callback.

`OCTAVIUS_SEEK_DEVICE_TRACE` enables seek/device tracing, with `OCTAVIUS_SEEK_DEVICE_TRACE_PATH` controlling its path. `OCTAVIUS_AUDIO_STAGE_TRACE` enables stage diagnostics. `OCTAVIUS_FFMPEG_LIFECYCLE_TRACE` enables decoder lifecycle tracing. Trace availability and fields depend on the build and enabled paths. A common monotonic timeline is needed to correlate records. Log timestamps alone cannot establish hardware playback.

## 15. Trace a seek end to end

```mermaid
flowchart TD
  A[UI seek milliseconds] --> B[Transport acceptance and sequence]
  B --> C[Session seek serial / generation]
  C --> D[Decode requested source range]
  D --> E[Complete PCM window and revision]
  E --> F{Ownership and live coverage valid?}
  F -->|no| G[Discard or prepare current window]
  G --> D
  F -->|yes| H[Publish positioned plan]
  H --> I[Ring insertion]
  I --> J[Callback gate and consumption]
  J --> K[Device buffer submission]
  K --> L[WASAPI loopback]
  L --> M[Physical speakers and A/V observation]
```

At each boundary record project generation, transport sequence, audio epoch, clip ID, revision, source-frame range and monotonic time where available. Also record whether the block was adopted, rejected, cancelled or flushed. A ring slot can be reused, so slot index alone is not a durable block identity. Match callback output frame ranges to source ranges and generation. The endpoint capture must be correlated with the expected source waveform. Keep callback delivery, OS endpoint match and physical audibility separate.

Useful failure classifications include stale PCM surviving a newer seek, prepared PCM rejected or never adopted, an empty ring after adoption, a parked or priming callback, and a device/endpoint delay after correct callback data. A full ring alone cannot show which destination is playing.

## 16. Retained corrections and evidence history

The following observations come from earlier qualification discussions. They are historical results, not new measurements on this HEAD. Executable identity, input media, settings and timing must be checked before comparing runs.

| Finding | Retained response | Evidence and limitation |
| --- | --- | --- |
| Initial Play silent for 3–4 s | Pre-open output device asynchronously when installing the session | Earlier run recorded 11.1 ms to first nonzero callback and the user heard prompt sound. Physical A/V offset remains separate. |
| Duplicate seek re-arm could flush twice | Avoid redundant plan publication for the same pending destination | Focused lifecycle tests passed historically. Warning disappearance alone did not prove recovery. |
| Slow superseded preparation | Cancellation-aware acquisition and ownership fences | Historical matched dry p50 1,535 to 382 ms and complete p50 1,549 to 406 ms. Cold and tail delays remained significant. |
| Pool lock held while child exited | Retire and spawn outside mutex, validate token on publication | Earlier max hold 1,253.38 to 0.06 ms. Child wait itself still reached about 1.22 s. |
| Advancing clock invalidated required work | Pin seek ownership and validate live readiness | Tests covered moving clocks, boundaries, revisions and overlapping clips. Pinning alone did not ensure convergence. |
| Serial second-window delay | Bounded live-handoff selection | Candidate v5 difficult 98.906 s seek changed 10.260 to 3.964 s to callback. Waveform correlations 0.917, 0.890, 0.956 in reported seeks. A warm seek was slower. |
| CPU competition | Retain unrelated held-frame eligibility-before-clone correction | Rejected copies 10 to 0 and 11.36 MB to zero in one capture. Audio benefit was not established. |

The v5 candidate was reported with SHA-256 `329BD2E6FF5F37FACACE71B267E69668DAB6EDA4BC4CA148616F14F63403E6BB`. This source inspection did not hash or run an executable and does not establish that this HEAD produced that binary.

Earlier ETW captures found FFmpeg ready-state delays of approximately 2.747 and 4.125 seconds in two slow cases versus 71 ms in one fast case. Octavius, WebView2 and DWM competed for CPU. Stack samples identified image copying, including `av_image_copy`, but did not prove that every copy was avoidable or the sole cause of audio delay. Pre-open waiting and post-open work varied. A previous endpoint capture showed approximately 31.5 s of quiet before a strong expected-region match. That capture did not establish the first incorrect boundary. Later callback-gate traces demonstrated re-arm convergence in two seeks, with roughly three seconds spent waiting for live readiness and only tens of milliseconds afterward. These observations come from different runs and cannot be summed into one causal trace.

## 17. Current risk and verification matrix

| Boundary | Source conclusion | Runtime status |
| --- | --- | --- |
| Session installation | Ownership checks and asynchronous creation | Current build unverified |
| Decode and cancellation | Complete-window validation and interruptible read checks | Real first-PCM tails remain variable |
| Pool publication | Token validation, destruction outside lock | Historical tests passed, real sustained contention remains open |
| Window selection | Anchor and bounded live forecast | Historical boundary improvement, warm-seek regressions possible |
| Multi-clip adoption | Per-slot revision and seek ownership checks | Complex real projects need qualification |
| Ring and callback | Bounded ring, generation and priming gates | Historical correct-generation callback observations, endpoint continuity open |
| Physical output | OS and hardware beyond callback | Physical speakers and A/V synchronization unverified |
| Waveform/extraction | Independent jobs and caches | Source mapped, no new runtime measurement |
| Export | Offline mix and streaming output | Source mapped, no new parity or export run |

Outstanding priorities are repeatable seek-to-endpoint latency, warm versus cold tails, overlapping voices, actual device continuity, ±20 ms A/V synchronization and sustained resource behavior. A capture must use equivalent media, device, project and interaction sequence. The original 32-second event is not fully explained. No new functional correction is justified by this documentation pass alone.

## 18. Source navigation for deeper inspection

| Question | Search anchors |
| --- | --- |
| Who owns the program session? | `octavius_audio_session_create`, `validate_audio_owner`, `validate_audio_parameter_owner` |
| Why is playback parked? | `arm_audio_session_if_ready`, `follow_audio_session_readiness`, `audio_ready_at_ms`, `callback_gate_reason` |
| Which window is next? | `select_live_handoff`, `prep_job_rank`, `prep_worker_main`, `PreparedSegment::is_current` |
| What did decoding return? | `decode_audio_range_selected`, `PersistentFfmpegDecoder`, `ensure_complete_audio_window`, `AudioPipe` |
| Where are samples mixed? | `render_worker_main`, `mix_block_clip`, `prepare_audio_window_cancellable`, `prepare_dry_clip_cancellable` |
| What reaches the callback? | `write_device_samples`, `build_output_stream`, `pcm_ring.rs`, `DeviceResampler` |
| How is the clock reconciled? | `playback_clock_main`, `reseek_audio_session_to`, `accept_transport_seek` |
| What runs offline? | `AudioMixer::render_audio_streaming`, `AudioMixer::render_audio` |
| What tests describe contracts? | `live_handoff_...` and `seek_anchor_...` in `audio_session.rs`, decoder tests in `audio_provider.rs`, audio crate `tests` |

This document covers the major production connections and relevant source ownership boundaries. Individual effect implementations, platform backend internals, codec library internals and every third-party instruction are outside the inspected source scope. Their exact execution and hardware behavior require matching symbols and runtime traces. No source or configuration changes were made.




## 19. Native command contract inventory

These are the literal program-session commands in `native-audio-transport.ts`. The prefix in the table is `octavius_audio_session_`. Payload names use frontend spelling. The bridge returns promises and converts native rejections for typed calls. The settle calls can return null when the native bridge is unavailable.

| Suffix | Request fields | Response or effect |
| --- | --- | --- |
| `create` | `assetsDir`, optional `followTransport` | Session information or rejection |
| `play` | optional `followTransport` | Armed or buffering |
| `pause` | none | Paused, already paused or no session |
| `seek` | `timeMs` | Reposition request |
| `playhead` | none | Numeric time in milliseconds |
| `is_active`, `is_playing` | none | Boolean state |
| `stats`, `prep_stats` | none | Session or preparation statistics |
| `dispose` | none | Dispose session |
| `set_effect_param` | `sessionToken`, `clipId`, `effectId`, `param`, `value` | Update clip effect parameter |
| `set_clip_volume` | `sessionToken`, `clipId`, `volumePct` | Update clip gain in percent |
| `set_volume` | `volume01` | Update master volume |
| `set_clip_keyframes` | `sessionToken`, `clipId`, `tracks` | Update clip automation |
| `set_clip_pan` | `sessionToken`, `clipId`, `pan` | Update clip pan |
| `set_track_effect_param` | `sessionToken`, `trackId`, `effectId`, `param`, `value` | Update track effect parameter |
| `set_clip_range_effects` | `sessionToken`, `clipId`, `rangeEffects` | Update range processing |
| `track_tap` | `trackId` | Optional track tap data |
| `tap` | optional `frames`, `columns`, `fftSize` | Mix tap data |
| `clip_preview` | `clipId`, optional `effect` and `columns` | Clip preview data |

The separate `octavius_audio_effect_curve` call takes `kind`, `params`, `xMin`, `xMax` and `points` and returns numeric pairs. Tap requests are coalesced while in flight and briefly shared by key in the frontend bridge. This prevents duplicate UI requests from automatically implying duplicate DSP jobs.

The desktop file also contains older `octavius_audio_load`, `octavius_audio_play`, `octavius_audio_pause` and `octavius_audio_seek` commands. These are distinct from the program-session command family used by the inspected bridge. A registered command alone does not establish an active UI caller.

## 20. Coordinates and example

```mermaid
flowchart LR
  T[Timeline time in ms] --> C[Clip start and trim]
  C --> M[Rate and retiming map]
  M --> S[Source time]
  S --> F[Source frame at native sample rate]
  F --> D[Decode and resample]
  D --> P[48 kHz session frames]
  P --> Q[Timeline block placement]
  Q --> O[Device output frames]
```

For an illustrative constant-speed clip starting at 10 s with trim-in 2 s and speed 1.5×, timeline 12 s maps to source 5 s. At 44,100 Hz that is source frame 220,500. At 48,000 Hz, 5 s corresponds to 240,000 source-time frames after rate conversion. The timeline position 12 s corresponds to session timeline frame 576,000. These coordinates have different origins. This example does not describe arbitrary speed ramps or reverse clips.

At 48 kHz, 512 device frames span about 10.67 ms. Device configuration and callback size can differ. A 5-second window is not a 5-second output buffer. The default ring holds 8,192 session frames. OCTAVIUS_RING_BLOCKS can change the configured capacity. Its sample and rate arrays use 98,304 bytes in total when each atomic 32-bit entry occupies four bytes, excluding object and allocator overhead.

## 21. Failure and recovery boundaries

| Condition | Source boundary | Consequence and verification |
| --- | --- | --- |
| Missing source or stream | Path resolution and decoder selection | Inspect source report and errors. Distinguish missing audio from unsupported decoding using probe evidence. |
| Partial pipe output | Complete-window check | Reject incomplete data. A successful read is insufficient. |
| New seek during a read | Cancellation and ownership fence | Stop obsolete preparation and reject stale results. Check that the latest seek completes. |
| Old child exits slowly | Decoder retirement | Wait occurs outside pool lock. The requesting worker can still be delayed. |
| Clip changes during processing | Revision validation | Reject or replace stale prepared PCM. |
| Clock advances during preparation | Handoff selection and live readiness | Re-evaluate the actual live position. Forecast is never permission to play future audio. |
| Parked session | Callback playing guard | Emit silence without advancing source consumption. |
| Generation differs | Callback generation guard | Do not consume stale source data. |
| Ring not primed | Callback priming guard | Emit silence until priming conditions pass. |
| Ring starvation | Ring consumption | Count missing frames. Repeated underrun handling can park playback. |
| Device error | CPAL error callback and output owner | Record status and use device lifecycle recovery. Check endpoint output after recovery. |

| UI buffering disappears | UI state and transport | Verify current-generation callback and endpoint waveform before declaring audible recovery. |

For diagnosis, correlate the same seek identity through transport, preparation, adoption and callback. Record the live target, requested window bounds, clip revision, generation, callback guard reason, consumed source range and endpoint match. Distinguish intentional parked silence from true ring underrun. If an event or device acknowledgment is absent, mark the boundary unverified.

## 22. Thread and process boundaries

```mermaid
flowchart TB
  subgraph Frontend
    U[UI interaction and polling]
  end
  subgraph Desktop process
    T[Transport and state]
    P[Preparation worker]
    M[Render worker]
    O[Device owner]
    C[Device callback]
    T --> P
    P --> M
    M --> C
    O --> C
  end
  subgraph Child process
    F[FFmpeg decode]
  end
  U --> T
  T --> U
  P --> F
  F --> P
  C --> E[OS endpoint]
```

The device owner builds and manages the stream. The backend invokes the callback. The callback must not wait for decoder work, process exit or UI IPC. Preparation can allocate and block on acquisition outside the callback. The render worker mixes into bounded blocks and observes ring backpressure. A process-level CPU total cannot identify which thread was delayed. Use thread scheduling evidence and stage timestamps to distinguish running, ready and waiting time.

Source-rate resampling in preparation and optional device-rate conversion in the callback have different deadlines and sample coordinates. The live audio decode and mix described here use CPU processing, with no required GPU stage. Video rendering and WebView work can compete for CPU and memory.

## 23. Evidence needed for release qualification

| Check | Evidence required |
| --- | --- |
| Cold and warm Play | Play request, first correct callback, endpoint match and audible observation |
| Repeated forward/back seeks | Latest accepted destination, no stale block consumption, seek-to-endpoint latency distribution |
| Long-GOP video with embedded AAC | Selected stream identity, complete window, decode and scheduling traces |
| Overlapping clips and retiming | Independent source mappings and revisions, correct mixed output |
| Pause/resume and project replacement | No old session publication or source advancement while parked |
| Device change or failure | Error status, stream recovery, correct endpoint and clock |
| Resource pressure | Process-tree private memory, ready/wait/running time, paging, queue occupancy |
| A/V synchronization | Independently measured endpoint and displayed frame timing against a common reference |
| Export parity | Compare equivalent source ranges and settings against offline output |
| Sustained use | Stable memory and continuity over a representative session |

Physical speaker continuity, full A/V synchronization and endurance remain open until measured. This atlas does not authorize changes to audio buffers, video scheduling or protected timeline and caption subsystems.


