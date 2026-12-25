# OCTAVIUS MDS — Session Guide

This guide covers starting, steering and stopping a Master Diagnostic Session
from the terminal/backend control surface. MDS has **no editor UI**; all
control goes through the existing `octavius_mds_*` Tauri command architecture.

## 1. Prerequisites

* The desktop shell is running in development mode (dev runtime is the primary
  qualification target) or a non-installer dev build is running.
* No installer build is required or produced for diagnostics.
* Session artifacts are written under `output_root`:
  * default: `%TEMP%\octavius-mds-sessions\MDS_SESSION_<wall_ms>_<id>\`
  * override: `OCTAVIUS_MDS_OUTPUT_ROOT` environment variable or the
    `outputRoot` command argument.
* Default profile: `active`; override with `OCTAVIUS_MDS_PROFILE`
  (`baseline` | `active` | `deep`) or the `profile` argument.

## 2. Control commands

All commands live in `apps/desktop/src-tauri/src/commands/mds.rs` and are
registered in `app.rs` through the production registration macro. They are
callable through the standard Tauri IPC bridge (the same path the editor
frontend uses).

| Command | Arguments | Returns |
|---|---|---|
| `octavius_mds_start` | `outputRoot?`, `profile?`, `scenarioId?`, `autoIdleThrottle?`, `deepWindowMs?`, `eventBufferCapacity?`, `captureVisualState?` | status JSON (`phase: "recording"`, effective profile, buffer stats) |
| `octavius_mds_stop` | — | `SessionOutcome` (dir, counters, findings, report paths, `analysis_ok`) |
| `octavius_mds_pause` | — | status JSON (`phase: "paused"`) |
| `octavius_mds_resume` | — | status JSON (`phase: "recording"`) |
| `octavius_mds_flush` | `timeoutMs?` | `{ flushed, queued_after, flush_count, events_written, bytes_written, write_errors }` |
| `octavius_mds_mark` | `label`, `detail?` | bool |
| `octavius_mds_annotate` | `label`, `detail?` | bool |
| `octavius_mds_snapshot` | `reason?` | snapshot JSON (written under `visual/state_snapshots/`) |
| `octavius_mds_request_deep` | `durationMs?` | `{ deep_active_until_ms, requested_ms }` |
| `octavius_mds_status` | — | status JSON (`{ phase: "none", active: false }` when none) |
| `octavius_mds_alloc_ids` | — | `{ trace_id, span_id }` or `{ active: false }` |
| `octavius_mds_alloc_span` | — | `{ span_id }` or `{ active: false }` |
| `octavius_mds_clock_sync` | — | `{ mds_mono_ns, wall_ms, active }` |
| `octavius_mds_record_events` | `events: MdsEvent[]` | `{ accepted, rejected, errors }` |
| `octavius_mds_record_interaction` | `kind`, `event?` | `{ meaningful, accepted, activity }` |
| `octavius_mds_note_runtime_activity` | — | bool |
| `octavius_mds_record_visual_state` | `record` | `{ accepted, differences, mismatches }` |
| `octavius_mds_analyze` | `dir` | analysis report JSON |
| `octavius_mds_registry` | — | subsystem registry, coverage counts, media capability rows |
| `octavius_mds_self_check` | `outputRoot?` | `SessionOutcome` for a synthetic end-to-end session |

Argument names are camelCase from TypeScript (Tauri maps them to snake_case
Rust parameters). Optional parameters may be omitted.

**Note:** `octavius_mds_start`, `stop`, `pause` and `resume` take
`tauri::AppHandle` (Wry) and are excluded from the mock-runtime test command
list (`#[cfg(not(test))]`) exactly like other Wry-only commands. Under test
builds, session control is exercised directly through
`crate::mds::{start_session, stop_session, ...}` (see
`apps/desktop/src-tauri/src/mds.rs` tests).

## 3. Typical terminal session

```text
# 1. Start a session (Active profile, scenario label optional)
octavius_mds_start { "scenarioId": "manual-preset-edit", "profile": "active" }
# -> { phase: "recording", session_id: "mds-...", dir: "...MDS_SESSION_..." }

# 2. Check state
octavius_mds_status
# -> effective_profile follows activity: active_interaction / genuine_idle

# 3. Mark an important moment before a manual step
octavius_mds_mark { "label": "apply-bold-pop", "detail": "select preset then inspect preview" }

# 4. Optionally arm a bounded Deep window for a short reproduction (e.g. 15 s)
octavius_mds_request_deep { "durationMs": 15000 }

# 5. Optionally take a synchronous snapshot mid-session
octavius_mds_snapshot { "reason": "before-export" }

# 6. Perform the manual editing work in the editor (no diagnostic UI involved)
#    The frontend client activates automatically after start (state event + poll)
#    and records interactions, dispatch spans, IPC timing and preset visual state.

# 7. Pause/resume around unrelated work if desired
octavius_mds_pause
octavius_mds_resume

# 7b. Optionally force a drain/flush without stopping (e.g. before inspecting
#     the live trace files on disk)
octavius_mds_flush { "timeoutMs": 1000 }

# 8. Stop, finalize and analyze
octavius_mds_stop
# -> SessionOutcome { dir, events_written, events_dropped, findings, report_path, ... }
```

