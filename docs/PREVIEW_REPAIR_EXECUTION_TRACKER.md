# Octavius Studio — Preview Repair Execution Tracker

**Authoritative specification:** `docs/PREVIEW_REPAIR_IMPLEMENTATION_PLAN.md` (v13, frozen).
**Programme directive:** autonomous preview repair execution (Phase 0 → 5 → final acceptance).
**Tracker created:** 2026-11-19.

## 1. Initial repository and baseline status (verified)

| Item | Verified value |
|---|---|
| Branch | `fix/preview-and-performance-issues` |
| HEAD at programme start | `f2ad82252672dddb592867194a57064d213466f5` (docs: v13 freeze) |
| Working tree | Clean (`git status --short` empty) |
| v13 plan | Present, 135,988 bytes, last write 2026-11-19 00:11:59 |
| Companion evidence | `PERFORMANCE_BASELINE_MEASURED_REPORT.md`, `RUNTIME_720P_PANEL_RESIZE_OBSERVATION.md`, `PACKAGING_BUILD_HANDOFF.md` all present |
| Release shell | `D:\octavius-tauri-target\release\octavius-tauri-shell.exe` — 95,193,600 bytes, 2026-11-18 20:20:18 |
| MSI / NSIS bundles | Present (548,835,608 / 464,623,343 bytes), 2026-11-18 |
| Rust | cargo 1.97.1, rustc 1.97.1 |
| Node / pnpm | v24.12.0 / 10.30.2 |
| GPU | NVIDIA GeForce GTX 1650, driver 610.91, 4096 MiB; Intel UHD Graphics secondary |
| WebView2 Runtime | 157.0.4341.60 |
| Display | 1536×864 (single monitor) |
| Active dev shell | No Tauri dev shell running; one orphan `node` process (PID 27752, started 2026-11-17) — not used for measurements |
| Source: 4K | `...\project-3aa464adfcda479c8b899\assets\d8f05b2076e5b29c.mp4` — 3840×2160, 25/1 fps, 43.8 s, 214.4 MB |
| Source: 720p | `...\project-3aa464adfcda479c8b899\assets\5c61224f6bbf4e83.mp4` — 720×1280, 30/1 fps, 30.5 s, 5.3 MB |
| Second 720p variant | `b98578cf3f00a2b2.mp4` — 720×1280, 30000/1001 fps, 9.1 s |
| Perf env gate | `OCTAVIUS_PREVIEW_PERF=1` (`protocol/src/perf.rs:626`, `preview_perf.rs:34`) |
| Static frontend dist | `apps/editor-ui/out` (configured `frontendDist` in `tauri.conf.json`) |

The recorded v13 baseline commit was `dc3a7de7c`; this was rechecked and is an ancestor of the actual HEAD. No source (application) commits exist after the release build — all subsequent commits are documentation only — so the packaged release binary still represents the current application source.

## 2. Phase status

| Phase | Status | Gate | Notes |
|---|---|---|---|
| Phase 0 — Release baseline | **RELEASE-NATIVE DIAGNOSIS COMPLETE / GUI MATRIX BLOCKED** | Must complete before Phase 1 | Production integration verified (`build-tauri.mjs` Next.js production build → `out`); packaged-release 4K playback reproduced (202 media-not-ready, hits=0, misses 1→202, restarts 0→13, 34 held-underrun, prime 15 ms–2.5 s); release harness cold decode 0.74–2.30 s (n=8) vs warm 737 µs; `PREVIEW_DIAGNOSIS_FINAL_REPORT.md` written. Interactive presentation matrix still requires human execution |
| Phase 1 — Restart attribution | NOT STARTED | Phase 0 gate | Instrumentation only |
| Phase 2 — Still raster correction | NOT STARTED | Phase 0 gate + Phase 1 | Highest-confidence fix |
| Phase 3 — Buffered prefetch | NOT STARTED | Evidence-gated | May close as `NOT JUSTIFIED` |
| Phase 4 — Async still acquisition | NOT STARTED | Concurrency design gate | May close as `NOT JUSTIFIED` |
| Phase 5 — Presentation reliability | NOT STARTED | Phases 0–4 completed | Composition identity + deadline policy |
| Final acceptance | NOT STARTED | All phases closed | Packaged 720p/4K matrix + independent audit |

## 3. Commit ledger

