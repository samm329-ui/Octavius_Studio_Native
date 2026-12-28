# Octavius Studio — Audio connection audit

**Prepared** 2026-12-29 01:35 IST (UTC+05:30)  
**Repository** D:\Octavius_Studio_Native  
**Branch** `production-readiness`  
**HEAD** `b060c35b300ba9984ab069a138880ba8d59f2e64`  
**Scope** Read-only source inspection of the working tree, with separate video-to-audio paths. No builds, tests, runtime launches, fixes or benchmarks were performed.

## 1. Summary and evidence boundary

Octavius has several connected audio pipelines. Program playback, Source Monitor playback, waveform analysis, extraction and export do not all share one session or extraction mechanism. A registered video asset can supply embedded audio directly to the mixer without creating a standalone WAV.

The principal source connections are implemented. Physical device output, measured latency, concurrency under load and preview/export parity remain unverified. No path is classified as fully Healthy or Slow without runtime evidence.

### Baseline

- Branch tracks `origin/production-readiness`. The working tree was dirty during inspection.
- Existing modifications include Preview, decoder, GPU, documentation and other work. A later status read also showed changes to `rust/engine/Cargo.lock` and `rust/engine/crates/octavius-playback/src/audio_session.rs`. The author and timing of those edits were not established.
- The audit inspected the working tree as read, not an immutable snapshot of HEAD. Concurrent edits can change the source after inspection.
- No source or documentation was modified during the audit. This report records the findings afterward.

## 2. System topology

~~~text
Program controls / Timeline / audio panels
                  |
       Frontend transport and bridges
                  |
           Tauri commands
                  |
     +------------+------------------+
     |                               |
Native playback clock           AudioSession
     |                               |
     |                       AudioMixer / decoder
     |                               |
     |                        PCM render windows
     |                               |
     |                         Output buffer
     |                               |
     |                        CPAL device stream
     |                               |
     |                        OS audio device
     |
     +--> playback-tick / playback-anchor --> frontend playhead

Project Media
  +--> Source Monitor --> separate source AudioSession --> device
  +--> Timeline video companion --> direct embedded-audio decode
  +--> Explicit extraction --> FFmpeg --> prepared WAV --> project asset
  +--> Waveform analysis --> peak buckets --> timeline
  +--> Export snapshot --> offline audio rendering --> encoded output
  +--> Captions / clipping --> independent scratch-audio preparation
~~~

Arrows represent logical connections. They do not mean every route executes on every frame.

## 3. Program playback

~~~text
Play / pause / seek
  -> frontend transport handler
  -> native-audio-driver
  -> native-audio-transport
  -> Tauri invoke
  -> commands/audio.rs
  -> AudioSession
  -> mixer and decoder
  -> PCM buffers
  -> CPAL callback
~~~

