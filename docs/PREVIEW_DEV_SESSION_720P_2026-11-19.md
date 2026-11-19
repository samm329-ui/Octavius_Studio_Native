# Dev-server 720p session capture — 2026-11-19

**Classification:** debug-profile evidence (`tauri dev`). It **does not** satisfy the v13 Phase 0 packaged-release gate. No optimization is authorised by this report.

## 1. Session identity

| Item | Value |
|---|---|
| Dev shell | PID 21376, unchanged from the 4K capture (started 2026-11-19 01:31:54) |
| Frontend log | `apps/editor-ui/.next/dev/logs/next-development.log` — 1,565 lines, 312,956 bytes, 00:00:05.846 → 00:17:24.464 |
| Local raw copy | `docs/evidence/DEV_2026-11-19_next-development_with-720p.log` (gitignored; `*.log`) |
| Browser session | `e8f77875` (same continuous dev session) |
| New section analysed | 856 lines after 00:07:49.298 (the end of the previous capture) |
| Levels in full log | 1,200 LOG, 309 WARN, 55 DEBUG, 1 INFO; **0 ERROR-level lines** |
| 720p media | Imported as `cartesia_audio_2026-03-23T18_51_20+05_30.mp4`, resolved to native asset `b98578cf3f00a2b2.mp4` — **720×1280, 30000/1001 fps, 9.109 s** |
| Live FFmpeg children | PIDs 16544 and 25764, both decoding `b98578cf3f00a2b2.mp4` with `-vf scale=252:448 -f rawvideo -pix_fmt rgba`, parented to PID 21376 |

Note: an earlier 18 matches for the literal `ERROR` were substring matches inside messages, not `level: ERROR`. There are no ERROR-level records in this session.

## 2. Operations observed

| Time | Event |
|---|---|
| 00:16:22–00:16:23 | Timeline-click seeks to 22,720 ms (twice, origin `timelineClick`) — overlaps the 4K clip still present |
| 00:16:41 | `req=21 revision done age=13906ms 3840x2160 PUBLISHED` — 4K frame, not 720p |
| 00:16:41 | 720p import picked; dispatched at 00:16:42 with `720x1280`, 29.97 fps, 9.1 s |
| 00:16:43 | 4K `revision done age=1169ms` |
| 00:16:45 | `SET_CANVAS`; zoom 0.2805 for 720×1280 in container 580×359; `preview_config resize 252x449` (normal panel) |
| 00:16:46 | `req=27 revision done age=338ms 720x1280 PUBLISHED` — first 720p frame |
| 00:16:46–00:16:47 | drag/revision 720p frames at ages 137 ms and 119 ms |
| 00:16:52–00:16:54 | Panel expanded: zoom 0.4625→0.468 for container ~798×599; `preview_config resize 252x448` then **421×749** |
| 00:16:56 | Heavy long-task window (7 tasks / 1,142 ms) begins around the expanded-panel transition |
| 00:17:00–00:17:03 | 720p transport frames at ages **649 ms** and 184 ms; resize to 421×749 at 00:17:00 |
| 00:17:15–00:17:16 | Largest long-task cluster (32 tasks / 4,068 ms; 24 / 2,543 ms); ruler seeks |
| 00:17:15 | Zoom back to 0.2805 / container 580×359; `preview_config resize 252x449` (normal panel again) |
| 00:17:16–00:17:24 | Ruler seeks to 1,120 ms and 400 ms; `req=42 transport done age=281ms 720x1280 PUBLISHED` at 00:17:24; log ends |

Both requested panel states are present: **normal** (252×449, zoom ≈0.280) and **expanded** (421×749, zoom ≈0.468, container ≈798×599).

## 3. Measured debug evidence

**Request-to-publish ages (720p):** 338, 137, 119, **649**, 184, 281 ms. For comparison, the same section's 4K frames were 13,906 ms and 1,169 ms.

**Main-thread long tasks (new section):** 40 windows, **27,943 ms** total blocked, worst window 4,068 ms.

| Time | count | totalMs | worstMs | marks |
|---|---:|---:|---:|---|
| 00:17:15.224 | 32 | 4,068 | 173 | none |
| 00:17:15.408 | 24 | 2,543 | 151 | none |
| 00:17:00.556 | 15 | 2,244 | 253 | none |
| 00:17:12.665 | 13 | 2,182 | 296 | none |
| 00:17:00.272 | 19 | 2,148 | 181 | none |
| 00:17:16.459 | 16 | 1,922 | 236 | none |
| 00:17:02.570 | 15 | 1,406 | 132 | none |
| 00:16:56.078 | 7 | 1,142 | 221 | none |

`worstMarks=none` throughout: the perf probe did not attribute the heaviest tasks to a specific handler.

**Frame delivery:** `arrived` 11 → 19 over ~43 s; during the 00:17:15 heavy cluster it remained **18** (no new ORPV frame for that interval). `decodeErrors=0`, `sharedErrors=0`, `coalesced=0` in every sample.

**Worker state (all new samples):** `workerState=waiting`, `workerMsSinceProgress=370`, `workerLoops=722`, `renderRequest=690`, `renderCompleted=414`, `ringDepth=1`, `streamSent=0`, `decodeError=0`, `lastError=""`. No decode error path is set.

**Tauri callback warnings:** 285 warning-level log lines matching `Couldn't find callback id …`, largely triplicated (browser + forwarded server copy) from roughly 95 distinct warnings. They cluster at panel-resize/reload moments (e.g. 00:16:52). This is consistent with Tauri's documented reload artifact; it is not proof of a transport failure.

## 4. What this establishes and what it does not

- **Establishes (debug only):** 720p still/transport frames publish at 119–649 ms in this session; expanding the panel (252×449 → 421×749) coincides with the largest long-task cluster and a pause in ORPV arrivals; no ERROR-level records, no decode errors, no stale-frame error path; the live 720p decoder uses two ffmpeg children scaled to 252×448.
- **Does not establish:** release-profile performance, native `fetch_us`/`held-underrun`/restart causes for this session (native stdout was not captured to a file), GPU/readback cost, 720p cold/warm distributions with ≥5 samples per operation, p50/p95 per operation, or numeric targets.
- **Gate:** Phase 0 remains **BLOCKED** on the packaged-release manual matrix (`PREVIEW_PHASE_0_RELEASE_BASELINE.md §4`). Phase 1 remains gated.

## 5. Raw evidence

- `docs/evidence/DEV_2026-11-19_next-development_with-720p.log` — verbatim full log, local gitignored copy; canonical source `apps/editor-ui/.next/dev/logs/next-development.log` (mtime 2026-11-19 01:46:10).
- All aggregate numbers and verbatim excerpts are embedded here, so the record is reproducible without the ignored raw file.
