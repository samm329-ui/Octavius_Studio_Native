# OCTAVIUS — Long-Session Stability Report

Status: **protocol + instrumentation defined; no long-session run has been
executed in this checkout.** This document does **not** claim 4-hour (or any
duration) stability. Any stability statement requires a recorded MDS session
with the evidence listed below.

## 1. What "long-session stability" requires evidence for

1. **Memory** — process working set and private bytes, system available RAM,
   commit headroom, OAMR aggregate and per-subsystem bytes over time.
2. **Cache behaviour** — retained bytes, capacity, evictions, admissions and
   rejections for each cache (frame cache, matte cache, preview ring, frame
   stream inflight, reader queue, etc.).
3. **Pressure handling** — OAMR pressure tier, machine headroom, reclaims,
   bytes reclaimed, admission rejections over time.
4. **Queues and backpressure** — MDS buffer counters (emitted/dropped/
   overflow/bytes retained) and pipeline coalescing counts.
5. **Behaviour** — errors, visual mismatches, state transitions, frame stage
   continuity across the whole session.
6. **Measurement overhead** — comparison of the same workload with MDS off,
   Baseline, Active and (bounded) Deep.

## 2. How MDS captures it

* Adaptive resource sampling on the collector thread (`metrics/samples.jsonl`):
  Baseline 2000 ms, Active 500 ms, Deep 200 ms. Samples include process RSS
  and private bytes, CPU, system available memory/commit, GPU engine
  utilization and VRAM, child processes (e.g. FFmpeg), OAMR aggregate and the
  14 named OAMR subsystem categories, pressure tier/level, reclaims, and the
  frame cache snapshot.
* Idle-aware throttling: genuine idle drops to Baseline automatically;
  background work (playback/export/inference/rendering) stays measured at
  Active/Deep while the cursor is stationary, so long background jobs are not
  invisible.
* Bounded retention everywhere: event queue (default 16 384, clamp
  256..1 048 576), visual queue (512), frontend queue (1024), collector batch
  writes; overflow is counted, never silent.
* Crash safety: manifest and JSONL traces are written incrementally so a
  long session that crashes remains analysable with `octavius_mds_analyze`.
* Analysis: `analysis/memory_analysis.json`, `analysis/cache_analysis.json`,
  `analysis/session_summary.json`, `reports/MASTER_SESSION_REPORT.md`.

## 3. Long-session procedure

1. Record baselines:
   * **A** idle dev environment (editor open, no work) for a fixed window;
   * **B** the long workload (e.g. repeated editing + playback + export);
   * **C** the same workload with MDS inactive, Baseline and Active for
     overhead comparison (Deep only in bounded windows).
2. Use `active` profile with `autoIdleThrottle: true`; arm `deep` only for
   short targeted windows.
3. Periodically call `octavius_mds_snapshot` (or `mark`) at fixed checkpoints
   so memory/cache growth can be compared at known points.
4. Stop normally. If the process is terminated, run `octavius_mds_analyze`.
5. Evaluate:
   * working set / private bytes trend at checkpoints (slope, not single
     values);
   * OAMR total and per-category trend; check no category grows unbounded;
   * cache retained vs capacity; eviction/rejection counts;
   * pressure tier transitions and reclaims;
   * MDS `events_dropped` / `overflow_events` (must be zero or explained);
   * error and visual-mismatch findings;
   * overhead delta between MDS off / Baseline / Active on the same workload.

## 4. Interpretation rules

* A rising curve is `RESOURCE ANOMALY` or `POTENTIAL ISSUE` unless a recorded
  error/defect exists; a statistical anomaly is never promoted to a confirmed
  defect.
* Memory pressure must be attributed separately to application, dev
  environment, hardware, instrumentation or mixed using the recorded process
  list and baselines A/B/C.
* A run shorter than the intended duration, or with dropped MDS events, cannot
  support a stability conclusion for the full duration.

## 5. Current state

* Sampling, bounded retention, crash-safe artifacts and memory/cache analysis
  exist and are covered by unit tests and the synthetic self-check.
* No long-session run (e.g. multi-hour) has been performed with this
  instrumentation; dev-mode overhead has not yet been quantified by an A/B/C
  comparison.
* Result: **NOT YET QUALIFIED** — no long-session stability claim is made.
