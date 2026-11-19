# Preview Diagnosis — Final Report (Phase 0)

**Date:** 2026-11-19
**Specification:** `docs/PREVIEW_REPAIR_IMPLEMENTATION_PLAN.md` v13 (frozen, authoritative)
**Branch / HEAD:** `fix/preview-and-performance-issues` @ `5e6082713` (tree clean at start; this report adds documentation only)
**Scope:** root-cause diagnosis of the 4K preview. No performance repair has been implemented.

---

## A. Executive diagnosis

The 4K preview is not smooth because **the streaming decoder cannot keep a frame window covering the playhead**, so the live render path misses on essentially every playback tick and the decoder is repeatedly killed and respawned. This was reproduced in the **packaged release** for the first time.

| # | Finding | Classification | Severity |
|---|---|---|---|
| 1 | Live playback: 202/202 ticks had no decodable frame; `hits=0`, `misses` 1→202, `restarts` 0→13, `last_miss` = `buffer-empty`/`stream-not-covering`; 34 `held-underrun` ticks with `render_us=0` | **CONFIRMED ROOT CAUSE** | Critical |
| 2 | Cold 4K seek/spawn/decode costs 0.74–2.30 s per fresh window (release harness, n=8), with packaged `prime_us` 15 ms–2,504 ms (median ≈330 ms). The decoder's "software decode is 20× cheaper" policy was measured at 720p and does not hold at 4K | **CONFIRMED ROOT CAUSE** | Critical |
| 3 | 4K GPU Media-node texture upload: p50 58 ms, p95 89 ms, max 186 ms (12 frames); full GPU execute p50 71 ms, max 266 ms. Compositor itself is fast (p50 4 ms) | **CONFIRMED CONTRIBUTING FACTOR** | Medium |
| 4 | Frontend main-thread long-task clusters at panel resize / ruler seek (27.9 s / 55 s totals) and Tauri callback-id warnings at resize | **REPRODUCED SYMPTOM — debug only**, release-unconfirmed | Medium |
| 5 | Resource telemetry sampler ran in the packaged shell, but no resource report was exported (export is an IPC command, GUI-only) | **NOT MEASURED for this workload** | Low (gap) |

**Bottom line:** initial acquisition and seeking are slow because each fresh 4K decode window costs ~0.7–2.5 s of cold seek+spawn+software decode. Playback is not smooth because the shallow single/dual-window cursor cannot cover the advancing playhead at 4K, producing continuous misses and 13 restarts in ~43 s. The GPU compositor, ORPV message copy, native transport and error paths are **not** the bottleneck.

---

## B. Confirmed root causes

### RC-1 — Decoder window coverage failure during playback (starvation + respawn churn)

- **Subsystem:** streaming video decoder / frame provider.
- **Source locations:**
  - `rust/export/crates/decoder/src/streaming/windows.rs:241-320` — `try_peek_frame`: a miss returns `stream-not-covering` (no covering window) or `buffer-empty` (covering window, but no frame within ±½ frame tolerance). This is a **non-consuming peek**; it never opens or repositions a window.
  - `rust/export/crates/decoder/src/streaming/windows.rs:483-497` — `ensure_live_shared` with `allow_concurrent_windows = false` takes **all** live streams (`Some(streams)`) and `kill_stream`s them, then respawns. Capacity deferral exists only in the `allow_concurrent_windows = true` arms (`:433-481`, the primer).
  - `rust/export/crates/decoder/src/streaming/process.rs:177-187` — each spawn increments `restarts`; `decoder_restarted()` is recorded when `prior_restarts > 0`.
  - `rust/export/crates/gpu/src/executor/media.rs:212` — on a media miss with nothing held, the GPU node logs `gpu.media-not-ready with no held frame; layer left empty (worker holds the last complete frame)` and **returns a blank texture**.
  - `apps/desktop/src-tauri/src/preview_loop/render.rs:900-910,1000-1010` — the render tick records `held-underrun` when no frame is produced.
