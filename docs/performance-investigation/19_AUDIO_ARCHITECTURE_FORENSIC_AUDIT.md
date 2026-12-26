# 19 — Audio Architecture Forensic Audit

**Repository:** `D:\Octavius_Studio_Native`  
**Branch inspected:** `production-readiness`  
**Revision inspected:** `b48757c94`  
**Audit date:** 2026-12-25  
**Mode:** read-only source audit. No source file, dependency, timeline, export path, or user data was modified. No branch operation, build, test execution, or migration was performed.

## Purpose and evidence standard

This report answers the questions raised in the consolidated Octavius Studio findings:

- what the current audio architecture actually is;
- which reported symptoms are explained by source code;
- which are confirmed defects, probable defects, or still unverified;
- whether GStreamer is suitable as the primary audio execution backend;
- what a safe target architecture and staged change plan look like.

Evidence labels used throughout:

- **CONFIRMED** — directly visible in the named source path and lines, or reproduced by a read-only runtime probe.
- **PROBABLE** — the code mechanism is proven, but the specific reported occurrence was not captured with counters or a recording.
- **UNVERIFIED** — the source does not establish it, or the available telemetry is insufficient. It is not treated as false.

No assertion in this report relies on the previous audit document being current. That document predates the windowed audio path and is called out where it is now stale.

---

## Executive recommendation

**Do not make GStreamer the primary audio execution backend.**

GStreamer is currently integrated only as the **exclusive preview video decoder**. It owns demux, video decode, colour conversion, and scaling for preview. The repository explicitly states in `rust/export/crates/decoder/src/gstreamer_provider.rs:1-15` that **Octavius's `AudioSession` remains the only playback clock**. No GStreamer audio element, sink, or `gstreamer-audio` dependency exists in the current audio path.

The observed symptoms do not have a decoder-backend cause. They come from four product-level integration gaps:

1. the audio session is created only on the first play intent;
2. structural OAMR edits are not synchronised into an active audio session;
3. multiple background/prep paths can leave the session's audio plan semantically stale while a revision watermark makes it look current;
4. long-clip seeks and waveforms are prepared lazily at coarse 5-second / whole-range granularity, with no "buffering" gate.

Replacing the audio backend with GStreamer would not fix those gaps. It would also introduce a second mixer/effect implementation and risk breaking the stated **OAMR ↔ export parity**, which is the core invariant of this project.

**Recommended target:** keep the current authoritative design — OAMR/SceneIR → immutable audio plan → `AudioSession` mixer → pre-rendered/live `ner-audio` DSP → lock-free PCM ring → `cpal`/WASAPI output. Add a proper **structural plan synchronisation and buffering state machine** to that design.

**Keep FFmpeg:** it remains required for import audio extraction (`octavius_extract_audio`), export encoding/muxing, and as the fallback audio decoder for codecs not covered by Symphonia. Removing FFmpeg is not part of any stage below.

**GStreamer's only potentially valid future role** is an optional *audio PCM decoder adapter* behind the existing decode abstraction, specifically to cover codecs Symphonia cannot read without FFmpeg's whole-file fallback. Even that is not justified until the correctness fixes are delivered and a codec gap is demonstrated. GStreamer must not own mixing, effects, automation, the timeline clock, or the master OAMR plan.

---

## A. Existing audio architecture map

### A.1 Authority and high-level data flow

OAMR/SceneIR and the timeline remain the source of truth. The audio session consumes a flattened `ExportSnapshot`/`ExportClip` view; it does not own the project document.

```text
OAMR / SceneIR / timeline state
        │
        │ project → ExportSnapshot
        ▼
AudioSession::create_at(project, assets_dir, priority_ms)
        │
        ├── synchronous priority preparation (budgeted, nearest target)
        └── background prep worker (windows or whole-clip PCM)
        │
        ▼
Rendered PCM / persistent live racks (ner-audio)
        │
        ▼
Block-producing worker (128-frame blocks)
        │
        ▼
PcmRing (lock-free SPSC; default 32 × 128 frames = 85.3 ms at 48 kHz)
        │
        ▼
cpal output callback → Windows WASAPI
        ▲
        │ play_at / seek_ms / pause / live parameter mailbox
Native transport and playback clock (video preview follows this clock)
```

Important ownership boundary:

- Audio timeline positioning and mix correctness are defended in Rust by `AudioSession`, not by GStreamer.
- Preview video is a **consumer** of source positions; it is not the audio clock.
- Export is a separate offline rendering path using `ner-audio`; the live session is an execution view of the same project plan, not the exporter.

### A.2 Engine construction and playback

Relevant source points:

| Area | Source | Evidence |
|---|---|---|
| Audio session core | `rust/engine/crates/octavius-playback/src/audio_session.rs` | `create_impl` / `create_snapshot_impl`, `play_at`, `seek_ms`, `publish_plan`, `build_plan_seed`, prep worker |
| Ring-buffer design | `rust/engine/crates/octavius-playback/src/audio_session.rs:82-112` | 128-frame DSP blocks; 32 ring blocks; 48 MiB synchronous prep budget |
| Output sink | `rust/engine/crates/octavius-playback/src/audio_sink.rs` | `cpal`/WASAPI sink; the real-time callback is not the DSP path |
| Tauri command surface | `apps/desktop/src-tauri/src/commands/audio.rs` | `octavius_audio_session_create` (214), play (321), pause (351), seek (363), parameter commands (459-596), dispose (673) |
| Native transport | `apps/desktop/src-tauri/src/state/transport.rs` | play start calls `session.play_at` (208-229); seek drives the audio session (around 535) |
| Drift correction | `apps/desktop/src-tauri/src/playback_clock.rs:461-552` | transport-level realignment calls `play_at(video_ms)` |
| Cargo feature/backend | `rust/engine/crates/octavius-playback/Cargo.toml:24-33` | `cpal` is the optional real audio-device dependency; no GStreamer dependency |

The callback itself is deliberately small: it drains PCM, while decoding, window preparation, rack construction, and whole-clip re-rendering occur off the callback thread. That design should be preserved.

### A.3 Long-clip windowing and preparation

The "windowed" mode is an optimisation for long clips:

- 5-second windows: `WINDOW_FRAMES = 240_000` at 48 kHz, `WINDOW_MS = 5_000.0` (`audio_session.rs:152-159`).
- A clip becomes windowed only when all of these hold (`clip_is_windowed`, around `audio_session.rs:4214-4240`):
  - estimated PCM exceeds the window threshold;
  - effective playback rate is 1.0;
  - there is no non-empty keyframe automation for the clip;
  - there are no enabled range effects.
- Each window is range-decoded with padding, rendered through the clip's static rack, and retained under a session window byte budget (`DEFAULT_WINDOW_BUDGET_BYTES`, 96 MiB).
- The nearest window(s) to the playhead are prepared synchronously within the 48 MiB sync budget; the rest go to the background prep worker. The single nearest clip is always prepared synchronously (`audio_session.rs:102-108`, priority preparation ordering around `audio_session.rs:1983-1998`).
- Background workers are generation-fenced and re-prioritised towards the current playhead (`audio_session.rs:886-922`).
- For clips that are not windowed, the fallback is the whole-clip prepared PCM. That includes long clips with keyframes, a non-1.0 rate, or range effects. This is a memory/startup risk even if it is not the current 27-minute reproduction.

