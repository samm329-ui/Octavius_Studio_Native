# OCTAVIUS OAMR — Qualification Readiness Gate

**Final decision:** `DESIGN APPROVED WITH EXPLICIT LIMITATIONS`

**Scope of this decision:** the **qualification design specification** (eight reconciled documents + this reconciliation deliverable set) is internally consistent, source-grounded, and executable in principle. This decision **does not** approve broad harness implementation, benchmark execution, fixture generation, or the manual editor qualification session. Those remain gated on the explicit limitations and actions below.

**Date:** 2026-12-24 · **Branch / HEAD:** `production-readiness` / `fad4551e5512343311dc182cf80d8d4dfaf72354`
**Deliverables created here:**
1. `OCTAVIUS_QUALIFICATION_DESIGN_RECONCILIATION.md`
2. `OCTAVIUS_TEST_TO_INSTRUMENTATION_TRACEABILITY.md`
3. `OCTAVIUS_QUALIFICATION_READINESS_GATE.md` (this file)

---

## 1. Why `DESIGN APPROVED WITH EXPLICIT LIMITATIONS` (and not the other two options)

- **Not `DESIGN NOT APPROVED`:** all eight expected documents were recovered and independently read (including architecture and subsystem measurement matrix); the target-directory policy, Cargo job limits, PF-1..PF-4 RAM thresholds, disk formula, FFmpeg 9.0.2 pinning, fresh-build provenance, debug-vs-release separation, canonical status/verdict vocabulary, 12-field scenario gate, stop-on-failure DAG, `TC-LNG-01` duration ambiguity, dedicated `TC-LNG-04` four-hour scenario, and rational-frame-rate fixture timing are now reconciled into one coherent specification. Every one of the 39 original test cases (plus `TC-LNG-04`) has a defined real measurement source, boundary, oracle, prerequisite or explicit `UNAVAILABLE` classification.
- **Not `DESIGN APPROVED FOR IMPLEMENTATION`:** implementation-blocking prerequisites remain — host RAM fails every preflight tier, several required harness/instrumentation items are not yet implemented or runtime-verified (B2-9, P0-2, P1-5, N-01/N-05/N-07/N-08/N-10/N-11), the shell MDS bridge has never been executed at runtime, fixture packs do not exist, T4 product targets are unapproved, physical presentation/GPU completion/physical A/V chain are unmeasurable on this hardware, and no owner approval for the multi-hour soak schedule has been recorded.

---

## 2. Unresolved issues table (severity, evidence, required action)

