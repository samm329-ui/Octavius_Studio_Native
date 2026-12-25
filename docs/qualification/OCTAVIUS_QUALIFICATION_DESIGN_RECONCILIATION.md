# OCTAVIUS OAMR — Qualification Design Reconciliation

**Status:** Design reconciliation and implementation-readiness correction only. **No qualification harness was implemented, no benchmark or test was run, no fixture was generated, no expensive build was started, and no manual editor session was started.**
**Date:** 2026-12-24 · **Repository:** `D:\Octavius_Studio_Native` · **Branch:** `production-readiness` · **HEAD:** `fad4551e5512343311dc182cf80d8d4dfaf72354`
**Authority:** `OCTAVIUS_QUALIFICATION_ARCHITECTURE.md` §3.4 (canonical cross-document contract) and `docs/oamr-forensics-2026-12-23/OAMR_IMPLEMENTATION_PLAN.md` (OAMR governing equivalent of the master specification).

---

## 1. Document recovery and independent read verification

All **eight expected documents exist** in `docs/qualification/` (untracked on `production-readiness`; earlier report of two missing deliverables is resolved by direct filesystem inspection). Both previously unreviewed documents were read **in full**, independently of references in the other six:

| # | Document | Bytes | Read verification |
|---|---|---:|---|
| 1 | `OCTAVIUS_QUALIFICATION_ARCHITECTURE.md` | 51,026 | **Read in full (297 lines)** — §3.4 canonical contract is authoritative |
| 2 | `OCTAVIUS_SUBSYSTEM_MEASUREMENT_MATRIX.md` | 82,187 | **Read in full (284 lines)** — Part I 12 subsystems + Part II D.1–D.12 |
| 3 | `OCTAVIUS_QUALIFICATION_TEST_CATALOG.md` | 117,778 | Read in full; 39 original IDs verified, + `TC-LNG-04` added |
| 4 | `OCTAVIUS_TEST_FIXTURE_SPECIFICATION.md` | 46,267 | Read in full; rational-rate rules verified, generator text corrected |
| 5 | `OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md` | 53,116 | Read in full; MDS field-level gate and source traps authoritative |
| 6 | `OCTAVIUS_QUALIFICATION_EXECUTION_SEQUENCE.md` | 116,371 | Read in full; 12-field `ScenarioGateSpec` and DAG stop rules verified |
| 7 | `OCTAVIUS_REGRESSION_AND_ACCEPTANCE_CRITERIA.md` | 119,338 | Read in full; T1/T2/T3/T4 target provenance verified |
| 8 | `OCTAVIUS_QUALIFICATION_IMPLEMENTATION_GAP_REPORT.md` | 165,094 | Read in full; Buckets 1–6 and 39-TC crosswalk verified |

**Mandatory evidence located and read:**
- MDS final audit: `docs/mds/OCTAVIUS_MDS_FINAL_AUDIT.md` (D1–D13; verdict **READY WITH DOCUMENTED LIMITATIONS**).
- OAMR governing equivalents: `docs/oamr-forensics-2026-12-23/OAMR_IMPLEMENTATION_PLAN.md` (873 lines) and `docs/Memory Management/details.md`. **No file literally titled "MASTER ARCHITECTURE IMPLEMENTATION SPECIFICATION" exists** — this filename-equivalence resolution is disclosed, not invented.
- OAMR qualification and root-cause evidence: `docs/oamr-forensics-2026-12-23/{OAMR_PRODUCTION_QUALIFICATION,PERFORMANCE_MEASUREMENT_BASELINE,OAMR_TEST_EXECUTION_REPORT,PERFORMANCE_ROOT_CAUSE_REGISTER,FOUR_HOUR_COMPOSITION_ROOT_CAUSE_REPORT}.md`. Note the brief's `OAMR_PERFORMANCE_BASELINE.md` does not exist; the actual file is `PERFORMANCE_MEASUREMENT_BASELINE.md`.
- MDS sources: `rust/export/crates/mds/src/*`, `apps/desktop/src-tauri/src/mds.rs`, `commands/mds.rs`, `apps/editor-ui/src/features/editor/bridge/mds-client.ts`, `presentation-trace.ts`.
- Existing benchmark examples and core source files (see `OCTAVIUS_TEST_TO_INSTRUMENTATION_TRACEABILITY.md` for exact line-verified citations).

---

## 2. Authoritative canonical policy (one policy across all eight documents)

### 2.1 Target-directory and Cargo policy — `D:\octavius-qual-target` (resolved)

