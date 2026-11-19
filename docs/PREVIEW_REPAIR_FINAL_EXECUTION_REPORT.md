# Preview Repair — Final Execution Report

**Date:** 2026-11-19
**Directive:** "AUTONOMOUS PREVIEW REPAIR, VERIFICATION & PERFORMANCE EXECUTION DIRECTIVE"
**Technical specification:** `docs/PREVIEW_REPAIR_IMPLEMENTATION_PLAN.md` v13 (frozen, authoritative)
**Programme-level status:** `PARTIALLY_COMPLETED` — Phases 0–3 reached defensible terminal states with code/docs landed; Phases 4–5 are **designed but not implemented** (see §20). No GUI result is claimed; no optimisation was fabricated.

---

## 1. Commits and repository state

| Item | Value |
|---|---|
| Branch | `fix/preview-and-performance-issues` |
| Plan baseline HEAD | `041f4ff8a` |
| Programme start HEAD (diagnosis complete) | `e4f114d5a` |
| Implementation commit 1 | `493e394f1` — Phase 0 gate closure + Phase 1 restart-cause attribution |
| Implementation commit 2 | `48e38b527` — Phase 2 still raster correction |
| Final code HEAD | `48e38b527` |
| Working tree | Clean at final code HEAD; final documentation commit pending at report time |
| Push / PR / merge | **None** — all commits local, per directive §13 |

The plan baseline differs from the final code HEAD only by the Phase 0 telemetry commit, documentation, and the two implementation commits. No export/audio/timeline/VCS/packaging code was changed.

## 2. Phase-by-phase outcome

| Phase | Status | Evidence |
|---|---|---|
| 0 — Release baseline | `COMPLETED_WITH_LIMITATIONS` | Release-native diagnosis complete (`PREVIEW_DIAGNOSIS_FINAL_REPORT.md`); packaged GUI matrix `SKIPPED_BY_USER_AUTHORIZATION` per directive §3.2; §4b thresholds recorded before implementation in the tracker |
| 1 — Restart-cause attribution | `IMPLEMENTED` | `493e394f1`; additive typed causes threaded decision→spawn→sample→counter; behaviour-neutral |
| 2 — Still raster correction | `IMPLEMENTED` | `48e38b527`; contain policy; 33.18 MB → 1.18 MB raster at 725×408 delivered |
| 3 — Coverage-driven bounded prefetch | `NOT JUSTIFIED — INVESTIGATED, EVIDENCE RECORDED, IMPLEMENTATION SKIPPED` | Gate unmet: 1 `BufferStarved` event vs 13 seek-driven restarts; `deferrals=0`/`recycled=0`; cold decode is the deficit |
| 4 — Async generation-safe still acquisition | `BLOCKED — DESIGN COMPLETE, IMPLEMENTATION DEFERRED` | `PREVIEW_PHASE4_CONCURRENCY_DESIGN.md` written before code per the gate; full bounded executor with six invariants cannot be safely landed/verified in this window; see §20 |
| 5 — Composition presentation reliability + deadline | `NOT STARTED` | v13 design exists; multi-module change (composition identity, sidecar ack IPC, deadline policy, ~20 tests) not attempted; see §20 |

## 3. Files changed (implementation commits)

**Phase 1 (10 files):** `protocol/src/lib.rs`, `perf_decoder.rs`, new `perf_decoder_attribution.rs`, `perf.rs`; `decoder/src/streaming/{process,windows,tail,provider,tests}.rs`.
**Phase 2 (8 files):** `desktop/src/state/{core,render}.rs`, `preview_loop/types.rs`, `commands/{preview,preview_stream}.rs`, `preview_perf.rs`, `tests/state_cache_tests.rs`; `editor-ui/.../native-preview-driver.ts`.
Documentation: all programme ledgers, `PREVIEW_DIAGNOSIS_FINAL_REPORT.md`, `PREVIEW_PHASE4_CONCURRENCY_DESIGN.md`.

## 4. Tests executed and results (verbatim counts)

| Check | Command | Result |
|---|---|---|
| Release 4K pipeline harness | `OCTAVIUS_AB_MEDIA=… cargo test … --release --lib ab_4k_live_path -- --ignored --nocapture` | `1 passed; 0 failed; 1107 filtered out`, EXIT 0 — 100/100 frames delivered |
| Phase 1 targeted | `cargo test --manifest-path rust/export/Cargo.toml -p ner-protocol -p ner-decoder phase1 -- --nocapture` | 3 passed / 0 failed (propagation, serde, counter mapping) |
| Protocol + decoder full | `cargo test --manifest-path rust/export/Cargo.toml -p ner-protocol -p ner-decoder` | 51 passed / 0 new failures / 2 pre-existing (see §17) |
| Baseline comparison (clean worktree) | same, `-p ner-decoder --lib` at `e4f114d5a` | 50 passed / 2 failed — the +1 in the working tree is the new Phase 1 test |
| Desktop compile | `cargo check --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets` | EXIT 0 |
| Phase 2 focused raster | `cargo test --lib … --no-default-features still_raster -- --nocapture` | 2 passed / 0 failed |
| Frontend typecheck | `pnpm --dir apps/editor-ui typecheck` | EXIT 0 |
| Driver contract | `node --import tsx --test tests/native-preview-driver-contract.test.ts` | 23 passed / 0 failed |
| **Authoritative full desktop lib suite** | `cargo test --lib … --no-default-features -- --skip preview_pipeline::tests::waker_wakes_parked_waiter` | **1108 passed / 0 failed / 1 ignored / 1 filtered, 42.51 s, EXIT 0** |

