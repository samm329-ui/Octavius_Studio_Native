# Octavius Studio — Audio implementation plan

**Updated** 2026-12-29 03:12 IST (UTC+05:30)  
**Repository** `D:\Octavius_Studio_Native`  
**Baseline branch** `production-readiness`  
**Baseline HEAD** `b060c35b300ba9984ab069a138880ba8d59f2e64`, as recorded during the connection audit  
**Status** Approved with conditions for Milestone 1 read-only baseline inspection only. Later milestones require separate approval.  
**Scope** Audio engineering and the audio side of Preview. This plan does not cover the visual Preview qualification workstream.

## 1. Decision and context

The [audio connection audit](AUDIO_CONNECTION_AUDIT_2026-12-29.md) records the earlier working-tree source. The [Milestone 1 baseline report](AUDIO_BASELINE_REPORT_2026-12-29.md) records the newer inspection. The review approves **Milestone 1 only** under the authorization boundaries in section 5. No application behavior change, build, test or runtime qualification is authorized by this document.

Preserve the existing native audio session, mixer, device output, project ownership checks, separate Source Monitor session and offline export. Measure first. Add scheduling, retirement or cache infrastructure only when evidence establishes a need.

### What changed after review

- The current default ring is **8,192 frames**, 64 blocks of 128 frames, approximately 170.7 ms at 48 kHz. The previous 4,096-frame configuration is historical.
- The [ring64 summary](../preview-native-presentation-qualification/stabilization-20261229/ring64-summary.json) records 238 audio samples, capacity 8,192, maximum observed underrun frames 0 and no last underrun. It covers that run only. It does not establish final desktop qualification or zero underruns under demanding workloads.
- Buffer occupancy, producer delay and actual underruns will be measured separately. No further buffer increase without evidence and a latency assessment.
- P0 correctness concerns are separated from P0 investigations. Worker detachment and independent budgets do not prove a leak or harmful overlap.
- Audio/video synchronization against native presentation is a separate qualification gate from preview/export PCM parity.
- Captions and clipping remain protected. Coordinate only at existing job boundaries if needed. Audio Lab is outside implementation scope and requires its own investigation if evidence implicates it.

## 2. Boundaries and preservation

The working tree was dirty during the audit. The audio session source was also modified in a later status read. Recheck branch, HEAD, full status, relevant diffs and feature flags before any approved work. Preserve other contributors' changes. Do not reset, stash, clean, switch branches or overwrite files.

**Protected areas** Timeline editing, caption/text and clipping internals, native visual Preview presentation, GStreamer video decoding, GPU rendering, fullscreen/overlay composition and unrelated subsystems. Audio/video synchronization may observe existing visual timestamps without changing their implementation. Do not introduce alternate presentation paths, browser automation or new frame transports.

**Audio Lab** Excluded. Its process/apply workflow has its own entry points. Only record resource use if it appears in a measured workload. Any fix requires a separately scoped investigation.

## 3. Evidence and priority register