| Item | Canonical rule | Evidence |
|---|---|---|
| Campaign target dirs | `CARGO_TARGET_DIR=D:\octavius-qual-target\export` for `rust/export/Cargo.toml`; `...\engine` for `rust/engine/Cargo.toml`; `...\orch` for `tools/qual-orchestrator`. Always pass `--manifest-path`, never build from repo root. | Architecture §3.4.1; Catalog CP-COMMON(2); ExecSeq §3.3; Gap §9.8 (corrected) |
| Existing user caches | `D:\octavius-tauri-target` (`debug`, `tmp`, `.rustc_info.json`, `CACHEDIR.TAG`), `D:\octavius-smoke-target`, and repo-local `target/` are **preserved; never used for campaign benchmark binaries, never cleaned or deleted, inspected read-only at most**. | Direct directory inventory on D:; Architecture §3.4.1 |
| Reclamation | Only **campaign-owned** `D:\octavius-qual-target\{export,engine}\debug` may be reclaimed after `binary_manifest.json` (binary SHA-256 + `source_fingerprint` + profile) is archived; any rebuild produces a new recorded binary SHA and is never merged into an earlier binary set. Never global `cargo clean`. | Architecture §3.4.1; ExecSeq §3.1/§5 Stage 8B |
| Disk budget | Initial full release+debug two-workspace build preflight requires **≥ 45 GiB** free D:; **30 GiB** total campaign-target footprint cap; fixture pack **< 12 GiB**; per-run runtime floor `max(stage_floor_gib, planned_outputs_gib*1.2 + 10)` with `stage_floor_gib = 10` (general) / `15` (heavy export/L3). Child `TEMP`/`TMP` redirected to `<run_dir>\tmp` on D:. | Architecture §3.4.1; ExecSeq §3.1 (corrected; flat 40 GiB removed) |
| Cargo jobs | `-j 1` explicitly on every `cargo` invocation, `CARGO_BUILD_JOBS=1`, `[build] jobs = 1` in **`.cargo/config.toml`** (root `Cargo.toml` is empty, 0 lines). One `cargo` process at a time, never concurrent with timing runs. | `.cargo/config.toml:22–26` verified live; Architecture §2/§3.4.1 corrected; ExecSeq §3.3 corrected |

### 2.2 Preflight, guardrail and heartbeat policy

| Gate | Free RAM | Commit | Disk | Scope |
|---|---|---|---|---|
| PF-1 | ≥ **2.5 GiB** | ≤ 88% | `max(10 GiB, outputs*1.2 + 5)` | L1 microbenchmark |
| PF-2 | ≥ **3.0 GiB** | ≤ 88% | `max(10 GiB, outputs*1.2 + 5)` | L2 integration / normal crate build |
| PF-3 | ≥ **3.5 GiB** | ≤ 88% | floor 15 GiB | Heavy release/shell links, 1440p/4K, **every 12-stream / 12-provider cell** (`TC-DEC-01/02` N=12, `TC-THR-02` 12 sessions) |
| PF-4 | ≥ **3.0 GiB stable 5 min** | **< 70%** | `outputs*1.2 + 10 GiB` | L6 endurance / long export; upgrades to PF-3 if a 12-stream arm is present |

Live guardrail (all runs, 100 ms sampler): Free RAM < **0.8 GiB for 10 consecutive s** OR commit > **92% for 10 s** → graceful cancel, snapshot evidence, Job Object tree termination after **20 s** grace, `status = aborted_guardrail` (L6 reason `SOAK_ABORTED_MEMORY_GUARDRAIL`), never a product correctness pass/fail. Idle non-harness CPU < 15% over preceding 5 s, AC power required. Preflight failure → `status = aborted_preflight`, reason `BLOCKED_ENVIRONMENT`, metrics `unavailable`.

**Current live host state (read-only re-check during reconciliation):** Free physical RAM **1.05 GiB** of 7.84 GiB; D: free **55.66 GiB**; earlier audit values 0.76/0.80 GiB, commit 85.49%. **Every PF-1..PF-4 gate fails now** — no build or benchmark may start.

**Heartbeat (unified):** `heartbeat.json` atomic temp-file+rename mtime update **≤ 10 s everywhere** (L1–L6), fields `{seq, phase, progress_units, wall_elapsed_s, free_ram_mib, commit_percent, private_bytes}`; stale mtime > 60 s (L1/L2) or > 120 s (L3/export/L5/L6) → `sample_before_kill.json` + Job Object kill, `status = timeout`. Reconciled ExecSeq §5A vs §6 discrepancy.

### 2.3 FFmpeg / ffprobe pinning (identical across all four consumers)

