# OCTAVIUS MDS — Architecture

Master Diagnostic Session (MDS) is a terminal/backend-only runtime measurement
and diagnostic layer for Octavius Studio. It adds **no visible editor UI**, does
not change editor behaviour, and is **inactive by default**: every hook is a
no-op until a session is explicitly started.

Schema versions: `EVENT_SCHEMA_VERSION = 1`, `ARTIFACT_SCHEMA_VERSION = 1`.

## 1. Components

```text
apps/editor-ui (TypeScript)
  src/features/editor/bridge/mds-client.ts     frontend event client (inactive by default)
  src/features/editor/bridge/mds-visual.ts     selective DOM/computed-style/2D-canvas evidence
  native-invoke.ts / native-content-driver.ts  IPC timing + trace handoff (mdsTraceId/mdsParentSpanId)
  dispatch-facade.ts                           dispatch spans sharing one trace with Rust
  data/caption-template-apply.ts               preset_apply span with effective params
  panels/preset-gallery-panel.tsx              preset_select span + card visual snapshot
        │  batched octavius_mds_record_events / immediate octavius_mds_record_interaction
        ▼
apps/desktop/src-tauri (Rust shell)
  src/mds.rs                                   session slot, ShellProbe, SpanGuard, pipeline hooks
  src/commands/mds.rs                          terminal/backend control commands (octavius_mds_*)
  src/commands/dispatch.rs                     octavius_dispatch / _fenced spans + trace correlation
  src/commands/export.rs                       export start / job / cancel spans + work lease
  src/commands/mask_intel.rs                   mask segment/track spans + work lease
  src/commands/playback.rs, audio.rs           transport/audio command spans
  preview_pipeline/ring.rs                     ring_publish frame_stage
  preview_loop/delivery.rs                     delivery_take frame_stage
  frame_stream.rs                              frame_stream_send / frame_stream_ack frame_stage
  preview_render/reader.rs                     reader_decode / reader_publish / reader_decode_error
        │
        ▼
rust/export/crates/mds (octavius-mds, deps: serde, serde_json only)
  schema.rs     44 Subsystem ids, EventKind, Outcome, ErrorClass, MdsEvent, event_schema_json
  clock.rs      monotonic ns/ms + wall-clock anchor
  buffer.rs     bounded EventQueue (drop-oldest with explicit counters)
  activity.rs   two orthogonal activity states + profiles + RAII WorkLease
  session.rs    SessionRecorder: collector thread, bounded queues, atomic artifact writes, stop/analyze
  visual.rs     VisualStateRecord + region analysis + expected-vs-actual comparison
  registry.rs   44-region subsystem registry + baseline media capability registry
  analysis.rs   automated analysis → analysis/*.json + reports/*
```

The dependency direction is one-way: `octavius-mds` has no dependency on the
shell, the editor UI, wgpu, FFmpeg or any media crate. The shell and the
frontend depend on it.

## 2. Session lifecycle

States: `none → recording ⇄ paused → stopped`.

| Command | Purpose |
|---|---|
| `octavius_mds_start` | Create session directory, write manifest/environment/registry/schema, start collector thread |
| `octavius_mds_pause` / `resume` | Stop/restart detailed collection; collector stays alive |
| `octavius_mds_flush` | Force the collector to drain and flush queued events to disk without stopping (bounded wait, max 2 s) |
| `octavius_mds_stop` | Flush queues, finalize manifest, run analysis, return `SessionOutcome` |
| `octavius_mds_mark` / `annotate` | Human markers/annotations (never filtered under Baseline) |
| `octavius_mds_snapshot` | Synchronous state snapshot under `visual/state_snapshots/` |
| `octavius_mds_request_deep` | Arm a bounded Deep window (default 30 s, min 1 s) |
| `octavius_mds_status` | Phase, effective profile, activity state, buffer stats, counters |
| `octavius_mds_alloc_ids` / `alloc_span` | Frontend id allocation from the session allocator |
| `octavius_mds_clock_sync` | Monotonic-ns ↔ wall anchor for `performance.now()` conversion |
| `octavius_mds_record_events` | Accept a batch of typed frontend events |
| `octavius_mds_record_interaction` | Record one interaction (immediate, exits idle without loss) |
| `octavius_mds_note_runtime_activity` | Frontend runtime-work pulse (animation/transition work) |
| `octavius_mds_record_visual_state` | Evaluate + queue a visual-state record |
| `octavius_mds_analyze` | Re-run analysis on any session directory (works on crashed sessions) |
| `octavius_mds_registry` | Subsystem registry, coverage counts, media capability rows |
| `octavius_mds_self_check` | Synthetic end-to-end session for smoke verification |

