# OCTAVIUS MDS — Final Implementation Completeness & Measurement Accuracy Audit

**Audit type:** independent, evidence-based, read-only source audit before the first manual qualification session.
**Audit date:** 2026-12-24 (session date).
**Scope:** entire MDS implementation in `D:\Octavius_Studio_Native` (branch `production-readiness`, uncommitted).
**Method:** direct inspection of production source, schema, session/collector code, shell bridge, frontend client and existing test files. Documentation was read only to check for doc/code divergence and was **not** treated as proof of implementation. No code was modified. No manual MDS session was started.

Companion documents produced by this audit:

1. `docs/mds/OCTAVIUS_MDS_REQUIREMENT_COVERAGE_MATRIX.md`
2. `docs/mds/OCTAVIUS_MDS_MEASUREMENT_ACCURACY_AUDIT.md`
3. `docs/mds/OCTAVIUS_MDS_MISSING_INSTRUMENTATION.md`
4. `docs/mds/OCTAVIUS_MDS_MANUAL_SESSION_READINESS.md`

---

## 1. Overall decision

**READY WITH DOCUMENTED LIMITATIONS** — the manual diagnostic session may start, provided the limitations in
`OCTAVIUS_MDS_MANUAL_SESSION_READINESS.md` are accepted and the session is not used to claim coverage it does not have.

The session control plane, typed event model, idle-aware activity state machine, bounded queue, background collector, bounded flush, persistence layout and automated analysis are implemented in source and the core crate's unit tests pass (32/32). Frontend client tests pass (13/13) and TypeScript compiles clean.

However, the implementation is **not** a complete measurement of the editor. The chain from user interaction to *actual presentation* is instrumented only up to FrameStream send (submission), not to WebView/GPU presentation; media fidelity, colour/precision, audio synchronisation, renderer/GPU execution, export completion and cache efficiency are **not measured**. In addition this audit found a small number of concrete correctness/accounting defects in the measurement layer (Section 4) that affect interpretation of specific fields but do not invalidate session lifecycle, event capture or the latency statistics that are built from spans.

---

## 2. Actual implementation inventory

### 2.1 Core crate `rust/export/crates/mds` (5,678 lines, deps: serde, serde_json)

| File | Lines | Role | Key items (evidence) |
|---|---:|---|---|
| `lib.rs` | 41 | Public surface, schema version constants | `EVENT_SCHEMA_VERSION = 1`, `ARTIFACT_SCHEMA_VERSION = 1` |
| `schema.rs` | 516 | Typed event model | `Subsystem` (44 kebab-case ids), `EventKind` (17), `Outcome`, `ErrorClass` (16), `MdsEvent` + builder (`with_trace`, `with_frame`, `with_ids`, `with_bytes`, `finish_span`), `event_schema_json()` |
| `clock.rs` | 100 | Clock domain | `mono_ns()`/`mono_ms()` from `OnceLock<Instant>`, `wall_ms()`, `clock_anchor()`, `format_utc_ms` |
| `buffer.rs` | 219 | Bounded non-blocking queue | `EventQueue::try_push` (`try_lock`, drop-oldest), `drain`, `stats`; counters `emitted/dropped/overflow_events/lock_contention_drops/dropped_bytes/bytes_retained/peak_bytes_retained/peak_queued` |
| `activity.rs` | 654 | Idle-aware activity state machine | `ActivityManager`, `IDLE_INTERACTION_ENTER_MS = 1500`, `ACTIVE_WORK_HOLD_MS = 400`, `NEVER_WORK_MS` sentinel, `MeasurementProfile::{Baseline,Active,Deep}` with `accepts(kind)`, `compute_snapshot` reasons (`deep_window_active`, `deep_window_expired`, `meaningful_input_within_hysteresis`, `runtime_work_active`, `no_input_and_no_runtime_work`), `WorkLease`, `global_activity()` |
| `session.rs` | 1,521 | Recorder, collector, persistence, flush, stop | `SessionRecorder::{start,start_with_activity,record_event,record_visual_state,mark,annotate,request_deep,pause,resume,snapshot,flush,status,stop}`, `TraceWriters`, `collector_loop` (lines 1014–1228), `run_synthetic_self_check`, `write_json_atomic` |
| `visual.rs` | 853 | Visual-state record + pixel-region analysis | `VisualStateRecord`, `analyze_rgba_region` (stride, `ALPHA_EPSILON=8`, `ALPHA_OPAQUE=248`, `MAX_SAMPLED_PIXELS=65_536`, `BACKGROUND_DETECT_RATIO=0.05`), `detect_background_mismatch`, `compare_expected`, `evaluate_visual_record` |
| `registry.rs` | 291 | Coverage registry + media capability registry | 44 subsystem seeds; statuses **5 IMPLEMENTED** (`fe-bridge`, `ipc`, `sh-runtime`, `sh-delivery`, `rs-oamr`), **39 PARTIAL**; `baseline_media_capability_registry()` 10 rows, all `Unverified` |
| `analysis.rs` | 1,483 | Automated analysis and reports | `analyze_session_dir`, `latency_stat`/`percentile` (`p99_ns: Option`, only at >= 20 samples), `MIN_SAMPLES_FOR_FINDING = 5`, `MIN_CONFIDENT_SAMPLES = 20`, thresholds 33.33 ms frame path / 100 ms general, `FindingClass` (7 classes), `render_markdown_report` |