| Slot | Path / SHA-256 | Verified live |
|---|---|---|
| Pinned `ffmpeg.exe` | `D:\Octavius_Studio_Native\rust\export\crates\decoder\ffmpeg-9.0.2-essentials_build\bin\ffmpeg.exe` — `3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec` | **YES** (Get-FileHash), equals `PINNED_FFMPEG_HASH` (`resolver.rs:26–27`) |
| Pinned `ffprobe.exe` | same directory — `f0d36ecbbdd3bcfac3efa078c96c7271c2e68b3810595552ac3b7f17e9a65c52` | **YES**, equals `PINNED_FFPROBE_HASH` (`resolver.rs:28–29`) |
| Ambient PATH 8.1.2 | `C:\ffmpeg\ffmpeg-8.1.2-essentials_build\bin\ffmpeg.exe` — `1326dde4c84ff1f96fe6b8916c5bed29e163e9b5dccf995f6f3db069d143ec5e` | **YES** — never used for campaign validation or bare-PATH callers |

Rules: engine `ner_decoder::find_ffmpeg()`/`find_ffprobe()` (`ffmpeg.rs:297–308` → `validated_runtime()` → `default_pinned_build()`, `resolver.rs:81–96`; `OCTAVIUS_FFMPEG` **not** read by top-level finder; `OnceLock` cached); fixture generator invokes full-path pinned 9.0.2 with `-threads 4`; benchmark child `PATH` prepends pinned 9.0.2 `bin` (verified with `where.exe ffmpeg`/`where.exe ffprobe` inside exact child env); independent validators use **only** full-path pinned 9.0.2 `ffprobe.exe`/`ffmpeg.exe`. Recorded separately in `context_key`: `engine_pinned_ffmpeg_sha256`, `engine_pinned_ffprobe_sha256`, `child_path_ffmpeg_sha256`, `historical_child_path_ffmpeg_sha256 = "unverified"`.

### 2.4 Provenance, profile separation, status and statistics

- **Fresh builds:** every benchmark/test executable is freshly built from recorded `source_fingerprint = sha256(git_head || tracked_diff_sha256 || untracked_source_manifest_sha256)` into campaign target dirs; `binary_sha256` recorded in `binary_manifest.json` and re-verified immediately before each run. Prebuilt unproven `.exe` files are quarantined to `QUARANTINED_REFERENCE`, never `M0_current`.
- **Debug vs release:** release = sole product-performance baseline (`M0_current`); debug = matched-profile historical reference arms (`H-2` project scale, `H-3` split delta vs snapshot, `H-4` 4h ops, `H-5` 1/4/8/12 decode). `cargo_profile` is mandatory in `context_key`; historical debug numbers are `HISTORICAL_REFERENCE_PARTIAL_CONTEXT`, never acceptance thresholds.
- **Canonical status enum:** `completed_valid`, `failed_correctness`, `failed_measurement_incomplete`, `failed_performance`, `aborted_preflight`, `timeout`, `aborted_crash`, `aborted_guardrail`, `harness_error`. Canonical run record filename: `run_manifest.json`.
- **Three independent verdict axes:** `correctness_verdict` (`PASS|FAIL|UNVERIFIED`), `measurement_completeness_verdict` (`COMPLETE|PARTIAL_CAPTURE|INVALID_TRACE|INCOMPLETE_REQUIRED|UNVERIFIED`), `performance_verdict` (`MEETS_TARGET|BELOW_TARGET|BUDGET_REFERENCE_ONLY|TARGET_NOT_DEFINED|REGRESSION_CONFIRMED|EQUIVALENT_WITHIN_NOISE_BAND|IMPROVEMENT_CONFIRMED|INCONCLUSIVE|NOT_COMPARABLE|UNVERIFIED`). No single merged PASS/FAIL; positive performance claims are mechanically suppressed unless Axis 1 = `PASS` and required Axis 2/measurement families = `COMPLETE`.
- **12-field `ScenarioGateSpec`:** `preconditions`, `environment_fingerprint`, `fixture_validation`, `warmup_and_measurement_windows`, `timeout_s`, `process_tree_cleanup`, `heartbeat`, `correctness_verdict`, `measurement_completeness_verdict`, `performance_verdict`, `evidence_output`, `exit_condition` (ExecSeq §5A). Runner refuses to launch a run with missing fields; `dag_continue_allowed = false` halts dependent branches after any correctness or required-measurement failure — no silent continuation, no automatic retry on correctness failure (timeout-only ≤1 retry with original quarantined).
- **Percentiles:** nearest-rank `ceil(p/100*n)-1`; `p50`/`p90`/`p95` only when `n >= 20` per run; `p99` reported at `n >= 20` with `low_n_tail_estimate: true` below `n = 100`, decision-grade only at `n >= 100`. Axis 3 compares per-run statistics `s_j` across `N >= 5` process runs via median + deterministic bootstrap CI + pairwise baseline self-noise band (Matrix D.4 line 351 corrected to this rule).