- **Runtime evidence (packaged release, PID 7256, `profile=release`, 43 s 4K playback):**
  - 202 `gpu.media-not-ready` warnings; `diag` counters `windows=0..2 deferrals=0 recycled=0 restarts=0..13 hits=0 misses=1..202`.
  - `last_miss`: `buffer-empty` ×170, `stream-not-covering` ×32.
  - 1 × `video.stream-stall-no-arrival live_tick=69 requested_source_ms=2069.8 silent_ms=752`.
  - 34 × `[TICK] … outcome="held-underrun"` with `render_us=0`; tick interval p50 = 302 ms, p95 = 1,414 ms, max = 3,525 ms (25 fps target = 40 ms).
  - Decoder re-primed at source positions 6,480 → 7,480 → 12,360 → 18,040 → 21,960 → 25,560 → 29,160 → 32,760 → 36,440 → 40,080 ms — i.e. a fresh window per advancing playhead region.
  - Ends with `pause-at-end playhead_ms=43800 duration_ms=43800` — the playhead reached EOF while the picture was still missing.
- **Measured impact:** 100% of live playback ticks failed to deliver a frame; the compositor rendered blank layers; `hits=0` means no frame was ever served from the live buffer during playback.
- **Reproduction conditions:** packaged release, 4K (3840×2160@25) clip on the timeline, continuous play. Also reproduces in dev-profile captures (ORPV `arrived` frozen, 233 requests / 23 completions).
- **Root-cause explanation:** the live path only *peeks* a shallow window (`windows.rs:241-320`). At 4K, advancing the playhead faster than a cold window can be established (RC-2) means the buffer never covers the request. The blocking path then replaces the cursor by killing and respawning ffmpeg (`windows.rs:483-497`). Because `deferrals=0` and `recycled=0`, the warm capacity-defence path never engages — exactly the previously recorded N15 finding, now confirmed in release. The worker's last complete frame remains in the analysis tap but is not attached to the GPU media node, so `media.rs:212` emits a blank texture.
- **Confidence:** **HIGH** (direct release evidence for the mechanism and the counters; exact per-frame `fetch_us` for this run was not captured — see G).
- **Missing evidence:** per-frame `fetch_us` distribution and buffer coverage ms in this specific packaged run (the "holding last good" line that carries `fetch_us` did not fire, because nothing was held).

### RC-2 — Cold 4K decode/window establishment is 0.7–2.5 s, invalidating the 720p-derived decode policy

- **Subsystem:** decoder spawn + ffmpeg software decode policy.
- **Source locations:**
  - `rust/export/crates/decoder/src/streaming.rs:14-45` — policy comment: preview streaming children always decode in **software**; "building an NVDEC session per spawned child cost 300 ms–1.5 s … software decode of one 720×1280 frame costs ~10–15 ms … 20× cheaper per restart". Lines 41-45 explicitly flag "source dimensions (4K+ can flip the decode-cost side of the ledger) … Re-measure before changing anything."
  - `rust/export/crates/decoder/src/streaming/process.rs:173-186` — kill + spawn + restart counter on each window establishment.
- **Runtime evidence:**
  - Release harness `ab_4k_live_path`, fresh process, `OCTAVIUS_AB_MEDIA=C:\Users\jishu\Downloads\303976.mp4` (3840×2160@25, 43.8 s, 224,832,427 bytes, re-verified with ffprobe), `edge=960`:
    - First harness run, cold frames: decode 2,033,181 µs / 1,801,305 µs / 1,862,577 µs; overall decode p95 = 1,916,667 µs, max = 2,033,181 µs (≈5 cold frames).
    - 5 independent fresh-process cold samples: decode 1,974,919 / 849,278 / 734,984 / 2,297,961 / 2,133,033 µs (n=5, p50 1,974,919 µs, p95 2,297,961 µs, max 2,297,961 µs).
    - Combined cold n=8 (above + 3 harness cold frames): min 735 ms, p50 ≈1.97 s, p95 ≈2.30 s, max 2.30 s.
    - Warm (runs 1–4, 80 frames): decode 436–1,504 µs, aggregate p50 = 737 µs.
  - Packaged release `prime_us` on 12 re-primes: 15,029 / 164,177 / 328,899 / **2,504,141** / 372,406 / 815,968 / 301,671 / 258,231 / 844,245 / 364,663 / 298,764 / 462,660 µs (median ≈330 ms, max 2.5 s).