### 2.2 Shell bridge and commands

| File | Lines | Role | Key items |
|---|---:|---|---|
| `apps/desktop/src-tauri/src/mds.rs` | 930 | Session slot, probe, span API, pipeline hooks, frontend ingestion | `SESSION`/`ACTIVITY`/`ACTIVE` globals, `fast_active()`, `ShellProbe` (`environment`, `sample`, `clock_anchor_extra`), `SpanGuard` (`finish`, `finish_ok`, `finish_error`, `Drop -> Unknown`), `begin_span`, `record_point`, `record_frame_point`, `note_interaction`, `note_pointer_move`, `note_runtime_activity`, `begin_work`, `on_ring_publish`, `on_delivery_take`, `on_frame_stream_send`, `on_frame_stream_ack`, `on_reader_decode`, `on_reader_decode_error`, `on_reader_publish`, `record_frontend_events`, `record_visual_state`, `alloc_ids`, `alloc_span_id`, `parse_profile`; 2 tests at lines 851–930 |
| `apps/desktop/src-tauri/src/commands/mds.rs` | 275 | 20 Tauri commands | `octavius_mds_start`, `stop`, `pause`, `resume`, `flush`, `clock_sync`, `mark`, `annotate`, `snapshot`, `request_deep`, `status`, `alloc_ids`, `alloc_span`, `record_events`, `record_interaction`, `note_runtime_activity`, `record_visual_state`, `analyze`, `registry`, `self_check` |
| `apps/desktop/src-tauri/src/app.rs` | — | Command registration | All 20 registered; `start/stop/pause/resume` gated `#[cfg(not(test))]` because `tauri::AppHandle` is not a valid `CommandArg` under Tauri's `MockRuntime` |

### 2.3 Instrumentation call sites actually present in the shell

