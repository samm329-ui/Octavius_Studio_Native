# OCTAVIUS MDS — Manual Session Guide

How to run a real manual editing session with MDS recording internal
behaviour while you operate the editor normally. No diagnostic UI is added and
no editor setting is changed.

## 1. Before you start

* Use the dev runtime (primary qualification target). Do not build an
  installer for diagnostics.
* Confirm free disk space for the session directory (JSONL traces are small,
  but long Deep sessions and visual records add files).
* Decide the output root: default `%TEMP%\octavius-mds-sessions\`, or set
  `OCTAVIUS_MDS_OUTPUT_ROOT` to a dedicated folder for the session.
* Close unrelated heavy applications if you want cleaner resource baselines;
  if you keep them open (e.g. VS Code, browser), the session records them so
  they can be attributed later.

## 2. Start the session (terminal/backend)

Invoke through the standard command architecture:

```text
octavius_mds_start {
  "scenarioId": "manual-<what-you-will-do>",
  "profile": "active",
  "autoIdleThrottle": true,
  "captureVisualState": true
}
```

Notes:

* `profile`: `baseline` | `active` | `deep`. Start with `active`.
* `autoIdleThrottle: true` keeps measurement light during genuine idle and
  automatically resumes detail when you interact or when background work
  (playback, export, inference, rendering) is running.
* Keep `deepWindowMs` default (30 s); use `octavius_mds_request_deep` only for
  short reproductions.
* After start, the frontend client activates automatically (state event +
  status poll). Nothing appears in the editor UI.

## 3. During the session

* **Operate the editor normally.** Interactions (click, key, text input,
  control change, wheel, scroll, drag start/end, selection) are recorded
  automatically; pointer movement alone is throttled and never counts as
  meaningful work.
* **Mark key moments** before/after an action you care about:

  ```text
  octavius_mds_mark { "label": "before-apply-preset", "detail": "optional note" }
  ```

* **Annotate observations** (e.g. "preview looked frozen for ~1 s"):

  ```text
  octavius_mds_annotate { "label": "observation", "detail": "..." }
  ```

* **Take snapshots** at checkpoints (memory/cache/activity at that instant):

  ```text
  octavius_mds_snapshot { "reason": "checkpoint-10min" }
  ```

* **Arm a Deep window** only for a short targeted reproduction:

  ```text
  octavius_mds_request_deep { "durationMs": 15000 }
  ```

* **Pause/resume** around unrelated work if you want to exclude it:

  ```text
  octavius_mds_pause
  octavius_mds_resume
  ```

* Check live status if needed: `octavius_mds_status` shows phase, effective
  profile, activity state (`active_interaction`,
  `idle_interaction_runtime_busy`, `genuine_idle`), buffer stats and counters.

### What is captured for a typical preset action

Example: select a text preset in the preset gallery.

1. `user_interaction` `click` on `target:preset:<id>` (immediate, not batched).
2. Frontend operation span `preset_select` (subsystem `ui-panels`) with preset
   id.
3. Frontend operation span `preset_apply` (subsystem `fe-bridge`) with the
   effective preset parameters summary and target clip count.
4. Frontend command span `dispatch:UPDATE_DETAILS` and Rust command span
   `dispatch:UPDATE_DETAILS` (subsystem `sh-runtime`) sharing the same
   `trace_id`, with revision before/after and changed count.
5. IPC round-trip timing for the invoke.
6. A selective visual-state record for the preset card canvas (geometry,
   computed style, text layout/hash, render path, optional bounded 2D pixel
   evidence).
7. Subsequent preview frame stage events (`reader_decode`, `ring_publish`,
   `delivery_take`, `frame_stream_send`) with frame identity when playback or
   preview refresh runs.

## 4. Stop and collect

```text
octavius_mds_stop
```

This flushes queues, finalizes `session_manifest.json`, runs automated
analysis and returns `SessionOutcome` with the session directory and report
paths. Read:

* `reports/MASTER_SESSION_REPORT.md`
* `reports/MACHINE_READABLE_SUMMARY.json`
* `analysis/*.json`

If the app crashed or was killed, run `octavius_mds_analyze { "dir": "..." }`
on the session directory.

## 5. Scenario recipes

### A. Preset selection end-to-end (first milestone)

1. Start session (`active`), mark `start`.
2. Click a text preset in the preset gallery.
3. Mark `applied`, wait for preview to settle, take a snapshot.
4. Stop and verify the trace chain `preset_select → preset_apply →
   dispatch:UPDATE_DETAILS (frontend + Rust) → IPC → frame stages` shares one
   trace id and that the visual-state record was accepted.

### B. Idle vs background work

1. Start session (`active`, `autoIdleThrottle: true`).
2. Do nothing for ~5 s (mouse stationary) → expect `genuine_idle` transition
   with reason `idle_interaction_timeout` and Baseline sampling.
3. Start playback/export and leave the mouse stationary → expect
   `idle_interaction_runtime_busy` and continued frame/work events.
4. Interact again → expect immediate `active_interaction` and the first
   interaction event present in the trace.
5. Move the mouse only → pointer moves update the pointer clock but do not
   keep interaction active.

### C. Development-environment attribution

1. Record Baseline A (idle dev env) for a fixed window.
2. Record Baseline B (active editing/playback scenario).
3. Record Baseline C (same workload with MDS stopped, then Baseline, then
   Active) to measure overhead.
4. Compare `system_environment.json`, `metrics/samples.jsonl`, process lists
   and report findings by cause (app / dev env / hardware / instrumentation /
   mixed).

### D. Export and mask inference

1. Start session, arm a bounded Deep window if needed.
2. Start an export and/or mask tracking; note `export_start`/`export_job`
   spans and runtime-work leases keep measurement active while running.
3. Stop and inspect `traces/export/events.jsonl`, `traces/runtime/events.jsonl`,
   and findings.

## 6. Safety and limitations

* MDS is inactive by default and adds no UI. When active it records compact
  typed events to `output_root` only; it never writes to the project.
* Do not claim format support, frame-rate accuracy, colour precision or
  long-session stability from a session unless the specific evidence exists
  and the relevant qualification document says it was reviewed. The media
  capability matrix starts every row `UNVERIFIED`.
* Check `events_dropped` in the outcome; if non-zero, rerun with a larger
  buffer or Baseline/Active instead of Deep.
* Visual-state evidence from CSS alone cannot prove a GPU defect; pixel
  evidence requires actual RGBA buffers.