- `592b89ccb5c76a13288b7a0b4abfb45f98ccf757` — Phase 0 resource telemetry (instrumentation only). Files: `apps/desktop/src-tauri/src/resource_telemetry.rs`, `resource_telemetry_platform.rs`, `resource_telemetry_pdh.rs`, `lib.rs`, `app.rs`, `commands/system.rs`; docs: Phase 0 baseline, test ledger, decision log, benchmark history, this tracker. Verification: 6 targeted tests, 1107 shell lib tests (0 failed, 1 ignored), release build, release smoke. No preview behaviour change.
- `cd8a1a19e` — telemetry SHA doc; `e534c4d31` / `b206ebd50` / `5e6082713` — dev-session evidence (4K, raw-log provenance, 720p). Documentation only.
- *(pending)* — `docs/PREVIEW_DIAGNOSIS_FINAL_REPORT.md` plus tracker/decision-log/ledger/benchmark-history updates. Final diagnosis with packaged-release evidence; no source change, no optimisation.

## 3a. Diagnostic evidence obtained (2026-11-19, release profile)

| Artifact | Content |
|---|---|
| `docs/evidence/RELEASE_CDP_4K_2026-11-19.log` (336,852 B) | Packaged release PID 7256 `profile=release`, 43 s 4K playback: 202 `media-not-ready`, `hits=0`, `misses` 1→202, `restarts` 0→13, `deferrals=0`, `recycled=0`, `last_miss` buffer-empty×170 / stream-not-covering×32, one `silent_ms=752` stall, 34 `held-underrun` ticks (`render_us=0`), 12 `prime_us` 15 ms–2.504 s, GPU Media node p50 58 ms, `pause-at-end` at 43,800 ms |
| `docs/evidence/AB4K_COLD_2026-11-19.out/.err` | `ab_4k_live_path` release harness, 5 runs × 20 frames, exit 0: cold decode 1.8–2.0 s/frame (≈5 frames), warm p50 737 µs, composite p50 4.2 ms, ORPV copy p50 124 µs, 100/100 delivered |
| Fresh-process cold samples | 5 independent `OCTAVIUS_AB_FRAMES=1` samples: decode 1,974,919 / 849,278 / 734,984 / 2,297,961 / 2,133,033 µs (n=5 p50 1.97 s, p95/max 2.30 s; combined n=8) |
| `docs/evidence/RELEASE_CDP_PROBE_2026-11-19.log` | Earlier packaged probe (GPU warm frame, first-use compile 33.5 ms) |

**Confirmed root causes:** (1) decoder window coverage failure → continuous live misses + 13 kill/respawn restarts; (2) cold 4K seek/spawn/decode 0.74–2.5 s invalidating the 720p-derived software-decode policy. **Contributing:** 4K GPU Media upload 58 ms p50. **Rejected:** compositor, ORPV transport, readback, decoder errors, capacity deferral, supersession. Full classification in `PREVIEW_DIAGNOSIS_FINAL_REPORT.md`.

## 4. Known constraints carried into execution

- Manual GUI interaction is **not authorized** for automation (no Playwright, no prohibited GUI automation). If the packaged GUI matrix cannot be executed autonomously, the exact manual procedure will be prepared and the unperformed operations recorded as awaiting human execution — never reported as passed.
- All Git commits remain local. No push, PR or merge.
- Phase 0 telemetry is instrumentation-only; no preview behaviour changes before the baseline is complete.

## 5. Final verification status (2026-11-19)

- **Authoritative full shell lib suite (isolated):** `1106 passed; 0 failed; 1 ignored; 1 filtered out; finished in 46.81s`, EXIT=0. The filtered test is the pre-existing load-sensitive `waker_wakes_parked_waiter` (passes 3/3 alone).
- Two earlier runs were **void** and are not counted: V1 stalled in that flaky test under load; V2 produced 8 timing-test failures caused by the agent's own concurrent 4K playback + GPU-counter polling. Both are recorded in `PREVIEW_REPAIR_TEST_LEDGER.md`.
- Release harness `ab_4k_live_path`: PASS (1 passed / 0 failed / 1107 filtered, exit 0).
- Final report: `docs/PREVIEW_DIAGNOSIS_FINAL_REPORT.md`. No source changed; no optimisation; Phase 1 blocked pending the packaged interactive GUI matrix.

## 6. Phase 0 gate closure under the execution directive (2026-11-19)

The newer "AUTONOMOUS PREVIEW REPAIR, VERIFICATION & PERFORMANCE EXECUTION DIRECTIVE" explicitly authorises implementation of the remaining phases and removes the packaged-GUI blocker. Per that directive §3.2:

- **Packaged production / GUI acceptance matrix:** `SKIPPED_BY_USER_AUTHORIZATION — PACKAGED PRODUCTION / GUI ACCEPTANCE`. This is an authorised scope exclusion, not a passed test and not a defect. No GUI result is claimed.
- **Phase 0 status:** `COMPLETED_WITH_LIMITATIONS` — release-native baseline and system-resource sampler captured and verified; packaged GUI matrix excluded by authorisation. Gate satisfied for implementation to proceed.
- **Baseline HEAD reverified immediately before first implementation commit:** `e4f114d5a89ae03935ff2bdfd815857365b49276`, branch `fix/preview-and-performance-issues`, clean tree. Plan baseline `041f4ff8a` differs only by the Phase 0 telemetry commit (`592b89ccb`) plus documentation commits; no preview-behaviour change.