The worker plan is rebuilt and swapped at control points with `publish_plan(force_fallback, position)` (`audio_session.rs:3473-3527`). `build_plan_seed` constructs live racks and records which clips/tracks are live (`audio_session.rs:3550+`). Continuous effect parameters are then routed through a mailbox only when the relevant clip is live in the current plan (`audio_session.rs:2795-2819`).

### A.4 Critical worker behaviour: missing windows are mixed as silence

The worker adopts prepared segments at block boundaries. The source comment is explicit:

- prepared segments "become audible when the cursor reaches them"; they are not a precondition for continued transport;
- **"Missing segments mix silence until their swap lands"** (`audio_session.rs:5321-5327`).

This is the core mechanism behind silent playback after a seek into an unprepared region. `seek_ms` updates the priority and republishes the plan; it does not wait for the target window to become ready. The transport can therefore report **playing** while the output is correctly producing zeros because the destination window is not yet available.

### A.5 Frontend lifecycle and editable state

The native audio driver is in `apps/editor-ui/src/features/editor/player/native-audio-driver.ts`.

- `ensureFreshBuffer` compares the currently loaded project revision with `getLastSeenNativeRevision()` and calls `sessionCreate("", followTransport)` only when they differ (`native-audio-driver.ts:97-128`).
- `ensureFreshBuffer` is called only from the `play` branch of `driveNativeAudio` (`native-audio-driver.ts:169-197`). That is confirmed by the two call sites: its definition and line 179.
- When the native transport is driving, the UI's `seek` audio leg returns immediately; the audio driver deliberately does not send a seek (`native-audio-driver.ts:205-208`). The transport/clock layer owns the audio seek.
- `confirm`-style invalidation is limited: `markNativeAudioStale()` sets the loaded revision to `-1` (`native-audio-driver.ts:266-268`), but it is called only by native-authority hydration paths (undo/redo/paste/open), not by ordinary timeline editing.
- After any successful continuous parameter update, the sync controller calls `markNativeAudioSessionCurrent()`, which sets the loaded revision to the current project revision (`native-audio-driver.ts:270-277` and `audio-param-sync.ts:191-198`). This is intended to prevent needless session rebuilds after live parameter changes.

The editor's `octavius://project-changed` subscriber updates the revision mirror and schedules matte preview staging. It does **not** notify or invalidate the audio driver (`apps/editor-ui/src/features/editor/editor.tsx:194-212`). Structural audio edits therefore do not reach an active session.

### A.6 Parameter synchronisation paths

`apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts` is a coalescing continuous-parameter controller. It supports:

- clip effect parameter;
- clip volume;
- clip pan;
- clip keyframes;
- clip range effects;
- track effect parameter.

It does **not** support structural effect add/remove, clip add/delete, clip trim/split, or track changes. Those are OAMR edits, not parameter updates.

Each successful update is considered a reason to mark the session current (`audio-param-sync.ts:186-207`). Combined with the fact that `AudioSession` only accepts `set_effect_param` for effects already in its session snapshot (`audio_session.rs:2780-2793`), this creates a dangerous mixed-revision state. See C-02.

Volume is the clearest working comparator: `set_clip_volume` directly updates the prepared clip and, when the clip is live, writes the mailbox (`audio_session.rs:2911-2939`). Effects that are present and live follow the same mailbox path. `bass-treble` is live-safe and its band parameters are continuous-capable (`rust/export/crates/audio/src/rack/builder.rs:208-239`; `param_mailbox.rs:326`). The DSP support is present; the observed no-effect symptom is not evidence that the equalizer DSP is missing.

### A.7 Waveform generation path

Frontend:

- `apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx` requests peaks for the entire displayed clip span:
  - start = `trim.from`;
  - duration = display span;
  - bucket count = clamped pixel width (`audio-waveform.tsx:207-216`, request around `218-262`).
- The frontend cache is keyed by native path, start, duration, and bucket count; it is limited to 128 entries (`audio-waveform.tsx:113-159`).
- After receiving peaks, the component normalises amplitudes to the **maximum peak in that specific window** (`audio-waveform.tsx:264-277`).

Backend:

- `octavius_audio_waveform_peaks` accepts the request and returns only that window's peaks.
- The cache key includes the canonical file, size, modification time, analysis version, fine-bucket resolution, and *window start/end* (`apps/desktop/src-tauri/src/commands/audio.rs:1116-1175`).
- On a miss, it decodes the requested range. The range analyser decodes in at most 32-second chunks and returns the requested bucket view (`rust/export/crates/audio/src/analysis/mod.rs`, `decode_range_to_waveform`).
- The primary range decoder is Symphonia. On failure, the FFmpeg fallback decodes the **whole file first and then slices** the requested range (`rust/export/crates/audio/src/lib.rs:2722-2782`).
- The native waveform client is `apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts` (call site in `audio-waveform.tsx:127-134`).

Consequences:

1. A 27-minute clip at typical initial zoom requests a 27-minute range. It cannot use a cached per-window subrange; each pan/zoom window is a separate range request.
2. A split changes the range and therefore causes a new decode. The parent envelope is not reused.
3. The display amplitude is renormalised per clip/window, so the same audio data will look different after a split even without any analysis error.
4. The UI wait time is the time to decode and aggregate the whole requested range. There is no initial precomputation and no progressive fill in this component.

### A.8 GStreamer path in the current application

The GStreamer runtime is the preview video stack, not an audio stack:

- `apps/desktop/src-tauri/src/gstreamer_runtime.rs:1-8` describes GStreamer as the "exclusive preview decoder"; it lists video-related required runtime files at lines 13-20.
- `packaging/scripts/build-release.ps1:137-146` validates the staged runtime against those video files.
- `rust/export/crates/decoder/src/gstreamer_provider.rs` builds preview video pipelines and uses `appsink`; its module documentation explicitly preserves `AudioSession` as the only playback clock.
- The decoder crate depends on `gstreamer`, `gstreamer-app`, and `gstreamer-video` (`rust/export/crates/decoder/Cargo.toml:21-23`; workspace `rust/export/Cargo.toml:63-66`). There is no `gstreamer-audio` dependency in the Rust audio path.
- No audio path calls GStreamer. `gstreamer_plugins_ready` in the decoder is a video-preview prerequisite check.

A read-only probe against the locally installed GStreamer SDK (`C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64`, version 1.28.9) found `audioresample`, `volume`, `equalizer`, `audioconvert`, `wasapi2sink`, `wasapisink`, `directsoundsink`, and `autoaudiosink`. This proves the **development SDK** can offer audio elements. It does **not** prove the application's runtime contract, packaging guarantees, or tested audio path, because the app validates only the video-required files and has no GStreamer audio pipeline.

### A.9 Import and export paths

- Import audio extraction uses FFmpeg in `apps/desktop/src-tauri/src/commands/media.rs:1007-1229` (`octavius_extract_audio`). It can materialise an audio asset as a WAV with exact in/out ranges and deduplicates matching prior extractions.
- The offline `ner-audio` crate (`rust/export/crates/audio`) is the DSP/export implementation. It is also the same DSP family used by the live racks, which is the basis of the export parity design.
- No GStreamer audio element participates in import or export.

### A.10 State of the existing audio audit

`docs/performance-investigation/09_AUDIO_ENGINE_AUDIT.md` predates the windowed preparation path and is stale in at least two respects:

- AUD-001 says `create()` decodes every clip whole. Long clips now have a windowed path, with whole-clip preparation retained only for clips that do not satisfy the windowing conditions.
- AUD-002 says `octavius_audio_load` blocking `AudioSession::create` directly in an async function. The current `octavius_audio_session_create` runs creation inside `tauri::async_runtime::spawn_blocking` (`commands/audio.rs:241-246`).

Those old findings should not be used as current evidence.

---

## B. Evidence-backed analysis of the reported symptoms

| Reported symptom | Source-level explanation | Evidence status |
|---|---|---|
| Audio unavailable after adding a clip; available only after playback starts | `AudioSession` is created only by `ensureFreshBuffer()` from the `play` branch of `driveNativeAudio` (`native-audio-driver.ts:97-197`). `commands/audio.rs:211-212` also documents "Opens no device until play." There is no session on timeline insertion. | **CONFIRMED behaviour; design limitation** |
| Waveform appears after ~30-40 s | The frontend requests the entire clip span; the backend decodes that full range (32-second chunks, cache keyed by window), with no precompute. A 27-minute clip is a grand total of sequential range analysis. Exact duration is device/codec dependent and was not re-measured here. | **CONFIRMED mechanism; timing not reproduced** |
| Waveform changes after splitting | Splitting changes requested start/duration and removes the cache hit; the component normalises each displayed window to its own maximum. Width also determines bucket count. The data is not necessarily wrong, but the visual scale changes. | **CONFIRMED visual behaviour** |
| Playback instability after repeated cuts | Structural cuts do not update the active session. At the next play the revision causes a rebuild and new async prep, with many session snapshots across repeated edits. Contention/underrun is plausible but was not measured. | **CONFIRMED stale session; underrun cause UNVERIFIED** |
| Seek kills audio ~7-8 s while video is smooth | When the transport drives, the UI audio seek leg is a no-op (`native-audio-driver.ts:205-208`); the transport/clock path does call `seek_ms`, but `seek_ms` only republishes and prioritises. Missing target windows are mixed as silence until background prep adopts them (`audio_session.rs:5321-5327`). With 5-second windows and a limited resident set, a seek into an arbitrary point is likely to hit an unprepared window. The 7-8 s figure is consistent with two window-level misses but is not a constant. | **CONFIRMED mechanism; exact waveform duration not measured** |
| Audio continues through an empty gap after deleting a clip | Ordinary project changes do not notify the audio driver (`editor.tsx:194-212`); only undo/redo/paste/open hydration marks it stale. The active session keeps its old clip layout until a new create. | **CONFIRMED defect** |
| Volume works, but bass/treble/EQ has no audible effect | Volume is explicitly synced and can use a live mailbox. `bass-treble` is live-safe and its parameters are continuous. However, session effects come from the session's creation snapshot; structural adds/removes are not synced. A structural stale session can additionally be declared current after a later successful continuous parameter update, suppressing the rebuild that would have applied the new effect. The EQ DSP itself is not the cause. | **CONFIRMED integration defects; exact user sequence needs reproduction** |
| Effects do not work in real-time preview | Same structural-plan gap. Effects already present in the session can work through the mailbox; effects that are not in the session cannot. | **CONFIRMED** |
| Private bytes grew to ~1.59 GB while `audio_session` peaked at ~85 MB | The MDS subsystem figure is not the whole-process figure. AudioSession's own PCM is one component; video preview buffers, waveform/decode allocations, and caches are outside that subsystem number. Source shows plausible audio memory transients (whole-clip path, FFmpeg whole-file fallback) but the reported data does not establish their share. | **UNVERIFIED attribution** |

### B.1 The seek gap in detail

At 48 kHz stereo float32, 27 minutes of raw PCM is approximately:

```text
27 × 60 × 48,000 × 2 channels × 4 bytes = 622,080,000 bytes ≈ 593 MiB
```

The per-session window budget is 96 MiB, and it must also account for any retained dry and rendered forms. Even under the most optimistic counting, only a fraction of the timeline can be resident. A seek to an arbitrary point therefore normally lands on an unprepared 5-second window. The exact pre-buffering time is the decode/render time for that window, but it need not be 7-8 s in every case. The user-visible failure is that the app continues to claim playback while output is silent.

### B.2 The waveform latency in detail

The first request at full zoom has `start = trim.from`, `duration = display duration`, possibly a full 27 minutes. `decode_range_to_waveform` works through that in 32-second chunks and only returns the requested bucket view after the range is processed. There is no background precompute at import and no persisted fine envelope at the asset level.

Because the soundtrack can be shorter than the display span, the component requests based on display duration. That can over-read beyond the audio; a shorter file may clip or the backend may cap the range. This is an additional inefficiency, not the primary waveform problem.

### B.3 The visual change after split in detail

Waveform data is peak data, but the displayed envelope is relative:

```ts
const max = max(peak in this window);
amplitude = peak * (1 / max);
```

After a split, each half is its own window. If one half has a lower peak, its waveform is scaled up relative to the other half. The `width`-driven bucket count changes as well. This guarantees a visible change when the same recording is split, even if no samples were lost. It also makes the waveform unsuitable as a visual audio-integrity check.

### B.4 The "no effect" symptom in detail

Three distinct facts must be separated:

1. **The DSP exists.** `bass-treble` is explicitly supported in `rack::is_live_safe_kind` (`builder.rs:216-239`) and its parameters are continuous (`param_mailbox.rs:326`; the EQ probe builds the shelf bands at `probe.rs:260-262`).
2. **Live parameters can work.** If the effect is present in the session and the clip is live, `set_effect_param` overwrites the prepared clip, writes the mailbox, and returns without a re-render (`audio_session.rs:2795-2819`).
3. **Structural changes are not live.** Adding, removing, enabling, or disabling an effect is a structural OAMR change; it is not one of the continuous commands in `audio-param-sync.ts`. The session keeps the old effect list until it is recreated. The download path's only automatic rebuild is on the next play, subject to the revision watermark.

The exact reported test might have been "add EQ while a session exists, drag a band, expect real-time change." That is guaranteed not to work for a new effect. If the effect existed before session creation, and no structurally stale session was erroneously marked current, it should work through the mailbox. The audit did not reproduce the user's exact sequence.

---

## C. Confirmed defects, probable defects, and unverified hypotheses

### C.1 Confirmed defects

#### C-01 — Structural OAMR edits do not update the active audio plan

**Classification:** CONFIRMED correctness defect.  
**Severity:** Critical for edit-while-playing and delete/gap cases.

The audio driver is event-driven only for play intent. Ordinary `project-changed` events update the revision mirror and matte preview staging but not the audio driver (`editor.tsx:194-212`). The active `AudioSession` holds a snapshot for its lifetime. Nothing calls `sessionCreate` or an equivalent plan update on a clip delete, trim, split, or effect add/remove.

**Observable consequences:** deleted or shortened clips remain audible while the session is alive; audio can continue through a now-empty gap; the audible layout disagrees with the timeline until a later rebuild.

#### C-02 — Revision watermark conflates continuous parameter validity with structural plan validity

**Classification:** CONFIRMED defect in the validity protocol.  
**Severity:** High; can mask structural staleness beyond the current play.