Start/stop/pause/resume also emit `octavius://mds-state` (phase/active/session
id/effective profile) so the frontend client can flip its `active` flag. No UI
is created or modified.

The session directory name is `MDS_SESSION_<wall_ms>_<id>/` under
`output_root` (default `%TEMP%/octavius-mds-sessions`, override with
`OCTAVIUS_MDS_OUTPUT_ROOT` or the `outputRoot` argument).

## 3. Activity model (idle-aware)

Two orthogonal states are tracked by `ActivityManager` (process-global, shared
by hooks and recorder):

* **Interaction** (`active` / `idle`): meaningful input with a 1500 ms
  hysteresis window. Pointer movement alone only updates the pointer clock and
  never counts as meaningful work.
* **Runtime work** (`busy` / `idle`): foreground/background work tracked by
  RAII `WorkLease`s (playback, audio, export, mask inference, etc.) and recent
  activity timestamps (ring publish, delivery, frame stream send, reader
  decode). A 400 ms hold window keeps runtime `busy` across the gaps between
  frames/leases. Runtime work stays measurable while the cursor is stationary.

Combined measurement states:

| Interaction | Runtime | Measurement state | Effective profile |
|---|---|---|---|
| active | any | `active_interaction` | Active (or Deep if armed) |
| idle | busy | `idle_interaction_runtime_busy` | Active (or Deep if armed) |
| idle | idle | `genuine_idle` | Baseline (when `auto_idle_throttle` is true) |

Every transition is recorded as a `state_transition` event with the reason
string (e.g. `meaningful_input`, `idle_interaction_timeout`,
`runtime_work_started`, `runtime_work_ended`, `deep_window_armed`). Leaving
idle automatically restores the configured profile; the first interaction that
exits idle is preserved by the frontend (`pendingFirstInteraction`) and is
always accepted under Baseline.

### Profiles and sampling

| Profile | Resource sample cadence | Retained event kinds |
|---|---|---|
| Baseline | 2000 ms | lifecycle, state transitions, session control, markers, annotations, errors, user interactions, commands, visual state |
| Active | 500 ms | all kinds |
| Deep | 200 ms | all kinds (bounded window) |

Deep is always a bounded window: either configured via `deep_window_ms` or
armed by `octavius_mds_request_deep`; it expires automatically. When idle
throttling is active, the configured profile is restored automatically on the
next meaningful interaction or runtime work.

## 4. Collection pipeline and boundedness

* **Event path:** hooks call `SessionRecorder::record_event`, which pushes
  into a bounded `EventQueue` (`event_buffer_capacity`, default 16 384, clamped
  256..1 048 576 from the command surface). Admission is non-blocking. When
  full, the oldest event is dropped and explicit counters are incremented
  (`dropped`, `overflow_events`, `lock_contention_drops`, `dropped_bytes`,
  `bytes_retained`, `peak_bytes_retained`).
* **Collector thread:** a single background thread (`octavius-mds-collector`)
  drains batches (`max_events_per_batch`, default 1024), filters by the
  effective profile (counting `filtered_by_profile`), writes append-only JSONL
  per trace category, drains the visual queue, and performs adaptive resource
  sampling through the `ResourceProbe`.
* **No disk I/O on media threads:** hooks only allocate an event and push it
  into the queue. Serialization and file writes happen on the collector thread.
  No per-frame JSON serialization occurs on render/decoder/stream threads.
* **Visual queue:** bounded at 512 records; oldest dropped when full.
* **Frontend queue:** bounded at 1024 events; batches of 256, flush threshold
  48, 300 ms debounce, failure backoff 2 s; one `pendingFirstInteraction` kept
  across state refresh; pointer moves throttled to 1/s.
* **Crash safety:** manifest is written atomically (`tmp` + rename) with
  `status: "recording"` at start and `status: "finalized"` at stop. Traces are
  append-only JSONL flushed per batch, so a crashed session leaves readable
  partial traces and `octavius_mds_analyze` can analyze the directory.
* **Overhead accounting:** session counters expose emitted/dropped/overflow/
  bytes/flush/write-error/filtered counters; the report includes them so
  measurement loss and overhead are always visible.

## 5. Resource probe (no duplicated telemetry)

`ShellProbe` reuses the existing measurement sources instead of adding new OS
sampling code:

* `resource_telemetry::capture_fresh()` — process/system CPU, memory, GPU
  engines, child processes;
* `preview_perf::capture_system_telemetry()` — system memory, GPU/VRAM, self
  usage, heaviest processes;
