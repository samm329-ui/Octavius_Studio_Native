# Workflow contracts and inspection notes

## Interactive editing

- **Move and trim** `timeline/timeline-drag-session.ts::flush` reads the current projection, resolves lane and snapping, suppresses sub-epsilon movement and dispatches local moves at animation-frame cadence. Linked clips move with the primary clip. The finalize path resolves overwrite, ends the local batch and mirrors the command list to the native batch. A native decline triggers cancel and rehydration. `timeline/timeline-trim-handler.ts` is a separate interaction path requiring the same parity checks.
- **Commit** `bridge/dispatch-facade.ts` routes native commands and local projection. `commands/dispatch.rs::octavius_dispatch` validates input and acquires the store lock for reduction. `dispatch_fenced.rs` provides an additional fenced path. `dispatch.rs::Store::dispatch` uses clip deltas and effect parameter diffs where supported and falls back to a project clone. Batches that mix unsupported changes can fall back to snapshots.
- **Propagation** `changed_slices.rs` classifies possible writes by command. Slice membership is conservative, and the shell invalidates preview only for render-relevant slices. `state/core.rs::note_preview_content_edit` advances snapshot identity, fences presentation, updates frame-cache identity and wakes preview. This is a soft content boundary, separate from seek cancellation.
- **Proposed** maintain a transient draft while dragging, commit one undo unit, and include old/new occupied ranges in the change descriptor. Linked clips, transitions, time warps and global effects require dependency expansion. Compare native and local final state and undo across a cancelled drag.

## Keyframes, effects and text

- `store/use-keyframe-store.ts::syncToEngine` and `mirrorKeyframeOp` coordinate keyframe edits. `panels/keyframe-panel.tsx` consumes the animation model. Track changes reach the store and evaluation through `keyframesByClip`. Test insertion, deletion, move and interpolation at boundary frames.
- `engine/effect-param-coalescer.ts` retains the latest value per clip/effect/parameter and flushes on an animation frame or commit. `player/effect-drag.ts` owns gesture lifecycle. `bridge/audio-param-sync.ts` separately coalesces live audio updates, with sequence and context fencing. Native pixel changes still invalidate the preview snapshot.
- `captions/caption-import-command.ts` plans imported cues, `caption-timeline.ts` maps source to timeline time and builds caption clips, and `commands/captions.rs` runs offline generation. `evaluation/src/word_resolve.rs` resolves animated word styling and placement. Text layout and raster belong to rendering. Text input should remain responsive during playback and should invalidate only affected caption intervals where safe.
- **Proposed** separate topology from parameter identity. Reuse stable text shaping only when font, text, layout, style and shaping inputs match. Word color changes may reuse layout if metrics are unchanged. Measure shaping calls before introducing another cache.

## Preview and media

- `playback_clock.rs::spawn_playback_clock` publishes desired frame keys and reconciles audio. `preview_pipeline/scheduler.rs` stores the desired index atomically. `preview_loop/render.rs::render_worker_main` serves the current snapshot and selects cache, fast path or general rendering. The fast path compiles a plan by snapshot revision and raster size and can hold the last frame on a decode miss.
- `preview_loop/warmer_and_rebuilder.rs::ensure_snapshot_with_budget` and `preview_pipeline/snapshot.rs::build_snapshot_with_registry` resolve providers, project projection and fonts. Snapshot reuse avoids repeating conversion every frame. The builder can return partial provider results or reuse a font store under its deadline policy. Capture skipped sources and snapshot age when measuring quality.
- `preview_pipeline/ring.rs` checks generation/revision at publication. `preview_loop/delivery.rs` selects latest frames and applies presentation decisions. `frame_stream.rs` sends ORPV bytes and tracks fetched/acknowledged payloads. The canvas in `player/webgpu-preview-canvas.tsx` uses a latest-frame mailbox and GPU blit. The native surface is opt-in with a fallback.
- `media_providers/cache.rs` routes source keys to physical cursor slots. `runtime/src/provider_map.rs` opens separate export cursors for overlapping uses and sets sequential fetch. Decode policy can demote hardware after an abnormal exit. Preserve this protection when changing backends.
- `preview_render/worker.rs` renders and validates persistent segments. `reader.rs` rechecks expected key and dimensions, then stamps the current presentation identity. A disk hit and a live frame-cache hit have different ownership and invalidation rules.

## Audio and analysis