| # | Severity | Issue | Evidence | Required action | Blocks |
|---|---|---|---|---|---|
| U-01 | **Critical** | Host Free RAM fails every preflight tier; expensive builds/benchmarks cannot start | Live recheck 2026-12-24: **1.05 GiB** Free RAM of 7.84 GiB (earlier 0.76/0.80 GiB); D: free 55.66 GiB; PF-1 requires ≥2.5 GiB, PF-2/4 ≥3.0 GiB, PF-3 ≥3.5 GiB | Operator closes background applications until Free RAM ≥3.0 GiB (≥3.5 GiB for heavy links/4K/12-stream), commit ≤88% (PF-4 <70%); orchestrator rechecks and records `aborted_preflight`/`BLOCKED_ENVIRONMENT` otherwise | **All builds and runs** |
| U-02 | **Critical** | `decode_stress` B2-9 additive flags not implemented → warm-excluded steady-state p95, per-seek simultaneous barrier, `--media-list` cross-stream isolation and `seek_pts_error_ms` percentiles are `unavailable` | `decode_stress.rs:451,481` single `PathBuf`; `:598,607` `i=0` in `seq_us`; `:622` once-only barrier; `:906` only `max_abs_seek_delta_ms` | Implement opt-in `--warmup-frames`, `--seek-barrier-per-seek`, `--media-list`, `--export-raw-samples` with stock default behaviour byte-identical; rebuild fresh with recorded SHA. Until then report those metrics `unavailable`/`cold_frame_inclusive` | `TC-DEC-01`, `TC-DEC-02` full claims |
| U-03 | **Critical** | External qualification orchestrator (N-01), fixture generator/validator (N-02), Win32 Job Object/sampler, run ledger and comparability engine do not exist | Gap §3 N-01/N-02; `tools/qual-orchestrator/` not present on disk | Implement WP-A/B/C (zero existing production files touched), pass N-01 self-tests on synthetic data before Stage -1 | **All stages** |
| U-04 | **High** | `FrameTimings` destructive consumption (`take_frame_timings` at `ring.rs:636`) and 256-slot wrap block product `PreviewRing` residency and `delivery_take → ipc_send` intervals | `ring.rs:636`; `protocol/src/perf.rs` `FRAME_TIMING_SLOTS = 256`; Trustworthiness §4 | Implement `P1-5` non-consuming export inside the existing ring consumer; never call `take_frame_timings` externally. Until then those cross-stage intervals are `unavailable` (use `FrameSample` `queue_us`/`delivery` + `presentation-trace` instead) | `TC-RND-03`, `TC-DEC-04`, `TC-RND-04` extra intervals |
| U-05 | **High** | MDS shell bridge is compile-verified only (never executed at runtime due to LLVM OOM); D1/D3/D4/D5/D6/D9/D13 defects remain | `OCTAVIUS_MDS_FINAL_AUDIT.md` §2.5/§4; verdict **READY WITH DOCUMENTED LIMITATIONS** | Run Gate G-0.2 smoke in real app before any MDS quantitative L5 claim; apply conditional D1/D3/D4-fields/D5 fixes or enforce the Trustworthiness §3 field gate (blocked/renamed fields) and use native `preview_perf` + `__octaviusPresentationTrace` + N-01 as primary L5 telemetry | MDS-dependent L5 arms, `TC-LNG-02` Arm L |
| U-06 | **High** | `P0-2` decode-sample ring wrap verification not yet wired (`DecodeRing` capacity 1024, ~2.8 s wrap at 12 streams × 30 fps) | `perf_decoder.rs:18,195`; Gap P0-2; Trustworthiness §1 forbidden claim #7 | Add `decode_samples_observed` to `PerfReport` from `DecodeRing::written()` (or prove bound mathematically per short segment); enforce `octavius_preview_perf_export` → `reset` drain and counter-delta completeness check | `TC-DEC-04`, all multi-stream L5 decode arms |
| U-07 | **High** | Physical display presentation and GPU completion are unobservable on WebView2 WebGPU | `presentation-trace.ts:12,52,133` `gpu_complete_us = 0`; `render.rs:1677` `presented = true` on ring publish; no DXGI/ETW present feedback | **Retain `UNAVAILABLE` explicitly** — do not weaken the requirement, substitute rAF proxy or hardcoded flag, or claim presented FPS. Optional future wgpu `TIMESTAMP_QUERY` probe in `qual_render_loop` may resolve GPU fence timing; physical scanout needs external capture/hardware | `TC-RND-01`, `TC-RND-02`, `TC-RND-04`, all presentation claims |
| U-08 | **High** | Numeric A/V sync threshold and other T4 product goals are unapproved (`approved_targets.json` values all `null`) | Doc 7 §5.1 Class T4; `TC-AUD-02` (`REQUIRES_OWNER_APPROVAL`); `PERF-006` cliff ratio; `PERF-007` threshold enforcement; soak MB/hour budget | Owner supplies approved values in `docs/qualification/approved_targets.json` (`status = APPROVED`, non-null `value`, `approved_by`); otherwise Axis 2 reports `TARGET_NOT_DEFINED`/`BUDGET_REFERENCE_ONLY` and measured distributions only | Axis 2 pass/fail on T4 items |
| U-09 | **High** | Physical acoustic/HDMI A/V chain requires external loopback/photodiode hardware; no audio endpoint verification yet | Gap §6; Trustworthiness §1 forbidden claim #5 | Software N-08 paired sampler reports `digital_pipeline_offset_ms`; physical chain stays `unavailable`; Stage -1 read-only audio endpoint check; absence ⇒ `UNVERIFIED`, never PASS with 0 underruns | `TC-AUD-02` physical claim, `TC-AUD-01` L5 arm |
| U-10 | **High** | `PERF-005` pending: pre-fix 1-ULP `f64` drift on snapshot undo/redo; `float_roundtrip` not enabled | `FOUR_HOUR_COMPOSITION_ROOT_CAUSE_REPORT.md:34`; `PERFORMANCE_ROOT_CAUSE_REGISTER.md`; ExecSeq Gate S2 | Measure truthfully as `failed_correctness` on strict 0-ULP contract with `pass_for_decode_and_render` vs `pass_for_state_integrity` split; **do not implement pending PERF fixes as part of qualification**; Stage 8B/9 state-integrity soaks require fix or written owner waiver | `TC-HIS-01/02`, `TC-LNG-01/04`, `IW-01` state-integrity pass |
| U-11 | **High** | Remaining Bucket 3/4 instrumentation not implemented (`history_matrix_bench` B2-4, `qual_render_loop` N-05, `qual_export_project` N-11, N-06/N-07/N-09/N-10, optional `qual_counters`, B2-9, P0-1..P0-6, P1-1..P1-6) | Gap §2/§3/§4; Traceability §3 readiness column | Implement only after owner approves the first tranche (WP-A/B/C + minimal headless drivers) under `-j 1` and PF gates; never merge unproven binaries into `M0_current` | Most `PREREQ` TCs |
| U-12 | **Medium** | `M0_current` is `TBD-M0`; all historical `H-1..H-6` numbers are partial-context references, not acceptance thresholds | Doc 7 §4.1/§4.2/§8.4; Architecture §3.4.4 | Run Stage 1 under fresh provenance-matched builds, N≥5 process repeats, drift screen, owner review/acceptance; debug arms separate from release | All Axis 3 regression verdicts |
| U-13 | **Medium** | Fixture packs and `FX-PROJ-2640-4H-STRUCTURE` bound-media project do not exist; stock `project-4h-v3.json` has `nativePath: null` on all 16 `mediaAssets` | `FOUR_HOUR_COMPOSITION_ROOT_CAUSE_REPORT.md:19`; Fixture §3.5/§4.3 | Generate minimum pack with full-path pinned FFmpeg 9.0.2 (<12 GiB, `-threads 4`), run 8-point `FIXTURE_VALIDATION`, bind all 16 media assets with `source_end_ms <= asset_duration_ms`, deserialize into `octavius_core::model::Project` for schema proof | All fixture-dependent TCs; `TC-LNG-01/04` |
| U-14 | **Medium** | `TC-LNG-04` full 432,000-frame 4-hour export cannot be a default wall-clock acceptance run on this host | `OAMR_PRODUCTION_QUALIFICATION.md:20`; `FOUR_HOUR_COMPOSITION_ROOT_CAUSE_REPORT.md:42` (~4.85 h video render alone + 2× audio pre-pass) | Execute 60 s / 1,800-frame excerpt(s) with exact `ffprobe -count_frames`; mark full 4 h export `DEFERRED_OWNER_SCHEDULED` with exact frame estimate; never extrapolate into pass/fail | `TC-LNG-04` dimension 4 |
| U-15 | **Medium** | `TC-LNG-02` requires a human operator for ~60–90 min (or 4 h extended); no unattended automation permitted | Catalog `TC-LNG-02`; Gap §5; ExecSeq Stage 8B | Schedule operator-assisted session with Arm L (MDS) and Arm M (MDS-off) separated; AC power + keep-awake + heartbeat ≤10 s; do not start until Stages 0–8 gates pass | `TC-LNG-02`, full campaign completion |
| U-16 | **Medium** | Owner review decisions requested in Gap §9 items 1–5 (first tranche scope, MDS role, DevTools manual vs automated, PERF fix deferral, hardware/L5 scope) have no recorded approval | Gap §9 | Obtain explicit owner decisions before authorizing WP-D1/WP-G or any MDS-heavy L5 telemetry; **default recommendation** = WP-A/B/C + minimal headless drivers first, native L5 telemetry, no PERF fixes | Broad implementation authorization |
| U-17 | **Low** | `OAMR_PERFORMANCE_BASELINE.md` (named in brief) and literal "MASTER ARCHITECTURE IMPLEMENTATION SPECIFICATION" file do not exist | Filesystem and full-content search; `PRE_IMPLEMENTATION_CONTEXT_REVIEW.md:13`; `OCTAVIUS_QUALIFICATION_ARCHITECTURE.md` §2 row 1 | Use disclosed authoritative equivalents (`PERFORMANCE_MEASUREMENT_BASELINE.md`, `OAMR_IMPLEMENTATION_PLAN.md` + `docs/Memory Management/details.md`); no action required unless owner supplies literal documents | None (disclosed equivalence) |
| U-18 | **Low** | `TC-FX-03` AI mask model weights presence unverified | Gap §6 hardware check 5; Catalog `TC-FX-03` | Stage -1 read-only local model path check (never auto-download); absent ⇒ `status = aborted_preflight`, `MODEL_WEIGHTS_UNAVAILABLE`, TC `UNVERIFIED` | `TC-FX-03` only |

