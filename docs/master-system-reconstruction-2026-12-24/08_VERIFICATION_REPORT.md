# Octavius Studio — Independent Architecture Verification Report (2026-12-24)

> **Update 2026-12-26:** This is the original 2026-12-24 audit record and is preserved unchanged for history. For the current system state see `10_UPDATE_2026-12-26.md` in this folder (diagram, registers and data files there carry `update2026-12-26` blocks).

Read-only, source-level verification of seven subjects raised against the master diagram.
No application source was modified. Findings and machine-readable evidence live in
`data/verification-findings.json` (28 findings) and new `RISK-065..071` entries were added to
`data/failure-register.json`.

## 1. Method and evidence rules

- Every conclusion below cites a file and line region read in this session.
- Production reachability was traced from the Tauri command / UI caller through the shell to the crate function; library-only code is labelled as such.
- Feature gates were checked in the two `Cargo.toml` files that decide what the shipping shell compiles (`octavius-playback` features `audio-device` only; `octavius-captions` features `backend-whisper`, `model-download`).
- Nothing was executed except small Node analysis scripts (IPC inventory, IPC usage scan, model build, link check). Runtime questions are listed in §7.
- Conclusions use: CONFIRMED DEFECT, CONFIRMED DESIGN LIMITATION, POTENTIAL RACE, ACCOUNTING GAP, FALSE POSITIVE, STALE FINDING, UNRESOLVED.

## 2. Prioritized register

| ID | Prio | Subject | Conclusion | Finding |
|---|---|---|---|---|
| VF-01 | P1 | 1 OAMR | CONFIRMED DEFECT | Shared matte-cache reclaimer self-deadlocks during over-hard-ceiling admission (preview path). |
| VF-02 | P1 | 1 OAMR | CONFIRMED DESIGN LIMITATION | Advisory admission can overcommit; Essential callers bypass rejection. |
| VF-03 | P2 | 1 OAMR | STALE FINDING | Diagram/table said 4 registered reclaimer tags and MatteCache exempt; production registers 5 tags, matte cache has a live reclaimer. |
| VF-04 | P3 | 1 caches | FALSE POSITIVE | `cache-fast` is a single-slot plan, not an accumulating cache; no OAMR gap. |
| VF-05 | P3 | 1 caches | ACCOUNTING GAP | `ShaderCache` is not OAMR-accounted/reclaimable, but bounded by the static shader catalogue. |
| VF-06 | P2 | 1 caches | ACCOUNTING GAP | Reader ahead queue (192 MiB) and FrameStream inflight are outside OAMR accounting. |
| VF-07 | P2 | 2 mask | FALSE POSITIVE | The unbounded mpsc `InferenceWorkerHandle` has no production caller; commands build the engine directly. |
| VF-08 | P2 | 2 mask | CONFIRMED DESIGN LIMITATION | Per-command 5-session model load, no single-flight, blocking loop in async command, same-request rerun does not cancel prior run. |
| VF-09 | P3 | 3 UI | FALSE POSITIVE | Clip Speed/Duration stub row is replaced in the rendered menu by the adoption row that opens the Speed dialog. |
| VF-10 | P3 | 3 UI | CONFIRMED DESIGN LIMITATION | Sequence preview-render rows disabled off-shell, wired in the Tauri shell. |
| VF-11 | P2 | 3 UI | CONFIRMED DESIGN LIMITATION | Central shortcut registry owns almost none of the real shortcuts (no id/bindable); 29 raw keydown listeners. |
| VF-12 | P3 | 3 UI | CONFIRMED DESIGN LIMITATION | `menu-item/` widgets have no importer; legacy caption backend retired. |
| VF-13 | P2 | 3 IPC | CONFIRMED DESIGN LIMITATION | 274 commands registered; 56 have no literal TS mention (API/diagnostic/legacy, including all cache and all legacy audio commands). |
| VF-14 | P1 | 4 schedule | FALSE POSITIVE | `FrameScheduler::publish` not notifying is safe: every run-gate transition notifies the waker; worker is self-timed while playing. |
| VF-15 | P3 | 4 diagram | STALE FINDING | `sh-transport-gate` / `sh-render-scheduler` were diagram orphans, not unconnected code. |
| VF-16 | P2 | 4 ring | POTENTIAL RACE | Reader and live worker publish same-era frames with no frame-index ordering fence in the ring. |
| VF-17 | P2 | 4 memory | CONFIRMED DESIGN LIMITATION | Combined retention: ring + FrameStream soft/forgiven/one frame; reader queue unaccounted. |
| VF-18 | P2 | 5 decoder | FALSE POSITIVE | GStreamer is genuinely the exclusive preview video decoder; FFmpeg is the export decoder. |
| VF-19 | P2 | 6 export | CONFIRMED DEFECT | Bootstrap launcher passes `--token`; the runtime CLI does not accept it. |
| VF-20 | P3 | 6 export | FALSE POSITIVE | `ExportService` single-flight TOCTOU is unreachable; desktop uses `ExportQueue` + `run_export_job`. |
| VF-21 | P3 | 6 export | CONFIRMED DESIGN LIMITATION | Legacy WS export adapter reachable via localStorage flag or off-shell. |
| VF-22 | P1 | 6 export | CONFIRMED DEFECT | Muxer `finish()` waits without timeout; a stalled ffmpeg keeps the single export worker blocked after the 15-min watchdog event. |
| VF-23 | P3 | 6 export | FALSE POSITIVE | Output validation and backup-swap atomic promotion are implemented as described. |
| VF-24 | P2 | 7 audio | CONFIRMED DESIGN LIMITATION | Legacy `PreviewAudioSink` is compiled out (NullSink); legacy audio commands have no UI caller. |
| VF-25 | P3 | 7 audio | FALSE POSITIVE | Loudness/waveform/spectrum/stereo/detection are consumed through `octavius_audio_analyze`. |
| VF-26 | P2 | 7 captions | CONFIRMED DESIGN LIMITATION | Shell enables whisper.cpp; refinement is `IdentityRefiner`; alignment validation is warning-only; interpolated words score 1.0. |
| VF-27 | P2 | 7 clipping | CONFIRMED DESIGN LIMITATION | Shell worker supplies extraction/transcription; crate discards `build_ranges` and V10.1 portfolio; render cancel per-clip only, no timeout/kill. |
| VF-28 | P3 | 1 governor | CONFIRMED DEFECT | Opt-in resource telemetry sampler stop flag is never read by its loop. |