If the application crashes before `octavius_mds_stop`, the session directory
still contains partial JSONL traces and a manifest with `status: "recording"`.
Run:

```text
octavius_mds_analyze { "dir": "<session directory>" }
```

## 4. Profiles

* **baseline** — low-frequency health (2 s resource samples), lifecycle,
  state transitions, errors, user interactions, commands, visual state.
* **active** — default; 500 ms resource samples and all event kinds.
* **deep** — 200 ms samples and all kinds, intended only for a bounded window
  (`deepWindowMs`, default 30 000 ms, minimum 1 000 ms) or via
  `octavius_mds_request_deep`.

Genuine idle (no meaningful interaction and no runtime work) automatically
throttles to Baseline when `autoIdleThrottle` is true (default). Background
work (playback, export, inference, rendering, animation) keeps the measurement
state `idle_interaction_runtime_busy`, so work continues to be measured while
the cursor is stationary. The first interaction that exits idle is always
recorded.

## 5. Reading the output

Start with:

1. `reports/MASTER_SESSION_REPORT.md` — human-readable session report with
   finding classes and evidence.
2. `reports/MACHINE_READABLE_SUMMARY.json` — same conclusions as structured
   JSON.
3. `analysis/subsystem_findings.json`, `analysis/latency_breakdown.json`,
   `analysis/pipeline_graph.json`, `analysis/visual_mismatches.json`,
   `analysis/memory_analysis.json`, `analysis/cache_analysis.json`.
4. Raw typed traces under `traces/<category>/events.jsonl` and visual records
   under `visual/visual-NNNNN.json`.

Finding classes:

| Class | Meaning |
|---|---|
| `CONFIRMED_DEFECT` | Recorded error outcome or explicit visual mismatch (never inferred from statistics alone) |
| `MEASURED_BOTTLENECK` | Measured p95 above threshold with enough samples |
| `VISUAL_MISMATCH` | Expected vs actual visual-state difference |
| `RESOURCE_ANOMALY` | Measured memory/pressure anomaly |
| `POTENTIAL_ISSUE` | Signal worth investigating, not confirmed |
| `UNVERIFIED` | Insufficient samples or unmeasured capability |
| `NORMAL_BEHAVIOUR` | Measured behaviour within expected bounds |

## 6. Overhead and loss accounting

Every session records emitted/dropped/overflow counters and buffer statistics.
Check `status.counters` (live) or `analysis/session_summary.json` (final):

* `events_emitted`, `events_dropped`, `overflow_events`, `lock_contention_drops`
* `filtered_by_profile`, `write_errors`, `bytes_retained`, `peak_bytes_retained`
* frontend stats via the client: queued/sent/dropped/flushes/flushFailures

If `events_dropped` is non-zero, the buffer capacity was exceeded; raise
`eventBufferCapacity` (bounded 256..1 048 576) or use Baseline/Active rather
than Deep for long sessions.

## 7. Environment variables

| Variable | Effect |
|---|---|
| `OCTAVIUS_MDS_OUTPUT_ROOT` | Default output root for `octavius_mds_start` |
| `OCTAVIUS_MDS_PROFILE` | Default profile (`baseline`/`active`/`deep`) |
| `OCTAVIUS_MDS_GIT_HEAD` | Override repo head recorded in `system_environment.json` |
| `OCTAVIUS_MDS_GIT_BRANCH` | Override branch recorded in `system_environment.json` |

MDS never changes editor settings, project files or media settings. It does
not write to the project being edited; artifacts go only under `output_root`.

## 8. Smoke verification

* Rust core crate: `cargo test --manifest-path rust/export/Cargo.toml -p octavius-mds`
  (44-region registry, event schema round-trip, bounded queue, activity state
  machine, session lifecycle, visual comparison, analysis, self-check).
* Shell bridge: `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib mds::`
  (session round trip with frontend batch + span correlation; inactive no-ops).
* Frontend: from `apps/editor-ui`, `node --import tsx --test tests/mds-client.test.ts tests/mds-visual.test.ts`.
* Synthetic end-to-end: `octavius_mds_self_check` or
  `octavius_mds::session::run_synthetic_self_check`.