A successful continuous update calls `markNativeAudioSessionCurrent()`, setting `loadedRevision = getLastSeenNativeRevision()` (`native-audio-driver.ts:270-277`, `audio-param-sync.ts:191-198`). That is only safe if the entire current revision's plan is represented in the running session. It is not safe if the revision also contains a structural change that the session can never apply through a continuous command.

A concrete sequence:

1. play (creates a session that does not include effect X);
2. add effect X in OAMR (structural revision);
3. successfully change the volume or another continuous parameter;
4. the continuous command calls `markNativeAudioSessionCurrent()`;
5. on the next play, `ensureFreshBuffer()` thinks the loaded revision is current and skips the rebuild.

The new effect can stay absent across subsequent plays until a separate invalidation path runs. This is a deterministic source-level path, not merely a UI timing concern. The exact observed EQ case might follow it in whole or in part.

#### C-03 — Seek to an unprepared region uses silent samples while transport reports playing

**Classification:** CONFIRMED latency/correctness defect for arbitrary seeks on long clips.  
**Severity:** High user-visible audio failure.

`AudioSession::seek_ms` reprioritises prep and republishes the plan. The target window is not synchronously guaranteed. The worker mixes silence for missing segments until their swap lands (`audio_session.rs:5321-5327`). There is no session-level "buffering" state reported to the UI, and the transport can keep advancing.

The report's 7-8 s observation is compatible with this design. It should be treated as an instance, not a fixed expectation.

#### C-04 — Active audio is not invalidated on ordinary structural changes

This is the same root as C-01, listed separately because it directly explains the "audio in an empty gap after deletion" symptom. **Classification:** CONFIRMED.  
**Severity:** Critical for correctness.

#### C-05 — Waveform visual scale is not split-invariant

**Classification:** CONFIRMED display defect (though statistically harmless).  
**Severity:** Medium; undermines trust and makes waveform verification unreliable.

Per-window peak normalisation and width-dependent bucketing change the waveform when a clip is split. The UI does not disclose the renormalisation.

#### C-06 — Waveform generation is demand-only, full-span, and non-reusable across split windows

**Classification:** CONFIRMED performance architecture defect.  
**Severity:** High for long assets.

The full range is decoded on demand; the cache key includes the requested window; split creates a new request; there is no asset-level precomputed envelope. The 30-40 s observation is plausible under this design, but the exact time must be measured on the target machine.

#### C-07 — FFmpeg range fallback decodes the entire file for every range request

**Classification:** CONFIRMED code behaviour.  
**Severity:** High for formats that defeat Symphonia; latent for the currently tested AAC file.

`decode_audio_range` tries the Symphonia range reader first. On any Symphonia error, `decode_audio_range_ffmpeg` calls `ner_decoder::decode_audio_via_ffmpeg(path)` and only then slices the range (`rust/export/crates/audio/src/lib.rs:2722-2782`). A seek or waveform range therefore turns into a full-file decode, including all allocations for the entire timeline. Symphonia's path avoids this for supported containers/codecs. This is a correctness fallback, not a good performance fallback.

#### C-08 — No pre-play session or prewarm

**Classification:** CONFIRMED design limitation, not a decoder failure.  
**Severity:** Medium UX issue.

`AudioSession::create` is called only on the first play intent. Timeline add does not create a session, and the command documentation says no device is opened until play. For a DAW-like expectation of auditioning/level preview before pressing play, this is a gap. It also means the first play pays for session creation.

#### C-09 — Track-effect parameter path is not wired to the current UI

**Classification:** CONFIRMED integration gap in this revision.  
**Severity:** Medium if track effects are an exposed feature; otherwise dead code.

`syncTrackEffectParam` exists in `audio-param-sync.ts`, the Tauri transport exposes `sessionSetTrackEffectParam`, and `AudioSession` implements it. However, there is no call site for `syncTrackEffectParam` and no TSX usage of `SET_TRACK_EFFECTS` in the inspected UI tree. If track-level effects are exposed through some path outside those searches, they still lack this live parameter synchronisation. This does not explain clip-level EQ failures by itself, but it is a real break in the advertised path.

### C.2 Probable defects

#### P-01 — Repeated cuts cause playback instability via prep/render contention and stale session churn

**Classification:** PROBABLE.  
**Evidence:** Each play after edits rebuilds the session; long-clip windows are prepared in background; each split creates additional clip slots and the next play may replay multiple windows. The audio ring is only about 85 ms at 48 kHz (32 × 128 frames) despite an outdated comment claiming 43 ms. If a worker misses a block due to decode/re-render contention, the callback has little slack. The pattern predicts underruns and momentary drops after many splits — the reported symptom.

**Missing:** no audio underrun counter or recorded output from the reproduction. This must not be reported as proven until instrumentation is added.

#### P-02 — The "no audible EQ" path is the structural staleness path

**Classification:** PROBABLE as the exact occurrence; CONFIRMED as a possible source path.  
The exact user actions are not recorded. The code path is deterministic once an effect is added to a live session and then a continuous parameter update marks the structurally stale session current. A recorded reproduction is required before attributing the specific incident.

### C.3 Unverified hypotheses

#### U-01 — Audio caused the process rise to ~1.59 GB

**Status:** UNVERIFIED. The MDS `audio_session` peak (~85 MB) is not the whole-process value. Whole-process private bytes include preview video frames, waveform decode, source caches, and other subsystems. Audio-side memory can spike in at least two source-supported places (whole-clip path for keyframed/rate-changed/range-effect clips; full-file FFmpeg range fallback), but no allocation trace ties those spikes to the reported peak. Do not attribute the entire increase to audio and do not dismiss audio as the cause of the entire increase.

#### U-02 — Audio underruns are the mechanism of "instability"

**Status:** UNVERIFIED. The ring and prep design make it plausible; no underrun count, callback starvation count, or output capture was provided.

#### U-03 — GStreamer preview video or its memory is the source of the 1.59 GB peak

**Status:** UNVERIFIED. It is a candidate subsystem alongside audio and timeline/preview staging. The MDS evidence provided does not give a per-subsystem breakdown sufficient to assign the peak.

#### U-04 — The specific waveform latency is caused by an FFmpeg fallback for the user's media

**Status:** UNVERIFIED. If the file's audio codec is supported by Symphonia, the range path is used; if not, each range may trigger the whole-file fallback. The user's file codec and decoder branch were not recorded in this audit.

---

## D. GStreamer capability and compatibility assessment

### D.1 What the repository actually uses

GStreamer's current role is:

- preview video decode, scaling, and colour conversion;
- appsink-backed delivery into Octavius's preview pipeline;
- an exclusive decoder with no FFmpeg video fallback (`gstreamer_runtime.rs:1-48`, `gstreamer_provider.rs` module documentation).

Its current non-role is:

- audio decode in the audio session;
- audio mixing;
- audio effects;
- audio output;
- audio clock;
- export.

The audio path is SMPTE-style PCM calculation driven by native transport, with `cpal` output. The two runtimes are coordinated by Octavius's own transport and frame-provider code, not by GStreamer's global pipeline clock.

### D.2 GStreamer strengths relevant to this problem

- Mature container/codec demux/decode, including decodebin.
- `appsink` can deliver PCM samples to a custom sink.
- `audioconvert`/`audioresample` can normalise format and rate.
- Built-in elements exist for volume, equalization, and audio sinks on Windows (confirmed in the local SDK: `volume`, `equalizer`, `audioresample`, `audioconvert`, `wasapi2sink`, `wasapisink`, `directsoundsink`, `autoaudiosink`).
- Pipeline seeking and preroll are mature.
- The runtime is already shipped for preview video, so the packaging cost of using existing GStreamer components for future audio decode is lower than introducing a completely new framework.