## 3. Subject 1 — OAMR accounting, reclamation and admission

### VF-01 (P1, CONFIRMED DEFECT) — matte-cache reclaimer self-deadlock
- `DirectoryMatteProvider::read_frame` holds the shared cache mutex while calling `put`:
  `rust/export/crates/mask-intel/src/provider_dir.rs:211-215`.
- `MatteCache::put` calls `request_memory_admission`:
  `rust/export/crates/mask-intel/src/cache.rs:214-225`.
- Over the hard ceiling `request_memory_admission` runs `enforce_pressure_policy(true)`
  (`rust/export/crates/protocol/src/resource_pressure.rs:771-792`), which invokes every registered
  callback (`:720-746`) with no recursion guard.
- The shell registers the `"matte_cache"` reclaimer that locks the same
  `Arc<std::sync::Mutex<MatteCache>>` (`apps/desktop/src-tauri/src/state/core.rs:521-535`), and the
  preview provider is given that shared Arc (`commands/mattes.rs:302-305,327`).
- Result on the over-ceiling path: same thread re-locks a non-reentrant `std::sync::Mutex`.
- Contrast: `readback_ring.rs:382-400` explicitly runs admission **outside** its lock "so pressure
  reclaimers cannot deadlock".
- Reachability: preview (shared cache). Export builds `provider_for_project(None)` with a private
  cache (`commands/export.rs:1227`) so it is not affected.
- No test covers this path. Runtime check: set ceilings below tracked bytes and call `read_frame`.