- **Measured impact:** cold 4K seek+decode is roughly **1,000–2,800×** the warm per-frame decode cost; each seek or initial acquisition can therefore block for hundreds of ms to 2.5 s.
- **Root-cause explanation:** the software-decode policy was justified by 720p measurements. At 4K the same `ffmpeg -ss … -vf scale` seek+pipe+software-decode path costs orders of magnitude more, so the stated assumption no longer holds. The policy document anticipates exactly this inversion but had not been re-measured at 4K.
- **Confidence:** **HIGH** for the measured cost and the policy mismatch. **NOT MEASURED:** whether NVDEC would be faster at 4K (the packaged log shows `hardware decoder selected: cuda (NVIDIA NVDEC)` at ~20:37:54 on the *random-access fallback* path, but no timing was captured). Do **not** conclude "switch to NVDEC" from this evidence alone.
- **Missing evidence:** A/B timing of hardware vs software decode specifically at 4K; per-stage breakdown of the 2.5 s prime (ffmpeg process start vs seek vs first-frame decode).

---

## C. Contributing factors

### CF-1 — 4K GPU texture upload (Media node) is materially expensive

- **Source:** `rust/export/crates/gpu/src/executor/media.rs` (Media node execute); `PIPELINE_TIMING` in `ner_renderer::pipeline`.
- **Evidence (packaged release):** `NODE_TIMING` Media n=12, p50 58 ms, p95 89 ms, max 186 ms; Composite n=16 p50 4 ms (p95 26 ms, max 63 ms); SolidColor p50 5 ms; Output ≈0 ms. `PIPELINE_TIMING gpu_execute_ms` n=16 p50 71 ms, p95 138 ms, max 266 ms. Warm-start first-use pipeline compile: composite 33.5 ms, copy 0.8 ms (one-time).
- **Impact:** ~58–186 ms added per successfully rendered 4K frame; a real cost, but an order of magnitude below RC-1/RC-2 stalls. The **compositor is not the bottleneck**.
- **Confidence:** HIGH (release measurements, n=12/16). Note only 12 frames actually reached the GPU during playback.

### CF-2 — Frontend main-thread long tasks at resize / ruler seek (debug-profile only)

- **Evidence:** 4K dev session 55 s total long-task blocked (worst 11,138 ms); 720p dev session 40 windows / 27,943 ms total, worst 4,068 ms, clustered at the expanded-panel transition and ruler seeks; ~95 distinct `Couldn't find callback id` warnings triplicated in the log, clustered at resize/reload. `worstMarks=none` throughout — the probe did not attribute the heaviest tasks to a handler.
- **Impact:** plausibly delays presentation after resize/seek, but **not release-confirmed**.
- **Confidence:** MEDIUM (debug only). Classified as reproduced symptom, not a confirmed release root cause.

### CF-3 — Cancellation is functioning, not a source of lost frames

- One `attach superseded mid-render (cancel flag observed)` in the three initial renders of the packaged run; the other requests completed. This is correct generation-boundary behaviour, not supersession churn.

---

## D. Rejected hypotheses

| Hypothesis | Evidence that disproves it | Verdict |
|---|---|---|
| GPU compositor is the primary bottleneck | Composite node p50 4 ms, p95 26 ms; render total p50 7.4 ms warm. Multi-second stalls are all in decode/prime. | **REJECTED** |
| Native ORPV message copy / delivery adds meaningful latency | ORPV copy n=100 p50 124 µs, p95 363 µs, max 508 µs; delivery total p50 309 µs, max 1.4 ms; 100/100 frames delivered, 0 coalesced drops. | **REJECTED** |
| GPU-to-CPU readback dominates | Harness `readback_us` = 0 across 100 samples; packaged readback is folded into `gpu_execute_ms` (p50 71 ms) but the Media-node upload, not readback, is the large term. | **REJECTED as primary cause** |
| Decoder errors / shared-texture errors cause the stalls | 0 ERROR-level lines in packaged and dev logs; `decodeErrors=0`, `sharedErrors=0`, `lastError=""` in all dev delivery samples. | **REJECTED** |
| `MAX_LIVE_STREAMS` capacity exhaustion is starving the live path | Packaged `diag`: `deferrals=0 recycled=0` on all 202 samples. The capacity check only runs in the primer's `allow_concurrent_windows=true` branch (`windows.rs:433-481`); the live path kills/respawns instead. Raising the cap would not help and would spawn more ffmpeg children. | **REJECTED** |
| Frames are being wrongly superseded | Only 1 correct mid-render cancellation of 3 initial renders; no evidence of repeated supersession causing frame loss. | **REJECTED as cause** |
| Hardware (NVDEC) session init is the cold-start cost on the live path | The live streaming path never calls `optimal_hwaccel()` (`streaming.rs:21-23`); the late `cuda` selection belongs to the random-access fallback. | **REJECTED for live path** |