---

## 3. Contradiction resolution register (applied to the eight documents)

| ID | Severity | Location(s) | Contradiction / ambiguity | Resolution applied | Evidence |
|---|---|---|---|---|---|
| R-01 | Critical | Architecture §3.4.1 vs Gap §3 line 348 & §9.8; ExecSeq §3.1/§5 Stage 8B | Gap offered `D:\octavius-tauri-target` reuse choice and asked user to pick; ExecSeq demanded flat 40 GiB free at Stage 8B | **One policy:** dedicated `D:\octavius-qual-target\{export,engine,orch}`; existing target dirs preserved; disk via ≥45 GiB initial / 30 GiB cap / per-run formula. Gap §3/§9.8 and ExecSeq §3.1/Stage 8B corrected. | Directory inventory; Architecture §3.4.1 |
| R-02 | High | ExecSeq §3.3; Architecture §2 line 88 | Claimed root `Cargo.toml` held `[env]` GStreamer, `[build] jobs=1`, runner | Corrected to **`.cargo/config.toml`**; root `Cargo.toml` is empty (0 lines) | Live file inspection |
| R-03 | Critical | Gap B2-3 & §7 TC-HIS-01/02 vs P0-4, Matrix D.1, Catalog, Doc 7 D.1 | B2-3 said `History` push-kind counters are not public / `P0-4` getter needed; P0-4 says they already exist | **P0-4 resolved, zero new getter**: `snapshot_pushes()` `history.rs:875`, `delta_pushes()` `:880`, `bytes()` `:858` are public and used by `project_scale_bench.rs:782,836–837`. B2-3, Gap §7 and Doc 7 D.1 corrected. Optional `qual_counters` only for sub-kind/clone/serialize counts. | Live source grep |
| R-04 | Critical | Matrix Part I D6 & D.6; ExecSeq Stage 5; Gap §1.2/N-07/N-08/§5/§7; Doc 7 D.6; Catalog TC-AUD-01/02 | `consumed_output_frames`, `underrun_window_count` as public, `underruns` as discrete event count | Corrected to verified API: `StreamStats.underruns` = silence-filled audio frames (not events), `underrun_autopaused` non-destructive, `was_underrun_autopaused()` read-and-reset, `underrun_window_count` private, `clock_playhead_ms()`/`playhead_ms()`/`consumed_source_frames`, `inject_worker_delay_ns` `#[cfg(test)]`, `consumed_output_frames` does not exist | `audio_session.rs:382,1451–1530,2668–2682,3795,3894,4472,9119–9157` |
| R-05 | High | Matrix D.4 last line vs Architecture §3.4.7 & Doc 7 §5.2 | `p99` rule `n >= 20` vs decision-grade `n >= 100` | Matrix D.4 corrected to canonical rule (`low_n_tail_estimate` below `n = 100`, decision-grade `n >= 100`) | Architecture §3.4.7 |
| R-06 | High | Doc 7 §1 Axis 2 vs Architecture §3.4.6 & ExecSeq §5A field 10 | `MISSES_TARGET` / `REQUIRES_OWNER_APPROVAL` used as verdict tokens | Doc 7 corrected to canonical `performance_verdict` vocabulary; `REQUIRES_OWNER_APPROVAL` is T4 *target status* only | Architecture §3.4.6 |
| R-07 | High | Fixture §4.1 step 1 & §4.2 example vs §2 item 1 & §3.2 barcode rule | `drawbox`/`drawtext` barcode and `binary_bars+drawtext` manifest example contradict font-free Rust raw RGB pipe + CRC-8 | Corrected §4.1 and §4.2 example to `rust_rgb_pipe_crc8_v1`, `pts_truth_ticks`, `av_sync_events`; rational-rate example `FX-VID-2997-1080P` | Fixture §2/§3.2/§3.6 |
| R-08 | High | Catalog TC-LNG-01 preconditions vs CP-COMMON PF-4 | `≥3.5 GiB` blanket vs PF-4 `3.0 GiB stable 5 min, commit <70%` (+3.5 only for 12-stream arm) | Corrected to PF-4 with explicit PF-3 upgrade for 12-stream cells | Architecture §3.4.2 |
| R-09 | High | ExecSeq §5A heartbeat ≤10 s vs §6 table 15 s / ≤10–15 s | Two heartbeat cadences | Unified **≤10 s** `heartbeat.json` mtime everywhere with `commit_percent` field; §6 status line/flush note retained as additional L6 logging | ExecSeq §5A row 7 & §6 |
| R-10 | Medium | ExecSeq §6 rule 3 vs Architecture §3.4.5 | `run.json` / `crashed` aliases | Corrected to `run_manifest.json` / `status = aborted_crash` | Architecture §3.4.5 |
| R-11 | High | Catalog TC-DEC-01/02 legacy fixture IDs vs Fixture §3.6 alias registry | `FX-DEC-LONGGOP-720P30` used in new configs | Normalized to canonical `FX-VID-30-LONGGOP-720P`; B2-9 prerequisites for warm-excluded p95, per-seek barrier, `--media-list` and seek-delta percentiles made explicit in Catalog and Gap §7 | `decode_stress.rs:451,481,598,622,906`; Fixture §3.6 |
| R-12 | High | Catalog TC-RND-03 vs Gap N-06 | Catalog implied shell-free `PreviewRing`/`FrameStream` path in `ner-protocol` | Corrected: `PreviewRing`/`FrameStream` are shell types; shell-free arm covers `PerfRing`/`DecodeRing` only; product residency requires `P1-5` non-consuming `FrameTimings` export at `ring.rs:636` or L5 | `ring.rs:636`; Gap N-06 |
| R-13 | Medium | Catalog TC-FX-03 vs Architecture §3.4.5 | Non-canonical `skipped_prerequisite_unavailable` | Corrected to `status = aborted_preflight`, `reason = MODEL_WEIGHTS_UNAVAILABLE`, TC verdict `UNVERIFIED` | Architecture §3.4.5; ExecSeq §5A row 1 |
| R-14 | Medium | ExecSeq Stage 7 & Gap §7 TC-EXP-03 vs Trustworthiness §4.1.1 | Invented `ExportPreset` enum | Corrected to explicit `ExportSettings` field tuples (`protocol/src/messages.rs:113–145`) validated against real enums and `muxer/src/profiles.rs`; no `pub enum ExportPreset` exists | `messages.rs:113–145` |
| R-15 | Medium | Doc 7 D.7/D.9 vs T2 table | `MatteCache` "sheds 50% under Critical" vs code `byte_budget / 4` | T2 code contract = `effective_budget_for_tier(Critical) = byte_budget / 4` (`cache.rs:132`); `RCR:64` 50% shed is descriptive `engineering_expected_result` with stated starting-cache precondition | `mask-intel/src/cache.rs:120–141`; Doc 7 T2 table |
| R-16 | Medium | Catalog TC-MEM-02 (20) vs ExecSeq Stage 8B / Gap N-10 / Doc 7 D.9/D.12 (30) | 20 vs 30 measured cycles | Canonical **2 warm + 30 measured cycles** for `TC-MEM-02`; Catalog corrected | ExecSeq Stage 8B; Gap N-10; Doc 7 D.9/D.12 |
| R-17 | Medium | Gap N-11 vs Trustworthiness §4.1.1 | `ExportSummary` referenced | Corrected to `PipelineSummary` (`runtime/src/pipeline.rs:64–72`), not `octavius-playback::export_chain::ExportSummary` | `pipeline.rs:64–72` |