### VF-02 (P1, CONFIRMED DESIGN LIMITATION) — advisory admission / Essential bypass
- Test pins advisory semantics: `resource_pressure.rs:969-980` (`admission_decision_is_advisory_not_reserved`).
- Over-ceiling branch: `:771-792`; `Essential` returns `AdmittedAfterReclaim` unconditionally at `:812-814`.
- Essential callers: `audio_session.rs:2077,2114`, `readback_ring.rs:327`, `preview_pipeline/ring.rs:449`.
- Concurrent-owner window example: decoded audio cache reads delta under a lock, releases it, admits, then re-locks to insert (`rust/export/crates/audio/src/lib.rs:231-243`). Frame cache serializes same-cache inserts via `&mut self` (`frame_cache.rs:568-616`); cross-cache remains unserialized.
- Bounded by per-owner budgets, but the hard ceiling is not a strict cap.

### VF-03 (P2, STALE FINDING) — reclaimer registry count
- `RECLAIMER_POLICY` = 10 entries: 4 `Registered` tags + 6 `Exempt` (`resource_pressure.rs:67-120`), and it marks `MatteCache` Exempt.
- Production registrations are 5 tags: `audio_clip_reuse_cache` (`audio_session.rs:1680`), `decoded_audio_cache` (`audio/src/lib.rs:169-172`), `readback_ring` (`readback_ring.rs:198`), `preview_ring` (`preview_pipeline/ring.rs:298`), and `matte_cache` (`state/core.rs:523-534`).
- The Exempt reasons for the other six say each owner reclaims inside its own admission/eviction path (decoder memo, GPU pool, GPU held media, frame cache, temporal cache, matte cache). For matte cache the table is stale: `cache.rs` now has a byte budget, LRU eviction, admission, and `reclaim_for_tier`.

### VF-04/05/06 (caches)
- `cache-fast` — FALSE POSITIVE: `apps/desktop/src-tauri/src/preview_pipeline/render.rs:263-275` is one struct slot `(revision, raster, Option<FastPathPlan>)`; `fast_path.rs` has no cache. Nothing accumulates.
- `cache-shader` — ACCOUNTING GAP: `rust/export/crates/gpu/src/shader_cache.rs` is a `HashMap<String, ShaderModule>` owned by `RenderGraphExecutor` (`executor/types.rs:263`), populated by `get_or_compile` in `executor/pipelines/*` and `passes.rs`; only an unused `clear()` exists. Bounded by the static shader-name catalogue; not in OAMR.
- Reader queue — ACCOUNTING GAP: `reader.rs:60,444-479` caps `queue_bytes` at 192 MiB locally; no `SubsystemMemory`, no admission, no reclaimer. At 4K RGBA (~33 MiB/frame) this is about 5 frames. FrameStream inflight budgets (`frame_stream.rs:75-89,387-424`) are also private counters not visible to `current_pressure_tier()`.

## 4. Subject 2 — mask inference worker

- **VF-07 FALSE POSITIVE**: `mask-intel/src/worker.rs:51-161` uses `std::sync::mpsc::channel()` (unbounded), per-task `NativePromptSegmentationEngine::default()`, per-task VOS clear, and frame-granularity cooperative cancel — but `InferenceWorkerHandle` / `submit_task` have **no production caller** (only `lib.rs:87` re-export and worker.rs tests; grep over `apps/desktop/src-tauri` and `rust`).
- **VF-08 CONFIRMED DESIGN LIMITATION** — the real production path is in the commands:
  - `commands/mask_intel.rs:46` (`octavius_mask_segment_frame`) and `:225` (`octavius_mask_track_sequence`) construct `NativePromptSegmentationEngine::default()` per call;
  - `inference.rs:59-71` probes checkpoint dirs and `Sam2Engine::load_from_dir` (`sam2_engine.rs:50-58`) creates 5 ONNX sessions per engine;
  - `ort_sys.rs:36-59` sets `with_intra_threads(4)` per session (DirectML attempt → CPU fallback); `ort_probe.rs:70-73` is a heuristic (`symbol || system32 || version contains "1."`);
  - `octavius_mask_track_sequence` is an `async fn` whose whole decode/inference loop (`mask_intel.rs:249-359`) runs synchronously inside the async task (no `spawn_blocking`);
  - `:220` inserts a new cancel flag for `request_id` without setting the previous flag (the `octavius_track_mask` path at `commands/dispatch.rs:292-299` does supersede). Two concurrent tracking runs therefore both execute, each with its own engine and thread pools.