* `ner_protocol::resource_pressure::global_resource_snapshot()` — OAMR
  aggregate bytes (14 non-overlapping subsystem categories), pressure tier,
  machine headroom, ceilings, reclaims;
* `AppState.frame_cache` — retained bytes, length, capacity, revision;
* `.git/HEAD` read directly (no process spawn) for repo head/branch, with
  `OCTAVIUS_MDS_GIT_HEAD` / `OCTAVIUS_MDS_GIT_BRANCH` overrides.

OAMR categories are recorded as separate named fields; MDS never sums
overlapping categories. GPU data is limited to existing engine utilization and
VRAM figures — MDS adds **no GPU readbacks** and makes **no unsupported GPU
counter assumptions**.

## 6. Correlation model

* Trace/span ids are allocated from one session allocator in Rust
  (`alloc_trace_id` / `alloc_span_id`). Frontend ids live in a high numeric
  range (`FRONTEND_ID_BASE = 4_000_000_000`) so they cannot collide.
* Frontend `withMdsOperation` establishes a trace; nested `mdsRecordPoint`,
  interactions and `withMdsDispatchTrace` inherit it.
* `withMdsDispatchTrace` records a frontend `command` span for the dispatch and
  passes `mdsTraceId`/`mdsParentSpanId` on `octavius_dispatch`,
  `octavius_dispatch_fenced` and `octavius_export_start`. Rust `begin_span`
  continues the same trace with the supplied parent id. Missing parameters
  default to `None`, so the wire contract is backward compatible.
* Correlation is never invented: pipeline edges in analysis are derived only
  from explicit `parent_span_id` links; frontend and Rust clocks are aligned
  through `octavius_mds_clock_sync` (midpoint offset estimate).

## 7. Analysis

`analyze_session_dir` reads `session_manifest.json` (or partial state for a
crashed session), all trace JSONL files and visual records, and writes:

* `analysis/session_summary.json`
* `analysis/pipeline_graph.json` (edges only from explicit parent links)
* `analysis/latency_breakdown.json` (p50/p95/p99, flags insufficient samples)
* `analysis/memory_analysis.json` (OAMR category breakdown, pressure samples)
* `analysis/cache_analysis.json`
* `analysis/visual_mismatches.json`
* `analysis/subsystem_findings.json`
* `analysis/regression_findings.json` (only when a comparison baseline is provided)
* `reports/MACHINE_READABLE_SUMMARY.json`
* `reports/MASTER_SESSION_REPORT.md`

Finding classes: `CONFIRMED_DEFECT`, `MEASURED_BOTTLENECK`, `VISUAL_MISMATCH`,
`RESOURCE_ANOMALY`, `POTENTIAL_ISSUE`, `UNVERIFIED`, `NORMAL_BEHAVIOUR`.
Statistical anomalies are never promoted to confirmed defects: only recorded
error outcomes / explicit visual mismatches produce `CONFIRMED_DEFECT`;
latency threshold breaches produce `MEASURED_BOTTLENECK`; fewer than
`MIN_SAMPLES_FOR_FINDING` (5) samples produce `UNVERIFIED`.

## 8. Invariants and constraints

1. No visible editor UI; no change to editor behaviour or scheduling.
2. Inactive by default; inactive hot-path cost is one atomic load.
3. No synchronous disk I/O on critical media threads.
4. No unbounded retention: every queue and file writer is bounded or rotated by
   session lifetime; visual queue capped; frontend queue capped.
5. No duplicated telemetry: reuse existing resource/preview/perf/telemetry sources.
6. No new dependencies beyond `serde`/`serde_json` in the core crate.
7. Collection is independent of the critical media path; dropping MDS events
   never affects playback, rendering, export or editing.
8. Visual-state evidence never infers a GPU defect from CSS alone or from a
   screenshot alone; pixel evidence comes only from actual RGBA buffers
   (Rust pipeline or bounded 2D-canvas `getImageData`).
9. Unsupported capability claims are not made: the media capability matrix
   starts every row `UNVERIFIED`.

## 9. Known limitations

* Coverage is partial for 39 of 44 regions (see
  `OCTAVIUS_MDS_MEASUREMENT_COVERAGE.md`); only 5 regions are fully
  instrumented end to end in this checkout.
* Per-frame encoder throughput, transcription provider timing, GStreamer
  internal queues, CDP latency, and per-reducer costs are not yet emitted.
* WebView serialization vs transfer cost is not separable on the frontend.
* The session must be started/stopped from a terminal/backend caller through
  the `octavius_mds_*` command surface; there is no in-editor button by design.