| Subsystem | Call site | What is emitted |
|---|---|---|
| Command dispatch | `commands/dispatch.rs` | `record_point` for decline / invalid / decode-error (lines 185, 194, 206), `begin_span` for dispatch (228, 349, 914), `begin_work` lease (381), trace/parent passthrough `mds_trace_id`/`mds_parent_span_id`, transport-mirror exclusion |
| Playback | `commands/playback.rs` | `begin_span` play/pause (152), seek (211), `record_point` (183), `note_runtime_activity` in `playback_tick` (275) |
| Export | `commands/export.rs` | `begin_span` export start (841), export job (1163), Export `begin_work` lease (1172), cancel `record_point` (1406) — no encoder/mux/audio/final-write events |
| Mask inference | `commands/mask_intel.rs` | `begin_span` segment/track (46, 349), MaskInference lease (343) |
| Audio | `commands/audio.rs` | `octavius_audio_load` span (57), Audio lease (76) — no decode/mix/underrun/sync events |
| Preview ring | `preview_pipeline/ring.rs:687` | `on_ring_publish` -> `sh-preview::ring_publish` frame_stage |
| Delivery | `preview_loop/delivery.rs:258` | `on_delivery_take` -> `sh-delivery::delivery_take` (with `coalesced`) |
| FrameStream | `frame_stream.rs:606`, `:350` | `on_frame_stream_send` (`sh-delivery::frame_stream_send`, `wire_bytes`, `copy_us`, `send_us`, identity, outcome), `on_frame_stream_ack` (`sh-delivery::frame_stream_ack`, point) |
| Reader | `preview_render/reader.rs:341`, `:518`, `:530` | `on_reader_decode` (`sh-preview-cache::reader_decode`), `on_reader_decode_error` (`error`/`media_decode`), `on_reader_publish` (`sh-preview-cache::reader_publish`) |

### 2.4 Frontend instrumentation

| File | Lines | Role |
|---|---:|---|
| `apps/editor-ui/src/features/editor/bridge/mds-client.ts` | 921 | Inactive-by-default client. `MAX_QUEUE=1024`, `MAX_BATCH=256`, `FLUSH_THRESHOLD=48`, debounce 300 ms, status poll 4 s, pointer-move throttle 1 s, failure backoff 2 s, `FRONTEND_ID_BASE=4_000_000_000`. Functions: `syncClock`, `refreshMdsState`, `enqueue`, `serializeEvent`, `flushMdsEvents`, `mdsRecordPoint`, `mdsBeginOperation`, `withMdsOperation`, `currentMdsDispatchTrace`, `withMdsDispatchTrace`, `mdsTrackIpc`, `noteMdsInteraction`, `noteMdsPointerMove`, `noteMdsRuntimeActivity`, `mdsRecordVisualState`, `estimatePayloadBytes`, `installMdsListeners`, test helpers. Listeners installed as an import side effect (lines 918–921) |
| `apps/editor-ui/src/features/editor/bridge/mds-visual.ts` | 450 | `fnv1aHex`, `analyzeRgbaRegionTs`, `sampleCanvas2dRegion` (2D canvas `getImageData` only), `captureMdsVisualState` (bounding rect, clipping bounds, computed style, text layout) |
| Hook modules | — | Only 5 production modules import the client: `bridge/native-invoke.ts` (`mdsTrackIpc`), `bridge/native-content-driver.ts` (`currentMdsDispatchTrace`), `bridge/dispatch-facade.ts` (`withMdsDispatchTrace`), `data/caption-template-apply.ts` (`withMdsOperation("fe-bridge","preset_apply",...)`), `panels/preset-gallery-panel.tsx` (`withMdsOperation("ui-panels","preset_select",...)`, `data-mds-preset-id`, canvas visual capture) |

### 2.5 Tests present

| Area | File | Count | Status |
|---|---|---:|---|
| Core crate | `rust/export/crates/mds/src/*.rs` (`#[cfg(test)]`) | 32 | **Executed: 32 passed, 0 failed** (`cargo test -p octavius-mds`, repeated 3x for 31-test version and once for 32-test version) |
| Shell bridge | `apps/desktop/src-tauri/src/mds.rs` | 2 (`shell_session_round_trip_and_frontend_batch`, `hooks_are_noops_without_active_session`) | **Compile-verified only** (`cargo check --lib --tests` EXIT 0). Not executed: building the test binary hit `rustc-LLVM ERROR: out of memory` on the 8 GB audit machine |
| Frontend client | `apps/editor-ui/tests/mds-client.test.ts` | 6 | **Executed: pass** |
| Frontend visual | `apps/editor-ui/tests/mds-visual.test.ts` | 7 | **Executed: pass** |
| Frontend typecheck | `tsc --noEmit` | — | EXIT 0 |
| Shell check | `cargo check --lib` / `--lib --tests` | — | EXIT 0 (logs `verify-mds-shell-check2.log`, `verify-mds-shell-check-tests.log`) |