---

## 4. Specific domain-design resolutions (source-grounded)

### 4.1 History (`TC-HIS-01..04`)
- **No production semantics change.** Push kind via `(Δsnapshot_pushes(), Δdelta_pushes())` from existing public getters (`history.rs:875,880`) read outside timers; `(1,0)` = snapshot fallback, `(0,1)` = delta family. Fallback reason is `derived_from_command_type` cross-checked against `dispatch.rs`; **`History` stores no reason string**, so a specific reason is never fabricated. `param_diff` vs `clip_delta` sub-kind and `begin_batch` clone counts require optional feature-gated `qual_counters` (off by default) or test-only allocator counter; these metrics are `unavailable` without it.
- **Allocation/copy costs:** `history_entry_bytes` uses `History::bytes()` JSON-length accounting (`estimated` basis, not heap RSS); true allocation count needs test-thread allocator counter or `qual_counters`.
- **Undo/redo correctness:** full `Project` equality **and** `f64::to_bits()` comparison on every float leaf computed **outside timers** (`max_ulp_diff == 0` contractual). `serde_json` `float_roundtrip` is not enabled; pre-fix `PERF-005` 1-ULP drift is reported truthfully as `failed_correctness` on strict contract with `Gate S2.pass_for_decode_and_render` vs `pass_for_state_integrity` scope flags (ExecSeq Stage 2).