### D.3 Why GStreamer should not own primary audio execution now

1. **It creates a second audio authority.** The live and export paths currently share the `ner-audio` DSP family and the OAMR-derived plan. A GStreamer mixer would need to reproduce every live-safe rack, automation, range effect, fade, pan, and equalization semantic exactly, or the preview would diverge from export.
2. **The project explicitly keeps `AudioSession` as the only playback clock.** Adopting a GStreamer audio sink/clock would create competing clocks and require reworking transport ownership. This is a deep architectural change, not a decoder swap.
3. **The observed defects are not decoder defects.** Lifecycle, structural plan synchronisation, window readiness, waveform caching, and normalisation are responsible. GStreamer would leave all of them unsolved.
4. **The current GStreamer audio capability is not a product contract.** The app only validates its video runtime requirements. Claiming a supported GStreamer audio path would require new plugin validation, packaging assumptions, failure handling, and Windows-device regression tests.
5. **The app already has a working low-level output path.** `cpal`/WASAPI plus the lock-free ring is a deliberate design. Replacing it would discard tested real-time safety for no proven benefit.
6. **GES is explicitly out of scope.** The timeline must remain OAMR-owned. Moving toward GES would compromise the project's own design constraints.

### D.4 Valid optional use: PCM decode front-end behind `ner-audio`

A narrowly scoped evaluation could use GStreamer to decode *audio PCM only*, delivered via `appsink` to the existing range-decode abstraction, and keep all mixing/effects in `ner-audio`. This would be most relevant if:

- a codec cannot be handled by Symphonia;
- FFmpeg's whole-file fallback is proven to be a real latency/memory problem;
- the GStreamer audio plugin set is validated and shipped;
- sample-exactness through priming/delay, seek, and resampling is proven.

This is an optimisation for decoder coverage, not a migration of the playback engine. It must be gated by a measurement decision. It should not be started before the correctness work. It must not replace FFmpeg; FFmpeg remains for import, export, fallback, and codecs that are not covered.

### D.5 Recommendation

- **Primary audio execution backend:** keep `AudioSession` + `ner-audio` + `cpal`.
- **Preview video:** keep GStreamer.
- **Audio decode:** keep Symphonia as primary, FFmpeg as fallback, and consider GStreamer PCM decode only as an optional, later, validated adapter.
- **Timeline, mix, effects, automation, export semantics:** never delegate to GStreamer or GES.

---

## E. Proposed target architecture and data flow

### E.1 Core invariants

1. **One authority:** OAMR/SceneIR/timeline state is authoritative. `AudioSession` consumes an immutable plan derived from it.
2. **One audio execution engine:** `ner-audio` DSP and `cpal` output remain the only audio engine. Export and live preview share the same DSP semantics.
3. **No stale audible plan:** a session may not continue playing audio derived from a structural plan that no longer matches OAMR.
4. **No silent "playing":** if the target audio window for a play or seek is not ready, the product enters an explicit buffering state instead of claiming playback while emitting zeroes.
5. **Bounded memory and bounded lookahead:** the PCM ring, window cache, whole-clip fallback, and decoder caches are explicitly budgeted and reported.
6. **Deterministic audio parameters:** continuous parameters remain mailbox-driven; structural changes are explicitly versioned and applied through a plan operation.
7. **Export parity is a release gate.**

### E.2 Target control and data flow

```text
                     ┌──────────────────────┐
 OAMR/SceneIR ──────▶│ AudioPlan coordinator│◀──── edit/log/undo events
 (authoritative)     └──────────┬───────────┘
                               │ immutable plan + structural revision
                               ▼
                  ┌───────────────────────────────┐
                  │ AudioSession plan manager     │
                  │ - current / replacing / stale │
                  │ - generation + plan revision  │
                  │ - play / seek / buffering FSM │
                  └───────┬───────────────┬───────┘
                          │               │
            structural plan updates     continuous parameter mailbox
                          │               │
                          ▼               ▼
              ┌───────────────────────────────────┐
              │ Preparation + DSP execution       │
              │ - window scheduler               │
              │ - live racks / fallback render   │
              │ - generation-fenced prep jobs    │
              └───────────────┬───────────────────┘
                              │ 128/256-frame blocks
                              ▼
                        PcmRing (bounded)
                              │
                              ▼
                      cpal / WASAPI sink

 UI waveform ───▶ asset-level fine envelope cache (stable global scale)
 GStreamer ─────▶ preview video frames (AudioSession remains clock)
 FFmpeg ────────▶ import extraction, range-aware fallback, export encode
```

### E.3 Session lifecycle state machine

Recommended observable states:

- `absent`: no session built (permitted only if the UI clearly offers a "no audio loaded" state or a quick build).
- `building`: plan being prepared; no audible output asserted.
- `ready`: target window prepared; can play.
- `buffering`: seek/plan replacement in progress; transport may be moving within a bounded policy, but output is not presented as normal audio.
- `stale`: OAMR structural revision newer than the session; **must not play stale audio**.
- `error`: creation/prep failed; surfaced, not silently treated as silence.

For the first release of the fix, it is acceptable for a structural edit to pause playback, show `building`, and resume only after the new session is ready. This is safer than allowing stale audio and is far simpler than incremental plan patching. Incremental in-session structural updates can be a later optimisation.

### E.4 Structural versus continuous revisions

The protocol should represent two independent concepts:

- **plan revision/fingerprint:** changes whenever the clip/effect/track graph changes: add/remove clip, trim/split, fade that affects structure, effect add/remove/enable/disable, track chain, keyframe/range-effect topology.
- **parameter revision:** changes for continuous values that a mailbox can apply: gains, volume, pan, continuous filter parameters.

The UI must not mark a session current based solely on an acknowledged continuous parameter when the plan revision differs. A `sessionUpdatePlan`/`replacePlan` operation should carry the new plan revision and a generation. It returns an acknowledgement only after the new plan is installed and the target window is ready, or it returns a `buffering` state with a completion generation.

### E.5 Seek and startup behaviour

- On play/seek, the session's target position is set.
- Until the target window is ready, the session must report `buffering`. It must not be reported as actively playing audio.
- For continuous scrubbing, the transport can keep moving for video, but audio remains in `buffering` until a stable target has been prepared. A short debounce is appropriate; the final position must win and older prep generations must be dropped.
- The 5-second window size is an execution detail, but the readiness gate is mandatory. The target window must be guaranteed before the state becomes `ready`.
- For long clips, the policy must avoid starting playback when the window at the playhead is missing. This is primarily a correctness condition, not a latency optimisation.

### E.6 Waveform

- Precompute a fine peak envelope once per audio asset, off the UI thread, at import or idle time.
- Cache it at asset level with the source fingerprint and analysis version.
- Render a viewport by resampling from the fine envelope. Splits, trims, and zoom changes should reuse the same source envelope.
- Use a stable amplitude reference (asset-level or a fixed project-level scale). Do not normalise each displayed window independently.
- If the full envelope is still being generated, return a partial or "analysis in progress" response; do not make the UI wait for the entire range with no feedback.
- Keep the current backend fine-bucket budget.

### E.7 Decoder and memory

