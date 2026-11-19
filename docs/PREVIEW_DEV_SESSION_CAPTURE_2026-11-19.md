# Dev-server preview session capture — 2026-11-19

**Classification:** debug-profile evidence (`tauri dev`). It **does not** satisfy the v13 Phase 0 packaged-release gate and must not be used to authorise an optimization. No frame or resource number here is release truth.

## 1. Session identity

| Item | Value |
|---|---|
| Dev shell PID | 21376 (started 2026-11-19 01:31:54) |
| Startup probe | `docs/evidence/DEV_2026-11-19_startup-21376.log`: IPC ready at t=28,724 ms, window shown at t=24,521 ms |
| Frontend log | `docs/evidence/DEV_2026-11-19_next-development.log` — 709 JSON lines, 140,730 bytes, 00:00:05.846 → 00:07:49.298 |
| Browser session id | `e8f77875` |
| Levels | 648 LOG, 36 DEBUG, 24 WARN, 1 INFO; **0 ERROR** |
| Imported media | `C:\Users\jishu\Downloads\303976.mp4` — verified 3840×2160, 25/1 fps, 43.8 s, 224,832,427 bytes (the same 4K source used previously) |
| 720p media | **Not imported in this session** — no 720p import event in the captured log |
| Native stdout | Not redirected to a file by `tauri dev`; native `fetch_us` / `held-underrun` / `restarts` lines for this session are therefore **not available** from the captured artifacts |

## 2. Operations observed (from frontend log)

| Time | Event |
|---|---|
| 00:03:37 | Worker idle, `arrived=0 delivered=0`; `worker-wait stageMs=4192` |
| 00:03:42 | First still published: `req=2 drag done age=102ms 274x487 PUBLISHED` |
| 00:05:16 | Preview config resize 252×449 |
| 00:05:29 | 4K import picked (`303976.mp4`, native shell) |
| 00:05:43 | Import dispatched; `req=5 drag done age=47ms 253x449`; `preview_config resize 725x408` |
| 00:05:47 | `SET_CANVAS` applied; transport seek to 0 |
| 00:05:49 | `req=10 revision done age=1187ms 3840x2160 PUBLISHED` |
| 00:05:54 | `req=12 revision done age=908ms 3840x2160 PUBLISHED` |
| 00:06:03–00:06:47 | Continuous playing / repeated pause events; `preview_config resize 723x406` then 998×561 then 725×408 |
| 00:06:42–00:06:50 | Largest long-task cluster and rapid pause sequence (playhead ~25.8 s → ~39.8 s) |
| 00:06:55 | `req=17 transport done age=826ms 3840x2160 PUBLISHED` |
| 00:07:01 | Pause at 43,800 ms; `req=18 transport done age=1054ms 3840x2160 PUBLISHED` |
| 00:07:49 | Log ends |

## 3. Measured frontend evidence

**Still/seek request-to-publish ages** (`reason=... done age=...`): 102, 62, 41, 47, 47, 93, **1187**, **908**, **826**, **1054 ms**. The three slow ones are all 4K frames (3840×2160). This reproduces the earlier 0.8–1.2 s frontend age class; the previously measured 1.6–4.2 s native still fetch cannot be confirmed here because native stdout was not captured.

**Main-thread long tasks:** 34 windows, total blocked 55,120 ms across the session; largest windows:

| Time | count | totalMs | worstMs |
|---|---:|---:|---:|
| 00:06:46.885 | 66 | 11,138 | 378 |
| 00:06:42.617 | 62 | 10,664 | 252 |
| 00:06:46.886 | 58 | 9,630 | 390 |
| 00:06:47.863 | 28 | 4,177 | 257 |
| 00:03:37.299 | 3 | 2,252 | 998 |
| 00:03:42.008 | 4 | 1,757 | 1378 |

`worstMarks=none` on the large windows — the existing perf-probe attribution did not name a handler for them.

**Frame delivery counters:** `arrived` stayed at **8** from 00:06:05 through 00:06:46 (~41 s of playback), then 9 at 00:06:55 and 10 at 00:07:02. `decodeErrors=0`, `sharedErrors=0` in every sample; `streamSent=0` throughout. No delivery error path is set — this is a timing/availability problem in the debug session.

**Worker state at end:** `workerState=waiting`, `workerMsSinceProgress=1108`, `workerLoops=234`, `renderRequest=233`, `renderCompleted=23`, `ringDepth=1`. Heavy supersession is visible (233 requests vs 23 completions) but is not itself proof of a defect.

**Diagnostics warnings:** 12 `Couldn't find callback id` warnings (Tauri reload artifact), 6 VideoDebug warnings, 6 other warnings. No ERROR-level lines.

**Resize events:** 274×486, 252×449, 725×408, 723×406, 998×561, 725×408 — panel resize occurs during the heavy cluster, consistent with the previously observed resize-related stress, but no causal conclusion is possible from this log alone.

## 4. System resource snapshot (live, not app-correlated)

A separate live capture from the new telemetry code while the dev shell was running produced: `system_per_core=630.85%`, **506 GPU Engine instances**, **9 per-core counters**, `children=0`, VRAM 0 in the test process context. This proves PDH is reading live system counters; it does **not** show that the GPU was saturated or that a particular preview operation caused the load.

## 5. What this session does and does not establish

- **Establishes (debug only):** 4K still publications repeatedly take ~0.8–1.2 s of frontend request age; main-thread long tasks spike during continuous play/pause + panel resize; delivered ORPV frames barely advance during ~41 s of playback; no decode error path is set.
- **Does not establish:** release-profile timing, native decoder fetch/seek cost, restart causes, GPU/readback cost under this workload, 720p behaviour, cold/warm distributions, p50/p95 per operation, or numeric targets.
- **Gate decision:** Phase 0 remains **BLOCKED** on the packaged-release manual matrix in `PREVIEW_PHASE_0_RELEASE_BASELINE.md §4`.

## 6. Raw evidence preserved

- `docs/evidence/DEV_2026-11-19_next-development.log` (verbatim frontend/dev-server log) — local copy; `*.log` is gitignored, so it is **not committed**. Canonical source: `apps/editor-ui/.next/dev/logs/next-development.log` (mtime 2026-11-19 01:36:35).
- `docs/evidence/DEV_2026-11-19_startup-21376.log` (verbatim startup probe) — local copy, also gitignored. Canonical source: `%TEMP%\octavius-startup-21376.log`.

All aggregate numbers and verbatim excerpts needed for the record are embedded in this committed report, so the analysis is reproducible without the ignored raw files.