---

## E. Performance baseline (release profile)

All numbers are from release-profile binaries. `n` = sample count. Times are µs unless stated.

| Stage | n | p50 | p95 | max | Source / conditions |
|---|---:|---:|---:|---:|---|
| Cold 4K decode (fresh window) | 8 | ≈1,970,000 | ≈2,300,000 | 2,297,961 | 5 fresh-process samples + 3 release-harness cold frames |
| Warm 4K decode | 100 (80 warm) | 737 | ~1,500 (warm-only est.) | 1,504 | Release harness runs 1–4 + aggregate |
| Render total (per frame) | 100 | 7,395 | 1,922,099 | 2,040,395 | Release harness (p95/max cold-inflated) |
| Composite (GPU node) | 100 | 4,194 | 5,969 | 37,751 | Release harness |
| Live peek (memo path) | 100 | 726 | 1,614 | 1,922 | Release harness |
| Tap copy | 100 | 29 | 323 | 576 | Release harness |
| ORPV message copy | 100 | 124 | 363 | 508 | Release harness (49.4 MiB / 100 frames) |
| Delivery total | 100 | 309 | 829 | 1,416 | Release harness (100/100 delivered, 0 drops) |
| GPU Media-node upload | 12 | 58,000 | 89,000 | 186,000 | Packaged release `NODE_TIMING` |
| GPU execute (full pipeline) | 16 | 71,000 | 138,000 | 266,000 | Packaged release `PIPELINE_TIMING` |
| Decoder prime (reposition) | 12 | ≈330,000 | ≈1,000,000 | 2,504,141 | Packaged release `prime_us` |
| Live tick interval | 35 | 302 ms | 1,414 ms | 3,525 ms | Packaged release `[TICK]` (target 40 ms) |

**Not measurable:** release-profile request→physical-display presentation age (needs GUI/CDP); per-operation p50/p95 for import / initial still / each of 5 seek positions / scrub / resize (needs the packaged interactive matrix).

---

## F. Full pipeline breakdown

| Stage | Measurement | Honest conclusion |
|---|---|---|
| **A. Request creation / supersession** | Initial attach/revision/drag renders streamed frame #0 (540×960) successfully; one correct mid-render cancellation. | Request creation works; initial still path works. |
| **B. Decoder acquisition** | `Video (streaming): 3840x2160 @ 25.00fps, 43.8s` at startup; first still frame delivered; 12 subsequent re-primes at 6.5–40 s with `prime_us` 15 ms–2.5 s. | Acquisition is functional but each fresh 4K window costs 0.7–2.5 s (RC-2). Random-access fallback selected CUDA at ~37 s (no timing). |
| **C. Decoder throughput / buffering** | `hits=0`, `misses=1..202`, `restarts=0..13`, `last_miss=buffer-empty` (170) / `stream-not-covering` (32), `deferrals=0`, `recycled=0`, `windows=0..2`, one `silent_ms=752` stall. | Decoder **did not** produce a frame fast enough for playback; not inferable from buffer depth — directly measured as zero hits. RC-1. |
| **D. GPU composition** | Media node p50 58 ms / max 186 ms; Composite p50 4 ms; full execute p50 71 ms / max 266 ms; first-use compile 33.5 ms. | Compositor cheap; Media texture upload is a moderate contributing cost (CF-1). Instrumentation overhead not separable from these timings. |
| **E. Readback / native delivery** | Harness readback 0 µs; ORPV copy p50 124 µs; delivery p50 309 µs; 100/100 delivered, 0 drops, 49.4 MiB copied. | Native delivery is **not** a bottleneck. Render completion did equal successful delivery in the harness; in the packaged live path, completion never occurred (RC-1). |
| **F. Frontend processing / presentation** | Debug sessions: long-task clusters at resize/seek, ORPV `arrived` frozen at 8 for ~41 s and at 18 during the heaviest 720p cluster; 233 requests vs 23 completions. Release: no CDP, so no request→presentation age. | Frontend/rAF presentation proxy **not measurable in packaged release**; debug evidence only (CF-2). |
| **G. Resource telemetry** | `[TELEMETRY] resource sampler started (500 ms cadence)` confirmed in packaged shell; implementation verified separately (6 tests; live Windows capture saw per-core 308–437%, 451 GPU engine instances, engine classes 3D/VideoDecode/VideoProcessing/Copy, 9 per-core counters). **No report exported for the 4K workload.** | Sampler operates; CPU/GPU/RAM/child correlation to the measured workload is an **unclosed gap**, not a negative finding. VRAM DXGI query still returns 0 in test context. |