- Keep Symphonia first.
- Make the FFmpeg fallback range-aware: use input seeking and exact trimming so a range request costs a range, not a full-file decode. Ensure sample-aligned output matches the existing decoder's sample positioning.
- Instrument and account for the decoder cache, waveform envelope budget, and any fallback full-file transient outside `AudioSession`'s memory subsystem.
- Long clips with keyframes, non-1.0 rates, or range effects currently fall back to whole-clip preparation. That is semantically safe but memory/latency expensive. Add explicit estimates and a separate budget/telemetry path; do not silently rely on the window budget for those clips.
- Do not raise the window size or remove windowing to hide a correctness issue. Fix the readiness gate.

### E.8 Telemetry

Add first-class counters for:

- `plan_revision` vs `applied_plan_revision`;
- number and age of stale sessions;
- per-window decode/prep duration, target vs background;
- window readiness at play/seek;
- memory owned by `AudioSession` plus separately accounted decoder/waveform caches;
- device underruns / ring underruns;
- number of cancelled/superseded prep jobs;
- user-visible buffering intervals and their cause.

This is required to turn the probable findings (P-01/U-02) into verifiable facts.

---

## F. Migration plan in safe stages

### Stage 0 — Baselines and instrumentation (no behaviour change)

**Goal:** establish reproducible evidence before any semantic fix.

- Build an audio-output capture harness and a 27-minute fixture with distinguishable markers.
- Add counters/logging for the items in E.8, especially: period with playhead but silent output, streaming session plan revision, window readiness, prep time, underrun, and cache bytes.
- Record baselines for first play, seek, delete-while-playing, effect add, split waveform, and repeated cuts.
- Verify which codec branch Symphonia uses for the reproduction file.
- Update `09_AUDIO_ENGINE_AUDIT.md` to mark stale findings, or add a prominent pointer to this audit. This is documentation only.

**Exit gate:** every reported symptom has either a reproducible baseline or a clearly recorded "not reproduced." No behaviour has changed yet.

### Stage 1 — Establish plan truth and stop stale audio

**Priority:** first corrective stage; highest value.

- Separate structural and continuous revisions in the audio-facing state.
- Add a native **plan replacement/update operation** (or, in the immediate fix, explicit invalidation plus rebuild).
- On structural project changes:
  - mark the audio session `stale`;
  - stop stale audio immediately;
  - build the replacement plan (coalescing rapid edits; newest generation wins);
  - do not report `ready` or `playing` until the replacement's target window is ready.
- Correct the revision watermark: a continuous-parameter acknowledgement may update only the parameter revision, never imply structural freshness.
- Ensure effect add/remove/enable/disable are structural changes. Add a structural revision bump at the right OAMR command boundary.
- Wire the track-effect parameter path if track effects are exposed.
- Add tests that prove no audio from a deleted clip and no audio in a deleted gap while the transport reports playing.

**Exit gate:** C-01, C-02, C-04 and the structural portion of C-09 are covered by automated tests; output capture proves no stale audio. Playback may momentarily show buffering during replacement. This is acceptable for this stage.

### Stage 2 — Buffer-aware play and seek

- Implement explicit `buffering` state when the target window is not ready.
- Do not let the transport start or continue normal audio playback if the target window is missing; temporarily pause audio while the transport position is being settled, or hold the audio session and clearly surface the state.
- Seek: cancel superseded prep, prioritise the final target, and only then mark audio ready.
- If the product wants immediate pre-play audition, build a session at project open or first edit. Otherwise keep the documented no-device-until-play policy but make the first play's buffering state explicit.

**Exit gate:** C-03 no longer manifests as silent playback in the playing state. Cold-seek time is reported, not guessed. Underrun instrumentation confirms no callback starvation pattern.

### Stage 3 — Waveform determinism and precomputation

- Add an asset-level fine envelope computed asynchronously at ingest or idle time.
- Change the viewport request to use that envelope and render partial/in-progress results rather than waiting for a whole-clip range.
- Make the amplitude scale split-invariant.
- Reuse the envelope for splits and trims.
- Retain the existing backend byte budget.

**Exit gate:** splitting a clip does not change the shape/scale of its shared audio window. The UI remains responsive while a cold envelope is generated. The first visible paint is not blocked on analysis of the entire 27-minute asset.

### Stage 4 — Decoder fallback and memory accounting

- Make the FFmpeg fallback range-aware (input seek + exact sample trim); avoid repeated full-file reads.
- Add correct budget accounting and telemetry for decoder caches and whole-clip fallbacks.
- Address the whole-clip fast path only after the above; do not assume windowing is always used.
- Add regression tests for AC-3 or other codecs that force the fallback.
- Confirm export parity after any decoder change.

**Exit gate:** unrelated file length no longer multiplies seek/range cost when the fallback is used; no memory regression; export output is unchanged within the project's parity criterion.

### Stage 5 — Optional GStreamer audio decode evaluation (decision gate, not a migration)

Only consider this after Stages 0-4:

- define a narrow PCM-only decoder adapter behind the existing `ner-audio` range API;
- use GStreamer only for formats where Symphonia is inadequate and FFmpeg's fallback is still too expensive;
- validate plugin packaging, delay/priming, resampling, sample-accurate seek, and A/V sync;
- prove output equivalence against FFmpeg for the same decoded range;
- keep FFmpeg, keep `AudioSession`, keep cpal output, keep OAMR and export unchanged;
- abandon the experiment if there is no demonstrated codec/performance gap.

**Never in this stage:** GStreamer mixing, GStreamer effects, GStreamer audio clock, GES, or removal of FFmpeg. The decision gate must be documented before code is written.

---

## G. Risks, performance considerations, and dependencies

### G.1 Correctness risks

| Risk | Why it matters | Mitigation |
|---|---|---|
| Structural plan replacement races with play/seek | Playback could start from a stale or newly replaced plan, or double-audition during replacement | Reuse generation fencing and transport gate; define plan generation as a first-class session state; tests for interleaved play/seek/edit |
| Stopping stale audio is mistaken for a normal pause | UX confusion; transport and audio states diverge | Report separate audio and transport states; add explicit buffering/stale telemetry |
| Continuous-update acknowledgement still marks a structurally stale plan current | Reintroduces C-02 | Split revision domains; make the invalid combination impossible at the type/protocol level, not by convention |
| In-session structural updates are implemented before the state machine | Complex block-boundary swaps with automation tails and track effects; high defect risk | First use whole-plan replacement with buffering; make incremental updates a later optimisation |
| Seek/range decoder change shifts samples | Export and live preview could diverge from the previous sample-accurate position | Sample-aligned parity tests against known markers; run the project's export parity gate |
| Waveform amplitude normalization changed in one path only | UI and fallback could disagree; split invariance still broken elsewhere | Use the same normalization policy for native and fallback envelopes; test both |
| Memory accounting changes with an incomplete map | The process peak could remain unexplained or be misattributed | Instrument caches, decode transients, and video frame buffers as separate subsystems |

### G.2 Performance trade-offs