Test coverage is concentrated on: clock, schema round-trip, bounded buffer drop/contention, activity state machine (idle hysteresis, pointer-move exclusion, runtime-busy-while-stationary, deep window, baseline filter, no phantom busy at start), session lifecycle, flush drain, pause/resume/deep, activity transitions, visual record evaluation, analysis latency stats / pipeline graph / missing metrics. **Not** tested at runtime: shell probe sampling, shell hooks, Tauri command argument paths, frontend-to-shell batching under real IPC, WebView clock behaviour, end-to-end frame path.

### 2.6 Documentation delivered under `docs/mds/`

`README.md`, `OCTAVIUS_MDS_ARCHITECTURE.md`, `OCTAVIUS_MDS_EVENT_SCHEMA.md`, `OCTAVIUS_MDS_MEASUREMENT_COVERAGE.md`, `OCTAVIUS_MDS_SESSION_GUIDE.md`, `OCTAVIUS_MDS_MANUAL_SESSION_GUIDE.md`, `OCTAVIUS_MDS_IMPLEMENTATION_REPORT.md`, `OCTAVIUS_MEDIA_CAPABILITY_MATRIX.md`, `OCTAVIUS_PREVIEW_PIPELINE_QUALIFICATION.md`, `OCTAVIUS_FRAME_RATE_QUALIFICATION.md`, `OCTAVIUS_COLOUR_PRECISION_QUALIFICATION.md`, `OCTAVIUS_LONG_SESSION_STABILITY_REPORT.md`.

Doc/code divergence found (details in Section 4): visual-state record file path is documented as `visual/visual-NNNNN.json` (`OCTAVIUS_MDS_EVENT_SCHEMA.md:157`, `OCTAVIUS_MDS_SESSION_GUIDE.md:132`) but code writes `visual/state_snapshots/visual-NNNNN.json` (`session.rs:1091–1095`).

---

## 3. What is genuinely implemented (and how strong the evidence is)

1. **Session lifecycle and control plane.** Start (refuses if active, `mds.rs:331–340`), pause, resume, snapshot, mark, annotate, request_deep, status, flush, stop, analyze, registry, self-check; 20 commands registered in `app.rs`; `commands/mds.rs` is a thin wrapper over the core recorder. Core lifecycle tests pass.
2. **Typed, versioned event model.** `MdsEvent` with session/scenario/trace/span/parent ids, monotonic + wall timestamps, outcome/error class, ids, bytes, frame index/generation/revision/PTS, detail. Old events without `schema_version` still deserialize (tested). Event schema JSON is emitted into every session directory.
3. **Idle-aware activity model.** Orthogonal interaction/runtime axes, 1.5 s interaction hysteresis, 400 ms runtime hold, sentinel fix so the process is not "runtime busy" before any work is noted, bounded deep window, per-profile retention filter, every transition recorded with from/to state, from/to profile and reason (`session.rs:1042–1063`). Unit tests cover each behaviour. Collector polls at 50–500 ms and records transitions directly into the pending batch (not via the bounded queue), so transitions are not dropped by queue overflow.
4. **Bounded, non-blocking hot path.** `try_lock` + drop-oldest `EventQueue`; no disk I/O on media threads; all JSON serialization and file writing occur on `octavius-mds-collector`; explicit `emitted/dropped/overflow/lock_contention_drops/dropped_bytes` counters; drops reported as a `POTENTIAL_ISSUE` finding rather than silently ignored.
5. **Collector and persistence.** Writes JSONL per trace category, visual-state records as individual JSON files, adaptive resource samples to `metrics/samples.jsonl`, flushes writers every tick, publishes counters, final drain on stop, atomic JSON writes for manifest/analysis. Session directory layout matches the requirement except the visual path doc mismatch noted above.
6. **Bounded flush.** `flush(timeout_ms)` capped at 2 s, wakes the collector, returns `flushed`, `queued_after`, `flush_count`, `events_written`, `bytes_written`, `write_errors`; does not stop recording; errors when stopped. (Guarantee is userspace-only — see Section 4.)
7. **Automated analysis with explicit uncertainty.** Seven finding classes; `CONFIRMED_DEFECT` only from recorded `outcome=error` with a non-benign error class; latency findings only at >= 5 samples with confidence downgraded below 20; `p99` omitted below 20 samples; missing audio telemetry reported as `UNVERIFIED`, not zero; pipeline edges only from explicit `parent_span_id` (`inferred=false`); overhead report explicitly states `controlled_comparison: "not_performed"`.
8. **Frontend client.** Inactive by default; first interaction exiting idle is preserved; clock anchor via `octavius_mds_clock_sync`; IPC spans with payload-byte estimation; trace handoff to `octavius_dispatch`; operation scopes for preset select/apply; DOM/CSS/canvas-2D visual state capture limited to the preset gallery card; global error/unhandled-rejection points; bounded queue and backoff. Unit tests pass.
9. **Coverage honesty.** Registry marks 39 of 44 regions PARTIAL; media capability matrix starts all rows `Unverified`; report summary carries explicit limitations; audio sync reports `UNVERIFIED` when no audio timing events exist. The implementation does not claim coverage it lacks in code-generated artifacts.