## 5. Subject 3 — UI and command reachability

- **VF-09 FALSE POSITIVE — Speed/Duration stub.** Base row at `menu-bar.tsx:454` (notice handler `:762`) has label `"Speed/Duration."`. The adoption catalogue (`catalog.ts:131,134`) inserts `clip.speedDuration` with the identical label after that anchor, and `mergeAdoptedMenus` removes base rows whose label matches an adopted leaf (`plan.ts:98-114`). The adopted handler opens the speed dialog (`useMenuAdoptions.tsx:203-207`). The base handler is unreachable dead code unless the merge fails.
- **VF-10** Sequence preview render: disabled when `!isNativeShell()` (`menu-bar.tsx:500-512`); window events consumed by `use-preview-render-status.ts:142,152` → native preview-render client. Design limitation (web build has no native render cache), wired in the desktop shell.
- **VF-11** Shortcut registry: `useShortcut` calls pass no `id` and no `bindable` (`editor.tsx:339-341`, `timeline.tsx:299-301`, `menu-bar.tsx:685,735`, `editor-context.tsx:32`), and the shortcuts dialog only offers "Change" when `shortcut.bindable` (`keyboard-shortcuts-dialog.tsx:161-170`). 29 raw `addEventListener("keydown"...)` sites exist across `apps/editor-ui/src`; those shortcuts cannot be remapped and are outside the dialog.
- **VF-12** `features/editor/menu-item/{texts,captions,sfx-add,voice-over-add,ai-voice-add}` have no importer in `src`.
- **VF-13** 274 registered commands, 0 duplicates, 0 missing definitions (`data/ipc-surface.json`). Literal scan (`data/ipc-usage-audit.json`): 218 mentioned somewhere in TS source, **56 not mentioned**; no unregistered TS command literal (the single `octavius_app` hit is an identifier, not a command). Groups with zero TS mentions: `cache` 5/5; `snap` 4/6; legacy audio 8; 12/34 VCS. All 56 are listed in the JSON. This is a literal scan, so a few could be reached through dynamically built names, but the listed groups were checked and none are.

## 6. Subject 4 — playback scheduling, waker, ring, memory gates

- **VF-14 FALSE POSITIVE — the publish/waker suspicion.** `FrameScheduler::publish` stores an `AtomicU64` only (`scheduler.rs:35-37`). The render worker parks **only** when `PreviewRunState::from_parts(cfg.enabled, transport.playing || preroll_render)` is not Playing (`preview_loop/render.rs:258-330`). Every transition that can open that gate calls `preview_waker.notify()`: play-arm (`state/transport.rs:192`), play-prepared → `bump_preview_generation` (`transport.rs:243`) → notify (`state/core.rs:842`), preview configure (`transport.rs:851`), content edit (`core.rs:1007`) / supersede (`:946`), still bump (`:1065`). While playing the worker is not parked — it paces itself on its own deadline (`render.rs:218-220,417,455,589-591`). `transport_set_rate`/`set_loop` do not notify and need not: they never open the gate while paused.
- **VF-15 STALE FINDING (diagram omission)** — `sh-transport-gate` and `sh-render-scheduler` are real and connected: transport gate locks in `state/transport.rs:90,286,348,396,515,637,682`, audio commands (`commands/audio.rs:245,306,335,350,658`), `state/core.rs:810,890,1085`; `commands/preview.rs:563-582` runs `begin_still_request` then `render_scheduler.submit`.
- **VF-16 POTENTIAL RACE — two producers, one ring.** Ring publish fences generation/revision only (`ring.rs:464-510`). The reader publishes only when `head_frame == desired` and stamps current identity (`reader.rs:230-352`). The live worker samples raw desired (`render.rs:394-400`) but renders a leaded target and publishes it (`:1587-1602`), with its skip test requiring the reader marker to equal the raw desired index (`:439-456`). If the reader publishes desired while live publishes a leaded target, the ring accepts both and `take_latest` returns the last pushed (`ring.rs:576-581`), which may have the lower frame index. No guard was found in delivery or `monitor_state`.
- **VF-17 memory gates.** Delivery gate is `frame_stream.inflight_bytes()` against 4 MiB (`delivery.rs:10,394-402`), with an `OversizedAdmissionGate` allowing one frame > 4 MiB only when inflight is zero, hard frame cap 64 MiB (`delivery.rs:21-37`). FrameStream: 64 MiB soft, 256 MiB hard including forgiven, 64 MiB cumulative forgiveness after 500 ms (`frame_stream.rs:75-89,387-424`). Worst tracked retention per attachment before refusal: 64 soft + 64 forgiven + one frame ≤ 64 MiB. PreviewRing is separately accounted and has a reclaimer (`ring.rs:292-326`); the reader queue is unaccounted (VF-06).