- `commands/audio.rs::octavius_audio_session_create` captures structure revision and transport intent, prepares via a blocking worker, then checks project and revision before replacing the session. `state/transport.rs` gates playback on readiness. `audio_session.rs` owns PCM preparation, render worker, ring and CPAL output. The device callback drains samples and must not perform project locking or global reclaim.
- `player/native-audio-driver.ts` tracks the audio structure watermark. `changed_slices.rs::audio_plan_changed` distinguishes structural from live parameter changes. Verify that every live command has a corresponding successful parameter update, especially while a new session is being prepared.
- `commands/audio.rs::octavius_audio_waveform_peaks` and `octavius_audio_waveform_prepare` use bounded window/cache machinery. UI `audio-waveform.tsx` requests envelopes through `native-waveform-client.ts`. Cache by asset identity and window, cancel obsolete requests, and keep scale consistent across splits. Audio Lab and caption generation remain offline jobs.
- **Proposed** use independent bounded analysis admission, with no callback dependency. Measure preparation latency, device underruns and waveform first paint separately.

## Export and secondary panels

- `commands/export.rs::spawn_export_worker` drives `runtime/src/pipeline.rs::run_export_job`. The pipeline evaluates at rational frame times, renders via `RenderPipeline`, converts only at output boundaries, streams to the muxer and validates before promotion. Compare the legacy `job.rs` entry point before changing its callers.
- `layout/editor-areas.tsx` provides source monitor, program monitor, keyframe controls and timeline. Source audio and program audio are mutually exclusive by policy. Scopes consume the preview tap. Browser/AI work uses separate process or worker boundaries. Visibility should stop only work with no remaining consumer.
- **Proposed** use a subscription lifetime for panel-only work. Preserve explicit jobs across panel closure and retain session state for rapid reopening. Measure idle wakeups and resume latency.

## Evidence boundaries

This trace describes reachable source paths and intended contracts. It does not prove that every build enables each path, that all tests pass, or that the native device and GPU meet deadlines. Remaining work includes runtime tracing of all command variants and optional panel paths, parity tests on actual media, and hardware qualification. Historical inventory files provide additional locators for auxiliary features.

## V2 interactive execution traces

### Move, trim and linked edits

1. Pointer input reaches the timeline handler. Geometry and snapping use the UI projection. Drag flush updates local clips and linked partners on animation frames.
2. Finalization resolves overwrite and mirrors the ordered native batch. The native Store applies commands, records history and returns identity information. On rejection, cancel and hydrate the UI.
3. Changed slices reach the shell. Render-relevant edits invalidate the snapshot and fence frame publication. The preview rebuilder resolves a new projection and provider bindings. Playback or seek selects the desired frame.
4. Evaluation selects clips using the revision index, resolves source times, transitions and effects, then renders. The ring and delivery enforce identity. The canvas uploads the latest valid frame. The still path has a separate response.
5. Structural audio changes trigger session preparation and fenced installation. Live parameter updates travel separately. The device consumes prepared samples.
6. In the proposal, publish old and new occupied ranges and expand overlaps and linked dependencies before reusing evaluation results. Unknown changes rebuild fully. Reuse decoded source frames only at the same source coordinate and settings.

### Keyframes and effects

1. A keyframe operation updates the UI track and mirrors its command through `mirrorKeyframeOp`. A parameter drag retains the latest keyed value until a frame or commit flush.
2. Native dispatch commits the command and classifies changed slices. Pixel changes invalidate preview state. The audio parameter bridge sends bounded sequenced live updates where applicable.
3. Evaluation samples interpolation at the requested time. Effects participate in graph construction and execution. A topology change can alter downstream dependencies and cannot be treated as a scalar update.
4. Proposed dependency expansion covers the interpolation interval on both sides of a moved keyframe and any extrapolation region. Preserve graph topology only when its inputs prove unchanged. Test first/last keys, interpolation modes, cancel and undo.

### Text and subtitles

1. Text controls edit clip content and style. Caption import maps source cues to timeline positions and builds caption clips. Offline generation creates a temporary WAV for transcription and returns generated cues.
2. Committed content travels through Store and preview invalidation. Evaluation resolves typography and word animation at time. Rendering owns font lookup, shaping and rasterization.
3. Proposed layout identity includes text, font, style metrics, bounds and shaping inputs. A color-only change can preserve layout only when metrics remain unchanged. Invalidate affected animated word ranges and downstream pixels.
4. Test typing composition, overlapping cues, right-to-left text, font substitution, word timing, undo and export parity.

### Simultaneous workload

During playback, drag a linked clip, adjust an effect, type a subtitle and request a waveform while an export and bake run. The current workers have independent queues and local bounds. Record each queue wait and resource reservation. Trace audio refill and callback deadlines independently of UI response. In the proposed design, noncritical preparation reserves ahead, background work yields at safe boundaries and obsolete preview requests are dropped. No critical path calls global admission or reclamation.

### Decode and file creation

Playback and export audio mixing read original or selected source containers. `decode_audio_range` attempts Symphonia and falls back to FFmpeg float PCM over stdout. Whole-file and streaming readers have their own lifetimes. A video container can carry the audio stream directly. Explicit extraction writes a project WAV, caption transcription uses scratch WAV, and the legacy waveform response can encode WAV in memory. Export `run_export_job` writes temporary raw f32le mixed audio when enabled and passes it to the muxer for movie output. These paths have different purposes and ownership. Record actual backend selection, temporary file creation and cleanup in runtime qualification.