---

## G. Remaining unknowns (genuinely unavailable or unproven)

1. **Packaged interactive GUI matrix (primary residual gap).** Import-4K → add-to-timeline → initial frame → play → pause → resume → 5 fixed seek positions → ruler scrub → panel resize → repeat-after-resize → sustained session → historical-preview enter/exit → live recovery, with ≥5 repetitions and p50/p95/max per operation. **Why not autonomous:** GUI automation tooling is absent (no AutoHotkey, nircmd, xdotool or UIAutomation); CDP was probed twice in the packaged binary (`WEBVIEW2_ADDITIONAL_BROWSER_ARGS`, including a unique `--user-data-dir`) and no debugging endpoint was exposed; the gstack-browse skill can attach only to a Chromium instance with CDP, not to this WebView2. Even a config-level `additionalBrowserArgs` build would still face Tauri's native file-picker for import, which CDP cannot drive. Exact manual procedure: `docs/PREVIEW_PHASE_0_RELEASE_BASELINE.md §4`.
2. **Release request→presentation age / rAF proxy** — requires in-page trace via CDP; unavailable as above. Do not conflate render completion with physical presentation.
3. **Resource-telemetry export correlated to the 4K workload** — sampler ran, but export is a Tauri IPC command requiring GUI; no artifact exists.
4. **Hardware vs software decode at 4K (A/B)** — not measured; cannot be inferred from the 720p-derived policy.
5. **Per-stage decomposition of the 2.5 s prime** (process start / seek / first decode), and per-frame `fetch_us` for the packaged playback run.
6. **720p packaged comparison** — optional; only dev-profile 720p evidence exists.
7. **VRAM** — DXGI query returned 0 in the unit-test process context; requires in-app re-check.

---

## H. Repair priority ranking (evidence-based, not implemented)

1. **P1 — Stabilize the streaming decoder window across monotonic 4K playback.** Eliminate kill/respawn per reposition and keep a window covering the playhead; attribute every restart to a cause. This addresses RC-1 and would remove the 100% live-frame miss rate. (v13 Phases 1 + 3 territory; no implementation here.)
2. **P2 — Re-measure decode backend at 4K, then decide policy.** Measure NVDEC vs software specifically at 4K before any change; the current policy is explicitly based on 720p. Addresses RC-2. Do not pre-commit to "enable hardware decode."
3. **P3 — Reduce 4K Media-node texture upload cost (58 ms p50 / 186 ms max).** Evaluate within the v13 raster-quality constraints; do not unilaterally change raster policy. Addresses CF-1.
4. **P4 — Confirm and, if justified, repair frontend long-task clusters on resize/seek.** Requires packaged GUI confirmation first (CF-2).
5. **Explicitly out of scope:** decoder lifecycle rewrite, shared-texture interop changes, compositor pooling, queue submission strategy, React rewrite, proxy media, zero-copy, governor changes. Nothing in this diagnosis justifies them.

---

## I. v13 phase status