### 4.2 Decoder (`TC-DEC-01..04`)
- Stock `decode_stress --media` takes **one `PathBuf`** (`decode_stress.rs:451,481`) replicated across N streams; `for i in 0..cfg.frames` includes `i = 0` (`:598,607`); `Gate::arrive_and_wait(5s)` runs **once before** the seek loop (`:622`); summary exposes `max_abs_seek_delta_ms` (`:906`) but not `seek_delta_ms` distribution or raw arrays; `outcome = PASS` checks `errors == 0 && synthetic == 0 && pts_regressions == 0` (`:877`) only (not requested work count or barcode pixels).
- **Concurrency workload:** 300 fixed iterations/stream, cold-inclusive envelope; warm-excluded steady-state p95, per-seek simultaneous barrier, `--media-list` cross-stream asset isolation and seek-delta percentiles are **`unavailable` until B2-9** (additive opt-in flags on the example, default behaviour byte-identical). External 40-cell CRC-8 barcode oracle verifies frame identity on seeks; external Win32 PID/creation-time census verifies zero orphan `ffmpeg.exe`/`ffprobe.exe`.
- **Gate:** every 12-stream cell requires **PF-3 ≥ 3.5 GiB** evaluated at that exact cell; failing PF-2≥3.0 but passing below PF-3 → `aborted_preflight` (`RAM_BELOW_12STREAM_GATE`), never run.

### 4.3 Preview and GPU (`TC-RND-01..04`, `TC-DEC-04`)
Six boundaries are kept strictly distinct, with no substitution:

| # | Boundary | Direct source | Qualification label |
|---|---|---|---|
| 1 | Frame publication to ring | `FrameSample.presented` hardcoded `true` on ring publish (`render.rs:1677`); `publish_sequence` at `ring.rs:629,669` | `published_to_ring` (never `presented`) |
| 2 | Frontend receipt | `presentation-trace.ts` `receive_us`; `PerfReport.frames` | `frontend_receive_us` (`measured_direct`, browser clock) |
| 3 | Painting / upload enqueue | `presentation-trace.ts` `padding_us` (legacy name for upload enqueue sink), `enqueue_us`, `canvas_painted_fps` from `framesPresented` | CPU enqueue + canvas paint proxy, **not** GPU completion |
| 4 | GPU submission | `queue.submit` CPU return / `channel.send` acceptance (`frame_stream.rs` `send_us`); export `FrameSample.gpu_execute_us` is a **sum of CPU node timers including `readback_us`** (`renderer/src/pipeline.rs:1511–1528`) | `cpu_submit_us` / `node_timer_sum_incl_readback_us` |
| 5 | GPU completion | `presentation-trace.ts:12,52,133` `gpu_complete_us` always `0` sentinel | **`UNAVAILABLE`** (never 0 ms execution) |
| 6 | Physical display presentation | No DXGI/ETW present feedback, no vsync timestamp in WebView2 WebGPU | **`UNAVAILABLE`** — retained explicitly, never weakened or inferred from rAF |

`FrameTimings` (`FRAME_TIMING_SLOTS = 256`) is destructively consumed at `ring.rs:636` (`take_frame_timings`); harness must never call it externally. Cross-stage intervals require `P1-5` non-consuming export inside the existing consumer.

### 4.4 Colour and precision (`TC-COL-01..03`)
Supported `PixelFormat` contract (`color/src/frame.rs:49–64`): `Rgba8`, `Bgra8`, `Rgba16`, `Rgba16Float` (working format), `Rgba32Float` — **no planar NV12/P010 internal variant**. Synthetic masters cover 8/10-bit `yuv420p`, 4:2:2, 4:4:4, packed RGB/alpha, BT.601/709/2020, limited/full range, PQ/HLG (probed). Correctness uses actual decoded output pixel patch values against independent closed-form ITU-R formulas **and** pinned FFmpeg swscale reference at the exact frame index, never container metadata alone; deliberate wrong-matrix negative control must fail. Barcode alignment is asserted before PSNR. `canonical_source_bits()` gate verified from `decoder/src/types.rs`, not assumed.

### 4.5 Audio (`TC-AUD-01..03`)
Verified `AudioSession` API (§4 R-04). Click/flash pairs are matched to corresponding video timestamps using fixture `av_sync_events` with exact rational frame-grid flash `k_m = ceil(m*fps_num/fps_den)` and fixture quantization `flash_pts_ms(k_m) - m*1000` explicitly subtracted. Audio absence → `UNVERIFIED` (never PASS with 0 underruns); WASAPI loopback software arm yields `digital_pipeline_offset_ms`; physical acoustic/HDMI chain `unavailable` without calibrated loopback/photodiode hardware; numeric A/V sync threshold `REQUIRES_OWNER_APPROVAL` (T4).