- **Ring headroom:** 32 blocks × 128 frames = 4,096 frames = 85.3 ms at 48 kHz. This is modest slack for a worker that can be paused by OS scheduling, decode I/O, or a fallback render. Any future structural operation must not block the worker or device callback. (The comment above `DEFAULT_RING_BLOCKS` still describes 16 blocks / 43 ms; that comment is stale.)
- **Window granularity:** 5-second windows mean even a perfect seek may have to decode up to 5 seconds of audio. The target architecture should not rely on 5-second prefetch to meet a tight seek target. The correctness gate is "don't play silence as if playing"; latency can be improved later with smaller windows or faster range decode.
- **Prefetch/render CPU:** background window preparation competes with playback rendering. Prioritisation helps, but instrumentation is needed to prove that decode contention does not cause underruns (P-01).
- **Memory:** 27 minutes of float32 stereo is ~593 MiB; the 96 MiB window budget keeps resident playback memory bounded. Whole-clip paths and fallback decodes can exceed that. The 48 MiB sync budget is a *preparation* budget, not a general memory cap.
- **Waveform cost:** precomputing full envelopes moves cost off the critical path and should be rate-limited/low-priority. Asset-level reuse is essential for splits and zoom.
- **First play:** prewarming reduces first-play latency but holds a device/session earlier. This is a product trade-off, not a free improvement.
- **Effect structure updates:** initially requiring a plan replacement may produce a brief audible gap. Applying structural changes live with crossfades is an advanced feature and should be separated from correctness.

### G.3 Dependencies and technology constraints

- **Rust workspace and Tauri/Cargo workflow** must be preserved. No release packaging changes are in scope.
- **FFmpeg** remains a hard dependency for `octavius_extract_audio`, export paths, and the fallback decoder. It must not be removed, even if the audio session uses Symphonia for the tested case.
- **GStreamer 1.28.9**: the local SDK provides audio elements, but the app's build/runtime contract only validates preview-video files. Any future audio-decode use would add packaging and plugin-availability dependencies. The current recommendation adds none.
- **cpal/WASAPI** is the current device backend. Changing it is not needed for the reported issues.
- **The BAT launcher and dev workflow** are unchanged; no new external service or runtime is required by Stages 0-4.
- **OAMR/SceneIR authority** must remain with the timeline engine. All structural audio changes are consequences of OAMR edits, not a second state store.

### G.4 Operational and testing dependencies

- Output verification needs a deterministic audio capture path (WASAPI loopback or a test sink) and a fixture with known markers.
- The measurement must record source-codec branch and GStreamer/FFmpeg availability. Otherwise "not reproduced" is indistinguishable from "different runtime."
- Tests must run on Windows with the same audio device configuration; results from a different output device or sample rate are not comparable.

---

## H. Reproducible test plan with measurable acceptance criteria

> All numeric targets below are **proposed acceptance thresholds** for the target architecture. They are not claims about current performance. Record Stage 0 baselines before enforcing them.

### H.1 Fixtures and environment

Use generated or licensed reference assets:

- **F1:** 27 min, 1920×1080, 30 fps, H.264 video, AAC 48 kHz stereo audio. One unique marker tone per minute so the tester can identify the audible minute from a recording.
- **F2:** audio-only, 48 kHz stereo, a codec/container that forces Symphonia to fall back to FFmpeg (for example, AC-3 in an MP4/MKV). Confirm the fallback branch by logging.
- **F3:** 27 min, 48 kHz stereo WAV containing alternating quiet/loud segments and per-second clicks, for exact timing and waveform tests.
- **F4:** the user's reproduction project if available, copied for testing only (never used as a source mutation target).

Environment record for each run:

- Windows build, CPU/GPU, output device, WASAPI mode, session sample rate;
- FFmpeg version/path;
- GStreamer runtime version/path and whether audio plugins are available;
- application build and source revision;
- whether audio output was captured by loopback or a test sink.

### H.2 Test cases

| ID | Scenario | Method | Pass criterion |
|---|---|---|---|
| T-01 | First play, cold | Open project, press Play, capture output | Either: (a) explicit buffering is shown until ready and then audio starts; or (b) if prewarmed, first audible sample at the current playhead begins within 100 ms p95 after Play at a prewarmed position. No interval >50 ms is silent while the UI claims normal playback. |
| T-02 | First play, already ready | Prewarm, press Play | First output sample corresponds to the playhead within the capture's 10 ms alignment resolution; no unintended leading silence >20 ms. |
| T-03 | Seek to unprepared point | Play at 0:00, seek to 23:00, capture output and UI state | The session enters/announces buffering; audio does not silently play through the target window. Once ready, output matches the 23:00 marker. No stale old-position audio after the seek completes. |
| T-04 | Rapid seek storm | Issue 20 seek requests over 2 s, end at a known marker | Only the final request may own the audio state; older generations are discarded. After settling, output matches the final marker. No orphan audio from an intermediate seek. |
| T-05 | Delete an audible clip while playing | Begin on a marker section; delete the clip under/around the playhead; capture | Audio from the deleted material stops within 100 ms or the transport pauses and surfaces the state. No deleted clip audio is audible after the replacement is ready. No empty-gap audio continues from the deleted clip. |
| T-06 | Split/trim while playing | Split the current clip three times; capture | Audible content corresponds to the post-split timeline. No stale pre-split clip boundaries. The session either enters buffering or applies the new plan, with no silent "playing" period. |
| T-07 | Add an effect while a session exists | Add `bass-treble`; change `bassGain` to a defined value; play | After the specified ready transition, the EQ effect is audible. If the design requires a plan replacement, it is completed before playback is reported ready. It must not be silently ignored. |
| T-08 | Continuous effect parameter | With an existing live effect, change a continuous band gain during playback | Audible change begins within 30 ms p95 of the acknowledged parameter boundary; no click, drop-out, or stale value. |
| T-09 | Track-effect path (if exposed) | Change a track effect parameter | The native session receives the update; audible effect is applied under the same conditions as clip effects. The UI path is present, not dead code. |
| T-10 | Waveform split invariance | Use F3; capture the waveform peak vector before and after a split; request both halves | For the shared material, the normalized peak shape matches after accounting for bucket resolution (within ±1 bucket and ±2% relative amplitude). A split alone must not rescale the displayed waveform. |
| T-11 | Cold waveform responsiveness | Open F1 with an empty waveform cache; interact with timeline/transport | Transport and UI are not blocked by waveform analysis. First visible waveform can render progressively; a cached full envelope paints within 200 ms. No "waiting for entire asset" state is required to play audio. |
| T-12 | Codec fallback cost | Use F2; seek to 20 positions across the file; measure fallback decode/traffic | A range request does not scale with file length. Seek cost for a 27-minute file is within 1.25× of a 5-minute file using the same codec and device (constant range size). No repeated whole-file decode per seek. |
| T-13 | Repeated cuts and playback | Create 20 sequential cuts; perform 10 play/pause/seek cycles | Zero underruns and zero missed window deadlines recorded by instrumentation. No stuck session. Output markers agree with the timeline after the final state. This makes P-01 falsifiable. |
| T-14 | Memory budget | Run 20 create/play/pause/dispose cycles on F1 | AudioSession-owned memory at steady state stays within 1.25× its configured window budget on the windowed path. Process-private-bytes growth after the 20 cycles is ≤50 MiB. No unbounded growth in decoder or waveform caches. |
| T-15 | A/V sync and drift | Play 27 min with marker audio; measure at 5, 15, and 25 min | Audio/video offset ≤40 ms p95 and ≤100 ms max at the sampled points. The audio clock does not drift outside the existing clock contract. |
| T-16 | Export parity | Render the test timeline through live and export paths using a deterministic effect chain | Export PCM versus the expected canonical result remains within the project's existing parity gate. Live windows and whole-clip paths produce the same signed sample sequence for the exercised effects at block boundaries. |
| T-17 | Source regression | Run the existing project tests for audio session, window prep, waveform, and GStreamer preview | All pass. No GStreamer audio dependencies or audio elements appear in the primary path. FFmpeg import extraction still works. |