| Source | Connection |
|---|---|
| [Program controls](../../apps/editor-ui/src/features/editor/scene/preview-transport.tsx#L118) | Initiates transport actions. |
| [Timeline](../../apps/editor-ui/src/features/editor/timeline/timeline.tsx#L469) and [timeline events](../../apps/editor-ui/src/features/editor/hooks/use-timeline-events.ts#L75) | Routes timeline interaction into transport and seek handling. |
| [Native seek](../../apps/editor-ui/src/features/editor/player/native-seek.ts#L74) | Coordinates transport and audio positioning. |
| [Audio driver](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts#L101) | Creates or refreshes sessions, coordinates playback and disposes sessions. |
| [Audio IPC bridge](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L355) | Serializes typed requests and receives native responses. |
| [Native audio commands](../../apps/desktop/src-tauri/src/commands/audio.rs#L342) | Creates and adopts sessions and handles transport operations. |
| [Audio session](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1207) | Prepares and manages playback audio. |
| [Output stream](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5046) | Selects device configuration and connects the output callback. |

### Ownership and lifecycle

Session creation captures project identity, epoch and audio revision. Before adoption, the native handler checks ownership under the transport gate. The response includes a session token and preparation information. The driver tracks session freshness and can retry creation.

~~~text
Project identity / epoch / audio revision
  -> create session against snapshot
  -> validate ownership under transport gate
       +--> current: adopt session and return token
       +--> stale: reject obsolete work
~~~

[Ownership validation](../../apps/desktop/src-tauri/src/commands/audio.rs#L21) and [session creation](../../apps/desktop/src-tauri/src/commands/audio.rs#L342) establish this source-level contract. The driver can follow the native transport instead of issuing a separate audio RPC for every transport intent. Stop orders pause and seek, and teardown disposes the session. Runtime race behavior remains untested.

## 4. Program audio APIs

All commands are registered in [app.rs](../../apps/desktop/src-tauri/src/app.rs#L193). Registration alone does not prove a production caller. Frontend payload definitions are in [native-audio-transport.ts](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L355).

| Exact command | Request / response and function |
|---|---|
| `octavius_audio_session_create` | `assetsDir`, optional `followTransport`. Returns session information and token. |
| `octavius_audio_session_play` | Optional `followTransport`. Returns `armed` or `buffering`. |
| `octavius_audio_session_pause` | Returns `paused`, `already-paused` or `no-session`. |
| `octavius_audio_session_seek` | `timeMs`. Repositions the session. |
| `octavius_audio_session_playhead` | Returns session playhead. |
| `octavius_audio_session_is_active` | Returns session activity. |
| `octavius_audio_session_is_playing` | Returns playing state. |
| `octavius_audio_session_stats` | Returns health, device and buffer statistics. |
| `octavius_audio_session_prep_stats` | Returns preparation statistics. Wrapper exists, but a production UI caller was not established. |
| `octavius_audio_session_is_rerendering` | Queries rerender state. |
| `octavius_audio_session_dispose` | Releases the session. |

Play being armed is distinct from proof of audible device output.

### Live parameter APIs

| Exact command | Payload and function |
|---|---|
| `octavius_audio_session_set_effect_param` | `sessionToken`, `clipId`, `effectId`, `param`, `value`. Updates a numeric clip effect parameter. Non-numeric input is refused by the native handler. |
| `octavius_audio_session_set_clip_volume` | `sessionToken`, `clipId`, `volumePct`. Updates clip volume in percent. |
| `octavius_audio_session_set_volume` | `volume01`. Updates master session volume. This command does not receive a token. |
| `octavius_audio_session_set_clip_keyframes` | `sessionToken`, `clipId`, `tracks`. Replaces clip automation tracks. |
| `octavius_audio_session_set_clip_pan` | `sessionToken`, `clipId`, `pan`. Updates stereo balance in the range −1 to 1. |
| `octavius_audio_session_set_track_effect_param` | `sessionToken`, `trackId`, `effectId`, `param`, `value`. Updates a track effect parameter. |
| `octavius_audio_session_set_clip_range_effects` | `sessionToken`, `clipId`, `rangeEffects`. Replaces the complete time-windowed effect list. |

[Native parameter handlers](../../apps/desktop/src-tauri/src/commands/audio.rs#L657) validate ownership under the transport gate for token-bearing mutations. Master volume has a different contract.

~~~text
Effect / volume / pan / automation edit
  -> committed project command
  -> dispatch facade
  -> audio parameter synchronization
  -> coalesce pending updates
  -> token-bearing IPC
  -> native ownership validation
  -> AudioSession parameter update
~~~

[Dispatch facade](../../apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts#L57), [parameter synchronization](../../apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts#L158) and [keyframe store](../../apps/editor-ui/src/store/use-keyframe-store.ts#L353) show the frontend handoff. Synchronization tracks project generation and session token, coalesces updates and rejects stale responses.

## 5. Return signals and frontend consumers

~~~text
Native playback clock
  +--> playback-tick   --> transport / timeline state
  +--> playback-anchor --> smooth playhead interpolation
  +--> playback-ended  --> native completion event

AudioSession / CPAL callback
  +--> buffer / device / underrun status
  +--> audio_session_stats response --> health notice
~~~

| Event | Producer and consumer |
|---|---|
| `octavius://playback-tick` | [Clock](../../apps/desktop/src-tauri/src/playback_clock.rs#L789) emits transport updates. [Native transport](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L214) consumes them. |
| `octavius://playback-anchor` | [Clock](../../apps/desktop/src-tauri/src/playback_clock.rs#L723) supplies clock anchors to [playhead interpolation](../../apps/editor-ui/src/features/editor/player/native-playhead-anchor.ts#L250). |
| `octavius://playback-ended` | [Clock](../../apps/desktop/src-tauri/src/playback_clock.rs#L748) emits completion. No literal frontend listener was found in the inspected search. Stopped state is also conveyed through transport updates. |
| `octavius://project-changed` | [Project publisher](../../apps/desktop/src-tauri/src/models.rs#L238) sends revisions to the [revision mirror](../../apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts#L158). Audio revision changes can invalidate session preparation. |
| `timeline-audio-ready` | Local frontend CustomEvent from [upload store](../../apps/editor-ui/src/store/upload-store.ts#L892). Carries an asset ID. No literal consumer was found. It does not prove device readiness. |

The [clock readiness logic](../../apps/desktop/src-tauri/src/playback_clock.rs#L471) can hold progression while audio is preparing, subject to a timeout. [Clock synchronization](../../apps/desktop/src-tauri/src/playback_clock.rs#L590) uses audio timing and drift-related coordination.

### Health and errors

[Session statistics](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1583) expose buffer and device information. [Session health notice](../../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx#L53) polls the stats and displays warnings. The [output callback](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4799) handles buffer consumption and underruns.

The device error callback records a status. I did not find a dedicated pushed audio-device-error event in the inspected output path. A successful play response is insufficient evidence of physical audio output.

## 6. Native device selection

~~~text
Preferences output selector
  -> native-audio-output bridge
  -> enumerate / select commands
  -> preferred device name
  -> AudioSession output setup
  -> CPAL stream
  -> operating system
~~~

| API | Function |
|---|---|
| `octavius_audio_output_devices` | Enumerates available output devices. |
| `octavius_audio_output_set` | Selects a named device or system default. |

Evidence [preferences dialog](../../apps/editor-ui/src/features/editor/settings/preferences-dialog.tsx#L173), [output bridge](../../apps/editor-ui/src/features/editor/bridge/native-audio-output.ts#L9), [output commands](../../apps/desktop/src-tauri/src/commands/audio_output.rs#L64), [device setup](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5046).

Device setup selects a compatible configuration, uses resampling where needed and creates the CPAL stream. The selection command can restart the program session and attempts rollback if applying the device fails. Physical output, hot-plug behavior and device latency were not verified.

## 7. Video-to-audio path A — direct source reuse

~~~text
Project Media video
  -> add video to timeline
  -> original nativePath
       +--> video clip
       +--> linked audio clip
              -> AudioMixer
              -> embedded audio decode
              -> PCM
~~~

Evidence [project panel](../../apps/editor-ui/src/features/editor/panels/project-panel.tsx#L823), [upload store placement](../../apps/editor-ui/src/store/upload-store.ts#L853), [audio companion placement](../../apps/editor-ui/src/store/upload-store.ts#L1043), [clip preparation](../../rust/export/crates/audio/src/lib.rs#L3374).

For a registered native video asset, the frontend can reuse the original video path for its audio companion. The mixer accepts video clips as audio sources. Clip details can carry an audio stream ordinal. Source trims, timeline position and playback rate affect the requested audio range.

The video placement happens before the companion audio work. The frontend mutes the video clip when adding the paired audio track. The direct path uses source-relative trims.

## 8. Video-to-audio path B — explicit extraction

~~~text
Video path + inMs / outMs
  -> nativeMediaClient.extractAudio
  -> octavius_extract_audio
  -> bounded native extraction lane
  -> FFmpeg
  -> staged 48 kHz stereo PCM WAV
  -> prepared media registration
  -> frontend asset adoption
~~~

Evidence [media client](../../apps/editor-ui/src/features/editor/bridge/native-media-client.ts#L189), [extraction command](../../apps/desktop/src-tauri/src/commands/media.rs#L1158), [FFmpeg invocation](../../apps/desktop/src-tauri/src/commands/media.rs#L1308), [publication](../../apps/desktop/src-tauri/src/commands/media.rs#L1401), [frontend extraction](../../apps/editor-ui/src/store/upload-store.ts#L894).

The command conditionally applies time boundaries and uses the following FFmpeg settings.

~~~text
-vn
-af aresample=async=1:min_hard_comp=0.000001:first_pts=0
-c:a pcm_s16le
-ar 48000
-ac 2
~~~

The native path includes deduplication, staging, cancellation checks and project-owned registration. A prepared WAV uses its own zero-based slice timing when placed on the timeline.

The frontend also has an extraction fallback with a 25-second Promise.race watchdog. The timeout alone does not establish that underlying work is cancelled.

### Cancellation

`octavius_cancel_import` signals import and audio cancellation flags in [media.rs](../../apps/desktop/src-tauri/src/commands/media.rs#L790). Extraction clears the shared audio cancellation flag when starting. The extraction lane is bounded and has deduplication. Whether overlapping operations can interfere with cancellation remains unverified.

## 9. Decoder and mixer

~~~text
Timeline clip details
  -> source path / nativePath
  -> source trim and timeline position
  -> playback rate / stream ordinal
  -> volume / pan / effects
  -> prepare_dry_clip
  -> selected or default range decode
       +--> Symphonia
       +--> FFmpeg
  -> PCM processing and mix
~~~

Evidence [source reader selection](../../rust/export/crates/audio/src/lib.rs#L409), [selected range decoding](../../rust/export/crates/audio/src/lib.rs#L2896), [FFmpeg range path](../../rust/export/crates/audio/src/lib.rs#L2942), [Symphonia range path](../../rust/export/crates/audio/src/lib.rs#L2996), [clip preparation](../../rust/export/crates/audio/src/lib.rs#L3374).

The source selects decoding strategies according to input. The Symphonia path declines certain AAC handling so FFmpeg can handle it.

A decode failure in clip preparation can return `Ok(None)`. This can omit the clip at this layer without propagating a fatal error. It is a verified source behavior. It has not been reproduced as an audible defect in this audit.

## 10. Source Monitor

~~~text
Source Monitor UI
  -> source open / play / pause / seek / step
  -> native source commands
  -> synthetic single-clip snapshot
  -> separate source AudioSession
  -> native device output
~~~

Evidence [source monitor store](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L173), [source commands](../../apps/desktop/src-tauri/src/commands/source_monitor.rs#L29), [source audio](../../apps/desktop/src-tauri/src/commands/source_audio.rs#L24), [native state](../../apps/desktop/src-tauri/src/state/core.rs#L79).

| API | Function |
|---|---|
| `octavius_source_open` | Opens a source asset. |
| `octavius_source_close` | Closes source resources. |
| `octavius_source_play` | Starts source playback. |
| `octavius_source_pause` | Pauses source playback. |
| `octavius_source_seek` | Repositions source time. |
| `octavius_source_step_frame` | Steps a source frame. |
| `octavius_source_status` | Returns source state and position. |
| `octavius_source_attach_stream` | Attaches the source video stream. |
| `octavius_source_detach_stream` | Detaches the stream. |
| `octavius_source_ack` | Acknowledges stream delivery. |
| `octavius_source_fetched` | Reports source-frame fetch state. |

The [source status poll](../../apps/editor-ui/src/features/editor/panels/source-monitor/source-monitor-store.ts#L101) updates the active source entry. Source playback can pause program playback. Reverse source playback pauses audio in the inspected native logic. Video stream transport is separate from the source audio session.

## 11. Waveforms, meters and analysis

~~~text
Timeline waveform
  -> native waveform client
  -> octavius_audio_waveform_peaks
  -> waveform cache / source range decode
  -> peak buckets and timing metadata
  -> waveform drawing

AudioSession
  -> mix / track tap
  -> IPC response
  -> audio analysis engine
  -> Audio Graph / meters
~~~

Evidence [waveform component](../../apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx#L129), [waveform client](../../apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts#L135), [native waveform commands](../../apps/desktop/src-tauri/src/commands/audio.rs#L1486), [channel analysis](../../rust/export/crates/audio/src/analysis/channel_waveform.rs#L245).

Waveform requests carry source path, start and duration in seconds, bucket count, asset identity and optional audio stream selection. Responses carry peak measurements and timing/sample metadata.

| API | Function |
|---|---|
| `octavius_audio_waveform_peaks` | Returns peak buckets for a source range. |
| `octavius_audio_waveform_bytes` | Returns alternate bytes-oriented waveform data. |
| `octavius_audio_waveform_prepare` | Prepares waveform data. A production caller was not established. |
| `octavius_audio_analyze` | Performs native audio analysis. A wrapper exists, but a definite panel caller was not established. |
| `octavius_audio_session_tap` | Returns measurements of the current session mix. |
| `octavius_audio_session_track_tap` | Returns measurements for a specified track. |
| `octavius_audio_effect_curve` | Returns sampled effect-curve points. |
| `octavius_audio_session_clip_preview` | Returns a clip-specific preview measurement with optional effect and column settings. |
| `octavius_audio_diagnose` | Provides diagnostics. A production consumer was not established. |

[Analysis engine](../../apps/editor-ui/src/features/editor/engine/audio-analysis-engine.ts#L299), [Audio Graph panel](../../apps/editor-ui/src/features/editor/panels/audio-graph-panel.tsx#L44), [tap bridge](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L450), [native taps](../../apps/desktop/src-tauri/src/commands/audio.rs#L812).

Equivalent in-flight tap requests are coalesced and recent results briefly reused. Taps are queried over IPC and are separate from the physical output callback.

## 12. Audio Lab

~~~text
Audio Lab panel
  -> native Audio Lab client
  -> process / apply commands
  -> processed asset
  -> project update
~~~

| API | Function |
|---|---|
| `octavius_audio_lab_process` | Requests native audio processing. |
| `octavius_audio_lab_apply` | Applies or registers processed audio for project use. |

Evidence [Audio Lab panel](../../apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabPanel.tsx#L172), [Audio Lab client](../../apps/editor-ui/src/features/editor/bridge/native-audio-lab-client.ts#L102), [native handlers](../../apps/desktop/src-tauri/src/commands/audio_lab.rs#L211).

The workflow has its own processing entry points. This audit did not establish that every operation uses the live playback buffer.

## 13. Export

~~~text
Project snapshot
  -> export command
  -> AudioMixer::render_audio_streaming
  -> offline audio stream
  -> encoder / muxer
  -> export file

Export job
  -> export-progress / export-done
  -> frontend export workspace
~~~

Evidence [export snapshot](../../apps/desktop/src-tauri/src/commands/export.rs#L1279), [runtime pipeline](../../rust/export/crates/runtime/src/pipeline.rs#L416), [audio export](../../rust/engine/crates/octavius-playback/src/audio_export.rs#L43), [export adapter](../../apps/editor-ui/src/features/editor/render/tauri-export-adapter.ts#L142), [export workspace](../../apps/editor-ui/src/features/editor/export-workspace/use-export-workspace.ts#L164).

| Event | Function |
|---|---|
| `octavius://export-progress` | Reports export progress. |
| `octavius://export-done` | Reports completion, failure or cancellation. |

The offline path shares audio infrastructure with playback but does not require a CPAL speaker stream. Matching preview and export output was not measured.

## 14. Captions and clipping

~~~text
Caption generation
  -> FFmpeg scratch audio, 16 kHz mono PCM
  -> caption model
  -> timed caption layers

Clipping job
  -> independent scratch audio preparation
  -> speech processing
  -> clipping results
~~~

Evidence [caption client](../../apps/editor-ui/src/features/editor/bridge/native-captions-client.ts#L137), [caption preparation](../../apps/desktop/src-tauri/src/commands/captions.rs#L219), [clipping command](../../apps/desktop/src-tauri/src/commands/clipping.rs#L111), [clipping worker](../../apps/desktop/src-tauri/src/commands/clipping_worker.rs#L46), [clipping client](../../apps/editor-ui/src/features/editor/bridge/native-clipping-client.ts#L192).

| Event | Function |
|---|---|
| `octavius://captions-progress` | Job progress. |
| `octavius://captions-model-event` | Model preparation/download status. |
| `octavius://clipping-progress` | Clipping job progress. |
| `octavius://clipping-done` | Terminal clipping outcome. |

Caption generation carries job identity and cancellation. Clipping has a separate worker and scratch-audio lifecycle.

### Shared media, separate work

~~~text
                    SAME VIDEO FILE
                          |
     +---------+----------+---------+----------+
     |         |          |         |          |
  Playback  Waveform    Export   Captions   Clipping
     |         |          |         |          |
    PCM      Peaks     Export     FFmpeg     Scratch
                       audio      16k mono    audio
~~~

Distinct entry points and lifecycles are established. Universal cache sharing was not established. It is unknown how often identical requests cause redundant decoding in practice.

## 15. Legacy audio APIs

| API | Function |
|---|---|
| `octavius_audio_load` | Loads audio through the older playback path. |
| `octavius_audio_play` | Starts legacy playback. |
| `octavius_audio_pause` | Pauses legacy playback. |
| `octavius_audio_seek` | Seeks legacy playback. |
| `octavius_audio_set_volume` | Sets legacy volume. |
| `octavius_audio_set_fade` | Sets fade behavior. |
| `octavius_audio_playhead` | Returns legacy playhead position. |
| `octavius_audio_is_active` | Queries legacy activity. |

Evidence [registration](../../apps/desktop/src-tauri/src/app.rs#L193), [legacy handlers](../../apps/desktop/src-tauri/src/commands/audio.rs#L1918). The modern driver uses the session family. An active production frontend caller for the legacy family was not established.

## 16. Classification

| Connection | Source finding | Classification |
|---|---|---|
| Program controls to session IPC | Explicit wiring | Unverified runtime |
| Session creation to ownership | Generation/revision checks | Unverified runtime |
| Session to CPAL | Output stream implemented | Unverified hardware |
| Native clock to frontend | Tick and anchor consumers | Unverified runtime |
| Playback completion | Event emitted, literal listener not found | Fragile / incomplete consumer evidence |
| Health to UI | Polling implemented | Unverified runtime |
| Parameter updates | Token validation and coalescing | Unverified runtime |
| Video to linked audio | Original path can be reused | Unverified runtime |
| Explicit extraction | FFmpeg and registration | Unverified runtime |
| Extraction cancellation | Shared cancellation flag | Fragile ownership boundary |
| Decode failure to mixer | Can omit clip via `Ok(None)` | Fragile error visibility |
| Source Monitor | Separate session | Unverified runtime |
| Timeline waveform | Native peaks request and response | Unverified runtime |
| Live meters | Session taps with coalescing | Unverified runtime |
| Export | Offline mixer | Unverified runtime |
| Captions / clipping | Independent preparation | Unverified runtime |

Fragile denotes a source-level risk boundary. No runtime failure was reproduced. No connection was classified Broken without evidence of an actual mismatch or failure.

## 17. Performance and concurrency

| Area | Source evidence | Unknown |
|---|---|---|
| Session preparation | Bounded windows and preparation | Startup latency |
| Decode | Symphonia / FFmpeg paths | Codec throughput |
| Device callback | Buffer consumption and counters | Actual underrun frequency |
| Parameter updates | Coalescing | Update latency |
| Waveforms | Cache-backed analysis | Cache hit rate |
| Extraction | Bounded execution and deduplication | Queue wait and processing time |
| Project switching | Ownership validation | Concurrent behavior |
| Export | Streaming render | Contention with live playback |
| Captions | Scratch preparation | Memory overlap |

The [full-decode cache](../../rust/export/crates/audio/src/lib.rs#L2678) has a 128 MB budget. [Playback reuse and window management](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1826) have separate controls. These do not establish a global memory limit.

## 18. Qualification and limitations

No desktop playback, device enumeration, audible-output test, benchmark or concurrency test was executed. This inspection did not examine every DSP algorithm or establish every dynamic caller of every registered command.

The source map establishes the principal connections and identifies missing caller evidence. It does not establish actual latency, reliable physical output, universal cache sharing or preview/export parity.

**Release gate** remains unqualified for physical output, timing, concurrent behavior and audio parity.

**Verification verdict** Full runtime qualification remains unverified. No runtime output was collected during this read-only audit.