## 7. Subject 5 — decoder selection per production path

| Path | Decoder | Evidence |
|---|---|---|
| Program monitor live | **GStreamerVideoProvider** (exclusive) | `media_providers/slots.rs:125-157,186-218`; `media_providers/cache.rs:478` |
| Source monitor | **GStreamerVideoProvider** (same opener) | `commands/source_monitor.rs:144` |
| Timeline still / scrub | same shared provider via `octavius_render_frame` and `StillAcquiringProvider` | `state/still_acquisition_provider.rs:45-140`; `commands/preview.rs:563-582` |
| Playback audio | `AudioSession` → `ner_audio` mixer `prepare_dry_clip` (symphonia, ffmpeg pipe fallback) | `octavius-playback/src/audio_session.rs` |
| Export video | **StreamingVideoProvider (FFmpeg)**, ImageProvider, AudioProvider | `runtime/provider_map.rs`; `decoder/src/asset_store.rs:238` |
| Images (all paths) | `ImageProvider` | `slots.rs:189-191` |

- GStreamer is not merely initialized: the shell's video opener calls `GStreamerVideoProvider::open_blocking_with_timeout`; the FFmpeg probe closure is `unreachable!()` (`slots.rs:151-155`). Startup fails closed if the runtime/plugins are missing (`app.rs:510-513`).
- HW decode: GStreamer uses the crash-marker demotion policy (`decoder_policy.rs`; `app.rs:520-530`). FFmpeg export is software-default; HW only with explicit `OCTAVIUS_PREVIEW_HWACCEL`/`OCTAVIUS_HWACCEL`, advertised hwaccel, codec allowlist, ≥720 px, 8-bit (`decoder/src/types.rs:514-551`). The "0.21x end-to-end" hardware figure exists only as a code comment (`streaming/process.rs:258-263`); no benchmark artifact was verified in this pass.

## 8. Subject 6 — export pipeline verification

- **VF-19 CONFIRMED DEFECT** — `bootstrap/src/launcher.rs:34-36` passes `--token`; `runtime/src/main.rs:31-51` `Cli` defines `daemon, port, idle_timeout, stop, diag`; `Cli::parse()` at `:84` rejects it.
- **VF-20 FALSE POSITIVE** — `ExportService` (`runtime/src/service.rs`) is referenced only by tests (`service.rs:366,406`, `transport_parity.rs:1192`). The desktop worker calls `ner_runtime::run_export_job` directly from a single queue thread (`commands/export.rs:1126-1138,1265-1267`); the legacy daemon uses `job.rs`.
- **VF-21** Legacy WS adapter: `resolveExportTransport()` returns the `localStorage["octavius.exportBackend"]` value when set, else `tauri-ipc` in the shell and `legacy-ws` off-shell (`tauri-export-adapter.ts:47-57`); `use-download-state.ts:77-102` branches accordingly.
- **VF-22 CONFIRMED DEFECT (P1)** — `StreamHandle::finish` (`muxer/src/lib.rs:927-952`) and `SequenceStreamHandle::finish` (`:1170-1196`) call `child.wait()` with no timeout. Only legacy `run_streaming_stdin_mux` has the 300 s bound (`:138,704`). `octavius_export_cancel` cancels the token directly (`commands/export.rs:1338-1350`); the pipeline checks it per frame (`pipeline.rs:817`) but not inside `finish()`. The watchdog emits `export-done` and cancels after 15 min of silence (`export_watchdog.rs:29-31,93-120`), so the UI is **not** left pending forever — but the worker thread never returns, the `q.cancel_tokens`/`requests` entries stay, and because the queue is one `std::thread` loop (`export.rs:1126-1138`), every later queued export never starts. The ffmpeg child is not killed until `Drop`, which cannot run while `wait()` blocks. `sequence` finish has the same issue.
- **VF-23** Output validation/promotion: `validate.rs:616-655` renames the previous output to `.previous.bak`, renames temp in, restores on failure, deletes backup only after success; pipeline runs sequence count validation or ffprobe + decode validation before promotion (`pipeline.rs:1037-1084`); errors/cancel never delete the final path (`commands/export.rs:1293-1297`).
- Stderr is drained on its own thread during streaming (`muxer/src/lib.rs:861-888`); stdin is closed before waiting; `Drop` kills and waits and joins the drain (`:979-996`); write errors trigger kill/wait (`:186-187`).