---

## 4. Defects and inaccuracies found by this audit

These are concrete source-level findings, ordered by impact on interpretation. None requires redesign; each is either a documentation correction or a small targeted fix.

### D1 — `flush()` reports `flushed: true` even if a writer flush failed, and flush errors are not counted
`session.rs:1156–1166` increments `flush_count` unconditionally after `if writers.flush_all().is_ok() { ... }`; a failed `flush_all()` is neither retried nor added to `write_errors`. `flush()` (`session.rs:814–819`) sets `flushed = true` when `queued == 0` and `flush_count` advanced. So `flushed` means "the collector ticked and drained the queue", not "the bytes reached the file". Metrics writer flush error is also discarded (`let _ = f.flush()`, lines 1160, 1199). `stop()` ignores `flush_all()` result (`let _ = writers.flush_all()`, line 1197).
**Impact:** `flushed: true` is a weaker guarantee than its name suggests. **Guarantee actually provided:** userspace `BufWriter` flush to the OS (write() syscall), no `fsync`/`sync_data`/`sync_all` anywhere in the crate (grep confirmed). Not durable against power loss or OS crash; `write_errors` is cumulative, not per-flush.

### D2 — Collector overhead is double-counted
`session.rs:1152` adds `sample_start.elapsed()` to `local.collector_overhead_ns`, then `session.rs:1168–1169` adds `tick_ns = tick_start.elapsed()`, which already includes the sampling block. Reported `collector_overhead_ns` and `collector_overhead_ratio_of_wall` are therefore inflated by the probe sampling duration (potentially the dominant part). Treat the overhead figure as an upper bound, not an exact measurement.

### D3 — Visual-state queue overflow and pause-time frontend queue clearing are not counted as losses
- `record_visual_state` (`session.rs:678–680`) removes the oldest record when `MAX_VISUAL_QUEUE` is exceeded with no drop counter; also the record is enqueued before `try_push` of the accompanying event, so a failed event push returns `false` while the record is still persisted.
- Frontend `onBecameInactive` (`mds-client.ts:284–291`) clears the pending queue without incrementing `droppedCount`; `noteMdsInteraction` failures are swallowed (`.catch(() => {})`, line 738); the single `pendingFirstInteraction` slot keeps only the first interaction while inactive.
- `mdsClientStats()` (sent/dropped/flushFailure counts) is exported but never consumed by any production module (grep: only definition), so **frontend event loss never reaches the session artifacts or the report**. The report's event-loss section covers only the Rust queue.
**Impact:** "events_dropped" in the report is a lower bound on total diagnostic event loss.