### 4.6 Export (`TC-EXP-01..04`)
`export_profile` returns exit 0 even on `run_export_job` `Err` (`export_profile.rs:329,441`) and its final probe checks only `out-0.mp4` metadata (no `-count_frames`); production `validate_export_output` (`runtime/src/validate.rs`) is `pub(crate)`, skips frame-count check when `nb_frames` is `None`, allows ±1 frame, and compares one mid frame only when `expected_frame_rgba.is_some()`. Therefore external pinned 9.0.2 `ffprobe -count_frames` is mandatory: `nb_read_frames == expected_timeline_frames` **and** `== PipelineSummary.frame_count` (two-stage renderer-vs-muxer attribution), presentation-order decoded PTS strictly increasing (not packet DTS under B-frames), audio sample count + duration tolerance derived from `validate.rs` (`max(2*frame_ms, 2048/sample_rate)`), L/R Goertzel 440/554 Hz, silence gaps, and ≥20 evenly spaced CRC-8 barcode frame-identity checks.

### 4.7 Memory and long-session; rational fixture timing
- Growth slopes vs plateau, OAMR 14-category accounting vs OS private bytes, `Exempt`/`Registered` policy, `MatteCache` `B/4` Critical, moving-block bootstrap CI on autocorrelated soak series, MDS **off** for primary retention arms (D13). Exact durations resolved in §5.
- **Rational fixture timing** (Fixture §2 already compliant; §4.1/§4.2 corrected): audio clicks at exact integer `s_m = m*sample_rate`; paired flash frames `k_m = ceil(m*fps_num/fps_den)` in `u128`; exact integer timebase ticks (`1/30000` for 30000/1001 → `k*1001`, `1/24000` for 24000/1001 → `k*1001`, `1/15360` for 30/1 → `k*512`); VFR 1/120000 tick grid; **never `frame_index % 30` or float `i*(1000.0/fps)`**. Stock `decode_stress` float request schedule is explicitly labelled a driver request schedule, not fixture ground truth.

---

## 5. Long-session exact durations and dedicated four-hour scenario

### 5.1 `TC-LNG-01` ambiguity resolved

| Field | Exact value |
|---|---|
| `total_wall_s` (soak window) | **9000 s = 150 min = 2.5 h** |
| `warmup_wall_s` | **1800 s = 30 min** (2 warm cycles × 15 min; excluded from steady-state slope fit, reported as cache-warming curve) |
| `measured_wall_s` | **7200 s = 120 min = 2.0 h** (`duration_hours = 2` means **measured** steady-state hours, not total) |
| `cycles_warmup` / `cycles_measured` / `cycles_total` | **2 / 8 / 10** (15 min each) |
| `post_cleanup_idle_s` | **60 s** after the 9000 s window (outside measured duration; total run-bundle wall 9060 s + final save/reopen check) |

### 5.2 `TC-LNG-04` — dedicated four-hour cinematic-project qualification (new final acceptance ID)

Consistent with `OAMR_PRODUCTION_QUALIFICATION.md` and `FOUR_HOUR_COMPOSITION_ROOT_CAUSE_REPORT.md`; fixture `FX-PROJ-2640-4H-STRUCTURE` (all 16 `mediaAssets` bound to real files, `clip.source_end_ms <= media_duration_ms` verified).

| Dimension | Exact value | Notes |
|---|---|---|
| 1. Project timeline duration | **14,400,000 ms = 14,400 s = 4.000 h** = **432,000 frames @ 30/1** | Fixture property (2,640 clips, 16 tracks, 1,760 effects, 377 masks, 528 keyframes, 15 transitions), **not** wall-clock runtime |
| 2. Wall-clock playback duration | **Screening: 3 × 600 s = 1,800 s (30 min)** windows at start/middle/end; optional owner-scheduled `4h_continuous_playback = 14,400 s` | Tagged `playback_mode: screening_windows | 4h_continuous` in `context_key`; never call 30 min screening "4 h playback" |
| 3. Wall-clock editing-soak duration | **`total_wall_s = 16,200 s` (4.5 h)** = `warmup_wall_s = 1,800 s` (0.5 h, 2 cycles) + **`measured_wall_s = 14,400 s` (4.000 h measured, 16 cycles × 15 min)**; `cycles_total = 18`; `post_cleanup_idle_s = 60` outside measured window | PF-4 (PF-3 for 12-stream arms); state-hash checkpoint oracle via `parity_runner`; cache budgets at hour 0 and hour 4 |
| 4. Wall-clock export duration | Mandatory **`export_window_s = 60`** (1,800 frames) excerpt(s), optional gated 10-min excerpt; exact pinned `ffprobe -count_frames` + barcode | **Full 432,000-frame export `DEFERRED_OWNER_SCHEDULED`** — historical 40.47 ms/frame implies ~4.85 h video render alone plus 2× audio pre-pass; never extrapolated into pass/fail |