## 9. Subject 7 — audio and captions

**Audio**
- Playback is `AudioSession` (`octavius_audio_session_*`, all in `native-audio-transport.ts`); `PreviewAudioSink` is `NullSink` because the shell enables only `audio-device` and not `legacy-audio-sink` (`octavius-playback/Cargo.toml`; `audio_sink.rs:28,693-713`). Transport consults the legacy sink only when no session exists (`state/transport.rs:53-60`).
- The legacy `octavius_audio_play/pause/seek/load/set_volume/set_fade/playhead/is_active` commands are registered but have no TS caller (VF-24; `ipc-usage-audit.json`) — their callback lock/alloc defect is unreachable in production.
- Export audio: `AudioMixer::render_audio_streaming` → f32le temp → muxer (`runtime/pipeline.rs:387-497`).
- Analysis consumers (VF-25): `octavius_audio_analyze` from `native-audio-analysis-client.ts:181`, `silence-native.ts:11`, `silence-detection.ts:10`; the analysis entry fans out to loudness/waveform/spectrum/stereo/detect (`audio/src/analysis/mod.rs`).

**Captions**
- Production shell features `backend-whisper` + `model-download` (`apps/desktop/src-tauri/Cargo.toml`). Generation: `commands/captions.rs:270-276` runs ffmpeg 16 kHz PCM through `wait_child_bounded` with cancel; `:284` `EngineBundle::installed`; `:295-302` `run_pipeline(..., cancel)`.
- `EngineBundle::installed` (also `offline`/`with_transcripts`) sets `IdentityRefiner` (`inference/mod.rs:106-159`): no real LLM refinement is wired. (VF-26)
- Alignment fallback marks words `Interpolated` with score 1.0 and `timing_confidence = None` (`word.rs:63`); `validate_alignment` is warning-only (`pipeline.rs:224`; `alignment/validate.rs:1-2`). Drift is clamped (`alignment/drift.rs`).
- Cancellation: checked before each chunk (`pipeline.rs:86-87`) and before sentence stage (`:189-190`); not inside a whisper inference call.

**Clipping**
- The shell's `commands/clipping_worker.rs` does the real work: ffmpeg 16 kHz PCM with bounded wait/cancel (`:48-84`), captions `run_pipeline` with cancel (`:86-117`), maps segments to `TimedSentence` (`:122-135`), `run_with_mapping` (`:154`), `render_all` with cancel closure (`:244-261`).
- Inside the crate: `pipeline.rs:127` discards `build_ranges` (`let _ranges`), `:133` emits "Transcription complete" over supplied sentences, `:145` discards merged text, `:192,209` runs V10.1 and discards the portfolio (`let _ = (blocks, portfolio, blueprints.len())`). Semantic annotation is deterministic (`semantic.rs`) — no model or network.
- Render: `render_one` calls `cmd.status()` with no timeout/kill (`render.rs:70-104`); `render_all` checks cancel only between clips (`:111-131`). (VF-27)
- Clipping worker imports the result into the timeline via `octavius_clipping_import`; results persist as `ClipSet` JSON.