### D4 — Frame identity and trace correlation stop at the shell boundary
- Frame hooks (`on_ring_publish`, `on_delivery_take`, `on_frame_stream_send`, `on_reader_decode`, `on_reader_publish`) create events via `recorder.new_event(...)` with **no `trace_id` and `parent_span_id = 0`** (`mds.rs:590–757`). Only the frontend dispatch → backend command span carries trace/parent linkage.
- `frame_stream_ack` is a point event with no frame index/generation/revision (only `seq` in the detail string).
- `on_reader_decode`/`on_reader_publish` pass `pts_us = None` and put `decode_us`/`queue_len`/`bytes` inside free-form `detail`/`output_id` strings, not structured fields.
- Frontend `withMdsOperation` restores `currentOperation` synchronously when `fn` returns (`mds-client.ts:488`), so dispatch calls issued after an `await` inside an operation are not parented to that operation; only synchronous propagation is supported.
**Impact:** the pipeline dependency graph can only show frontend-dispatch → backend-command edges. A "preset select → effective params → rendered output" chain is correlated only up to the backend dispatch span; frame-stage events cannot be causally linked to the triggering command. They can be time-correlated (same clock domain) and matched by frame index/generation/revision.

### D5 — Analysis under-reports edge counts and never populates queue delay
- `analysis.rs:496`: `count: acc.durations.len().max(1)` — a pipeline edge whose child events carry no duration reports `count = 1` regardless of how many events occurred (and `transfer_bytes` is the sum of `max(payload, input, output)` per event, an approximation that can double-count when several byte fields are set).
- `queue_delay_ns` is defined in the schema and read by analysis (`analysis.rs:470–472`) but **no code in the crate, shell or frontend ever sets it** (grep: zero producers). The "Queue delay avg" column is always `-`.
- `audio_event_count` counts any event in `pb-audio`/`ex-audio` or whose op contains `"audio"`; with only `octavius_audio_load` instrumented this produces `PARTIAL` audio sync with no timing content.
- `audio_sync` and `frame_delivery` sections are honest, but the frame-delivery document only counts frame-stage ops/outcomes and frame-index regressions; it does not compute dropped/duplicated/reordered frames because the events needed for that (per-frame presentation, dropped-frame events) are not emitted.

### D6 — Misleading field/name semantics in the resource probe
- `ShellProbe::sample` (`mds.rs:250–254`) maps `system_commit_bytes` from `base.memory.system_commit_available_bytes`. The field name says commit; the value is *available commit*. A reader can misread it as total commit.
- `admission_rejections: 0` is a hard-coded placeholder (`mds.rs:279`); no admission-rejection data is collected.
- `process_cpu_percent` uses `process_percent_per_core`; `system_cpu_percent` prefers `system_percent_normalized` with fallback `system_percent_per_core` — the two fields can be on different normalisation bases and the sample carries no unit tag.
- `gpu_dedicated_bytes` is adapter VRAM capacity, not per-process GPU usage; `gpu_used_vram_bytes` (system-wide, from `preview_perf` telemetry) sits in `extra`. No exact app GPU memory figure exists.
- `CacheSnapshot` for `frame_cache` sets only `retained_bytes` and a free-text `note` (`mds.rs:121–131`); `capacity_bytes` stays 0, so the "retained exceeds capacity" finding can never fire, and no hit/miss/eviction/insertion counters are collected. The report's "Cache Efficiency" section is effectively empty for this session.
- Child processes are reported with `role: None` and `cpu_percent: None` (`mds.rs:222–232`); no attribution to Next.js, TypeScript server, WebView2, FFmpeg or GStreamer.

### D7 — Visual-state capture is narrow and mostly DOM/CSS evidence
- Production capture exists only in `preset-gallery-panel.tsx:392–407`, on a canvas element in the preset card, on preset selection. Pixel evidence comes from `getImageData` on a **2D canvas only** (`mds-visual.ts:356–374`); WebGL/WebGPU/compositor output is explicitly not sampled (comment line 355). No renderer-state or GPU-resource visual checks exist.
- `compare_expected` thresholds are fixed (opacity/alpha 0.02, colours normalised string compare, `non_transparent_ratio < 0.01`); CSS mismatches are labelled `dom_computed_style` with confidence 0.75–0.85 and pixel mismatches `pixel_evidence` 0.9–0.95. The separation is honest, but it does not test "parameter changed in UI but did not reach renderer"; there is no event comparing effective params against renderer state.
- Visual-state records are persisted to `visual/state_snapshots/visual-NNNNN.json`, contradicting `OCTAVIUS_MDS_EVENT_SCHEMA.md:157` and `OCTAVIUS_MDS_SESSION_GUIDE.md:132`.