### H.3 Evidence collection

For each test, retain:

- the source revision and runtime versions;
- the fixture hash and codec branch;
- the UI state timeline (playhead, audio state, client event timestamps);
- captured audio with a known sample offset;
- MDS counters and subsystem memory;
- a pass/fail result with the measured first-sample, gap, seek, and underrun values.

A test is not "passed" by absence of a log line; the output must be captured or a counter must prove the invariant.

---

## I. Exact files needing modification later

The list below is the implementation scope implied by the recommended plan. No listed file has been modified by this audit. The list is not a migration to GStreamer; it is the surface needed to make the existing architecture correct.

### I.1 Stage 1 — structural plan truth and stale-state prevention

| File | Required change |
|---|---|
| `rust/engine/crates/octavius-playback/src/audio_session.rs` | Add a structural plan/revision concept; support plan replacement or explicit invalidation; expose stale/buffering state; ensure missing windows are not reported as normal playback; add generation-fenced plan replacement if implemented at this layer; extend telemetry. |
| `apps/desktop/src-tauri/src/state/transport.rs` | Mark audio stale on structural changes when appropriate; coordinate transport gating with the audio state; ensure play/seek only arms the new plan after readiness (or reports buffering). |
| `apps/desktop/src-tauri/src/playback_clock.rs` | Reconcile drift/seek handling with the new buffering state; never request `play_at` into an unready structural plan without reflecting the state. |
| `apps/desktop/src-tauri/src/commands/audio.rs` | Add the plan-replacement/structural-update command or status query; extend `AudioSessionInfo`/status with audio state and readiness; keep `spawn_blocking` for creation. |
| `apps/editor-ui/src/features/editor/player/native-audio-driver.ts` | Subscribe to structural audio invalidation; stop treating a continuous-update acknowledgement as proof of structural freshness; trigger/await a new session plan; expose buffering/stale state. |
| `apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts` | Separate parameter and plan revision bookkeeping; do not call the structural "session current" path after continuous updates alone; add a structural-plan sync operation if a new RPC is introduced. |
| `apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts` | Add typed IPC for the new structural update/state commands. |
| `apps/editor-ui/src/features/editor/editor.tsx` | Route ordinary `project-changed` structural events to the audio invalidation/synchroniser, not only to matte preview staging. |
| `apps/editor-ui/src/features/editor/panels/effect-controls/applied-effect-row.tsx` | Ensure effect add/remove/enable/disable are treated as structural changes; only parameter changes should use the continuous path. |
| `apps/editor-ui/src/features/editor/panels/effect-controls/effect-controls-inner.tsx` | Keep continuous volume/parameter dispatch separated from structural effect updates. |
| `apps/editor-ui/src/features/editor/hooks/use-timeline-events.ts` (and any edit command dispatch that reaches audio) | Confirm that structural edits are routed through the invalidation path and do not silently leave the audio plan stale. |

If track effects are an exposed feature, additionally wire the currently unused path:

| File | Required change |
|---|---|
| `apps/editor-ui/src/features/editor/bridge/audio-param-sync.ts` | Call `syncTrackEffectParam` from the track-effect control path. |
| Track-effect UI component(s) that dispatch `SET_TRACK_EFFECTS` | Add parameter sync and structural invalidation; the current tree has no TSX call site for either. |
| `rust/engine/crates/octavius-playback/src/audio_session.rs` | Already implements `set_track_effect_param`; verify it is reachable and tested end-to-end. |

### I.2 Stage 2 — readiness and buffering

| File | Required change |
|---|---|
| `rust/engine/crates/octavius-playback/src/audio_session.rs` | Define and expose prepared-state queries; make window readiness part of the play/seek contract; do not advance "audible" state on silent windows. |
| `apps/desktop/src-tauri/src/commands/audio.rs` and `state/transport.rs` | Propagate buffering/readiness to the UI; gate or pause transport audio during unresolved seeks. |
| `apps/editor-ui/src/features/editor/player/native-seek.ts` | Surface buffering feedback for native-transport-driven seeks; do not assume an unqualified seek is immediately audible. |
| `apps/editor-ui/src/features/editor/player/native-audio-driver.ts` | Display/observe readiness; coordinate first-play and seek state. |
| UI transport/status components that render transport state | Show `buffering`/`stale` as distinct from normal playback. |

### I.3 Stage 3 — waveform

| File | Required change |
|---|---|
| `apps/desktop/src-tauri/src/commands/audio.rs` | Add asset-level envelope precomputation or a persistent fine-envelope path; keep cache and byte budget; expose progress/range reuse. |
| `rust/export/crates/audio/src/analysis/mod.rs` | Reuse/precompute envelopes; ensure range analysis does not force a whole-clip wait. |
| `apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx` | Stop per-window normalization; use stable scaling; render from the asset envelope; keep split/trim reuse; adjust cache semantics. |
| `apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts` | New request/progress shape if the backend gains precomputed envelopes. |

### I.4 Stage 4 — decoder fallback and cache accounting

| File | Required change |
|---|---|
| `rust/export/crates/audio/src/lib.rs` | Replace full-file FFmpeg range fallback with a range-aware decode; maintain sample alignment. |
| `rust/export/crates/decoder/src/audio_provider.rs` | Add a range-aware FFmpeg helper (input seek, exact trim) or a streaming fallback. |
| `rust/export/crates/audio/src/analysis/mod.rs` | Use the range-aware fallback; keep chunked range analysis. |
| `apps/desktop/src-tauri/src/commands/audio.rs` | Account for waveform/decode caches and whole-clip fallbacks in diagnostics. |
| `rust/engine/crates/octavius-playback/src/audio_session.rs` | Report whole-clip vs windowed memory and fallback use; add underrun/readiness counters. |

### I.5 Documentation and tests

| File | Required change |
|---|---|
| `docs/performance-investigation/09_AUDIO_ENGINE_AUDIT.md` | Mark old AUD-001/AUD-002 as superseded or fix their descriptions. |
| New/expanded tests in the owning crates (`audio_session.rs` tests, `commands/audio.rs` tests, Rust audio analysis tests) | Encode T-03/T-04/T-05/T-06/T-07/T-10/T-12 and readiness invariants. |
| New UI/integration tests for the audio driver | Prove structural invalidation, revision-domain separation, and buffering state. |

### I.6 Explicitly not needed for this recommendation

Do not change the following merely to adopt GStreamer for audio:

- `rust/export/Cargo.toml` and `rust/export/crates/decoder/Cargo.toml` (no new `gstreamer-audio` dependency under this plan);
- `apps/desktop/src-tauri/src/gstreamer_runtime.rs`;
- `packaging/scripts/build-release.ps1`;
- `apps/desktop/src-tauri/tests/gstreamer_preview_integration.rs`;
- FFmpeg dependencies and `commands/media.rs` extraction unless implementing Stage 4's fallback improvements.

Any Stage 5 GStreamer PCM decoder experiment would be a separately reviewed change and must not remove any FFmpeg dependency or alter OAMR/export authority.