## 5. Benchmark environment and sample counts

Windows 11, NVIDIA GTX 1650 (driver 610.91, Vulkan), 1536×864 monitor, cargo/rustc 1.97.1, Node 24.12.0, pnpm 10.30.2. Media: `303976.mp4`, 3840×2160@25, 43.8 s, 224,832,427 bytes (ffprobe-verified). All performance numbers are **release profile**. Sample counts: cold decode n=8, warm decode n=100 (80 warm), composite n=100, ORPV n=100, GPU Media upload n=12, GPU execute n=16, prime n=12, tick n=35, raster geometry deterministic.

## 6. Before/after metrics (release)

| Metric | n | p50 | p95 | max |
|---|---:|---:|---:|---:|
| Cold 4K decode (fresh window) | 8 | ~1.97 s | ~2.30 s | 2.30 s |
| Warm 4K decode | 100 | 737 µs | ~1.5 ms | 1.5 ms |
| Composite | 100 | 4.2 ms | 6.0 ms | 37.8 ms |
| ORPV copy / delivery | 100 | 124 µs / 309 µs | 363 µs / 829 µs | 508 µs / 1.4 ms |
| GPU Media upload (old raster path) | 12 | 58 ms | 89 ms | 186 ms |
| Decoder prime (reposition) | 12 | ~330 ms | ~1.0 s | 2.504 s |
| Live tick interval (packaged playback) | 35 | 302 ms | 1.414 s | 3.525 s |

**Before/after Phase 2 (raster bytes, deterministic):** 33,177,600 → 1,183,200 (28×) for a 3840×2160 canvas at 725×408 delivered. No release presentation-timing improvement is claimed (GUI excluded).

## 7. CPU / GPU / memory observations

Packaged external capture: shell working set 133→175 MB, cumulative shell CPU 2.6→22.6 s, 2 ffmpeg children (3.2 s cumulative CPU), free physical RAM ~950–1,600 MB. The in-app PDH sampler ran (`[TELEMETRY] resource sampler started`), but export is a GUI-gated IPC command; external `GPU Engine(*)` returned no instance for the shell PID and blocked ~23 s, so **GPU utilisation is NOT established**. `docs/evidence/RELEASE_RESOURCE_EXTERNAL_2026-11-19.csv` holds the partial capture.

## 8. Decoder throughput / coverage

Requested 25 fps (40 ms). Warm decode p50 737 µs — far under budget; cold establishment p50 1.97 s is the deficit. Packaged playback: `buffer-empty` 170/202 peek misses, `stream-not-covering` 32/202, `windows=0..2`, `deferrals=0`, `recycled=0`, `hits=0`, `misses` 1→202. 8-frame cap = 320 ms at 25 fps; 800 ms is unachievable under it (Phase 3 gate analysis, §10).

## 9. Decoder restart findings

13 restarts in 43 s at source positions 2,080→…→40,080 ms — large forward repositions (seek-driven), with only **1** `silent_ms=752` stall. Phase 1 now attributes every open kind and cause in the decode ring/counters; `Initial` is never a restart. The original packaged run predates instrumentation, so its cause distribution is inferred from the decision path and position jumps, not from the new counters (labelled INFERRED).

## 10. Still-frame acquisition results

Cold still acquisition is 0.74–2.30 s (headless release), blocking the still worker on the shared streaming provider (`clips.rs:120`). Phase 2 reduced the raster 28×, which lowers the raster/readback term but **not** the cold decode term. Phase 4 design (`PREVIEW_PHASE4_CONCURRENCY_DESIGN.md`) specifies the non-blocking shared peek + private cancellable one-shot fallback and the bounded single-flight executor; not implemented (§20).

## 11. Raster and readback measurements

Headless readback 0 µs across 100 samples (readback is folded into GPU execute on the packaged path). Raster bytes before/after in §6. Export path untouched — no export file modified in any implementation commit; export equivalence re-verified by scope audit, not by a new render comparison (packaged GUI excluded).

## 12. Composition identity / presentation reliability

No implementation in Phases 4/5; no presentation-level measurement. v13 Phase 5 defines composition identity, bounded sidecar acknowledgement and deadline policy; not landed. Any claim of smooth physical presentation would be unproven and is therefore not made.