---

## 3. Gates before implementation or execution authorization

1. **Preflight RAM/disk gate (U-01)** passes on the live host; otherwise any attempted build records `aborted_preflight`.
2. **Owner approval of first implementation tranche (U-16)** — recommended: WP-A/B/C + minimal headless drivers, zero existing production files touched, `-j 1`, dedicated campaign target dirs only.
3. **Stage -1 provenance and Stage 0 instrumentation/fixture gates** pass before any quantitative claim (`boundary_audit.json`, G-0.1/G-0.2/G-0.3, `FIXTURE_VALIDATION` `all_passed`, negative controls).
4. **Stage 1 `M0_current` accepted** (N≥5 process runs, drift screen, comparable `context_key`) before Axis 3 regression gating.
5. **T4 owner-approved targets (U-08)** supplied before any T4 numeric pass/fail; otherwise `TARGET_NOT_DEFINED`.
6. **Explicit limitations accepted** for unobservable boundaries (U-07, U-09) and deferred full 4 h export (U-14).
7. **Human operator scheduled** for L5/L6 manual sessions (U-15).

---

## 4. Explicit limitations retained in the design (never weakened)

- `gpu_complete_us` = **`UNAVAILABLE`** (0 sentinel); physical display presentation FPS = **`UNAVAILABLE`**; `canvas_raf_observed_us` is a rAF proxy only; `FrameSample.presented` is relabelled `published_to_ring`; export producer `gpu_execute_us` is relabelled `node_timer_sum_incl_readback_us`.
- Physical acoustic/HDMI A/V sync chain = **`UNAVAILABLE`** without external loopback/photodiode rig; only `digital_pipeline_offset_ms` is measurable in software.
- Warm-excluded decode p95, per-seek simultaneous barrier, cross-stream asset isolation, and exact `seek_pts_error_ms` distributions = **`UNAVAILABLE`** until B2-9 is implemented.
- Product `PreviewRing` residency / `FrameTimings` cross-stage intervals = **`UNAVAILABLE`** until P1-5 is implemented.
- Questioned MDS fields remain **blocked/renamed** per `OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md` §3; `Baseline` profile is never treated as MDS-off (D13).
- No invented performance thresholds: Axis 2 cites only T1 rational budgets, T2 code contracts, T3 register/plan entries (hard vs engineering expected distinguished), or T4 approved values; all T4 values are currently `null`/`REQUIRES_OWNER_APPROVAL`.
- **39 tests were not implemented, not executed; no fixtures generated; no benchmarks, builds or manual session started.**