Original 39 IDs preserved; total catalog IDs now **40** (39 original + `TC-LNG-04`).

---

## 6. Instrumentation dependency graph and MDS gate summary

Full per-test traceability is in `OCTAVIUS_TEST_TO_INSTRUMENTATION_TRACEABILITY.md`. Dependency order:

```
Stage -1 (env + SHA provenance + fresh builds)
   └─ Stage 0 (G-0.1 clock, G-0.2 MDS smoke [L5], G-0.3 A/B, G-0.4 boundary audit, FIXTURE_VALIDATION)
       └─ Stage 1 (M0_current + empirical noise band)
           ├─ Bucket 1 as-is native telemetry / examples (zero source edits)
           ├─ Bucket 2 additive harness flags (B2-1..B2-9) + Bucket 4 P0/P1 instrumentation
           ├─ Bucket 3 new Rust drivers (N-01..N-11)
           └─ MDS field gate (D1–D13) ONLY for L5 arms that cite MDS quantitatively
```

**Mandatory MDS audit handling:** MDS is observability, not an accuracy guarantee. Questioned fields (`collector_overhead_ns`, `queue_delay_ns`, `events_dropped` as total loss, `admission_rejections`, `system_commit_bytes`, cache efficiency, `audio_sync`, `pipeline_graph` edge `count`) are **blocked** or renamed until fixed (`OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md` §3). D1 flush status (`flushed: true` can follow failed `flush_all()`) → verify `write_errors == 0`, collector joined, file byte sizes and JSONL line counts. D3 frontend loss uncounted → `presentationTraceDropped()` and `filtered_by_profile` reported separately. D4 frame correlation → composite frame key `(context_id, generation, revision, sequence)`, causal claims require A/B intervention. D13 `Baseline` profile still constructs hot-path events → G-0.3 Arm A is **MDS stopped**, never an active Baseline session. Shell MDS bridge runtime verification (G-0.2) remains a prerequisite; native `octavius_preview_perf_*` and `window.__octaviusPresentationTrace` handles are source-verified and require smoke confirmation in the real app.

---

## 7. Verification performed in this reconciliation task (read-only)

| Check | Command / method | Observed result |
|---|---|---|
| Branch / HEAD / worktree | `git status --porcelain=v1 --branch`; `git rev-parse HEAD` | `production-readiness`, `fad4551e5...`; many pre-existing modified/untracked files; **no git reset/clean/stash/checkout/stage/commit/push** |
| Target dir inventory | `Get-ChildItem D:\octavius-tauri-target, D:\octavius-smoke-target` | `D:\octavius-tauri-target\{debug,tmp,.rustc_info.json,CACHEDIR.TAG}`, `D:\octavius-smoke-target\...` — **preserved untouched** |
| Live RAM / disk | `Get-CimInstance Win32_OperatingSystem`; `Get-PSDrive D` | **Free RAM 1.05 GiB** / 7.84 GiB, D: free **55.66 GiB** → fails PF-1..PF-4 |
| FFmpeg SHA-256 | `Get-FileHash` on three binaries | 9.0.2 `3256173f…` / `f0d36ecb…`, PATH 8.1.2 `1326dde4…` — matches docs |
| Protected EO18-B files | `git status --porcelain=v1 -- <3 paths>` | **No output** — `transitions.rs`, `fft_filter.rs`, `transition_eval.rs` untouched |
| Source claims | Live `Select-String` on `history.rs`, `decode_stress.rs`, `presentation-trace.ts`, `audio_session.rs`, `resource_pressure.rs`, `validate.rs`, `export_profile.rs`, `resolver.rs`, `messages.rs`, `cache.rs`, `.cargo/config.toml`, `ring.rs`, `commands/preview.rs` | All reconciled citations verified at live line numbers |

**VERDICT: PASS** — for design reconciliation scope only. No harness implementation, no test execution, no builds, no fixtures, no manual session.

---

## 8. Final decision

See `OCTAVIUS_QUALIFICATION_READINESS_GATE.md`: **`DESIGN APPROVED WITH EXPLICIT LIMITATIONS`**, with the full unresolved-issues table (severity, evidence, required action).