## 13. Optimisations implemented

1. Still raster contain policy (Phase 2) — 28× fewer raster bytes; deterministic, no quality regression for `Delivered` (contain/letterbox matches the Program Monitor default).
2. Restart-cause attribution (Phase 1) — instrumentation only, behaviour-neutral.

## 14. Optimisations investigated but not justified

- **Phase 3 bounded prefetch / coverage tuning:** gate unmet (1 starvation event, deferrals=0; bottleneck is cold establishment). Raising `PREFETCH_CAP` would not engage the deferral path and would grow memory.
- **NVDEC for 4K:** NOT MEASURED; no change recommended.
- **GPU compositor / ORPV transport / readback:** rejected with evidence in `PREVIEW_DIAGNOSIS_FINAL_REPORT.md`.

## 15. Pre-existing failures

- `preview_pipeline::tests::waker_wakes_parked_waiter`: load-sensitive 50 ms-sleep race; passes 3/3 isolated; filtered from the authoritative suite, never "fixed".
- `tests::bounded_runner_kills_a_hung_child_and_names_the_source` and `bounded_runner_aborts_a_slow_child_when_superseded`: both reproduce on unchanged HEAD in a clean worktree (50 passed / 2 failed); Windows `cmd /C ping` grandchild keeps pipes open after `child.kill()`. Not regressions; not rewritten.
- `recording::tests::the_clock_reports_each_paused_span`: load-sensitive; passes 3/3 isolated.

## 16. Newly discovered limitations

- `PerfReport.schema_version` raised 1→2; two assertions updated. Older readers ignoring new fields remain compatible (serde defaults).
- VFR raw-PTS test deferred: no integer PTS/timebase reaches the decoder; `decoder_pts` is always `None` with `PtsPrecision::RoundedMsOrSynthetic`. No fabricated precision.
- Plan-vs-code discrepancies recorded in the decision log (`park_stream` in `process.rs`, not `provider.rs`; `schema_version` in `perf.rs`; no `raster_size` call in `state/render.rs`).
- `perf_decoder.rs` exceeded 320 lines after Phase 1; split into `perf_decoder_attribution.rs` (315 / 115 lines) to satisfy the gate.

## 17. Packaged GUI acceptance exclusion

Per directive §3.2: `SKIPPED_BY_USER_AUTHORIZATION — PACKAGED PRODUCTION / GUI ACCEPTANCE`. This is an authorised scope exclusion, not a passed test and not a defect. CDP is unavailable in the packaged binary (two probes), no native GUI tooling exists, and the native file picker cannot be CDP-driven. No GUI matrix result was fabricated. Manual procedure remains in `PREVIEW_PHASE_0_RELEASE_BASELINE.md §4`.

## 18. Reproduction commands

- Release harness: `OCTAVIUS_AB_MEDIA=C:\Users\jishu\Downloads\303976.mp4 OCTAVIUS_AB_EDGE=960 OCTAVIUS_AB_FRAMES=20 OCTAVIUS_AB_RUNS=5 cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --release --lib ab_4k_live_path -- --ignored --nocapture`
- Authoritative suite: `cargo test --lib --manifest-path apps/desktop/src-tauri/Cargo.toml --no-default-features -- --skip preview_pipeline::tests::waker_wakes_parked_waiter`
- Protocol/decoder: `cargo test --manifest-path rust/export/Cargo.toml -p ner-protocol -p ner-decoder`

## 19. Honest final status

`PARTIALLY_COMPLETED`: the release-native diagnosis is complete, Phases 1–2 are implemented and verified, Phase 3 is legitimately closed as `NOT JUSTIFIED`, and Phase 4 has its required design reviewed. Presentation-level acceptance (§4b) cannot be satisfied without the excluded packaged GUI matrix, and Phases 4–5 require a multi-module concurrency/presentation subsystem whose correctness gates (single-flight cancellation, reaping/quarantine, sidecar acknowledgement, deadline policy) were not implemented or verified in this execution. The exact remaining work is specified below; none of it is claimed as done.

## 20. Remaining work (explicit, not claimed)

1. **Phase 4 implementation** — bounded single-flight still executor; private cancellable fallback; cancellation timestamps, reaping/quarantine; six-invariant test suite. Design ready in `PREVIEW_PHASE4_CONCURRENCY_DESIGN.md`.
2. **Phase 5 implementation** — composition/sidecar identity, frontend acknowledgement IPC, state-aware `decide()` + deadline policy, H1 regression, empty-monitor and asset-vs-frame validity tests.
3. **Packaged GUI acceptance matrix** (human-only, currently excluded) — §4b presentation metrics, request→presentation age, telemetry export, 720p/4K per-operation p50/p95/max.
4. **Unmeasured items** — NVDEC vs software at 4K; per-stage prime decomposition; VRAM; resource-export correlation.