## Cache propagation by edit

The current implementation generally invalidates render-relevant snapshot identity conservatively. The table distinguishes current behavior from proposed finer reuse. All proposed reuse must compare against a full rebuild.

| Edit | Current propagation | Proposed dependency and reuse |
|---|---|---|
| Move | Store placement changes, snapshot and frame identity invalidate. The next evaluation builds or selects its revision index. | Replace old and new occupied intervals, expand overlaps and linked clips. Source decode remains reusable at the same source time. Invalidate composited pixels and artifact keys in affected ranges. |
| Trim | Placement or duration changes reach the same render boundary. Audio structure may require a new session. | Update interval boundaries and source mapping. Reuse unchanged decoded source positions. Recompute transitions, audio windows and affected composite ranges. |
| Split | Store creates clip identities and updates placement. Revision invalidation reaches preview. | Update both clip intervals and linked identities. Preserve source data, rebind evaluation and audio dependencies, and invalidate composition where boundary behavior changes. |
| Source replacement | Media and project changes invalidate preview identity. Provider resolution can reopen routes. | Invalidate source fingerprints, decoder data, waveform, PCM and dependent artifacts. Preserve unrelated source data. Rebuild mapping and recheck duration. |
| Transition | Render-relevant changes invalidate the snapshot and frame cache identity. | Rebuild transition topology and overlap dependencies across both inputs. Retain compatible source decodes and GPU allocations after completion. |
| Effect parameter | Coalesced command updates invalidate the preview snapshot. Audio parameters can use a separate live path. | Retain graph topology if compatible. Update node parameters and dependent output ranges. Preserve unaffected media and layout. Topology changes rebuild affected graph edges. |
| Keyframe | Track update reaches native state and render evaluation. | Expand influence between neighboring keys and extrapolation. Invalidate evaluated parameters and downstream pixels or PCM. Rebuild topology only when required. |
| Text or subtitle | Content update reaches Store, snapshot and time-based text resolution. | Update cue ranges and text layout identity. Retain layout for proven metric-neutral style changes. Invalidate affected word animation and raster output. |

GPU pool entries are allocation resources. Their reuse depends on size, format, usage and completion, independently of the validity of the pixels previously stored. Persistent artifacts are validated by content and profile. Presentation identity rejects late results even when content storage remains reusable.

### Discrete edit ordering

A razor split enters through timeline-clip-interactions.ts. Ripple deletion is planned in timeline-ripple-actions.ts, while drop overwrite planning is in timeline-overwrite.ts. Source insertion can shift subsequent clips. Preserve their ordered commands and undo grouping through the native bridge. A split can preserve source samples while changing clip identity, keyframe ownership and transition boundaries. Ripple and insert can affect the entire downstream range. Validate all resulting intervals and audio routing against full reconstruction.

## V2.1 audio traces

### Source to waveform

1. The native UI requests a source tile. The shell resolves the asset and checks its memory key. On a miss, a blocking analysis worker decodes bounded ranges.
2. The range decoder probes and selects audio with Symphonia. Failure invokes the FFmpeg float pipe. Analysis removes leading seek overlap, folds interleaved samples into fine peaks and returns actual range metadata.
3. The present path combines channels and merges fine buckets for the requested resolution. The UI maps source time to the clip display. The proposed path preserves per-channel peaks and validates persistent chunks before decode.
4. A split or trim reuses source-relative peaks. A source replacement invalidates the fingerprint. Obsolete requests must not publish under a new identity.

### Decoder diagnosis

Run the same source, selected stream and requested sample range with test-only forced backends and auto selection. Capture actual decoded bounds, frames per channel, rate, layout, peak, RMS, continuity and duration. If PCM differs, inspect stream selection, timestamps and seek behavior. If PCM matches but peaks differ, inspect bucket alignment and channel handling. If peaks match, inspect display mapping and scale. Record the fallback reason.

### Clock synchronization

The device callback consumes prepared frames and advances the consumed source position using playback rate. The playback clock compares valid audio position against its monotonic anchor. The current correction can trim the anchor, reseek or recover. The proposed mapping binds output frames, rate and media anchor to the active epoch. Reject stale samples after seek, pause, loop or device change. Measure actual presentation and audible onset independently.

### PCM session preparation

A structural edit requests a new fenced session. Eligible long static rate-1 clips prepare 5-second windows with 250 ms context; other clips can retain whole dry and rendered buffers. Live parameter updates follow their separate path. The proposed planner classifies finite-context and stateful effects, admits buffers before allocation and retains checkpoints where valid. Compare window boundaries and fades against whole-clip output. The audio worker refills the ring and the callback consumes it without global admission.