---

## 5. Worktree and asset preservation attestation

| Protection | Verified state at end of reconciliation |
|---|---|
| Branch / HEAD | `production-readiness` / `fad4551e5512343311dc182cf80d8d4dfaf72354` — unchanged |
| Git operations | **No** `reset`, `clean`, `stash`, `checkout`, `add`, `commit`, `push` |
| Target dirs | `D:\octavius-tauri-target`, `D:\octavius-smoke-target` — preserved untouched; no `cargo clean` |
| Protected EO18-B files | `rust/engine/crates/octavius-core/src/transitions.rs`, `rust/export/crates/audio/src/rack/fft_filter.rs`, `rust/export/crates/evaluation/src/transition_eval.rs` — `git status --porcelain=v1` returned **no modifications** |
| Pending `PERF-004..010` fixes | **Not implemented**; measuring known defects is not authorization to fix them |
| Files changed here | Only documentation under `docs/qualification/`: targeted consistency edits to the eight existing documents + the three new reconciliation deliverables |

---

## 6. Verification summary for this reconciliation task

- Eight documents recovered and read in full (architecture and subsystem measurement matrix independently reviewed).
- MDS final audit (D1–D13) and OAMR governing/qualification/root-cause evidence read.
- Live source verification of `history.rs`, `decode_stress.rs`, `presentation-trace.ts`, `audio_session.rs`, `resource_pressure.rs`, `validate.rs`, `export_profile.rs`, `resolver.rs`, `messages.rs`, `cache.rs`, `.cargo/config.toml`, `ring.rs`, `commands/preview.rs` — all corrected citations grounded in observed lines.
- Live FFmpeg SHA-256 hashes, Free RAM (1.05 GiB), D: free space (55.66 GiB) and target-directory inventory verified.
- 17 specific cross-document contradictions/ambiguities resolved (R-01..R-17 in `OCTAVIUS_QUALIFICATION_DESIGN_RECONCILIATION.md` §3); 18 unresolved external prerequisites/approvals catalogued above.

**VERDICT: PASS** — for design reconciliation only. Implementation and execution authorization remain gated by §3.

**FINAL DECISION: `DESIGN APPROVED WITH EXPLICIT LIMITATIONS`**