- **Phase 0 (release baseline + root-cause diagnosis):**
  - Production integration **verified**: `apps/editor-ui/scripts/build-tauri.mjs` runs a real Next.js production build, extracts prerendered `index.html`/`edit.html` + `_next/static` into `apps/editor-ui/out`, which Tauri loads via `frontendDist`. The `out` artifact exists; the packaged shell starts, initialises GPU, restores the 4K project and runs (no packaging blocker).
  - Release-profile native diagnosis: **COMPLETE** (RC-1, RC-2, CF-1, rejected hypotheses, baseline tables above).
  - Packaged interactive GUI matrix: **BLOCKED — human execution required** (§G.1). Not claimed as passed.
  - **Honest gate evaluation:** Phase 0 is **substantially complete at the release-native/integration level**; the gate is **not fully satisfied** because the interactive presentation matrix is genuinely unavailable autonomously. Per the completion directive §14, every unavailable GUI measurement has been isolated and explicitly documented rather than fabricated.
- **Phase 1 entry criteria:** **NOT SATISFIED.** No preview performance optimisation has been started; Phase 1 remains blocked until the packaged GUI matrix is executed and the final report is accepted by the user.

---

## J. Git and verification record

### Commits (all local, on `fix/preview-and-performance-issues`; no push/PR/merge)
| Commit | Content |
|---|---|
| `592b89cc` | Phase 0 system resource telemetry (CPU/GPU/RAM/child-process sampler) |
| `cd8a1a19` | Telemetry commit SHA documentation |
| `e534c4d31` | 4K dev-session capture (debug evidence) |
| `b206ebd50` | Raw dev-log provenance clarification |
| `5e6082713` | 720p dev-session capture (debug evidence) |
| *(this report + tracker/ledger updates — pending commit)* | Final diagnosis, packaged-release evidence, explicit GUI gap |

### New evidence artifacts (gitignored `docs/evidence/`, local only)
- `RELEASE_CDP_4K_2026-11-19.log` (336,852 bytes) / `.err` — packaged release PID 7256, `profile=release`, full 43 s 4K playback with the RC-1 counters.
- `RELEASE_CDP_PROBE_2026-11-19.log` — earlier packaged probe (startup/GPU warm frame).
- `AB4K_COLD_2026-11-19.out` / `.err` — release harness, 5 runs × 20 frames, exit 0.
- `DEV_2026-11-19_next-development_with-720p.log` — prior 720p debug capture.
- Canonical paths are embedded here so the record is reproducible without the ignored files.

### Verification
- Release harness `ab_4k_live_path`: **PASS** (1 passed, 0 failed, 1107 filtered out; exit 0). Built in `release` profile (3m02s first build).
- Full shell lib suite: **authoritative isolated run 1106 passed / 0 failed / 1 ignored / 1 filtered, EXIT=0, 46.81 s** (targeted telemetry 6 passed / 0 failed). The filtered test is the pre-existing load-sensitive `preview_pipeline::tests::waker_wakes_parked_waiter` (50 ms sleep + snapshot-before-notify race at `preview_pipeline/tests.rs:1739-1749` against an unbounded `waker.rs:67-72` wait); it passes 3/3 in isolation (0.05–0.06 s each). Two earlier runs are **void** and not counted: one stalled in that flake under load (`EXIT=-1`), and one produced 8 timing-test failures caused by the agent's own concurrent 4K playback + GPU-counter polling. Both are recorded in `PREVIEW_REPAIR_TEST_LEDGER.md`. No source changed at any point in this diagnosis.
- External resource capture during a second packaged run (PID 10476, 4K decode confirmed, 0 `media-not-ready` in its shorter ~12 s window): shell working set 133→175 MB, shell CPU 2.6→22.6 s cumulative, 2 ffmpeg children, available RAM ~950–1,600 MB; external `GPU Engine(*)` returned no instance for the shell PID and blocked ~23 s, so **external GPU utilisation is not established**. Artifacts: `docs/evidence/RELEASE_RESOURCE_EXTERNAL_2026-11-19.csv`, `RELEASE_RES_4K_2026-11-19.log`.
- Frontend `build:tauri` artifact exists at `apps/editor-ui/out`; packaged shell + MSI/NSIS bundles previously rebuilt successfully.
- No source, build-script or configuration file was changed by this diagnosis. No optimisation was implemented.

### Remaining acceptance requirement
Execute `docs/PREVIEW_PHASE_0_RELEASE_BASELINE.md §4` on the packaged release by an authorised human tester, then accept this report and decide Phase 1 entry.