| ID | Classification | Evidence | Decision |
|---|---|---|---|
| A | P0 correctness concern | [prepare_dry_clip](../../rust/export/crates/audio/src/lib.rs#L3374) returns `Ok(None)` after decode failure | Introduce distinguishable outcomes after compatibility review |
| B | P0 investigation | [dispose](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3660) joins preparation, [Drop](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4395) detaches it | Measure worker overlap and retention before adding a retirement manager |
| C | P0 investigation | [Window limits](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L160), [reuse cache](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1890), [decode cache](../../rust/export/crates/audio/src/lib.rs#L2678) | Measure aggregate tracked and process memory |
| D | P0 investigation | [Ring default](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L97) and [ring64 trace](../preview-native-presentation-qualification/stabilization-20261229/ring64-summary.json) | Retain 8,192; qualify under representative load |
| E | P0 investigation | [Session create](../../apps/desktop/src-tauri/src/commands/audio.rs#L342) checks epoch, revision and transition sequence | Test stale completions and audible ownership before redesign |
| F | P1 conditional | [Extraction cancellation](../../apps/desktop/src-tauri/src/commands/media.rs#L790) signals separate import and audio flags | Reproduce interference before replacing with per-job cancellation |
| G | P1 conditional | [Playback end](../../apps/desktop/src-tauri/src/playback_clock.rs#L748) and [tick listener](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L214) | Verify stopped state before adding another listener |
| H | P1 conditional | [Device status](../../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx#L150) and [output selection](../../apps/desktop/src-tauri/src/commands/audio_output.rs#L81) | Verify failure visibility and recovery before introducing events |
| I | P1 conditional | [Parameter coalescing](../../apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts#L158) and [native token checks](../../apps/desktop/src-tauri/src/commands/audio.rs#L657) | Preserve; repair only reproduced stale or dropped updates |
| J | P1 conditional | [Direct video audio](../../apps/editor-ui/src/store/upload-store.ts#L853) and [WAV extraction](../../apps/desktop/src-tauri/src/commands/media.rs#L1158) | Profile duplication and retain both legitimate workflows |
| K | P0 qualification | [Playback clock](../../apps/desktop/src-tauri/src/playback_clock.rs#L590) and [output callback](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4912) | Measure physical A/V sync separately from PCM parity |
| L | P1 conditional | [Offline rendering](../../rust/export/crates/runtime/src/pipeline.rs#L416) | Compare against live PCM with deterministic fixtures |

P0 correctness concerns have a demonstrated source-level failure mode. P0 investigations require measurement or reproduction. P1 changes are conditional. None of these labels authorize a broad rewrite.

## 4. Current architecture

~~~text
Editor controls / project state
  -> native audio driver -> Tauri audio commands
  -> project-owned Program AudioSession
  -> decode / clip processing / mix -> PCM ring -> CPAL -> OS device
  <- native transport tick / anchor <- playback clock
  <- stats query <- session health / device status

Source Monitor -> separate source AudioSession -> same engine / output machinery
Project media -> direct embedded audio decode OR explicit FFmpeg WAV extraction
Waveform -> source analysis -> peak buckets
Export -> offline mixer -> encoder / muxer
Captions / clipping -> existing independent job boundaries
~~~

[Audio driver](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts#L101), [IPC bridge](../../apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts#L355), [source session](../../apps/desktop/src-tauri/src/commands/source_audio.rs#L24), [audio mixer](../../rust/export/crates/audio/src/lib.rs#L3374).

The arrows are logical dependencies. The physical audio callback does not wait on frontend IPC. Sharing code does not imply sharing decoded buffers or identical processing lifecycles.

## 5. Milestone 1 — Baseline and instrumentation

**Decision** Read-only baseline inspection is authorized. Instrumentation code changes require explicit approval. Runtime execution, builds, tests and desktop launches require separate approval. No functional audio behavior changes are authorized in Milestone 1. Record unavailable measurements as unverified.

### Evidence and rationale

The create handler already records timing and ownership information. Relevant existing code in [commands/audio.rs](../../apps/desktop/src-tauri/src/commands/audio.rs#L342) includes

~~~rust
let diag_t0 = std::time::Instant::now();
let epoch = state.audio_session_epoch.fetch_add(1, Ordering::AcqRel);
let audio_seq = state.audio_transition_seq.load(Ordering::Acquire);
let (audio_revision, project_epoch) = {
    let store = state.store.lock();
    (store.audio_revision(), store.epoch())
};
~~~

The same handler records resolve, create, install, preparation and retained-window statistics. Extend that system where possible. [Session statistics](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1655) and [health polling](../../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx#L53) already expose several relevant counters.

### Planned steps

1. Capture repository status, feature flags, hardware, OS, audio device, sample rate, buffer settings and exact media/fixture identity.
2. Inventory existing diagnostics and tests. Record the effective ring capacity and any `OCTAVIUS_RING_BLOCKS` override.
3. Trace session creation, install, pause, seek, replacement, disposal and worker exit with session and project identifiers.
4. Trace window request, queue, decode, processing, publication and consumption using monotonic timestamps.
5. Record ring occupancy, producer gaps, priming silence, actual underruns and automatic pauses as separate quantities.
6. Capture process and child-process memory, tracked Rust bytes, active jobs and worker counts before, during and after each workload.
7. Measure the audio clock against native video presentation and physical A/V output using the method in section 12.

### Measurement contract

| Measurement | Unit and owner | Interpretation |
|---|---|---|
| Session create / install | µs per session | Separate media resolution, preparation and installation |
| Worker retirement | ms from retirement to exit | Distinguish detached work from abandoned work |
| PCM reservations | bytes per allocation owner | Count shared allocation once |
| Ring occupancy | frames, capacity and time | Report low-water / high-water and producer gaps |
| Underruns | missing frames and incident count | Exclude deliberate priming and paused silence |
| Window preparation | queue/decode/process/publish µs | Locate the first missed deadline |
| Process memory | RSS or platform working set, peak and settled | Include FFmpeg children separately |
| A/V offset | ms and drift over time | Separate clock estimates from observed physical output |

Keep real-time instrumentation allocation-free and nonblocking. Aggregate counters outside the callback. Do not log per sample or introduce IPC from the callback.

### Baseline workloads

- Play from zero and nonzero positions, pause/resume, seek forward and backward.
- Switch Program and Source repeatedly; close Source during preparation.
- Play a multitrack timeline while generating waveforms, extracting audio and running existing caption/clipping jobs through their normal interfaces.
- Repeat with export and rapid gain changes, recording each workload separately.
- Use long recordings, mono/stereo, multichannel, 44.1/48/96 kHz and embedded streams where supported.
- Repeat the ring64 workload and a more demanding representative cinema workload. Record environment and actual observed output.

These runtime workloads are proposed for a separately approved measurement pass. Representative coverage must include high-resolution video with embedded audio, long-GOP and variable-frame-rate media where supported, long recordings, multiple simultaneous audio tracks, different codecs and channel layouts, and real project timelines with effects and retiming. Record verified media characteristics and project identity for each run. Synthetic tones and short fixtures alone cannot qualify the cinema workload.

**Gate** Review measurement completeness and reproducible failures. If baseline data cannot distinguish the cause, improve measurement before approving changes. No policy or buffer-size change is part of this milestone.

## 6. Milestone 2 — Session ownership and retirement

**Decision** Conditional on evidence. First qualify the existing behavior.

### Current logic

[Explicit disposal](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3660) signals shutdown and joins workers. [Drop](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4395) signals preparation shutdown and detaches the preparation thread to avoid waiting for an in-flight decode. Other workers can still be joined. A detached thread can finish an existing decode after the session has been replaced.

~~~rust
self.prep_shared.shutdown.store(true, Ordering::Release);
if let Ok(mut g) = self.prep_thread.lock() {
    let _detached = g.take();
}
~~~

This establishes a lifecycle difference. It does not establish unbounded retention, memory leakage or a user-visible stall.

### Investigation and conditional correction

- Count live and retiring workers, retirement duration, retained bytes and project-switch latency.
- Check cancellation points inside decoding and whether a decoder can safely stop early.
- Verify project ID, epoch, audio revision, session token and transition sequence at result installation.
- If overlap is harmful, first bound outstanding preparation and invalidate stale work. Introduce a retirement registry only if the simpler mechanism cannot account for or limit overlap.
- Never block the transport gate, UI or device callback on a long decoder join.

**Proposed ownership sketch** This is a design illustration.

~~~rust
struct AudioWorkOwner {
    project_id: String,
    project_epoch: u64,
    audio_revision: u64,
    session_token: Option<String>,
}
~~~

Use asset/job ownership for background work when a playback session token is inappropriate. Reject stale publication and release resources against the original owner.

**Evidence to collect** Complete old requests after a project switch, replace sessions during decoding and repeat play/seek/pause. Verify the newest valid session wins and old sound never resumes. Measure cleanup and worker counts after settling.

**Files** [audio_session.rs](../../rust/engine/crates/octavius-playback/src/audio_session.rs), [commands/audio.rs](../../apps/desktop/src-tauri/src/commands/audio.rs), [native-audio-driver.ts](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts), [source_audio.rs](../../apps/desktop/src-tauri/src/commands/source_audio.rs).

## 7. Milestone 3 — Typed decoder outcomes

**Decision** Approve design and targeted correction after caller compatibility review. This is the clearest source-confirmed correctness concern.

### Current behavior

[prepare_dry_clip](../../rust/export/crates/audio/src/lib.rs#L3374) uses `Ok(None)` for several legitimate skips and after decode errors.

~~~rust
let (decoded, actual_start_ms) = match decoded_range {
    Ok(d) => d,
    Err(e) => {
        if is_video {
            debug!("AudioSession: video has no decodable audio {}: {e:#}",
                asset_path.display());
        } else {
            warn!("AudioSession: failed to decode {}: {e:#}",
                asset_path.display());
        }
        return Ok(None);
    }
};
~~~

A missing source, mute/solo exclusion, no audio stream and a genuine decode failure require different responses. A video decode failure cannot be assumed to mean the video lacks audio. Classify a stream as absent only with trustworthy metadata or a successful bounded probe of the relevant source. A failed, incomplete or unavailable probe leaves presence unknown. Unsupported, temporarily unavailable and cancelled decoding retain distinct outcomes where known, with uncertainty preserved when the backend cannot identify the cause.

### Proposed contract

~~~rust
// Design sketch, not an existing API.
enum AudioPreparationOutcome {
    Ready(PreparedDryClip),
    Skipped(AudioSkipReason),
}

enum AudioSkipReason {
    Muted,
    ExcludedBySolo,
    NoAudioStream,
    NotAnAudioClip,
}

enum AudioPreparationError {
    MissingMedia,
    UnsupportedFormat,
    DecodeFailed,
    Cancelled,
    ResourceLimit,
}
~~~

Inventory callers before changing the return type. Introduce an adapter where compatibility is needed. Determine stream absence from trusted metadata or a bounded probe. Represent pending work in the session preparation state rather than treating it as a permanent skip.

| Condition | Preview policy | Export policy |
|---|---|---|
| Muted / solo-excluded / no audio stream | Skip with reason | Skip with reason |
| Missing required media | Report clip and asset identity | Fail with actionable error unless an explicit existing policy permits otherwise |
| Decode failure | Surface affected clip and continue only under a defined policy | Fail required audio rendering |
| Cancelled | Discard obsolete result | Cancel job |
| Pending | Report preparation state | Await within job policy |

Return structured clip-level diagnostics through the existing session response/health mechanism where feasible. Avoid exposing raw paths in ordinary UI messages. Deduplicate repeated warnings.

**Tests** Video without audio, valid silent audio, muted clip, missing file, corrupt file, unsupported stream, cancelled preparation and one failing clip among multiple valid clips. Check preview status and export result independently.

**Gate** No required audio silently disappears from a successful export. Legitimate silent clips remain valid.

## 8. Milestone 4 — Memory and ring measurements

**Decision** Measurement first. Implement enforcement only for demonstrated resource pressure.

### Existing limits

[Session limits](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L104) include a 48 MiB estimated synchronous preparation budget, with the nearest clip allowed to prepare regardless of that budget. Window defaults are 5 seconds with 250 ms padding and a 96 MiB window budget. The [session reuse cache](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1890) has a 128 MiB limit and 64 entries. The [full-decode cache](../../rust/export/crates/audio/src/lib.rs#L2678) has a separate 128 MiB budget.

These are local limits or estimates. They do not establish total process memory. Do not add them as if all allocations were independent or fully occupied.

### Memory accounting boundaries

| Category | What can be measured | Limitation |
|---|---|---|
| Rust-owned PCM and rings | Capacity in bytes, allocation lifetime, owner | Track capacity as well as length |
| Shared decoded blocks | One allocation identity and reference count | Avoid double counting readers |
| Resampling / processing scratch | Peak simultaneous input, output and scratch bytes | External library internals may be opaque |
| Decoder libraries | Known buffers and timing where exposed | Internal allocations may be untracked |
| FFmpeg | Child count, process working set and lifetime | Separate from parent allocation accounting |
| Overall process / system | OS working set, peak and memory pressure | Includes non-audio and OS-managed memory |

Start with observational accounting. If measurements show a need, add reservations at allocation boundaries with RAII release, including transient buffers. Check size arithmetic and allocation failures. Keep existing local limits. Track external memory separately and do not claim a hard process-wide cap.

~~~text
Request -> estimate tracked bytes -> reserve -> allocate -> use -> release
                         |
                   denied / pressure
                         -> evict unused data or defer background work
                         -> report failure if required work cannot fit
~~~

Choose a shared dependency layer only after reviewing Cargo dependencies. A module in the playback crate alone cannot serve lower-level decoder crates if that creates a dependency cycle.

### Ring behavior

[Current callback](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4912) fills missing output with zeroes. Priming silence and real starvation are distinct. Repeated underruns can trigger automatic pause.

~~~rust
for rest in f..frames {
    emit(rest, 0.0, 0.0);
}
~~~

Record producer scheduling delay, decode time, occupancy before callback, device callback interval, missing frames and auto-pause. Keep the default at 8,192 frames. At 48 kHz, 4,096 frames represent about 85.3 ms and 8,192 about 170.7 ms of capacity. Capacity is not measured end-to-end latency.

If a miss is reproduced, determine whether the cause is producer delay, decode time, invalidation, device scheduling or readiness. Prefer a targeted scheduling or preparation fix. Any buffer change requires measured underrun and latency comparisons.

**Gate** Tracked memory and process memory are reported separately. No unexplained growth after repeated workloads settle. Playback has no unexplained underruns in the agreed workload. Record exceptions and hardware limits.

## 9. Milestone 5 — Background admission and cancellation

**Decision** Conditional after profiling. Preserve existing bounded lanes and deduplication.

### Evidence

[Extraction](../../apps/desktop/src-tauri/src/commands/media.rs#L1176) uses a dedicated bounded audio lane by default. The source records source path, size, modification time and requested range for reuse. The [general cancel command](../../apps/desktop/src-tauri/src/commands/media.rs#L790) sets separate import and audio flags. Extraction clears its own audio flag at startup.

The earlier audit's description of a single shared import/extraction flag was imprecise. The general command deliberately signals both. Investigate individual-job cancellation only if overlapping requests or a cancel gesture cause incorrect behavior.

### Proposed policy

- Keep the callback independent of all scheduling.
- Prioritize current playhead preparation and interactive seek work.
- Bound background decoding and child processes. Give export fair progress.
- Coalesce equivalent requests only when their source, stream, range and output format match.
- Add per-job cancellation handles if evidence shows that the current scope is insufficient.
- For shared work, cancel one subscriber without cancelling work still needed by others.
- Remove unpublished temporary files on failure or cancellation. Preserve referenced project assets.
- Reject publication after project epoch changes.

~~~text
Job A cancelled -> A stops / releases its references
Job B active    -> B continues
Project closed  -> cancel outgoing project jobs -> reject late publication
~~~

~~~rust
// Design sketch, subject to existing job APIs.
struct AudioJobContext {
    job_id: String,
    project_epoch: u64,
    cancellation: CancellationToken,
}
~~~

Use existing job identifiers and cancellation primitives where possible. Captions and clipping may participate through existing job admission interfaces only. Do not change model processing, text editing, caption alignment or clipping algorithms.

### Extraction contracts

[FFmpeg extraction](../../apps/desktop/src-tauri/src/commands/media.rs#L1308) currently requests 48 kHz stereo signed 16-bit PCM. [Provenance publication](../../apps/desktop/src-tauri/src/commands/media.rs#L1401) records source identity and range.

~~~text
-vn
-af aresample=async=1:min_hard_comp=0.000001:first_pts=0
-c:a pcm_s16le
-ar 48000
-ac 2
~~~

Normal playback can reuse the original video path through [upload-store.ts](../../apps/editor-ui/src/store/upload-store.ts#L853). Keep explicit WAV extraction for consumers that need a derivative. If adding new stream or format choices, extend the derivative identity to include them and a processing version. Confirm stream selection before reusing a derivative.

**Tests** Cancel A while B runs, switch projects during publication, repeat equivalent requests, request different streams or formats, and check temporary-file cleanup. Confirm no unnecessary WAV for direct playback.

## 10. Milestone 6 — Program, Source, completion and devices

**Decision** Verify first. Repair only demonstrated defects.

### Session coordination

[Source audio](../../apps/desktop/src-tauri/src/commands/source_audio.rs#L24) builds a single-clip snapshot with the existing AudioSession machinery. The source explicitly pauses Program audio on source play.

~~~rust
pub(crate) fn pause_program_audio(state: &AppState) {
    if let Some(session) = state.audio_session.lock().as_mut() {
        session.pause();
    }
}
~~~

The output stream can remain open while paused for fast resume. Measure retained resources and device streams before choosing an idle-release policy. Preserve distinct session ownership and ensure only the intended session is audible. Do not close every device stream on pause without measuring resume cost.

### Completion

[Playback clock](../../apps/desktop/src-tauri/src/playback_clock.rs#L748) emits `octavius://playback-ended` after pausing at end. The [transport listener](../../apps/editor-ui/src/features/editor/player/native-transport.ts#L214) consumes ticks, including transitions. No literal ended-event consumer was established in the audit.

Test normal end, seek-to-end, rate changes, delayed ticks and a new play command immediately after end. Add idempotent, sequence-fenced end reconciliation only if the current path fails. A delayed end must never stop newer playback.

### Device health

[Output selection](../../apps/desktop/src-tauri/src/commands/audio_output.rs#L81) validates the requested device, restarts the Program stream and attempts rollback on failure. [Health notice](../../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx#L150) polls status and displays unavailable or stream-error messages.

Test no device, unplug during playback, failed switch, failed rollback, reconnect and project switch during recovery. Verify UI state and actual audible output. If recovery is required, perform bounded retries outside the callback and honor the selected device. Do not silently switch to another device without a defined policy. Add transition events only if polling proves insufficient, retaining a queryable snapshot.

## 11. Milestone 7 — Cache reuse and parameter qualification

**Decision** Profile before introducing shared decoding infrastructure.

### Cache reuse

The mixer and playback session already have different caches. Measure decode invocations, bytes retained, cache hits, time saved and source identity for playback, waveform and export. Independent entry points do not prove redundant work for each request.

If profiling justifies sharing, cache immutable source blocks keyed by source identity, selected stream, range, sample rate, channel layout and decoder/processing policy. Invalidate changed files. Keep processed clip data separate when effects, gain or retiming differ. Evict unreferenced data within the budget and never wait for cache work in the callback.

### Parameters

[Parameter synchronization](../../apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts#L158) coalesces updates and fences ownership. [Native handlers](../../apps/desktop/src-tauri/src/commands/audio.rs#L657) validate tokens for clip and track updates. Master volume has no token. Establish whether it is intentionally global before changing that contract.

Exercise rapid gain/pan and effect changes, structural edits during a drag, and project switches with pending updates. Verify the final committed value reaches the active session. Preserve supported live updates and avoid full rebuilds unless necessary.

## 12. Cinema timing and A/V synchronization

This qualification has two independent gates. A passing PCM comparison does not establish physical A/V synchronization.

### Gate A — Preview versus export PCM

[Clip preparation](../../rust/export/crates/audio/src/lib.rs#L3400) maps source trim and playback rate to decode ranges. [Export](../../rust/export/crates/runtime/src/pipeline.rs#L416) uses offline audio rendering. Shared infrastructure does not guarantee identical output.

~~~text
Timeline snapshot -> live pre-device PCM
                  -> offline reference PCM
                  -> compare sample alignment, duration, gain and channels
~~~

Create deterministic impulses and tones with known positions. Test mixed sample rates, multiple streams, nonzero start timestamps, trims, fades, mute/solo, automation, retiming and overlapping tracks. Compare in a common sample domain with documented resampling and codec-delay policy. Preserve channel identity and precision in reference files. The 16-bit stereo extraction derivative is not a substitute for multichannel or high-resolution source qualification.

Define per-fixture tolerances before running tests. Compare pre-device PCM first, then encoded export with codec delay accounted for.

### Gate B — Native Preview A/V synchronization

[Playback clock](../../apps/desktop/src-tauri/src/playback_clock.rs#L471) gates readiness and [audio clock coordination](../../apps/desktop/src-tauri/src/playback_clock.rs#L590) handles timing. [Device callback](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4912) reports consumed frames and device timing when available.

~~~text
Known video flash / audio impulse
  -> timeline time and source PTS
  -> native video presentation timestamp
  -> audio consumption / device-clock estimate
  -> measured physical display and audio output
  -> offset, drift, jitter and uncertainty
~~~

Record transport rate, playback start, seek/resume, clip transitions, buffering and long-run drift. Use an approved physical capture method or synchronized external measurement when available. OS loopback and native timestamps can provide intermediate evidence, with their latency limitations documented. Record device, display refresh, sample rate, measurement method and uncertainty. If physical observation is unavailable, mark physical sync unverified.

**Gate** Compare observed offset and drift against agreed cinema editing tolerances on supported hardware. Do not infer physical synchronization from successful presents, PCM equality or a clock timestamp alone. Visual Preview defects remain in the separate visual workstream.

## 13. File ownership and proposed changes

| File | Responsibility | Change condition |
|---|---|---|
| [audio_session.rs](../../rust/engine/crates/octavius-playback/src/audio_session.rs) | Lifecycle counters, window/ring timing, tracked bytes | Milestone 1 instrumentation, later evidence-led fixes |
| [commands/audio.rs](../../apps/desktop/src-tauri/src/commands/audio.rs) | Session diagnostics, ownership, structured results | Targeted changes after approval |
| [audio/src/lib.rs](../../rust/export/crates/audio/src/lib.rs) | Typed decode outcomes and compatible callers | Milestone 3 |
| [commands/media.rs](../../apps/desktop/src-tauri/src/commands/media.rs) | Extraction job cancellation and provenance | Only after concurrency evidence |
| [source_audio.rs](../../apps/desktop/src-tauri/src/commands/source_audio.rs) | Source session ownership and cleanup | Only after reproduced lifecycle issue |
| [native-audio-driver.ts](../../apps/editor-ui/src/features/editor/player/native-audio-driver.ts) | Latest intent and session lifecycle | Targeted ownership corrections |
| [audio-param-sync.ts](../../apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts) | Coalesced parameter delivery | Only for reproduced failures |
| [session-health-notice.tsx](../../apps/editor-ui/src/features/editor/panels/session-health-notice.tsx) | User-facing health and clip issues | Extend existing notice as needed |
| [audio_output.rs](../../apps/desktop/src-tauri/src/commands/audio_output.rs) | Device selection and recovery | Conditional on device tests |
| [playback_clock.rs](../../apps/desktop/src-tauri/src/playback_clock.rs) | Timing evidence and completion | Conditional on measured mismatch |
| [channel_waveform.rs](../../rust/export/crates/audio/src/analysis/channel_waveform.rs) | Waveform source work and accounting | Conditional on profiling |
| [runtime/pipeline.rs](../../rust/export/crates/runtime/src/pipeline.rs) | Offline render qualification | Conditional on evidence |
| Captions / clipping | Existing job boundaries only | Internal implementation protected |
| Audio Lab | No planned changes | Separate investigation if needed |

New modules are optional. Prefer extending existing ownership and diagnostics where they already fit.

## 14. Qualification matrix

| Test | Evidence required |
|---|---|
| Session replacement during decode | Old worker cannot install or become audible, counts settle |
| Rapid seek and play/pause | Latest intent wins, measured startup and seek latency |
| Program/Source switching | One intended audible owner, no accumulating sessions |
| Ring64 representative playback | Occupancy, producer delay, underrun count, physical output |
| Concurrent waveform/extraction/speech jobs | Job wait, memory peak, playback continuity |
| Cancellation and project replacement | Correct job cancelled, no stale publication or orphaned temporary file |
| Missing and corrupt audio | Structured reason, correct preview/export policy |
| Device disconnect/reconnect | Accurate state, bounded recovery and audible result |
| Parameter drag and automation | Final value matches active session |
| Preview/export PCM | Sample alignment, duration, gain and channel comparison |
| Physical A/V sync | Offset, drift, uncertainty and hardware evidence |

Run deterministic unit and integration tests after the corresponding implementation is approved. Desktop qualification must record direct audible/visual evidence and the supported hardware configuration. A passing build or synthetic test alone cannot qualify physical output.

## 15. Approval sequence

| Order | Milestone | Decision |
|---|---|---|
| 1 | Baseline and instrumentation | Approve this milestone only |
| 2 | Retirement, ownership and stale-result tests | Conditional on measurements |
| 3 | Typed decoder outcomes | Approve targeted correction after compatibility review |
| 4 | Memory accounting and buffer starvation | Measure first, enforce only with evidence |
| 5 | Background admission and cancellation | Conditional on measured contention or reproduced cancellation failure |
| 6 | Program/Source, device recovery and completion | Verify first |
| 7 | Cache sharing, timing and parity qualification | Profile first, qualify independently |

Each milestone needs a reviewable change list, regression evidence, before/after measurements and a rollback path. Changes should be independently reversible. Preserve existing settings and use observation-only mode for proposed resource controls before enabling enforcement. Milestone 1 approval covers read-only inspection and reporting. Request explicit approval for any instrumentation edits or runtime/desktop launch. Review evidence and obtain separate approval for each later milestone.

### Acceptance and rollback

- Establish numerical memory and latency targets from baseline hardware and representative projects. Record tolerances and workload dimensions before judging results.
- If new accounting rejects valid projects, disable enforcement and retain observation.
- If retirement tracking delays switching, revert the scheduling change while retaining stale-result fencing.
- If cache reuse changes samples, disable that reuse and compare against the uncached reference.
- If a recovery loop fails, stop retries and surface the device state.
- If audio parity or sync fails, retain the separate failure evidence and withhold the corresponding release gate.

## 16. Review decision

**Milestone 1 only** is approved within section 5's boundaries. The read-only baseline is recorded in the linked report. Instrumentation and runtime measurements await explicit approval. No broad audio rewrite, visual Preview repair or change to protected subsystems follows from this plan. The previous ring64 run is encouraging evidence for one configuration and workload. It does not close the audio or visual Preview release gates.

**Current evidence status** Source inspection and existing trace review only. No new tests, builds, playback runs or hardware measurements were performed for this revision.