### §4b success thresholds derived from the measured release baseline (recorded BEFORE implementation)

Provisional numeric targets derived from the recorded 4K release baseline (`PREVIEW_DIAGNOSIS_FINAL_REPORT.md`, `PREVIEW_REPAIR_BENCHMARK_HISTORY.md`). All are release-profile, cold/warm separated, and must be re-stated with sample counts at acceptance. Per-mode and per-workload; hardware ceiling respected, not silently relaxed.

| Metric | Measured baseline (4K release) | Approved provisional target | Applies to |
|---|---|---|---|
| Inter-presentation interval p95 | 302 ms p50 / 1,414 ms p95 (target T = 40 ms @25 fps) | p95 <= 40 ms where hardware sustains it; otherwise report measured ceiling explicitly vs 40 ms | Phase 5 |
| Time to first valid preview frame | cold decode p50 ~1.97 s, max 2.30 s (n=8); warm p50 737 us | cold <= measured warm-bound + bounded spawn; target set from achievable 0.74-2.30 s distribution, not invented | Phase 4 |
| Playback recovery after seek / longest presentation gap | packaged re-prime 15 ms-2.504 s (median ~330 ms, n=12) | bounded, no unexplained starvation; every restart has a recorded cause | Phases 1, 3, 5 |
| Decoder restarts + causes | 13 restarts in 43 s, cause previously unrecorded | every restart attributed; Initial never counted as restart; no unbounded growth | Phase 1 |
| Late/dropped/starvation counts | hits=0, misses 1->202, 34 held-underrun, deferrals=0 | no unexplained starvation; counters distinct (§4a) | Phases 3, 5 |
| Audio/video drift | existing 20 ms audio-master threshold | <= 20 ms; audio never re-seeked | Phase 5 |
| 4K GPU Media upload (contributing factor) | p50 58 ms, max 186 ms | unchanged or improved; no raster-quality regression | Phase 2 |
| Still raster bytes | 3840x2160 still ~33.18 MB at ~725x408 delivered | raster <= delivered geometry (contain), ~1.18 MB at 725x408; export unchanged | Phase 2 |

These thresholds are provisional until the packaged GUI matrix (excluded) can confirm presentation-level numbers; native release measurements are the authority in its absence.

## 7. Phase outcomes so far

| Phase | Status | Commit |
|---|---|---|
| Phase 0 — baseline | `COMPLETED_WITH_LIMITATIONS` (packaged GUI `SKIPPED_BY_USER_AUTHORIZATION`) | e4f114d5a (+ gate docs in 493e394f1) |
| Phase 1 — restart attribution | `IMPLEMENTED` | 493e394f1 |
| Phase 2 — still raster correction | `IMPLEMENTED` | (pending commit) |
| Phase 3 — coverage-driven prefetch | pending decision | — |
| Phase 4 — async still acquisition | pending design/decision | — |
| Phase 5 — presentation reliability | pending | — |

## 8. Phase 3 outcome

| Phase | Status | Commit |
|---|---|---|
| Phase 3 — coverage-driven prefetch | `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` (gate unmet: 1 BufferStarved event vs 13 seek-driven restarts; deferrals=0; cold decode is the deficit) | n/a (docs in next commit) |

## 9. Final programme status (2026-11-19)

| Phase | Terminal status | Commit / document |
|---|---|---|
| Phase 0 | `COMPLETED_WITH_LIMITATIONS` | e4f114d5a + gate docs in 493e394f1 |
| Phase 1 | `IMPLEMENTED` | 493e394f1 |
| Phase 2 | `IMPLEMENTED` | 48e38b527 |
| Phase 3 | `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` | decision log |
| Phase 4 | `BLOCKED — DESIGN COMPLETE, IMPLEMENTATION DEFERRED` | docs/PREVIEW_PHASE4_CONCURRENCY_DESIGN.md |
| Phase 5 | `NOT STARTED` | v13 design only |

**Programme-level status:** `PARTIALLY_COMPLETED`. Final report: `docs/PREVIEW_REPAIR_FINAL_EXECUTION_REPORT.md`. Authoritative suite at final code HEAD `48e38b527`: 1108 passed / 0 failed / 1 ignored / 1 filtered, 42.51 s, EXIT=0. Packaged GUI acceptance `SKIPPED_BY_USER_AUTHORIZATION`. No push/PR/merge.