### D8 — Overlap between `ipc` spans and backend command spans
`mdsTrackIpc` (`mds-client.ts:634–664`) measures from the caller's start timestamp to promise resolution, i.e. serialization + IPC + Rust command execution + response deserialization, labelled `subsystem: "ipc"`, `op: <command>`. The same command is separately measured by the backend span. The two are in different subsystems so they are not merged in per-op statistics, but any reader summing subsystem latency will double-count command time. The label `ipc` should be read as "IPC round trip", not "IPC transfer".

### D9 — `EventQueue::stats()` on lock contention reports `queued = capacity`
`buffer.rs` `stats()` returns `capacity.min(...)` when the lock is contended (documented in code). `flush()` uses `queued == 0` as its completion condition (`session.rs:812–816`); under contention this makes `flush()` conservatively wait until timeout and return `flushed: false` with `queued_after` possibly equal to capacity even if the queue is actually empty. Also `queued` is a snapshot: events emitted concurrently after the check are not covered by the `flushed` result.

### D10 — Environment snapshot is thin and partly env-derived
`ShellProbe::environment` (`mds.rs:135–183`): `cpu_model` comes from the `PROCESSOR_IDENTIFIER` environment variable (generic family string, not brand/model); `logical_cpus` from `available_parallelism`; RAM and GPU adapter/VRAM from `preview_perf::capture_system_telemetry`; `extra` records `debug_build`, `pid`, `TAURI_ENV_DEBUG`, target. There is no detection of Next.js dev server, HMR/websocket activity, TypeScript server workers, WebView2/Chromium version, FFmpeg/GStreamer subprocesses, disk I/O, page faults or hard faults. Dev-vs-app cause separation cannot be produced from this environment record alone.

### D11 — Documented visual path mismatch (see D7)
Code: `visual/state_snapshots/visual-NNNNN.json` (`session.rs:1091–1095`). Docs: `visual/visual-NNNNN.json` (`OCTAVIUS_MDS_EVENT_SCHEMA.md:157`, `OCTAVIUS_MDS_SESSION_GUIDE.md:132`).

### D12 — `visual_snapshots` counter mixes two artifact types
Collector increments `visual_records` and `visual_snapshots` for every visual-state record (`session.rs:1099–1100`); `snapshot()` increments `snapshot_writes`, which `current_counters` adds into `visual_snapshots` (`session.rs:854–856`). Therefore `visual_snapshots` = visual-state records + manual diagnostic snapshots, while `analysis` also reports `snapshot_files`. The two cannot be reconciled from the summary alone.

### D13 — Baseline profile still constructs events on hot paths
`record_event` filters by profile after the caller has already built the full event (`session.rs:635–643`). `on_ring_publish`, `on_delivery_take`, `on_frame_stream_send`, `on_reader_decode` therefore still allocate strings/format and lock the session slot in Baseline, even though the event is then rejected and only counted in `filtered_by_profile`. The overhead is small but non-zero; "Baseline is cheap" is not strictly accurate for frame hooks.

---

## 5. Coverage summary by directive area