## 10. Diagram changes made from this verification

`MASTER_SYSTEM_DIAGRAM.html` was rebuilt from the corrected model (589 nodes, 640 edges; was 590/564). Only claims proven wrong by source were changed:

- `mask-worker` status `confirmed` → `declared-unused`; `sh-mask-segment` description rewritten; edge `sh-mask-segment → mask-worker` replaced by `sh-mask-segment → mask-inference`.
- `oamr-reclaimer` (5 production tags, stale MatteCache table entry), `oamr-admission` (Essential bypass, inline enforce), `mask-cache` (admission while holding shared mutex) details corrected; `mask-cache → oamr-reclaimer` edge added.
- Duplicate nodes `cache-fast` and `cache-shader` removed; `sh-fast-path`, `gpu-shadercache` details corrected; edges `gpu-pipelines/gpu-executor → gpu-shadercache` added; `cache-reader-queue` node added (partial) with `sh-reader-worker → cache-reader-queue → sh-preview-ring`.
- `sh-frame-scheduler`, `sh-transport-gate`, `sh-preview-ring`, `sh-reader-worker`, `sh-delivery-worker`, `sh-frame-stream` details corrected; waker edges added for snapshot rebuilder and decode warmer; clock/preroll/still → transport gate; `ipc-grp-preview → sh-render-scheduler → sh-still-executor`.
- Decoder selection: `dec-gst` (exclusive preview), `dec-selection` (export only), `sh-media-slots` (GStreamer opener) details; `sh-media-provider-cache → sh-media-slots → dec-gst`; `sh-app-entry → sh-gstreamer-runtime → dec-gst`; `sh-app-entry → sh-decoder-policy → dec-hwpolicy`.
- Export: `ex-service` status → `declared-unused`; `ex-bootstrap` status → `partial` (token mismatch); `mux-mp4` detail (no finish timeout); `sh-export-worker` detail (watchdog 15 min, blocked queue).
- Audio/captions/clipping: `pb-audio-sink`, `cap-alignment`, `cap-llm-refine`, `clip-v101`, `clip-render` details corrected; audio analysis fan-out edges added.
- Orphan fixes: `ipc-generate-handler → ipc-grp-*` (17 edges); menu hubs `ui-menubar → ui-menu-*`; sidebar/workspace/export edges.
- Unrelated false positives were left untouched in the model where they were only omissions (e.g. remaining orphan panels/stores are diagram omissions, not runtime findings).
- Registers: `data/verification-findings.json` (new, 28 findings); `data/failure-register.json` extended to 71 entries (RISK-065..071).

Orphan nodes reduced from 93 to 49; the remainder are dead/declared-unused nodes, un-wired UI store/panel detail (diagram omissions, not source defects), and declared-but-unused dependencies.

## 11. Runtime verification still required

1. Reproduce VF-01 under a low test ceiling with a shared matte cache.
2. Instrument ring publish order vs frame index during steady playback with preview-render enabled (VF-16).
3. Suspend the ffmpeg child during mux finish, cancel, enqueue another export (VF-22).
4. Time a cold `octavius_mask_segment_frame` and run two concurrent `octavius_mask_track_sequence` calls (VF-08).
5. Confirm the packaged app shows Sequence > Render Previews enabled and hit Enter (VF-10).
6. Confirm browser-tools/MCP paths do not construct any of the 56 unmentioned command literals dynamically (VF-13).
7. Run the bootstrap `start` command (VF-19).
8. Re-measure HW vs SW decode on target hardware (the 0.21x figure is a code comment only).

## 12. Verdict

VERDICT: PASS (static verification complete) — 3 confirmed defects at P1/P2 with direct source evidence (VF-01, VF-22, VF-19), 1 P1 suspicion disproved (VF-14), 1 P1 design limitation confirmed (VF-02), and the remaining items classified in the register above. Runtime experiments in §11 are required before claiming any of these are observed at runtime or fixed.