| Area | Status | Strongest evidence |
|---|---|---|
| Idle-aware session, hysteresis, background work measured, first event never lost, transitions with reason | Implemented, core unit-tested | `activity.rs`, `session.rs:1042–1063`, 7 activity tests; frontend `pendingFirstInteraction` |
| Unified typed event/trace model, versioned schema, no invented correlation | Implemented, unit-tested | `schema.rs`, `clock.rs`, schema round-trip tests, `pipeline_graph` `inferred=false` |
| Subsystem instrumentation across 44 regions | Partial (5 implemented / 39 partial) | `registry.rs`, shell hook call-site table above |
| Visual-state diagnostics without UI, no pixel claim from CSS | Partial (preset canvas only) | `visual.rs`, `mds-visual.ts`, preset panel |
| Pipeline cost and data movement | Partial (ring → delivery → stream send → ack, reader decode/publish) | `mds.rs` hooks, `frame_stream.rs:582–619` |
| Session control and artifacts | Implemented | 20 commands, `session.rs`, layout |
| Automated analysis classes and uncertainty | Implemented, unit-tested; some field defects (D5) | `analysis.rs`, tests |
| First milestone trace (preset select → params → rendered output) | Partial: correlated to backend dispatch; rendered/presented end not instrumented | `preset-gallery-panel.tsx`, `caption-template-apply.ts`, `dispatch.rs`, D4 |
| Dev-runtime and hardware baselines A/B/C | Partial/thin: process+system+GPU util snapshots only | `ShellProbe`, D10 |
| Media fidelity / colour / precision / frame-rate qualification | Not implemented (registry rows `Unverified`) | `registry.rs` media matrix |
| Audio / effects / export / persistence depth | Partial at best (spans only, no internal stages) | hook call-site table |
| Reliability, bounded queues, flush, overhead | Implemented with caveats (D1, D2, D3, D9, D13) | `buffer.rs`, `session.rs:798–833, 1156–1228` |
| Tests | Core 32/32, frontend 13/13, tsc clean; shell tests compile-only; no runtime shell/WebView test | Section 2.5 |

---

## 6. Test evidence (this audit)

| Check | Command / scope | Result |
|---|---|---|
| Core crate unit tests | `cargo test --manifest-path rust/export/Cargo.toml -p octavius-mds` | 32 passed, 0 failed |
| Frontend MDS tests | node test runner, `tests/mds-client.test.ts` + `tests/mds-visual.test.ts` | 13 passed |
| Frontend related contract tests | existing bridge/dispatch contract tests | 57 passed |
| Frontend typecheck | `tsc --noEmit` | EXIT 0 |
| Shell compile check | `cargo check --lib` and `--lib --tests` | EXIT 0 |
| Shell bridge runtime tests | `cargo test --lib mds::` | **Not run** — test-binary codegen hit `rustc-LLVM ERROR: out of memory` on this 8 GB machine; not retried per instruction |
| Production EXE/MSI build | — | Not run (prohibited) |
| Manual session | — | Not started (prohibited) |

Compile checks prove the shell code type-checks; they do **not** prove shell probe sampling, hook behaviour or command argument wiring work at runtime.

---

## 7. Residual risks and conclusion

1. **Interpretation risk (highest):** a reader of the report may treat "frame_stream_send ok" or "delivery_take" as evidence that a frame was presented. It is not. Presentation, GPU execution and compositor output are unmeasured. The report and manual guide must be read with `OCTAVIUS_MDS_MISSING_INSTRUMENTATION.md`.
2. **Loss accounting risk:** frontend-side losses, visual-queue overflow and pause-time queue clearing are not reflected in session counters (D3); `events_dropped` is a lower bound.
3. **Flush durability risk:** `flushed: true` is a userspace flush and can be reported after a silent flush error (D1). Do not use flush as a crash-recovery barrier; use `stop` and verify `write_errors` and artifact presence.
4. **Analysis field risks:** edge `count`, `transfer_bytes`, empty `queue delay`, cache efficiency and audio sync sections carry little information (D5, D6). Do not cite them as measurements of those quantities.
5. **Runtime shell integration untested:** two shell tests exist but have never executed. The first manual session will be the first runtime exercise of `ShellProbe`, the hooks and the 20 commands in the real app.

Subject to these documented limitations, the implementation is coherent, matches its own architecture, keeps the OAMR architecture untouched, adds no visible editor UI, and is fit for the first manual session as a **diagnostic evidence-collection** run — not as a qualification pass for media fidelity, presentation or performance claims.

**Recommendation:** proceed to the manual session with `OCTAVIUS_MDS_MANUAL_SESSION_READINESS.md`; treat D1–D3 and D5–D7 as known caveats to be corrected in a subsequent small fix batch, not as blockers to starting.
