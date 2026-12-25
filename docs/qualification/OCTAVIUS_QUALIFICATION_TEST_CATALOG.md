# OCTAVIUS OAMR — Qualification Test Catalog

**Status:** Design only (not implemented). Test IDs below are stable campaign identifiers.
**Conventions used by every test case below (so per-test entries stay exact, not vague):**

- **Common preconditions (`CP-COMMON` — governed by Architecture §3.4 canonical contract, which is authoritative over every per-test shorthand):**
  - (1) **Preflight tiers (PF-1..PF-4, Architecture §3.4.2):** L1 runs ≥ **2.5 GiB** Free RAM (PF-1); L2 runs / normal builds ≥ **3.0 GiB** (PF-2); heavy release/shell links, 1440p/4K runs, and **every 12-stream / 12-provider concurrency cell** (`TC-DEC-01` N=12, `TC-DEC-02` N=12, `TC-THR-02` 12 sessions) ≥ **3.5 GiB** Free RAM (PF-3 — 3.0 GiB is **not** sufficient for a 12-stream cell); L6 ≥ **3.0 GiB** stable 5 min + pre-start commit < 70% (PF-4). Pre-start commit ≤ 88% for PF-1/2/3, idle non-harness CPU < 15% for 5 s, AC power. Live guardrail on all runs: Free RAM < 0.8 GiB for 10 consecutive s or commit > 92% for 10 s → graceful cancel, 20 s grace, Job Object tree termination (`aborted_guardrail`). Current host Free RAM **0.80 GiB** (commit 85.49%) **fails** all RAM preflights.
  - (2) **Target dirs & Cargo serialization (Architecture §3.4.1):** `CARGO_TARGET_DIR=D:\octavius-qual-target\export` for `rust/export`, `D:\octavius-qual-target\engine` for `rust/engine`, `D:\octavius-qual-target\orch` for the orchestrator crate — always set explicitly with `--manifest-path`, `-j 1` and `CARGO_BUILD_JOBS=1`, one `cargo` at a time, never concurrent with timing runs. `D:\octavius-tauri-target` and repo `target/` are **never** used for campaign builds and **never** deleted or cleaned. Reclaiming campaign-owned debug subdirs after archived baseline SHAs is allowed only under Architecture §3.4.1 disk policy.
  - (3) **Fresh provenance & binary SHA:** every benchmark/test executable freshly built from recorded `source_fingerprint` into the campaign target dirs; `binary_sha256` recorded in `binary_manifest.json` and verified before each run (prebuilt unproven binaries **forbidden** for baselines). Child `TEMP`/`TMP` redirected to `<run_dir>\tmp` on D:.
  - (4) **Fixture & FFmpeg:** fixture SHA-256 verified against validated `fixture_manifest.json` (`valid: true`). Single pinned **FFmpeg 9.0.2** everywhere: engine `find_ffmpeg()`/`find_ffprobe()` verified in a fresh process to resolve `rust/export/crates/decoder/ffmpeg-9.0.2-essentials_build/bin/` (`ffmpeg.exe` SHA `3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec`, `ffprobe.exe` SHA `f0d36ecbbdd3bcfac3efa078c96c7271c2e68b3810595552ac3b7f17e9a65c52`); child `PATH` prepends this pinned `bin` so bare-PATH callers (`octavius-preview-cache`, `video_provider.rs`) also get 9.0.2 rather than ambient PATH 8.1.2 (verified via `where.exe ffmpeg`/`ffprobe` in exact child env); fixture generator invokes full-path pinned `ffmpeg.exe`/`ffprobe.exe` with `-threads 4`; independent validators use **only full-path pinned 9.0.2 `ffprobe.exe`**. (`OCTAVIUS_FFMPEG` does **not** override top-level `ner_decoder::find_ffmpeg()` — `resolver.rs:48–96` — and is OnceLock-cached.) Profile discipline: release = `M0_current` product baseline; debug = separate matched-profile historical arms only.
  - (5) **Scenario 12-field gate & 3-verdict rule (Architecture §3.4.5–3.4.6, ExecSeq §5A):** every scenario specification and run manifest carries: `preconditions`, `environment_fingerprint` (`context_key` + `source_fingerprint` + binary/FFmpeg SHA), `fixture_validation`, `warmup_and_measurement_windows`, `timeout_s`, `process_tree_cleanup`, `heartbeat`, `correctness_verdict`, `measurement_completeness_verdict`, `performance_verdict`, `evidence_output`, and `exit_condition` (plus `status` from the canonical enum and `dag_continue_allowed`). `F-COMMON` failure rule: **any failed correctness assertion** (`correctness_verdict = FAIL` → `status = failed_correctness`) or **invalid/incomplete required measurement** (`measurement_completeness_verdict` = `INVALID_TRACE`/`INCOMPLETE_REQUIRED` → `status = failed_measurement_incomplete`) **halts dependent scenarios immediately** — the harness **never silently continues**, never computes pass percentiles on incomplete traces, and never relabels them `completed_valid`. Timeout/crash maps to `timeout`/`aborted_crash` (not `harness_error` unless harness itself is broken); MDS loss/flush defects follow `OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md` §3 (no silent loss tolerance).
- **Repetition default (`R-DEFAULT` — hierarchical statistics per Architecture §3.4.7):** 1 pilot run (discarded), test-specified warm-up (excluded from measured windows), then **5 independent measured process runs** for L1/L2/L3 headless (L5: 3–5 fresh measured windows/segments with non-wrapping drain per segment; L6/long export per explicit run count). Within each run compute `p50`/`p90`/`p95` (nearest-rank `ceil(p/100*n)-1`) only when `n >= 20` samples; `p99` only when `n >= 20` and tagged `low_n_tail_estimate` below `n = 100` (non-decision-grade `< 100`; decision-grade `p99` needs `n >= 100`). Across runs report median of run-level `s_j`, min/max, IQR/CV and Document 7 §5.2 bootstrap CI / self-noise band (`N >= 5`; extend to 10 runs pre-declared if CV > 0.10 — measurement allocation rule, not a product pass threshold).
- **Percentile formula**: nearest-rank `ceil(p/100*n)-1` on sorted ascending samples (matches `ner_protocol::perf::nearest_rank`).

Test level labels: `L1` microbenchmark · `L2` subsystem integration · `L3` stress · `L4` regression · `L5` real-editor manual · `L6` long-session.

---

## 1. History, project state, dispatch, undo/redo, snapshots (Domain 1)

### TC-HIS-01 — Compact delta vs snapshot fallback across operation types and project sizes
- **Level / mode:** L1 / automatic (`project_scale_bench` extension mode `history_matrix`).
- **Objective:** Reproduce historical 4.3 ms vs 56 ms split comparison and determine which exact operations trigger snapshot fallback, with why and at what memory/latency cost.
- **Preconditions:** `CP-COMMON`. Run in **both** debug (comparability to historical debug baseline) and release (for true product cost; never mix).
- **Fixture:** Generated media-free projects at 100, 500, 1,000, 2,000, 5,000 clips across 8 tracks (deterministic seed 42); cloned fresh per trial child process.
- **Exact workload:** Single-command edits of each type: `MOVE`, `SPLIT`, `DELETE`, `TRANSFORM`, `UPDATE_EFFECT` (known delta-capable); `ADD_EFFECT`, `REMOVE_EFFECT`, `TOGGLE_EFFECT`, `KEYFRAMES`, `ROLL`, `SLIP`, `SLIDE` (historical snapshot-fallback candidates per PERF-005); heterogeneous batches `split+move` and `move+add_effect`.
- **Input parameters:** `clips ∈ {100,500,1000,2000,5000}`, `ops` as listed, `reps = 5`.
- **Steps:** Fork child process → build project and warm undo stack (2 warm ops, undone) → start process sampler → execute 100 measured dispatches, resetting from a cloned baseline project **outside** the timed region before each iteration (so history eviction and stack depth stay identical across iterations) → inside each iteration time (a) dispatch, (b) undo, (c) redo separately, clearing history between iterations outside timers → exit child.
- **Instrumentation required:** `project_scale_bench` child fork harness (extended `history_matrix` mode from Bucket 2 B2-4 — stock binary only runs `scale`/`history`/`multitrack`/`splitcompare`) + timer around `Store::dispatch`, `undo`, `redo` (`Instant` outside production code); push class via **existing public getters** `s.history.snapshot_pushes()` and `delta_pushes()` (`history.rs:875,880` — **no new accessor needed**; `history.bytes()` at `:858` for JSON-byte footprint) sampled immediately outside timers. Fallback reason classification = `(Δsnap, Δdelta)` (`(1,0)` snapshot vs `(0,1)` delta-family) cross-checked against command kind from a table verified against `dispatch.rs` (`derived_from_command_type` tag); `param_diff` vs `clip_delta` sub-kind split and exact batch clone counts require optional `qual_counters` (prerequisite only if sub-kind/clone-count metrics claimed). ULP oracle compares `f64::to_bits()` on every float leaf (and full `Project` equality as `stress_campaign` does — string JSON equality alone is insufficient without `float_roundtrip`) computed outside timers. MDS **off** (avoid overhead on L1 inner loop).
- **Measurements collected:** `dispatch_total_us` (canonical unit µs, derived ms labelled `calculated` — replaces ambiguous `dispatch_total_ms` label that said "(as µs/ms pair)"), `history_mode` (`snapshot` / `delta_family` coarse, `sub_kind` only with `qual_counters` or verified command map), `history_entry_bytes` (`history.bytes()` delta — JSON-length estimate basis labelled `oamr_accounting`/serialized-size estimate, not heap RSS), `history_undo_us`, `history_redo_us`, `undo_redo_ulp_drift` (`max` over all `f64` fields via `to_bits()`), process working set/private bytes delta.
- **Correctness assertions:** (a) after `undo`, serialized project equals pre-dispatch project **bit-exactly** on `f64` bits (`undo_redo_ulp_drift == 0`); (b) after `redo`, equals post-dispatch project bit-exactly; (c) `History` delta inverse check passes where delta path used.
- **Performance metrics:** p50/p95 dispatch, undo, redo; history bytes/op; ratio `snapshot_mean_dispatch / delta_mean_dispatch` (calculated).
- **Repetition and warm-up:** `R-DEFAULT` inside fresh forked child per `clips` value; 20 untimed warm iterations before measured batch.
- **Failure criteria:** Any ULP mismatch beyond Axis 1 contract (`max_ulp_diff != 0` for exact-undo contract) or inverse failure (`failed_correctness`). Performance regression gating uses Document 7 Axis 3 statistical comparison against provenance-matched `M0_current` noise band on identical `context_key` (never raw historical debug numbers as hard pass/fail constants — historical 4.345/56.389 ms values are reported in `HISTORICAL_REFERENCE_PARTIAL_CONTEXT` comparison tables alongside `M0_current`).
- **Expected evidence:** `history_matrix.json` rows per `(clips, op)` with mode counts, distributions and 0-ULP oracle result.
- **Dependencies:** L1 build of `octavius-app` example only (no shell link).

### TC-HIS-02 — Delta-merge batch replay and snapshot fallback memory profile
- **Level / mode:** L2 / automatic (`cargo test -p octavius-core` + example scenario).
- **Objective:** Verify `merge_clip_edits` / batch close does not silently fall back or corrupt selection state, and measure retained stack growth.
- **Preconditions:** `CP-COMMON` (L1-level free RAM ≥ 2.5 GiB).
- **Fixture:** Project with 2,000 clips, mixed tracks, keyframes and effects.
- **Exact workload:** 200 multi-step batches of 5–20 heterogeneous edits each (`move`, `split`, `effect toggle`, `keyframe edit`, `trim`), interleaved with undo/redo to 50 and 100 depth, plus undo/redo to empty stack.
- **Input parameters:** `seed = 1234`, `batch_count = 200`, `ops_per_batch ∈ [5,20]`.
- **Steps:** Deterministic op generator → execute with timed batch begin/end → record delta vs snapshot push counts, retained bytes, stack length; after 200 batches undo all and verify exact equality with initial serialized project.
- **Instrumentation required:** **Existing public getters** `History::snapshot_pushes()` (`history.rs:875`), `delta_pushes()` (`:880`), `bytes()` (`:858`) — **no new accessor needed**. Optional global allocation counter compiled only in benchmark example (not production); `qual_counters` only if `param_diff` vs `clip_delta` sub-kind or exact batch clone count is claimed.
- **Measurements collected:** `batch_clone_us`, `batch_clone_bytes` (if instrumented), `history_entry_bytes`, `history_snapshot_ratio`, `undo_redo_ulp_drift`.
- **Correctness assertions:** Full undo returns project to exact initial state; full redo restores final state; `snapshot_pushes` count matches recorded fallback list exactly; replay verification never accepts a non-inverse delta.
- **Performance metrics:** p95 batch end time, total retained history bytes at batch 200 vs 20.
- **Repetition and warm-up:** 5 runs, 10 warm batches discarded.
- **Failure criteria:** Non-inverse batch merge accepted, ULP drift, or unbounded snapshot growth with no eviction (`snapshot_entries` budget check).
- **Expected evidence:** Test log + JSON stats file.
- **Dependencies:** `octavius-core` / `octavius-app` tests (no shell).

### TC-HIS-03 — Save, serialization, reopen and recovery integrity
- **Level / mode:** L1/L2 / automatic.
- **Objective:** Measure project save/parse/reopen and quantify duplicate serialization on save (`PERF-010`).
- **Preconditions:** `CP-COMMON`; local NTFS path on D: with ≥ 5 GiB free; OS page cache state recorded (warm cache default; cold-cache comparison optional with explicit label).
- **Fixture:** 2,000-clip project and media-bound 2,640-clip project JSON (from fixture spec).
- **Exact workload:** 10 consecutive atomic saves to alternating files, 10 parses, 10 full reopens via Store; cancelled save mid-write test (fault injection at temp file rename).
- **Input parameters:** `project_clips = 2000` and `2640`, `reps = 10`.
- **Steps (exact verified functions — replaces unresolved "or ..." alternatives):**
  - **Headless L1/L2 arm (`octavius-app` crate, no shell link):** use public `octavius_app::persistence_ops` functions at exact verified paths: `save_project_to_file(&project, path)` (`persistence_ops.rs:61–63`), `save_project_atomic(&project, path) -> Result<Vec<u8>>` (`persistence_ops.rs:66–83`, returns serialized bytes written), and `load_project_from_file(path) -> Result<(Project, ProjectFile)>` (`persistence_ops.rs:171–182`). (`save_project_to_path_async` is **not** a public `octavius-app` function — it is a private shell function `async fn save_project_to_path_async` at `apps/desktop/src-tauri/src/commands/project.rs:170`.) Measure three separate `Instant` spans outside library code: (1) harness-level `serde_json::to_vec(&project)` baseline serialization, (2) `save_project_to_file` call wall, (3) `load_project_from_file` reopen wall; read `std::fs::metadata(path).len()` after save and compare with serialized byte length. Verify internal serialization count of `save_project_atomic` by reading `persistence_ops.rs:66–83` in Stage 0 `boundary_audit.json` (count `serde_json::to_*` calls inside source — exact static count without touching library code).
  - **Shell save-path `PERF-010` arm (`octavius_project_save`, Level L5 real shell command or single targeted PF-3 shell test — reported in separate L5 context, never merged with L1 numbers):** duplicate serialize is verified at `commands/project.rs:181–185`: inside `spawn_blocking`, after `persistence_ops::save_project_to_file(&project, &path_for_io)?` it runs `serde_json::to_string(&project).map(|s| s.len()).unwrap_or(0)` a **second** time solely to return byte length (`save_project_to_path_async` at `commands/project.rs:170`). Measure `octavius_project_save` (`commands/project.rs:126`) end-to-end in L5 via harness command wrapper / native timing around the Tauri invoke boundary (MDS span optional — respect D8 overlap and G-0.3). Exact serialize-count assertion `serialize_calls_per_save == 1` after `PERF-010` fix uses optional `#[cfg(feature = "qual_counters")]` counter or static source check + byte-timer corroboration; no production semantics are changed by measurement. Cancelled-save fault injection uses a test-only filesystem target in campaign sandbox (e.g. invalid target directory or harness-controlled failing writer) — never kill OS power mid-user-file and never target user project files.
- **Instrumentation required:** Scoped timers around file write, extra serialization, flush/rename; optional MDS session on shell command wrapper only if running L2 shell-free path is insufficient.
- **Measurements collected:** `project_serialize_ms`, `save_total_ms`, `parse_ms`, `reopen_ms`, file bytes written, peak private bytes.
- **Correctness assertions:** Reopened project equals saved project bit-exactly (modulo explicitly non-persisted fields listed by schema); file size equals `metadata().len()`; failed/interrupted save never replaces last-good file with a partial JSON.
- **Performance metrics:** Save p50/p95, reopen p50/p95; saved-bytes-per-ms ratio.
- **Repetition and warm-up:** 3 warm saves to dummy path discarded; 10 measured.
- **Failure criteria:** Data corruption on reopen or temp-file clobber of last-good project.
- **Expected evidence:** `persistence_results.json` + hash equality proof.
- **Dependencies:** `octavius-app` persistence code; no shell build needed.

### TC-HIS-04 — Interactive dispatch and undo/redo in the real editor
- **Level / mode:** L5 / **actual editor required** (user-driven, MDS + optional `preview_perf` on).
- **Objective:** Measure how backend delta/snapshot costs translate into interactive UI dispatch latency in the real editor dev runtime.
- **Preconditions:** `CP-COMMON`; `tauri dev` running on Windows with Next.js dev server settled; MDS active profile session started via terminal (`scenario_id = "TC-HIS-04"`); editor visible.
- **Fixture:** Media-bound 2,000-clip project loaded in real app (or closest loadable large project within free RAM).
- **Exact workload:** Human executes labelled blocks of 20 actions: block A move clips on timeline, block B toggle/apply effect, block C keyframe edit, block D batch multi-select move+split; 20 undo and 20 redo at end of each block.
- **Input parameters:** MDS `active` profile; block markers via `octavius_mds_mark` before each block.
- **Steps:** Mark `block_A_start` → perform 20 moves → `block_A_end`; repeat B–D; mark undo block → perform undos → redo block; stop MDS session (`flush` then `stop`, verify `analysis_ok`).
- **Instrumentation required:** MDS session (frontend `ipc` spans + backend dispatch spans + interaction events); optional frontend `longtask` observer (new opt-in diagnostic).
- **Measurements collected:** Frontend `ipc` round-trip per `octavius_dispatch`, Rust command span duration, interaction-to-dispatch lag, main-thread `long_task_ms`, `events_dropped`.
- **Correctness assertions:** Visual state on timeline after each block matches intended edit count; undo/redo returns playhead clip layout to expected state; no `OutOfMemory` or IPC error outcomes in trace.
- **Performance metrics:** Dispatch round-trip p50/p95/p99 (`n` reported), lock contention drops.
- **Repetition and warm-up:** 2 warm actions per block before marker; 3 session runs on separate editor starts if feasible.
- **Failure criteria:** Any command `error` outcome; UI desync; MDS drop rate invalidating block-level latency conclusions (marked `unverified` for lost blocks).
- **Expected evidence:** MDS session directory + harness-sliced CSV of span durations by block + operator log.
- **Dependencies:** Stage 0 MDS gate and `PERF-005` state known.

---

## 2. Media import, decoding, seeking and concurrency (Domain 2)

### TC-DEC-01 — Historical 1/4/8/12-stream concurrency reproduction (no seeks)
- **Level / mode:** L3 / automatic (`decode_stress` existing binary, rebuilt from current source with SHA recorded).
- **Objective:** Reproduce and decompose the 13.5/30.9/39/85.1 ms p50 and 18.5/64/142/3,577 ms p95 historical decode results.
- **Preconditions:** `CP-COMMON`; N ∈ {1,4,8} cells require **PF-2** (Free RAM ≥ 3.0 GiB); **N=12 cell requires PF-3 (Free RAM ≥ 3.5 GiB)** and is skipped with `status = aborted_preflight` (`BLOCKED_ENVIRONMENT`, reason `RAM_BELOW_12STREAM_GATE`) if 3.0 GiB passes but 3.5 GiB does not — never run 12 streams on a 3.0 GiB pass. Release build is `M0_current` product baseline; separate debug build is run **only** for matched-profile historical `H-5` reference arms (labelled `HISTORICAL_REFERENCE_PARTIAL_CONTEXT`, never mixed). Child `PATH` prepends pinned 9.0.2 `bin` and child `TEMP`/`TMP` redirected to `<run_dir>/tmp`.
- **Fixture:** `FX-VID-30-LONGGOP-720P` (canonical fixture ID — replaces wrong `FX-DEC-LONGGOP-720P30`; 720p30 H.264, `30000/1000`, keyint 120, `bf 2`, `sc_threshold 0`, 120 s). Cross-stream distinct-asset integrity arm uses `FX-STREAMS-SET-12` (12 files with unique baked stream tint/ID). Note stock `decode_stress --media` takes **one single `PathBuf`** (`decode_stress.rs:451,481`) replicated across all N stream threads — it measures same-file concurrency only and **cannot** detect cross-stream asset swapping.
- **Exact workload:** Continuous concurrent decode, no seeks (`--seeks 0`), `N ∈ {1,4,8,12}` streams, **fixed 300 requested decode iterations per stream** (`for i in 0..cfg.frames` at `decode_stress.rs:577` — note provider may serve cached/sequential frames, work is request-count equal per cell and wall throughput is also recorded). Stock binary passes `req = (i * frame_ms).min(span)` using float `frame_ms = 1000.0 / r.fps` — recorded as driver request schedule, not exact rational PTS.
- **Input parameters:** `--media <abs_path_to_FX-VID-30-LONGGOP-720P.mp4>` (**required flag**, omitted in earlier draft — stock exits code 2 without it), `--streams {1,4,8,12}`, `--frames 300`, `--seeks 0`, `--seed 42`, `--out <run_dir>`, `--run-id <id>`, `--commit <short_sha>` (unverified label inside JSON — real provenance in external manifest).
- **Steps:** Preflight (PF-2/PF-3 by N) → verify fixture SHA-256 and `valid: true` → verify pinned engine `find_ffmpeg()` + child `PATH` resolution via `where.exe` → launch freshly built `decode_stress` inside Windows Job Object with `--out <run_dir>` → external 100 ms Win32 process sampler (N-01 `TC-THR-01` overlay) records full descendant tree → hard timeout **600 s** per run with Job Object tree kill → verify process exit code AND JSON `outcome == "PASS"` → external barcode identity oracle run on a separate sequential spot-check pass (because stock `decode_stress` checks PTS only, not pixels).
- **Instrumentation required:** Stock `decode_stress` (`summary.json` at `:890–932` — aggregate `sequential` `stats_json` `{count,p50_us,p90_us,p95_us,p99_us,max_us,sum_us}` + `per_stream` `seq`/`seek` stats, `first_frame_us`, `open_us`, `errors`, `synthetic`, `pts_regressions`, `stalls`, `restarts`). **Verified stock limitations (reconciliation):** (a) `seq_us` **includes `i = 0` first frame** (`:577–590`) and there is **no `--warmup-frames` flag and no internal 60-frame unmeasured warm-up**; (b) raw `seq_us` arrays are **not** written to JSON; (c) no `DecodeRing` export CLI exists in binary — do not claim `DecodeRing` telemetry from stock `decode_stress` (`DecodeSample` export exists in shell `PerfReport` for L5 `TC-DEC-04` instead). `DecodeRing` CLI / `summary` export marked optional, not assumed. OAMR governor context: `system_headroom()` is None in headless runs; `OCTAVIUS_CPU_DECODE_THREADS` IS supported (`video_provider.rs:66–71`, default on 4C/8GB = 2 per `:105–108`) — record resolved `cpu_decode_threads` in `context_key`.
- **Measurements collected:** From stock `summary.json` (labelled `cold_frame_inclusive: true`): `seq` p50/p90/p95/max (`p99` per Architecture §3.4.7 with `n=300` ≥ 100 so decision-grade tail eligible, still report `n`), `first_frame_us` (`first_frame_after_open_ms` = `first_frame_us/1000` distinct from `open_us`), `open_us`, aggregate throughput fps, `errors`, `synthetic`, `pts_regressions`, `stalls`, `restarts`, monitor process/thread/min-available-bytes aggregates. External N-01 sampler supplies exact byte `process_private_bytes`/`working_set_bytes`, CPU% normalized on stated basis (0–100% of all logical CPUs and raw core-equivalents both printed; stock stdout `cpu_busy_percent` = `cpu_s/wall_s*100` one-core basis labelled explicitly), page faults and 100 ms peak series. **Warm-excluded steady-state `seq` p95** and **per-stream sample-size-verified warm distributions** are **prerequisite-dependent on Bucket 2 `B2-9`** (additive `--warmup-frames 60` / raw sample or `seq_warm` stats export in `decode_stress.rs`); without `B2-9` they are reported **`unavailable` (`warm_excluded_p95`)**, never derived by pretending stock `seq.p95_us` excluded warm-up. Cross-stream asset isolation metric is `unavailable`/`not_tested_by_single_media_driver` unless `B2-9 --media-list` is added (or 12 separate single-stream processes run on the 12 distinct files and cross-checked via external barcode read — labelled multi-process arm, distinct context).
- **Correctness assertions:** Process exit code 0 **and** `summary.outcome == "PASS"`; `errors == 0`, `synthetic == 0`, `pts_regressions == 0`; `sequential.count == streams * 300` (explicitly check `count` matches requested work, which stock `outcome` does not assert); all returned frame dimensions equal configured output box (`1280×720` expected — verified via external `FrameProvider` spot check or `B2-9` per-frame dims record); **zero orphan `ffmpeg.exe`/`ffprobe.exe` children** attributable to run PID after exit (checked by external N-01 PID/creation-time census). Stock binary does not check pixel dimensions or barcode in-process — pixel/barcode assertions run in the external oracle arm and are a separate explicit assertion record (`oracle: independent`).
- **Performance metrics:** Per-stream & aggregate `seq` p50/p95 (`cold_frame_inclusive` tag for stock; `cold_frame_included = false` tag only for `B2-9` warm-excluded series); throughput fps; p95 ratio `seq_p95(N) / seq_p95(1)` (`calculated`); `time_to_first_frame_ms` = `first_frame_us / 1000` reported separately (includes provider open/first get_frame envelope per driver — exact timer boundary verified in `boundary_audit.json`).
- **Repetition and warm-up:** `R-DEFAULT` = 1 discarded pilot + **5 fresh process runs per stream count**. **Stock binary warm-up:** no internal warm-up exists today — first frame `i=0` is part of `seq_us`. With stock binary (Bucket 1) report cold-inclusive series as primary stock envelope and report `first_frame_us` separately; warm-excluded steady-state distribution (`first 60 decoded frames/stream excluded`) requires **`B2-9` prerequisite implemented first**, and until then warm-excluded p95 is `unavailable` rather than fabricated.
- **Failure criteria:** Correctness failure (`errors != 0`, `synthetic != 0`, `pts_regressions != 0`, `count` mismatch, `outcome != PASS` or exit code ≠ 0, pixel dimension mismatch in oracle arm, surviving orphan children, or run > 600 s timeout) → `correctness_verdict = FAIL` (`failed_correctness`) or `status = timeout`, **`dag_continue_allowed = false`** for dependent cells in same group. Measurement-completeness failure (e.g. claiming warm-excluded or cross-stream assertions while driver fields absent without marking `unavailable`, or sampler failed to record required series) → `failed_measurement_incomplete` and blocks dependent pass claims. Pure concurrency cliff (higher p95 at 8→12 streams with all correctness assertions passing) is recorded as `performance_verdict = BELOW_TARGET` / `REGRESSION_CONFIRMED` or `BUDGET_REFERENCE_ONLY` with `status = completed_valid` — a measured bottleneck, not a harness error.
- **Expected evidence:** Raw `decode_stress` JSON per run + process time series + equivalence key.
- **Dependencies:** Canonical fixture `FX-VID-30-LONGGOP-720P` validated (alias `FX-DEC-LONGGOP-720P30` normalized); Stage 1 preflight pass; 12-stream cell requires PF-3 ≥ 3.5 GiB Free RAM.

### TC-DEC-02 — Concurrent seek latency (simultaneous vs staggered release)
- **Level / mode:** L3 / automatic (`decode_stress --seek-mode simultaneous|staggered`).
- **Objective:** Measure seek p50/p95/p99, first-frame-after-seek latency and PTS accuracy under 1/4/8/12 streams.
- **Preconditions:** Same as `TC-DEC-01`.
- **Fixture:** Canonical `FX-VID-30-LONGGOP-720P` (long GOP stresses intra-GOP decode chain; `FX-DEC-LONGGOP-720P30` is a legacy alias only).
- **Exact workload:** Random seeks to predetermined positions from `--seed` across file duration (avoid last/first GOP boundary effects or report them separately), `--seek-mode simultaneous` (stock `Gate::arrive_and_wait(5s)` barrier runs **once before** the seek loop, `decode_stress.rs:622`; true per-seek simultaneous release requires **B2-9 `--seek-barrier-per-seek`**) and `staggered` (natural progress), `--streams {1,4,8,12}`.
- **Input parameters:** `--media <abs_path_to_FX-VID-30-LONGGOP-720P.mp4>`, `--seeks 30`, `--seed 42`, `seek_mode ∈ {simultaneous, staggered}`; 12-stream cell requires **PF-3 ≥ 3.5 GiB** Free RAM (inherited from `TC-DEC-01`).
- **Steps:** Stock binary has no warm continuous decode phase (`seq_us` includes frame 0); warm-excluded steady-state arm requires **B2-9 `--warmup-frames 60`** before claiming it → release seeks at declared barrier mode → record seek-to-frame latency, returned PTS delta, frame decode distribution → repeat until 30 seeks completed per run.
- **Instrumentation required:** Stock `decode_stress` barrier + `seek_us` + `seek_delta_ms` arrays (internally collected at `:633` but summary exposes only `max_abs_seek_delta_ms`); **B2-9 prerequisite** for `seek_pts_error_ms` percentiles, per-seek barrier and `--media-list` cross-stream identity. `DecodeSample` (`requested_pts_ms`, `returned_pts_ms`) is available only in L5 `PerfReport`, not stock `decode_stress`.
- **Measurements collected:** Seek-to-frame p50/p95/p99/max ms (`cold_frame_inclusive` unless B2-9 warm-excluded), `seek_pts_error_ms` distribution (B2-9; otherwise `unavailable`, with stock `max_abs_seek_delta_ms` as descriptive bound), stall/timeout/restart counts, CPU/threads/page faults during seek bursts.
- **Correctness assertions:** Returned frame PTS within target tolerance (or recorded exact offset from `DecodeSample`, zero negative backwards jumps in sequential segments); zero decode errors; no cross-stream frame mix-ups (each provider checked independently).
- **Performance metrics:** Seek p50/p95/p99; ratio `simultaneous_seek_p95 / staggered_seek_p95`.
- **Repetition and warm-up:** 5 runs per cell; 60 warm frames before first seek.
- **Failure criteria:** Timeout explosion (seek > scenario per-seek timeout recorded in params, configured from pilot max × 3, never a silent unbounded wait) or returned PTS outside tolerance.
- **Expected evidence:** Seek sample arrays per stream + aggregated distribution + process sampler timeline.
- **Dependencies:** `TC-DEC-01` fixtures and runner.

### TC-DEC-03 — Codec, bit depth, pixel format and container matrix (decode-level and end-to-end contract)
- **Level / mode:** L2 / automatic.
- **Objective:** Establish which formats are **actually supported end-to-end** vs decoder-level-only vs unsupported, using real providers and pixel output checks.
- **Preconditions:** `CP-COMMON` (L2 RAM ≥ 3.0 GiB if spawning many ffprobes sequentially).
- **Fixture:** Media fixtures from `OCTAVIUS_TEST_FIXTURE_SPECIFICATION.md`: MP4 H.264 yuv420p 8-bit, MP4 H.264 10-bit High10, MKV FFV1 8/10-bit, MOV ProRes (if library present — probed, not assumed), WebM VP9, MP4 HEVC/AV1 (probed), Y4M/raw planar inputs if supported; MKV long-GOP; audio-only MP3/AAC/WAV.
- **Exact workload:** Sequential open + decode first frame, middle frame, last frame + seek to 5 known timestamps for each asset; record `FrameProvider` output pixel format, dimensions, returned bytes, `canonical_source_bits()`.
- **Input parameters:** `matrix` of ~15–20 assets; `seek_points = [0.1T, 0.25T, 0.5T, 0.75T, 0.9T]`.
- **Steps:** Probe capability via `ner-decoder` format/capability APIs + `ffprobe` metadata → open with real provider → decode and validate pixel statistics against ground-truth mean RGB per patch → record outcome (`SUPPORTED_END_TO_END`, `DECODER_LEVEL_ONLY`, `UNSUPPORTED`, `UNVERIFIED`).
- **Instrumentation required:** Existing `format_support.rs`/`capability_cache_test.rs` patterns, `bitdepth_probe.rs`, `DecodeRing` export.
- **Measurements collected:** Open ms, decode ms, seek ms, returned pixel format/bytes, `canonical_source_bits()`, patch mean RGB vs ground truth.
- **Correctness assertions:** Returned dimensions match config box; pixel patch means within tolerance of ground truth (catches wrong YUV matrix or 8-bit truncation); capability classification never marks a format `SUPPORTED` solely from `ffmpeg -decoders` listing; audio-only assets produce no video provider and valid audio stream metadata.
- **Performance metrics:** Per-format open and decode p50/p95.
- **Repetition and warm-up:** 3 runs per asset (first cold cache run recorded separately from 2 warm runs).
- **Failure criteria:** Silent wrong-format pixel conversion, crash/panic, mislabelled support claim.
- **Expected evidence:** Updated capability table JSON + CSV of measured vs theoretical support.
- **Dependencies:** `ner-decoder` tests (no shell build).

### TC-DEC-04 — Preview queue residence and reader cache path in real editor
- **Level / mode:** L5 / **actual editor required**.
- **Objective:** Measure reader → queue → ring → delivery → stream handoff for cache hits vs live decode on known media, including queue residence.
- **Preconditions:** `CP-COMMON`; L5 manual gate passed (`preview_perf` ring enabled; `preview_diag` enabled; MDS active session with `scenario_id="TC-DEC-04"`).
- **Fixture:** Project with one 60 s 720p30 H.264 clip and prebaked/cached segment vs uncached segment A/B.
- **Exact workload:** Play 20 s uncached, seek to cached region play 20 s, scrub back/forward 30 steps, loop across boundary 3 times.
- **Input parameters:** 30 fps playback budget `33,333 µs`.
- **Steps:** Enable `preview_perf` ring via existing debug API → mark `uncached_play` in MDS → operator plays/scrubs per script → mark `cache_done` → export `perf().samples()` and `preview_diag` ring alongside MDS session.
- **Instrumentation required:** `preview_perf` (`FrameSample` 12 stages), `preview_diag`, MDS `sh-preview`/`sh-delivery`/`sh-preview-cache` frame-stage events. (Optional new `queue_residence_ms` field if implemented before run.)
- **Measurements collected:** `FrameSample` stage distributions, `delivery_take` coalesced counts, `ring_publish`/`delivery_take` deltas from `FrameTimings` (exported before 256-slot wrap — note: export snapshots at each marker rather than only at session end to avoid 256-slot eviction), `reader_decode` events.
- **Correctness assertions:** No `reader_decode_error` flood on cache path (or if cache fails and falls back to live, fallback count matches `reader_decode_error` count — explicit causal explanation); frame identities remain monotonic during continuous play segments.
- **Performance metrics:** Stage p50/p95, queue depth/coalescing rate, budget miss rate.
- **Repetition and warm-up:** 2 warm playback runs; 3 measured runs.
- **Failure criteria:** Stuck preview (no new frame identity for > 2 s while transport playing, threshold from `PREVIEW_LIVENESS_MS = 1500` monitor liveness concept) or persistent stale-generation wrong asset (`MonitorPresentationState::obsolete` persisting > 2 s after seek).
- **Expected evidence:** Sliced `FrameSample` JSON, MDS session dir, correlation CSV by `(generation, frame_index)`.
- **Dependencies:** L5 instrumentation bridge for exporting `preview_perf`/`FrameTimings` at markers.

---

## 3. Frame transport, IPC, rendering, GPU, presentation (Domain 3)

### TC-RND-01 — Controlled single-layer and multilayer rendering budget (headless render pipeline)
- **Level / mode:** L2/L3 / automatic (reuse `export_profile` render stage path without encoder or with encode broken out separately — see TC-EXP-01; use headless render loop harness for pure render stages).
- **Objective:** Decompose render cost (`media_fetch`, `media_upload`, `composite`, `effects`, `grading`, `readback`) for 1, 2, 4, 8 video layers at 720p and 1080p and compare against 33.33 ms budget.
- **Preconditions:** `CP-COMMON`; release profile; free RAM ≥ 3.0 GiB.
- **Fixture:** Synthetic RGB/FFV1 and 8-bit H.264 layers with known pixel patches; composition projects with 1/2/4/8 stacked video layers (with opacity transforms so layers actually composite, and a separate no-blend occlusion control to measure visible-pixel work).
- **Exact workload:** Render 120 frames per composition at fixed frame step (no seek, sequential play).
- **Input parameters:** `W×H ∈ {1280×720, 1920×1080}`, `layers ∈ {1,2,4,8}`, `precision ∈ {Rgba8Fast, Rgba16FloatQuality}` (both run; never mix in one table).
- **Steps:** One-time pipeline init timed separately (`pipeline_init`) → warm render 20 frames discarded → render 120 measured frames recording per-frame stage durations → verify golden pixel output on frames 0, 60, 119.
- **Instrumentation required:** `StageGuard` (`OCTAVIUS_EXPORT_PROFILE=1` or programmatic equivalent) + per-frame stage JSON dump (check `profile.rs` output format; add machine JSON writer if console-only). MDS optional.
- **Measurements collected:** Per-frame `render_eval` (or render envelope) and sub-stage distributions, `pipeline_init_ms`, per-frame readback/upload bytes, peak RSS/private bytes, GPU engine utilisation (from OS counter sampler at 250 ms).
- **Correctness assertions:** Output frame hashes match CPU reference golden within defined tolerance (PSNR/mean abs error per profile); frame count 120/120; no dropped/reordered internal render output; pixel parity between CPU and GPU paths within FP16/RGBA8 tolerance.
- **Performance metrics:** Render envelope p50/p95/p99/max, sub-stage p50/p95, `frame_budget_miss_rate` at 33.33 ms and 41.67 ms.
- **Repetition and warm-up:** 20 warm-up frames + 5 runs of 120 frames (also report single-process 600-frame sustained run to expose thermal/GPU clock drift).
- **Failure criteria:** Wrong pixels, fallback to CPU silently (`last_backend` reporting must be asserted to match requested backend), or unhandled OOM on 4 GB GPU.
- **Expected evidence:** `render_stages.json` + golden comparison JSON + GPU engine utilisation CSV.
- **Dependencies:** Stage timers exported as JSON; deterministic layer fixtures.

### TC-RND-02 — GPU submission vs GPU completion vs readback separation
- **Level / mode:** L2 / automatic (GPU integration test in `ner-gpu` / executor harness).
- **Objective:** Establish true GPU execution/sync cost separate from CPU `queue.submit` cost and `readback_texture` blocking time.
- **Preconditions:** `CP-COMMON`; GTX 1650 selected as adapter (record `adapter_name` in run manifest; assert discrete adapter or mark run mismatched-hardware).
- **Fixture:** Fixed composite scene (1080p, 2 layers + 1 transition + colour grade) built on `RenderGraphExecutor`.
- **Exact workload:** 200 iterations: build passes → `queue.submit` (timed) → explicit GPU completion wait (`device.poll`/maintain until map callback — timed separately from submit) → readback map wait.
- **Input parameters:** `resolution = 1920×1080`, `iterations = 200`, `ring_depth` current ReadbackRing default.
- **Steps:** Warm 20 frames → measure submit duration, poll/fence wait duration, readback map duration, total CPU wall per iteration; run second arm with 2-frame overlap allowed (if existing ReadbackRing supports non-blocking try-readback) to measure pipelining gain without changing production defaults.
- **Instrumentation required:** Scoped timers around submit vs wait (`poll` / map callback timestamp); `ReadbackRing` in-flight bytes counters.
- **Measurements collected:** `submit_cpu_us`, `gpu_wait_us`, `readback_wait_us`, CPU wall total, `readback_bytes`.
- **Correctness assertions:** Readback pixels match reference render; zero `ReadbackRing` leaked slots (`in_flight_bytes == 0` at end after drain — `PERF-003`/`ReadbackRing` Phase 0 regression guard).
- **Performance metrics:** Ratios of submit vs wait vs total; overlap gain ratio (`calculated`).
- **Repetition and warm-up:** 20 warm frames; 5 runs of 200 frames.
- **Failure criteria:** Leaked in-flight readback bytes after drain, timeout on map callback, pixel mismatch.
- **Expected evidence:** Per-iteration timing CSV + summary percentiles + ReadbackRing accounting snapshot.
- **Dependencies:** `ner-gpu` test harness on real GPU (47–49 tests historically pass on GTX 1650).

### TC-RND-03 — Frame transport and IPC throughput ceiling (ORPV + FrameStream)
- **Level / mode:** L2/L3 / automatic (`ner-protocol` ring/counter arm + L5 editor telemetry) and **L5** cross-check in editor. `PreviewRing` (`apps/desktop/src-tauri/src/preview_pipeline/ring.rs`) and `FrameStream` (`apps/desktop/src-tauri/src/frame_stream.rs`) are **shell types, NOT `ner-protocol` modules** — a shell-free `ner-protocol` ring arm can only exercise `PerfRing`/`DecodeRing`, never product `PreviewRing` residency.
- **Objective:** Measure ring residency, delivery coalescing, ORPV copy and channel send costs and ack loop timing.
- **Preconditions:** `CP-COMMON`; shell `PreviewRing`/`FrameStream` path measured via L5 `preview_perf`/`presentation-trace`, or one targeted `src-tauri` test build only under PF-3 (Free RAM ≥ 3.5 GiB, single attempt — never loop-retry after LLVM OOM).
- **Fixture:** Synthetic RGBA frames at 720p and 1080p with embedded frame counter and gradient for identity verification.
- **Exact workload:** Publish N=2,000 frames into PreviewRing at controlled rates (30 fps paced, 60 fps paced, and unthrottled max rate) while delivery drains to a consumer with configurable delay (0 ms, 5 ms, 20 ms simulated slow consumer to force backpressure/coalescing).
- **Input parameters:** `frame_bytes = 1280*720*4` and `1920*1080*4`, `consumer_delay_ms ∈ {0, 5, 20}`, `rate_fps ∈ {30, 60, uncapped}`.
- **Steps:** Start delivery consumer → publish frames → collect ring publish timestamps, delivery take timestamps (`FrameTimings`), coalesced counts, ORPV copy/send durations, ack sequences → drain and join workers.
- **Instrumentation required:** `P1-5` non-consuming `FrameTimings` export at existing consumer `ring.rs:636` (never call destructive `take_frame_timings` externally; 256-slot ring overwrites otherwise), `frame_stream` counters, `preview_diag::ring_outcome`. Primary shell-free L2 path uses `PerfRing`/`DecodeRing` public APIs plus `FrameSample` `queue_us`/`delivery`; product `PreviewRing` residency requires P1-5 or L5.
- **Measurements collected:** Ring residency (`delivery_take_at - ring_publish_at`), handoff to send (`ipc_send_at - delivery_take_at`), `copy_us`, `send_us`, coalesced frame count, dropped/stale frames, inflight bytes peak.
- **Correctness assertions:** Every delivered frame is the newest available per policy (no stale older frame delivered after a newer one in same generation); sequence numbers strictly monotonic; zero frame data corruption (check embedded counter in received pixels); all inflight slots released at end.
- **Performance metrics:** p50/p95 residency and copy/send times; delivery throughput fps vs consumer delay curve.
- **Repetition and warm-up:** 200 warm frames; 5 runs per parameter combination.
- **Failure criteria:** Out-of-order delivery within same generation, corruption of pixel identity marker, inflight gate deadlock.
- **Expected evidence:** Batch-exported `FrameTimings` + sequence integrity audit report.
- **Dependencies:** `P1-5` non-consuming `FrameTimings` export (or L5 `preview_perf` + `presentation-trace` arm); N-06 ring arm for shell-free `PerfRing`/`DecodeRing` capacity/residency.

### TC-RND-04 — End-to-end real-editor playback frame flow to canvas (presentation proxy)
- **Level / mode:** L5 / **actual editor required**.
- **Objective:** Measure user-visible playback flow from backend render to frontend WebGPU canvas upload and rAF observation, with strict non-presentation labels.
- **Preconditions:** `CP-COMMON`; editor running with WebGPU preview surface visible (`WebGPUPreviewStatus == "live"`), `localStorage.setItem("octavius.presentationTrace","1")` set **before reload** (trace enabled at module load, `presentation-trace.ts:66–76`); MDS active session.
- **Fixture:** Single 1080p30 (and separate 720p30) H.264 timeline, 60 s duration, no transitions and a second variant with transitions.
- **Exact workload:** 3 playback segments of 30 s each, separated by seek and loop wrap; 2 pause/resume cycles and 2 seeks during playback.
- **Input parameters:** `budget_us = 33,333` (30 FPS) and `16,667` for a separate 60 fps fixture run.
- **Steps:** Mark `seg_start` → operator plays → `seg_end` → pull `getPresentationTrace()` (capacity 512 — **export every segment via terminal-triggered script/readout, not only at end**, and read `presentationTraceDropped()` before reset) → pull `preview_perf::snapshot` report → stop MDS.
- **Instrumentation required:** `presentation-trace.ts` ring (opt-in, bounded), `preview_perf` `PerfRing`, `FrameStream` counters, MDS.
- **Measurements collected:** `receive_us` spacing (frame receipt cadence), `parse_us`, `padding_us` (enqueue sink), `enqueue_us`, `ack_rtt_us`, `canvas_raf_observed_us - receive_us` lag (labelled rAF proxy), `monitor_presentation` state and `validForCurrentAsset`/`validForCurrentRequest` flags, `presentationTraceDropped()`, `gpu_complete_us` (expected 0 → reported `unavailable`).
- **Correctness assertions:** `presentationTraceDropped() == 0` during clean segments (or declared loss window); `valid_for_current_request` true for all steady-state frames outside defined seek-settle window; `monitor_presentation` reaches `displaying` and returns to it within defined seek-settle budget after each seek; zero `StaleGeneration` wrong-asset paint after seek settle.
- **Performance metrics:** Frame cadence interval p50/p95/p99, rAF-proxy lag p50/p95, ack RTT p50/p95, `frame_budget_miss_rate` from `preview_perf`.
- **Repetition and warm-up:** 10 s warm playback discarded; 3 measured 30 s segments × 3 runs if time/memory permit.
- **Failure criteria:** Frozen canvas (`monitorPresentation` stuck non-`displaying` > `PREVIEW_LIVENESS_MS = 1500` ms during playback), persistent `obsolete` asset after seek settle, trace dropped samples > 1% invalidating cadence claims (`unverified`).
- **Expected evidence:** `presentation_trace.json` per segment, `preview_perf` report JSON, MDS session dir, explicit note that physical display presentation and GPU completion were `unavailable`.
- **Dependencies:** L5 harness export bridge for `presentation-trace` and `preview_perf`.

---

## 4. Frame-rate pacing, drops, duplicates, stale, VFR/CFR (Domain 4)

### TC-PAC-01 — CFR pacing and drop/duplicate accounting under overload
- **Level / mode:** L3 (headless paced loop) + L5 cross-check in editor.
- **Objective:** Quantify frame-budget misses, coalesced drops, duplicates and stale frames when delivery or render exceeds budget.
- **Preconditions:** `CP-COMMON` (headless) or L5 gate (editor).
- **Fixture:** 30 fps CFR clip (and 60 fps CFR clip for 16.67 ms budget variant); heavy synthetic layer/effect load toggleable to induce controlled overload (e.g. switch from 1 light layer to 4 effect-heavy layers at t=10 s).
- **Exact workload:** 40 s playback: t=0–10 s light load baseline, t=10–25 s overload, t=25–40 s recovery back to light load.
- **Input parameters:** `fps = 30`, `budget_us = 33,333`, overload layer count `4`.
- **Steps:** Mark three phases via MDS markers / harness phase boundaries → record per-frame timestamps, identities, `coalesced`, `deadline_miss`, `superseded` flags → compute metrics per phase.
- **Instrumentation required:** `preview_perf` `FrameSample` (`deadline_miss`, `superseded`, `total_us`), MDS `delivery_take` coalesced count (structured or parsed in harness), `preview_diag` underrun counters.
- **Measurements collected:** `frame_interval_p50/p95/p99_ms`, `frame_budget_miss_rate`, `coalesced_count`, `duplicate_frame_rate`, `stale_generation_dropped`, recovery time after overload removed.
- **Correctness assertions:** No frame index skipped during light-load baseline beyond recorded drops/coalescing (accounting equation: `scheduled_unique_frames == delivered_unique + coalesced + explicitly_dropped`); no `generation` regression.
- **Performance metrics:** Budget miss rate per phase, p95 interval during overload, recovery time to steady cadence.
- **Repetition and warm-up:** 5 s warm play before t=0; 3 runs.
- **Failure criteria:** Accounting equation fails (unexplained frame loss — `failed_correctness`); permanent overload state after recovery phase (`inferred` scheduler starvation until corroborated).
- **Expected evidence:** Per-phase `FrameSample` slices and frame-accounting ledger CSV.
- **Dependencies:** Structured `coalesced` field export (or preview_diag equivalent).

### TC-PAC-02 — VFR vs CFR timestamp and frame pacing fidelity
- **Level / mode:** L2 (decoder/timebase level) + L5 (editor playback of VFR clip).
- **Objective:** Verify VFR source timestamps are preserved and not forced onto a constant-Δ grid, and quantify rational-fps rounding (29.97 fps).
- **Preconditions:** `CP-COMMON`.
- **Fixture:** VFR fixture with exact ground-truth PTS list (e.g. pattern: 3 frames at 1/60 s intervals, then 9 frames at 1/24 s intervals, alternating, total 600 frames) and 29.97 fps CFR fixture (`30000/1001`).
- **Exact workload:** Decode all frames sequentially via `FrameProvider`, record returned PTS; then play 20 s on timeline in editor (L5 arm) and compare delivered `timestamp_us` to source PTS mapping.
- **Input parameters:** VFR fixture seed pattern above; 29.97 fps rate `num=30000, den=1001`.
- **Steps:** Read ffprobe ground-truth PTS → run provider decode loop → compare index-to-PTS mapping and interval errors → editor playback run comparing `FrameSample.time_us` deltas to fixture expected intervals.
- **Instrumentation required:** `DecodeSample` / provider `get_frame` metadata + fixture ground-truth JSON.
- **Measurements collected:** Per-frame `returned_pts_ms` vs ground-truth PTS delta, `vfr_pts_deviation_ms`, rational frame index time error after 1,000 frames.
- **Correctness assertions:** Decoded frame count equals ground truth frame count; no duplicate PTS in sequential decode; VFR inter-PTS interval pattern preserved within decoder frame-interval rounding (half source tick); 29.97 fps frame `k` timestamp error `< 1 ms` after 1,000 frames (rational arithmetic check, not float ms accumulation).
- **Performance metrics:** Decode throughput on VFR (performance secondary; pacing correctness primary).
- **Repetition and warm-up:** 3 runs.
- **Failure criteria:** VFR flattened to uniform interval, drift accumulating linearly with frame index, dropped frames.
- **Expected evidence:** `pts_truth_vs_observed.csv` (frame index, truth PTS, observed PTS, error ms).
- **Dependencies:** VFR ground-truth generator in fixture spec.

### TC-PAC-03 — Seek storm, generation fencing and loop-wrap stale protection
- **Level / mode:** L5 (editor) with L2 support test on generation fences.
- **Objective:** Verify rapid seeks and loop wraps never present/deliver stale pre-seek frames and measure recovery.
- **Preconditions:** `CP-COMMON`; MDS + `preview_perf` + `presentation-trace` enabled.
- **Fixture:** 60 s timeline with 3 visually distinct media clips (solid colour codes 1, 2, 3 baked into fixture sources) at non-overlapping positions, plus loop region 10–14 s.
- **Exact workload:** 50 random seeks at 100 ms intervals (faster than decode) followed by 10 paced seeks at 1 s intervals; then 3 loop wraps; end with single seek to known colour region C and hold 3 s.
- **Input parameters:** `seek_burst_interval_ms = 100`, `paced_interval_ms = 1000`.
- **Steps:** Mark `storm_start` → issue 50 timed seeks (operator or harness dispatch loop via terminal script) → `storm_end` → final seek to C → hold 3 s → extract trace and check `valid_for_current_request` and clip colour on canvas sample after settle.
- **Instrumentation required:** `preview_diag` generation/ring outcomes, MDS `sh-delivery` events, `presentation-trace` validity flags (`valid_for_current_asset`, `valid_for_current_request` — `presentation-trace.ts:60–61`).
- **Measurements collected:** `first_frame_after_seek_ms` for paced seeks, stale-at-publish drop count, `validForCurrentRequest == false` samples outside seek-settle window, recovery duration.
- **Correctness assertions:** After the final 3 s settle, displayed frame belongs to colour C (`valid_for_current_asset == true`, pixel patch colour within tolerance of C); zero frames from generation `< current_generation` painted after fence check (unless ring `StaleGeneration` explicitly dropped before delivery).
- **Performance metrics:** Paced first-frame-after-seek p50/p95; post-storm recovery time.
- **Repetition and warm-up:** 5 warm seeks; 3 bursts.
- **Failure criteria:** Final canvas shows wrong clip/colour after 3 s (`CORRECTNESS_DEFECT` — cross-source contamination or dead delivery).
- **Expected evidence:** Trace JSON + final canvas pixel sample evidence + `preview_diag` ring outcome counts.
- **Dependencies:** `preview-trace` validity fields populated on real path (verify in pilot — test strings exist, runtime verification needed).

---

## 5. Colour science, pixel formats, bit depth, precision (Domain 5)

### TC-COL-01 — Conversion math unit/golden parity (matrix, range, transfer, primaries)
- **Level / mode:** L2/L1 / automatic (`cargo test -p ner-color` + new golden vector test).
- **Objective:** Verify YUV↔RGB conversion against independent reference formulas across BT.601/BT.709/BT.2020 matrices, limited/full range, SDR transfers.
- **Preconditions:** `CP-COMMON` (small memory footprint).
- **Fixture:** Synthetic YCbCr code-value grid: {0, 16, 32, 64, 128, 188, 235, 254, 255} luma × chroma combinations, plus HDR code points (64, 940 equivalents scaled per bit depth 10-bit/12-bit).
- **Exact workload:** Convert code values with explicit `Matrix`, `Range` and `Transfer` parameters (`color/src/spaces.rs` APIs) to float RGB and compare with independent test oracle formulas written directly from ITU-R constants (not calling production `ycbcr_to_rgb`).
- **Input parameters:** Matrices {BT.601, BT.709, BT.2020}, ranges {limited, full}, bit depths {8, 10, 12}; tolerance = 1.0 LSB of target bit depth (derived from quantization unit, not arbitrary).
- **Steps:** Generate code grid → run production conversion and independent oracle → assert max absolute error → run existing `spaces_tests`/`transform_tests`.
- **Instrumentation required:** None beyond test harness (pure function tests; timing unnecessary except micro-cost).
- **Measurements collected:** Max/mean error in linear RGB and LSB equivalents; conversion micro-throughput (secondary).
- **Correctness assertions:** All code points within derived 1 LSB quantization tolerance; out-of-range clamp behaviour explicit and consistent with `Range` contract; `from_code` unknown codes return `None` rather than wrong default matrix silently (verify actual `Option` behaviour).
- **Performance metrics:** Microseconds per Mpix for each format pair (`calculated` from timed batch / pixel count).
- **Repetition and warm-up:** 3 timed batches of 1 Mpx.
- **Failure criteria:** Any code point error > tolerance (`CONFIRMED DEFECT` class).
- **Expected evidence:** Test pass output + max error table per matrix/range.
- **Dependencies:** `ner-color` only (cheap compile).

### TC-COL-02 — End-to-end pixel format & bit-depth fidelity through decode → render → export (Rgba8 vs Rgba16Float)
- **Level / mode:** L2 (pipeline level) + external pixel oracle; L5 variant optional.
- **Objective:** Determine where 10-bit precision or colour tags are lost between source decode, canonical render, preview path and export path.
- **Preconditions:** `CP-COMMON`; release or explicitly labelled debug profile.
- **Fixture:** `FX-COL-10BIT-GRADIENT` (10-bit H.264 High10 and FFV1 10-bit with smooth 10-bit grey/colour ramps + solid colour patches with exact code values) and `FX-COL-709-SDR` / `FX-COL-601-SD` / `FX-COL-2020-HDR` (HDR probed — if HDR path unsupported, classify `UNSUPPORTED`/`UNVERIFIED` rather than failing silently).
- **Exact workload:** Decode source frames via canonical provider (`canonical_source_bits()` checked) → render through `Rgba16FloatQuality` and `Rgba8Fast` → export short segment (H.264 high-quality bitrate profile and FFV1 lossless if muxer supports) → decode exported file independently with `ffmpeg` CLI to RGB/RGBA raw.
- **Input parameters:** Bit depths {8, 10}, precision profiles {`Rgba8Fast`, `Rgba16FloatQuality`}, colour matrix tags {BT.709, BT.601, BT.2020 probe}.
- **Steps:** Record `ffprobe` source tags → decode first/mid frame via app pipeline and save raw RGBA16/RGBA32F reference → export segment → external `ffmpeg` decode output → compare patch RGB values and gradient quantization steps.
- **Instrumentation required:** Pipeline stage/precision path config (`rendering_profile`), `PixelFormat` (`color/src/frame.rs:49`), external `ffmpeg`/`ffprobe` oracle (not app's capped preview decoder for validation — avoids `PERF-001` class blind spot).
- **Measurements collected:** `source_pix_fmt_tag`, `canonical_source_bits()`, `internal_pixel_format`, `patch_rgb_error_max`, `patch_rgb_error_mean`, `precision_bits_effective` (ramp steps), `output_color_metadata`.
- **Correctness assertions:** (a) `canonical_source_bits()` returns ≥ 10 for 10-bit source on canonical path (contract gate per `types.rs`); (b) 8-bit source decoded and exported without matrix/range swap (`patch_rgb_error` within codec quantization tolerance measured from lossless FFV1 round-trip baseline); (c) output `color_space`/`color_primaries` tags match expected output space (never wrong BT.601 on HD export without explicit tag); (d) 10-bit gradient through `Rgba16FloatQuality` preserves more than 256 distinguishable code levels (catches hidden 8-bit truncation); (e) container pixel tags alone are never accepted without patch pixel check.
- **Performance metrics:** Per-stage cost comparison between `Rgba8Fast` and `Rgba16FloatQuality` (`media_upload` bytes differ — report both).
- **Repetition and warm-up:** 3 export runs per cell after 1 warm init run.
- **Failure criteria:** Wrong colour matrix/range shift on patches, hidden 8-bit truncation in canonical/precision path, output colour tags mismatched to rendered pixels.
- **Expected evidence:** Patch measurement table + gradient histogram/step-count plots data + `ffprobe` stream JSON + raw frame SHA-256 manifest.
- **Dependencies:** Canonical provider test API + external `ffmpeg` raw frame decode script.

### TC-COL-03 — HDR / transfer function capability gate (PQ / HLG probe)
- **Level / mode:** L2 / automatic capability probe.
- **Objective:** Determine whether BT.2020 PQ / HLG paths work end-to-end or only exist as enum variants in `spaces.rs`.
- **Preconditions:** `CP-COMMON`.
- **Fixture:** Synthetic BT.2020 PQ ST.2084 and BT.2020 HLG clips (encoded only if FFmpeg build supports PQ/HLG colour tag flags — verify with test encode and `ffprobe` tag readback).
- **Exact workload:** Probe metadata tags (`Matrix`/`Transfer`/`Primaries` `from_code` lookup for codes 9 BT.2020, 16 PQ, 18 HLG) → decode via `FrameProvider` → render and measure patch values.
- **Input parameters:** 3 colour combinations: BT.709 SDR (control), BT.2020 PQ, BT.2020 HLG.
- **Steps:** `ffprobe` verify tag write succeeded (never assume encoder wrote tags) → decode via app provider → measure output patch values and compare against SDR-only baseline to see if transfer function is applied or ignored.
- **Instrumentation required:** `ner-color` `from_code` + runtime decode path config readout.
- **Measurements collected:** Applied matrix/transfer codes (from runtime path or probe instrumentation), patch RGB output.
- **Correctness assertions:** Capability outcome assigned strictly: `SUPPORTED_END_TO_END` (transfer applied correctly to patch values), `DECODER_LEVEL_ONLY` (decodes to RGB but transfer/tag ignored or clamped — classified partial, never full HDR support), or `UNSUPPORTED`.
- **Performance metrics:** None (capability gate).
- **Repetition and warm-up:** 2 runs.
- **Failure criteria:** Report generation would label HDR supported while patch shows PQ curve ignored — gate blocks that report claim.
- **Expected evidence:** HDR capability classification record with pixel measurements and `ffprobe` JSON.
- **Dependencies:** `spaces.rs` codes verified.

---

## 6. Audio decode, mixing, buffering, underruns, A/V sync (Domain 6)

### TC-AUD-01 — Live audio continuity, underrun counting and auto-pause under CPU load
- **Level / mode:** L2 (headless `AudioSession` tests — existing `octavius-playback` suite) and L5 (real audio device playback).
- **Objective:** Verify underrun detection, window accounting and auto-pause behaviour, and measure live playback underruns on realistic timeline load.
- **Preconditions:** `CP-COMMON` for headless; L5 requires real Windows audio output device active (device name/rate recorded — silent/no-audio-device environment must be reported as `UNVERIFIED`, never pass with 0 underruns if device wasn't running!).
- **Fixture:** Timeline with 2 overlapping 48 kHz stereo WAV clips (continuous sine + amplitude modulated envelope so gaps are detectable), and known click pulse every 1,000 ms for alignment.
- **Exact workload:** Headless: simulate overloaded prep (`audio_session.rs` line ~358 explicitly supports overloaded machine test path). L5: play 60 s with and without concurrent decoder load (1 vs 8 streams).
- **Input parameters:** 48 kHz sample rate, 60 s window, `load_streams ∈ {0, 1, 8}`.
- **Steps:** Start session → record baseline `underruns` and `underrun_window_count` → run window → read stats and `underrun_autopaused` → for L5 also sample audio playhead every 100 ms to check continuity.
- **Instrumentation required:** Verified `AudioSession` public API: `stream_stats()` (`:3795`) → `StreamStats.underruns` (silence-filled audio frames, NOT discrete events), non-destructive `StreamStats.underrun_autopaused` (`:1502`, `:3849`), `clock_playhead_ms()` (`:2675`) / `playhead_ms()` (`:2668`), `consumed_source_frames` (`:1530`); `was_underrun_autopaused()` (`:3894`) is read-and-reset (call once at window end). `underrun_window_count` (`:382`) is private; `inject_worker_delay_ns`/`arm_perf_recording` are `#[cfg(test)]` (in-crate unit test only). Avoid lock-taking `record_perf` during timing-sensitive pass unless A/B measured.
- **Measurements collected:** `audio_underrun_frames` (`calculated` ms via `frames * 1000 / SESSION_RATE`), `underrun_autopaused`, audio playhead advance per 100 ms vs 100 ms expected, audio callback CPU (if non-blocking telemetry path confirmed; real-device absence → `UNVERIFIED`).
- **Correctness assertions:** Headless synthetic overload increments underrun counters as designed and triggers auto-pause at threshold; real-device playback playhead advances monotonically by wall duration ± buffer tolerance; underruns = 0 on clean baseline without concurrent load.
- **Performance metrics:** Underruns/min under load levels; playhead slip rate ms/min.
- **Repetition and warm-up:** 5 s warm playback discarded; 3 runs of 60 s per load level.
- **Failure criteria:** Audio callback crash/panic, negative playhead jump during linear playback, auto-pause with underrun count 0 (counter inconsistency).
- **Expected evidence:** Stats deltas per window + playhead trace CSV + recorded audio device metadata.
- **Dependencies:** Avoid running full `octavius-playback` lib suite in default parallel mode for timing (historical 450 s runtime, filter to `audio_session` tests to save time — single filtered invocation, not repeated).

### TC-AUD-02 — A/V synchronization drift over continuous playback and after seeks
- **Level / mode:** L5 / **actual editor + audio device required**.
- **Objective:** Measure signed audio-vs-video offset on a deterministic lip-sync clapper fixture without inferring sync from smooth video.
- **Preconditions:** L5 gate + audio device verified producing sound (non-zero output meter or loopback check if available; otherwise mark unverified physical audio); clock/pair capture method validated.
- **Fixture:** `FX-AV-SYNC-720P30` — video shows frame-number flash / white frame every 1.0 s, audio emits 1 kHz 5 ms click at exact same timestamps; PTS map in fixture JSON.
- **Exact workload:** Play 60 s continuously (check drift), then 20 seeks to non-keyframe positions followed by 5 s playback each (check post-seek resync).
- **Input parameters:** Flash period 1,000 ms, audio click 1 kHz 5 ms.
- **Steps:** Start playback with MDS marker → sample pairs of (`audio_playhead_ms`, latest canvas-painted frame `timestamp_us` + paint timestamp) at 20 Hz from existing frontend state (`notePresentedFrame` / `webgpu-preview-state` + audio session playhead query) → compute `av_offset_ms` for flash frames near click times → repeat after seeks.
- **Instrumentation required:** `N-08` paired sampler: audio playhead readout via verified `AudioSession::clock_playhead_ms()`/`playhead_ms()` (non-callback-blocking; `consumed_output_frames` does not exist) paired with canvas frame `timestamp_us` at `notePresentedFrame` / `presentation-trace` boundary. A/V sync pairs must be matched to **paired flash frame `k_m = ceil(m*fps_num/fps_den)`** from the fixture `av_sync_events` manifest, subtracting exact fixture quantization `flash_pts_ms(k_m) - m*1000` (rational-rate fixtures `30000/1001` and `24000/1001` included; never `frame_index % 30`). Requires small bridge or sampling script using existing read endpoints (N-08).
- **Measurements collected:** `av_offset_ms` distribution overall and in 10 s windows (digital pipeline offset only unless loopback hardware exists), `audio_playhead_position_ms` slope vs wall clock (`drift_ms_per_min`), post-seek offset settle time.
- **Correctness assertions:** Offset sign convention documented; mapped to paired `av_sync_events[m]` (flash frame `k_m` + audio click sample `m*sample_rate`), not nominal `m*1000`; steady-state window mean offsets within declared acceptable lip-sync window (numeric target `REQUIRES_OWNER_APPROVAL` — reported as measured distribution until approved); no monotonic drift exceeding window slope after seek; physical acoustic/HDMI chain `unavailable` without loopback rig.
- **Performance metrics:** Offset mean/p95 absolute, drift slope ms/min, post-seek settle ms.
- **Repetition and warm-up:** 5 s warm; 3 full runs.
- **Failure criteria:** Monotonic drift accumulating across 60 s; persistent wrong-offset after seek not converging; audio device absent (mark `UNVERIFIED`, never PASS).
- **Expected evidence:** Sampled offset time series + window stats + explicit epistemic tags (`measured_direct` for clocks, `inferred` for physical sound emission without loopback).
- **Dependencies:** Small non-blocking playhead/frame pair readout.

### TC-AUD-03 — Export audio pre-pass cost and bit-exact parity
- **Level / mode:** L2 / automatic (offline export audio pipeline test).
- **Objective:** Measure duplicate audio decode/resample pre-pass (`PERF-004`) and prove optimization preserves bit-exact PCM when unnormalized, or isolate the exact pass causing non-parity.
- **Preconditions:** `CP-COMMON`.
- **Fixture:** Projects with 10, 50, 200 short audio clips (5–10 s WAV and AAC clips at 44.1 kHz and 48 kHz, some with crossfades/volume curves, some with and without normalize/loudness effects).
- **Exact workload:** Render full export audio stream to PCM buffer/file; run twice: (a) current code baseline, (b) after any future conditional-prepass change (A/B qualification, not implementation now). Record pre-pass vs streaming split.
- **Input parameters:** `clip_counts = {10, 50, 200}`, `normalize = false` and `true`, `reps = 5`.
- **Steps:** Warm filesystem cache once (excluded) → run offline audio mix with new `audio_prepass_ms` / `audio_stream_ms` StageGuards (or harness timers around phases in test build) → write float32 PCM to temp file → compute SHA-256 of canonical PCM float bits → compare across runs and between paths.
- **Instrumentation required:** Sub-timers in `render_audio_streaming` / `ClipVoice` phases (instrumentation item I-AUD-1).
- **Measurements collected:** `audio_export_prepass_ms`, `audio_export_stream_ms`, `audio_mix_ms`, `audio_pcm_hash_parity`, process peak RSS, `SourceKind::Whole` non-Symphonia whole-file memory (`DecodedAudioCache` retained bytes).
- **Correctness assertions:** PCM hash identical across repeated runs of same path; for unnormalized clips pre-fix vs post-fix hashes bit-exact; for normalized clips LUFS/loudness within defined loudness tolerance measured by existing audio tests (`audio_mixer_test.rs`); exported audio sample count matches expected duration × sample rate within codec frame rounding tolerance explicitly recorded.
- **Performance metrics:** Pre-pass fraction of `audio_mix` time; scaling ratio `mix_ms(200) / mix_ms(10)` vs clip count.
- **Repetition and warm-up:** 1 warm run + 5 measured runs.
- **Failure criteria:** Non-deterministic PCM hash across identical runs; NaN/Inf samples in output PCM (assert all samples finite); unbounded memory growth with non-Symphonia `SourceKind::Whole` files on 4-hour project.
- **Expected evidence:** Timing breakdown JSON + PCM SHA-256 manifest + sample count check.
- **Dependencies:** `ner-audio` / `audio` integration test target (no shell link).

---

## 7. Effects, compositing, transitions, captions, masks, AI inference (Domain 7)

### TC-FX-01 — Layer and effect scaling matrix with output correctness
- **Level / mode:** L2 / automatic (CPU `ner-renderer` + GPU `ner-gpu` comparison harness).
- **Objective:** Identify which effects/transitions cause stage spikes and whether CPU and GPU produce matching images.
- **Preconditions:** `CP-COMMON`; discrete GPU verified.
- **Fixture:** Composition with 1, 2, 4, 8 video layers + parameter sweep of individual effects (brightness, blur, hue-rotate, curves, transform/scale/rotate, opacity keyframes), transitions (cross-dissolve, wipe, slide — from `transitions_registry`), grading LUT.
- **Exact workload:** Render 60 frames across transition boundary and 60 frames steady-state per effect/layer configuration on CPU and GPU; run caption overlay variants (0, 10, 50 text items on screen).
- **Input parameters:** Layer counts {1,2,4,8}; effect sets enumerated; `Rgba16FloatQuality` and `Rgba8Fast` separately.
- **Steps:** Render CPU reference and GPU frame sequences → compute per-pixel difference metrics → record per-stage timing (`raster.effects`, `composite`, `grading`) and `gpu_submits_per_frame` → repeat per configuration.
- **Instrumentation required:** `StageGuard` sub-stage timers, `ner-gpu` executor instrumentation counter for `queue.submit` (proposed small atomic counter), caption stage timer.
- **Measurements collected:** Stage p50/p95/max ms, `gpu_submits_per_frame`, `cpu_gpu_parity_max_delta`, `effect_layer_throughput` curve.
- **Correctness assertions:** CPU vs GPU difference within precision profile tolerance on every pixel (define per-pixel max LSB tolerance derived from FP16 vs u8 rounding — no silent hue/matrix corruption); transition endpoints match pure start/end states at t=0 and t=1; caption text hash/layout matches expected cue positions (no clipping unless `overflow: clip` expected — can use `visual.rs` rules for layout evidence on headless bbox only if applicable, otherwise pixel bbox check).
- **Performance metrics:** Per-effect added ms/frame over baseline; max frames within 33.33 ms for layer count `L`.
- **Repetition and warm-up:** 10 warm frames; 5 runs.
- **Failure criteria:** Shader corruption (like historical `hue-rotate` `sin_a` bug), solid/opacity FP16 mismatch, uncapped error > tolerance.
- **Expected evidence:** Effect/layer matrix CSV with parity deltas and stage timings.
- **Dependencies:** `ner-gpu` and `ner-renderer` tests/examples.

### TC-FX-02 — Mask cache bounds, pressure eviction and cache coherency
- **Level / mode:** L2 / automatic (tests + mask workload example; avoids live AI model download if models absent by testing `MatteCache` directly and real inference path separately if model assets present).
- **Objective:** Re-verify `PERF-003` closure at runtime under memory pressure and prove shared `AppState` invalidation actually invalidates cached mattes.
- **Preconditions:** `CP-COMMON`; real model path marked `UNVERIFIED` if model weights are absent (do not substitute mock as end-to-end model proof).
- **Fixture:** Synthetic matte bitmaps of 1080p and 4K size; real model inference segment subset if weights present.
- **Exact workload:** Insert mattes until bytes reach 1.2× configured `byte_budget`; switch OAMR pressure tier to Elevated/Critical via test hooks (existing pressure test helpers) and force admission/eviction; access cached mattes concurrently from render + writer threads; invalidate shared `AppState` range via `octavius_mask_invalidate_range` path and query old keys.
- **Input parameters:** `byte_budget` default from `cache.rs`; `threads = 8`; `entries` sized to exceed budget.
- **Steps:** Populate → measure `retained_bytes` peak → assert ≤ budget (plus documented entry-granularity allowance measured and stated) → trigger Critical tier admission → assert eviction reduces retained bytes → run coherency test against shared `AppState` cache (regression guard for historical `mask_intel.rs` creating a new empty `MatteCache::new()` no-op bug — verify current code calls shared cache).
- **Instrumentation required:** `MatteCache` retained bytes + budget readout, proposed hit/eviction counters, `global_resource_snapshot()` tier/bytes.
- **Measurements collected:** Peak/retained `matte_cache` bytes, eviction count, `cache_hits`/`cache_misses`, concurrent get/put latency, invalidation stale-hit count.
- **Correctness assertions:** Retained bytes bounded under pressure; 0 hits returned for invalidated frame ranges; coherency between render cache and matte cache maintained (existing 7-step Arc-aware test scenario extended to runtime concurrent load).
- **Performance metrics:** Put/get latency p50/p95 under eviction pressure; eviction scan time.
- **Repetition and warm-up:** 5 runs.
- **Failure criteria:** Budget exceeded without eviction, stale matte served after invalidation, deadlock under concurrent get/invalidate (run with test timeout).
- **Expected evidence:** `ner-mask-intel` test logs + cache accounting JSON + targeted shell cache test result (single targeted shell test only if shared `AppState` path requires it).
- **Dependencies:** Targeted shell test linker memory risk noted; prefer crate-level test on `MatteCache` + non-AppHandle unit test on helper.

### TC-FX-03 — AI mask segmentation and tracking latency / cancellation
- **Level / mode:** L2 (if models local) and L5 (actual editor). **Conditional on local model weights present.**
- **Objective:** Measure real model preprocess → inference → postprocess → cache stages and verify cancellation latency.
- **Preconditions:** `CP-COMMON`; model files discovered locally (record SHA-256); if absent, scenario records canonical `status = "aborted_preflight"` with `reason = "MODEL_WEIGHTS_UNAVAILABLE"` and TC verdict `UNVERIFIED` — never runs mock and claims model speed.
- **Fixture:** 10-frame and 120-frame 720p clips with clear moving foreground object (synthetic shape with distinct colour against flat background — known ground-truth mask IoU!).
- **Exact workload:** 30 single-frame segment calls at random frames; 5 tracking sequences of 60 frames with cancel after 500 ms.
- **Input parameters:** `frames = 30` segment, `seq_len = 60` track, `cancel_delay_ms = 500`.
- **Steps:** Warm 3 calls → measure per-call stages → run cancellation → measure time from cancel signal to worker quiescence and GPU resources released.
- **Instrumentation required:** MDS spans exist (`octavius_mask_segment_frame` etc.); add preprocess/model/postprocess timers inside `mask-intel` provider.
- **Measurements collected:** Total and sub-stage inference ms, `MatteCache` bytes before/after, cancellation latency ms, peak CPU/GPU RAM.
- **Correctness assertions:** Mask IoU against known synthetic shape exceeds fixture-derived threshold (e.g. > 0.85 for clean geometric shape — IoU math verified); cancelled tasks leave zero running inference after join; cached matte matches fresh uncached matte pixel-for-pixel.
- **Performance metrics:** Inference p50/p95 ms; cancel p95 latency; cache hit speedup ratio.
- **Repetition and warm-up:** 3 warm calls; 5 runs (L5: 2 runs of 30 calls).
- **Failure criteria:** IoU below threshold on clean geometric fixture, cancellation never terminates, retained GPU/RAM grows per call without bound.
- **Expected evidence:** Stage timing JSON + IoU report + post-cancel resource series.
- **Dependencies:** Local model weights.

---

## 8. Export, encoding, muxing, audio, validation (Domain 8)

### TC-EXP-01 — Historical export throughput reproduction and stage decomposition
- **Level / mode:** L1/L2 (binary harness) / automatic — `export_profile` rebuilt from current source in **release** profile with SHA recorded.
- **Objective:** Reproduce 360p 17.5 FPS, 720p 22.7 FPS, 720p multilayer 11.5 FPS and stage costs; separate fixed init/validate overhead from steady-state per-frame cost.
- **Preconditions:** `CP-COMMON`; release build; free RAM ≥ 3.0 GiB; encoder resolved explicitly (`libx264` default — record encoder list via `-encoders` and assert libx264 chosen, never silently substituted).
- **Fixture:** Built-in synthetic multilayer generator used by `export_profile.rs` (lines 154+ — inspect exact generator to freeze media parameters: resolution, 10-bit FFV1 + brightness + global grading, 2 video layers per historical description; also external fixture variant using `FX-H264-1080P30` for real decode path).
- **Exact workload:** Three historical workloads:
  - W1: `640×360`, 30 fps, 60 frames, single layer;
  - W2: `1280×720`, 30 fps, 120 frames, single layer;
  - W3: `1280×720`, 30 fps, 60 frames, `MULTILAYER=1` (2 layers + 10-bit FFV1 + effects + grading).
  Use `OCTAVIUS_PROFILE_RUNS` inside process **and** 5 fresh-process runs (separates in-process repeat from cold start).
- **Input parameters:** Env `OCTAVIUS_PROFILE_W/H/FPS/FRAMES/MULTILAYER`, `OCTAVIUS_EXPORT_PROFILE=1`, `OCTAVIUS_PROFILE_RENDERING` set explicitly and recorded (do not rely on default).
- **Steps:** Fresh process → run with profiling enabled → save stage output and exported file → run external `ffprobe`/`ffmpeg` verification after timing window → delete or retain artifacts per retention policy.
- **Instrumentation required:** Existing `StageGuard` timers in `pipeline.rs` + per-frame `render_eval` duration series if needed for p95 (currently baseline reports avg/max) + external process sampler for peak working set/private bytes.
- **Measurements collected:** `export_job_total_ms` (`pipeline_total`), `export_end_to_end_fps` (`calculated` = frames/wall s), `pipeline_init_ms`, `build_provider_map_ms`, `audio_mix_ms`, `render_eval` avg/max (+ p50/p95 if per-frame exported), `raster.*` sub-stages, `frame_encode_write_ms`, `mux_and_encode_ms`, `ffprobe_validate_ms`, `readback_bytes`, peak working set/private bytes.
- **Correctness assertions:** Process exit 0; independent `ffprobe -count_frames` equals expected frame count (60/120); container duration equals frames/fps within half-frame + timebase tolerance; decoded PTS monotonic; exported patch colours match expected composition (`output_visual_psnr_db` above threshold derived from codec settings); container resolution equals requested W×H.
- **Performance metrics:** End-to-end FPS, steady-state render FPS (`1 / render_eval_avg`), fixed overhead seconds/job (`pipeline_init + build_provider_map + ffprobe_validate`).
- **Repetition and warm-up:** 1 warm process (discarded) + 5 fresh-process measured runs; internal `RUNS` reported individually, never averaged away.
- **Failure criteria:** Wrong frame count/duration/resolution, non-monotonic PTS, validation failure, missing stage timers. Performance differences vs historical are reported as regression observations only if equivalence key matches (engine FFmpeg 9.0.2 pinned pair matches historical `3256173f…` when child `PATH` is pinned to 9.0.2 so `ffprobe`/`ffmpeg` subprocesses do not silently use PATH 8.1.2; code-diff and profile differences still labelled explicitly).
- **Expected evidence:** Per-run `export_stages.json` (canonicalized from `profile.rs` output), `ffprobe` JSON, external sampler CSV, equivalence key.
- **Dependencies:** `export_profile` release build (one-time rebuild when free RAM ≥ 3.0 GiB).

### TC-EXP-02 — Resolution gate incl. 1440p/4K validation and `PERF-001` regression guard
- **Level / mode:** L2 / automatic (`ner-runtime` validate tests + `export_profile` run at 2560×1440 and 3840×2160 on representative short clips).
- **Objective:** Verify `PERF-001` fix at runtime on real exports above 1080p and confirm pixel dimensions of validation decode match probed output.
- **Preconditions:** `CP-COMMON`; 4K short duration (e.g. 30 frames) to bound memory/time; free RAM ≥ 3.0 GiB.
- **Fixture:** Single-layer and 2-layer test compositions at 1920×1080, 2560×1440, 3840×2160.
- **Exact workload:** Export 30-frame MP4 at each resolution; verify temp file promoted to final path and passes independent `ffprobe` and full-frame decode.
- **Input parameters:** Resolutions as above, `frames = 30`, codec H.264 (plus HEVC probe only if explicitly enabled — no silent encoder substitution).
- **Steps:** Export with `OCTAVIUS_EXPORT_PROFILE=1` → inspect `validate_export_output` result → independently `ffprobe` width/height and decode frame 0 with `ffmpeg -vf scale=...` (no preview cap) → compare raw frame byte length to W×H×4 (or expected pix_fmt size) and patch pixels.
- **Instrumentation required:** Export `StageGuard` (`ffprobe_validate`), harness external `ffmpeg` decoder.
- **Measurements collected:** Export stage times, validate time, `output_frame_count`, decoded frame byte size vs expected, peak RSS/private bytes.
- **Correctness assertions:** Exit 0 and final file exists (not deleted by validation failure); `decoded_bytes == expected_full_res_bytes`; duration within tolerance; patch colours match reference.
- **Performance metrics:** `ffprobe_validate_ms` share of total; memory peak scaling with pixels.
- **Repetition and warm-up:** 3 runs per resolution.
- **Failure criteria:** Any 1440p/4K export rejected by validator while `ffprobe` confirms valid dimensions (`CORRECTNESS_DEFECT`).
- **Expected evidence:** Validation test results + external decode byte counts + `ffprobe` streams.
- **Dependencies:** `ner-runtime` `validate` tests (no shell build) + release example.

### TC-EXP-03 — Codec/container/audio combination integrity and muxer lifecycle under failure
- **Level / mode:** L2 / automatic (`ner-muxer` streaming mux tests + pipeline export combinations).
- **Objective:** Verify muxer stdin streaming lifecycle, stderr drain, cancellation/timeout kill-reap and audio/video mux sync on real short exports.
- **Preconditions:** `CP-COMMON`.
- **Fixture:** Projects with video + stereo audio, audio-only export (if supported), video-only export, multi-audio-track mix; induced encoder failure (invalid output dir read-only / killable child / injected bad frame format in test).
- **Exact workload:** 5 normal exports (H.264/AAC MP4 at 360p/720p/1080p; also verify non-default accelerators are opt-in only — assert no silent hardware encoder substitution); 5 cancel mid-export runs (cancel at 20%, 50%, 80% progress); 3 forced stdin write failure tests.
- **Input parameters:** Cancel progress fractions {0.2, 0.5, 0.8}; timeout per test 60 s (safety harness bound).
- **Steps:** Run export → cancel via public cancel API → await job completion/cancelled state → snapshot process list for surviving `ffmpeg` children from this job → inspect output temp files and final path state.
- **Instrumentation required:** `muxer` child PID tracking / test handles, MDS `export_cancel` point + `export_job` span if run with MDS, external process sampler by PID.
- **Measurements collected:** Cancel-to-joined latency (`shutdown_latency_ms`), surviving child count (`orphan_children_after_stop`), stderr capture size, mux `mux_and_encode_ms`, temp file cleanup.
- **Correctness assertions:** Zero surviving `ffmpeg` children after cancel+join; no deadlock on stderr pipe during long runs (stderr size > pipe buffer 4–64 KB — muxer stderr drain test with verbose `-loglevel debug` or synthetic stderr flood in muxer unit test); failed/cancelled job never overwrites an existing valid destination file; successful exports have `abs(audio_duration - video_duration)` within declared mux tolerance and audio PCM finite/non-silent when input non-silent.
- **Performance metrics:** Cancel latency p50/p95/max; audio-video duration delta ms.
- **Repetition and warm-up:** 5 cancel runs per fraction (repetition already across 5 runs).
- **Failure criteria:** Any orphan child or overwrite of valid file or deadlock at timeout (`CORRECTNESS_DEFECT` / `failed_correctness`).
- **Expected evidence:** Process-tree snapshots pre/post cancel + muxer test output + media stream durations from `ffprobe`.
- **Dependencies:** `ner-muxer` tests (cheap) and `ner-runtime` lifecycle tests.

### TC-EXP-04 — Preview vs export visual and colour consistency
- **Level / mode:** L2 (render pipeline comparison) + L5 spot check in editor.
- **Objective:** Detect divergence between what user sees in preview and what export produces for the same timeline frame.
- **Preconditions:** `CP-COMMON`; `preview_perf` capture path or exported preview frame PNG/RGBA obtainable; note preview path may use preview decode `max_edge` and `Rgba8Fast` while export uses full-res — differences must be explained by named boundary, not ignored.
- **Fixture:** Timeline containing effects, transition, caption, colour grade, opacity/transform keyframes at known times; source media colour patches.
- **Exact workload:** Capture frames at t = 0.5 s, 2.0 s, 5.2 s (transition midpoint), 8.0 s via canonical preview render pipeline (`RenderPipeline` configured for preview target) and via export pipeline for same project; compare full frames.
- **Input parameters:** Frame timestamps fixed to exact integer frame indices of project rate; precision profiles recorded for each.
- **Steps:** Render canonical preview frames to RGBA buffer (headless render API, no screenshot of monitor unless L5 arm) → export MP4 → extract exact frame indices from MP4 with `ffmpeg -vf select='eq(n,idx)'` → compare per-patch mean RGB and PSNR.
- **Instrumentation required:** Existing render/export pipeline APIs; `ner-color` pixel readout; external `ffmpeg` frame extraction.
- **Measurements collected:** Mean absolute RGB delta per patch, PSNR dB, structural difference map bounding boxes (where differences occur: edges/text vs whole frame vs colour cast).
- **Correctness assertions:** Global colour-cast absence (mean delta per channel consistent within tolerance); difference magnitude and location classified (`precision difference`, `decode cap scaling difference` — normal vs `colour/timing/effect mismatch` — defect); mismatch reports must cite which pipeline configs differed.
- **Performance metrics:** Time to render canonical preview frame vs export render frame (secondary).
- **Repetition and warm-up:** 2 runs.
- **Failure criteria:** Whole-frame colour shift (matrix/range mismatch) or wrong frame content at timestamp (frame selection/timebase mismatch).
- **Expected evidence:** Per-timestamp comparison metrics + difference images (small PNGs stored outside repo or in run bundle) + config dump of both paths.
- **Dependencies:** Headless canonical preview render entry point (avoid `render_monitor_with_providers` trap path that builds font store/CPU renderer each call — `details.md` warns of this; use `render_monitor_with_cached_resources` or `PreviewRenderContext`).

---

## 9. Memory, caches, allocations, ownership, reclamation (Domain 9)

### TC-MEM-01 — Cache byte budget and pressure scaling across all OAMR caches
- **Level / mode:** L2 / automatic (`cargo test` per crate: `octavius-playback` FrameCache filtered test, `ner-renderer` TemporalFrameCache, `ner-audio` cache tests with `global_audio_cache_test_lock` or serialized `--test-threads=1`, `ner-mask-intel`).
- **Objective:** Verify byte budgets, hit/eviction behaviour and `Critical` tier scaling, and quantify cache hit copies (`PERF-009`).
- **Preconditions:** `CP-COMMON` (L2 RAM ≥ 3.0 GiB). Use **serialized cache tests** where global caches exist (`--test-threads=1`) or per-cache lock — known hygiene rule (`PERF-011`).
- **Fixture:** Synthetic frames (`1080p RGBA8` = 8.29 MB each) and audio buffers sized to exceed cache budgets by 1.5×.
- **Exact workload:** Fill each cache to > budget → verify eviction; fill working set of N unique items (slightly > budget), then loop repeatedly to measure LRU hit rate and thrash vs sequential loop; switch pressure to Critical and insert more.
- **Input parameters:** `working_set_factor ∈ {0.5, 1.0, 1.5, 3.0}` of budget bytes.
- **Steps:** For each cache instance in isolation (no process-global interference) → run workload → read retained bytes and budget → compare hit rates and record copy bytes on hit.
- **Instrumentation required:** Relaxed-atomic cache counters (`hits`, `misses`, `evictions`, `insertions` — instrumentation item I-MEM-1); retained bytes from OAMR `SubsystemAccounting` or `retained_bytes` field.
- **Measurements collected:** `cache_hits`, `cache_misses`, `cache_evictions`, `cache_insertions`, retained bytes peak/current, `byte_budget`, `cache_deep_copy_bytes` (from return-path instrumentation or size arithmetic verified by allocation counter).
- **Correctness assertions:** `retained_bytes <= effective_budget` (with `effective_budget = budget` Normal, `budget/2` Critical per `frame_cache.rs:680` — assert documented policy for each cache, not assume all equal FrameCache); OAMR category accounting returns to baseline after cache drop (`add_subsystem_bytes` balanced — no accounting leak); cache hits return identical content bytes to inserted values.
- **Performance metrics:** Hit rate per working-set factor; mean get latency on hit (with copy cost visible in `Rgba8`/f32 copies).
- **Repetition and warm-up:** 1 warm fill pass; 5 runs of measurement cycles.
- **Failure criteria:** Accounting imbalance (`subsystem_bytes` ≠ 0 after drop of all cache contents), budget violation, hit content corruption, data race/deadlock under serialized and threaded stress.
- **Expected evidence:** Per-cache CSV + OAMR `SubsystemMemory` before/after balance table.
- **Dependencies:** Crate-local tests; avoid shell test binary.

### TC-MEM-02 — Cancellation and close retention (decode, render, export, mask)
- **Level / mode:** L2 (export/decode headless cancel) and L5 (editor close project / remove media).
- **Objective:** Determine whether resources retained after cancel/close return to baseline and within what delay.
- **Preconditions:** `CP-COMMON`; record baseline after warm-up idle; MDS off on primary retention arm (D13 — MDS allocations contaminate leak slopes).
- **Fixture:** Project with multiple media providers and cached frames/mattes; 30-cycle open→play/decode→cancel→close→remove cycle.
- **Exact workload:** Repeat 30 times: open providers/project → decode 300 frames (or play 5 s) → cancel immediately → close/remove → trigger available public cleanup/reclaim API (no direct private cache manipulation in L5) → sample resources at +1 s, +5 s, +15 s after close.
- **Input parameters:** `cycles = 30` measured (canonical across Catalog, ExecSeq §5 Stage 8B, Gap N-10 and Document 7 D.9/D.12), `warmup_cycles = 2`, `settle_delays_s = {1, 5, 15}`.
- **Steps:** Record pre-cycle baseline (private bytes, working set, handle/thread count, OAMR 14 categories, `ffmpeg` child count) → run cycles with periodic OAMR/private byte samples → after cycle 30 apply settle samples → compute retained bytes and slope per cycle (moving-block bootstrap CI).
- **Instrumentation required:** `global_resource_snapshot()` (OAMR categories), Win32 process memory/handle/thread counters (`N-01`), external child process snapshot by PIDs; optional MDS resource series for separate L5 Arm L only.
- **Measurements collected:** `oamr_subsystem_bytes` trajectory per category, `process_private_bytes`, `process_working_set_bytes`, handle/thread counts, child process count before/during/after, `reclaims_triggered`, `post_cleanup_retention_ratio`.
- **Correctness assertions:** OAMR accounted bytes for close-owned categories return to baseline (± small explicitly documented resident cache portion such as shared provider memo — each category's expected retained policy stated before run); zero child processes surviving after close+cleanup; zero monotonic linear increase in OAMR total across all 30 cycles that fails to plateau by cycle 30 (or flagged as potential leak requiring follow-up).
- **Performance metrics:** Cancel-to-release latency for decode memory and child processes; OAMR bytes retained per completed cycle (slope bytes/cycle with moving-block CI).
- **Repetition and warm-up:** 2 warm cycles discarded; 30 measured cycles.
- **Failure criteria:** Orphaned child processes; OAMR accounting bytes remaining > 0 for a fully dropped category; OAMR bytes rising every cycle with non-plateauing linear slope and flat cache hit counts (suggestive leak — `RESOURCE ANOMALY`, `inferred` until heap trace).
- **Expected evidence:** Per-cycle time series + pre/post table per OAMR category + child PID list diffs.
- **Dependencies:** Public close/cancel APIs callable from harness or L5 MDS/operator sequence.

### TC-MEM-03 — Admission gate, `Exempt` vs `Registered` reclaimer policy audit
- **Level / mode:** L2 / automatic (`ner-protocol` resource pressure tests + targeted cache tests).
- **Objective:** Verify `SubsystemMemory` Exempt and Registered policies behave as documented when pressure rises, and admission denial works for `NonEssential` vs `Essential` classes.
- **Preconditions:** `CP-COMMON`.
- **Fixture:** None external (in-memory allocation objects/leases).
- **Exact workload:** Simulate headroom drop from Normal → Elevated → Critical using `publish_system_headroom_with` / test pressure helpers in `resource_pressure.rs`; attempt `request_memory_admission` with Essential and NonEssential memory classes; trigger registered reclaimers and measure which `Exempt` caches reclaim on their own admission path.
- **Input parameters:** Headroom levels derived from `system_tier_for(SystemHeadroom)` thresholds in code (read constants — do not hardcode invented thresholds).
- **Steps:** Read tier thresholds from source → drive `TierLatch` through rise (2 samples) and fall (4 samples) transitions → assert hysteresis sample counts → exercise each of the 14 `SubsystemMemory` categories against its row in `RECLAIMER_POLICY`.
- **Instrumentation required:** `global_resource_snapshot()` fields (`tier`, `accounted_tier`, `system_headroom`, `reclaims_triggered`, `bytes_reclaimed_total`).
- **Measurements collected:** Pressure transition latencies in governor samples, reclaim counts and bytes reclaimed per category, admission grant/deny counts.
- **Correctness assertions:** `TierLatch` rises only after required consecutive samples and falls only after its fall hysteresis; `Exempt` categories never spuriously require a static callback to reclaim safely (test verifies they reclaim via owner admission); `Essential` admission decisions follow documented policy; `reclaims_triggered` monotonic.
- **Performance metrics:** Reclaim callback execution time (budget impact on caller).
- **Repetition and warm-up:** 5 runs (state reset cleanly per run — OAMR statics are process-global, so fork fresh test process per configuration or serialize with lock and restore ceilings/state in guard).
- **Failure criteria:** Global OAMR static state leaks across test cases without restoration, hysteresis violated, reclaimer deadlock.
- **Expected evidence:** Policy × category matrix of pass/fail with observed values.
- **Dependencies:** `ner-protocol` tests (fast: historically 0.61 s lib tests).

---

## 10. Threads, locks, queues, scheduling, subprocesses, shutdown (Domain 10)

### TC-THR-01 — Process-tree CPU, thread and page-fault saturation accounting
- **Level / mode:** L3 support measurement (runs automatically alongside TC-DEC-01/02 and TC-EXP-01).
- **Objective:** Attribute slowdowns to CPU core saturation, thread oversubscription, page faults or child process CPU rather than guessing from wall latency.
- **Preconditions:** `CP-COMMON`; runs only while a parent L3 scenario is active (shares its preflight and baseline).
- **Fixture:** Inherits parent workload fixture.
- **Exact workload:** Sample at 100 ms throughout measured phase: main process and all descendant processes (recursive process tree walk, matched by `(pid, creation_time)`), per-process `kernel_time + user_time` deltas, thread count, working set, private bytes, page fault count (`ProcessMemoryCounters.PageFaultCount`), and I/O read/write bytes (`GetProcessIoCounters` — added to existing sampler).
- **Input parameters:** `sample_interval_ms = 100` (cost of sampler itself measured and included in overhead report).
- **Steps:** Start sampler thread in harness before workload barrier → run workload → stop sampler → compute per-process CPU%, total process-tree CPU%, thread-sum over time, page-fault rate/s, disk read/write MB/s → align timestamps with stage latency series.
- **Instrumentation required:** Extend existing `decode_stress` sampler (Win32 `GetProcessTimes`, `GetProcessMemoryInfo`, `GetProcessIoCounters`, thread snapshot) to write JSONL time series file.
- **Measurements collected:** `per_process_cpu_percent` (normalized explicitly as % of total machine capacity: `cpu_delta_ms / (sample_wall_ms × logical_cpus) × 100`, with per-core value also derivable and labelled), `thread_count`, page-fault rate, `memory_compression` indicator (free RAM + page faults correlated), `process_read/write_bytes_s`.
- **Correctness assertions:** Sampler never loses track of child PIDs created mid-run (process snapshot reconciliation each interval catches short-lived `ffprobe` spawns — record transient spawn count separately); CPU% bounded [0, 100] on normalized scale.
- **Performance metrics:** Peak/mean process-tree CPU% vs 8 logical CPUs; peak threads on 4 physical cores; page-fault bursts coinciding with p95+ latency frames.
- **Repetition and warm-up:** Shares parent run's warm-up/measure windows.
- **Failure criteria:** Sampler itself consumes > 5% of one core for sustained intervals (measured via its own thread CPU time — `inferred` overhead threshold documented as sampler self-check, not product threshold) → reduce sample rate and flag.
- **Expected evidence:** `process_tree_series.ndjson` (100 ms rows) + summary per scenario run.
- **Dependencies:** Extends existing `decode_stress` Win32 sampler code (reuse, don't duplicate).

### TC-THR-02 — Subprocess orphan, cancel and shutdown hygiene (decoder, muxer, ffprobe)
- **Level / mode:** L2/L3 / automatic.
- **Objective:** Prove providers, muxer and shell preview workers terminate and reap children and threads on cancel/drop/error.
- **Preconditions:** `CP-COMMON`.
- **Fixture:** Long-GOP 1080p clip and audio file; corrupt/truncated MP4 fixture for decoder error-path teardown (see `integrity_failure_test.rs` — reuse).
- **Exact workload:** Create N=16 `StreamingVideoProvider` sessions → spawn children → (a) drop all without reading further, (b) cancel mid-seek ×20, (c) kill/corrupt input mid-read, (d) close muxer early while encoder stderr active. Track thread count of harness process and child process list before and after join/drop.
- **Input parameters:** `sessions = 16`, `cancel_iterations = 20`.
- **Steps:** Baseline thread/child snapshot → run each arm → drop/cancel objects and wait for documented join/cleanup → snapshot threads/children → assert restoration.
- **Instrumentation required:** Win32 thread snapshot (counts threads in current process) + process tree snapshot; `preview_diag` worker exit/panic counters where shell path included.
- **Measurements collected:** Harness thread count delta after cleanup, surviving child PIDs, `worker_panics`, `worker_exited`, shutdown latency ms, `lock_poison_recovered` delta.
- **Correctness assertions:** Harness thread count returns to baseline ± bounded pool retention (state exact expected baseline: 0 net new threads for non-pooled paths; document thread pools explicitly); zero surviving `ffmpeg`/`ffprobe` children spawned by the test; `worker_panics == 0`; no mutex left poisoned (`lock_poison_recovered` only proves recovery — any panic is a failure).
- **Performance metrics:** Drop/cancel teardown p50/p95/max ms; thread cleanup time.
- **Repetition and warm-up:** 3 runs per arm.
- **Failure criteria:** Orphan child, leaked thread count growing across 3 runs, panic/worker death, deadlock past timeout.
- **Expected evidence:** PID/thread lifecycle log with creation timestamps and exit timestamps.
- **Dependencies:** `ner-decoder` and `ner-muxer` crates (no shell required for provider/muxer arms).

### TC-THR-03 — Queue residence and condvar starvation under producer/consumer imbalance
- **Level / mode:** L2 / automatic (headless preview/reader queue test).
- **Objective:** Separate producer starvation (queue empty → consumer waits) from consumer starvation (queue full → producer blocks/drops).
- **Preconditions:** `CP-COMMON`.
- **Fixture:** Synthetic frame queue / `WindowLimiter` or `PreviewRing` + `delivery` worker with controllable artificial CPU delay.
- **Exact workload:** Run 20 s with consumer speed = 2× producer speed (producer-bound), then consumer speed = 0.5× producer speed (consumer-bound), then balanced.
- **Input parameters:** Target rates producer {30, 15, 60} fps, consumer {60, 15, 30} fps.
- **Steps:** Inject controlled `std::thread::sleep`/busy work in test harness workers → record enqueue/dequeue timestamps, `worker_wait_exit(waited_us)` (`preview_diag` existing metric) and occupancy → compute queue residence vs wait time.
- **Instrumentation required:** Enqueue timestamp on queued item (`queue_residence_ms` proposed field) or harness wrapper queue; `preview_diag` worker wait counters.
- **Measurements collected:** `queue_residence_ms` (p50/p95), `worker_wait_us` total, occupancy distribution, drops/coalesces.
- **Correctness assertions:** Residence + service time ≈ end-to-end item delay within scheduling tolerance (accounting check per item); no negative wait/residence; FIFO order preserved where FIFO policy is specified.
- **Performance metrics:** p95 queue residence under consumer-bound phase vs producer-bound phase; occupancy saturation fraction of time.
- **Repetition and warm-up:** 3 runs of 20 s per rate pair.
- **Failure criteria:** Item order violation or deadlock; residence measured without matching dequeue timestamp.
- **Expected evidence:** Queue occupancy and residence time series.
- **Dependencies:** Queue timestamp field in test or production struct (tiny addition).

---

## 11. Development runtime, WebView2, Next.js, HMR, React (Domain 11)

### TC-DEV-01 — Process-role resource attribution in real editor dev runtime
- **Level / mode:** L5 / **actual editor running in dev runtime**.
- **Objective:** Separate memory and CPU used by Rust backend, WebView2 processes, Next.js dev server, `cargo`/`rustc` and compiler workers from the editor's own workload cost.
- **Preconditions:** `CP-COMMON`; editor running via normal Windows dev workflow; no active compilation at start of measured window (verify `rustc` CPU ≈ 0 and record).
- **Fixture:** Media-bound medium project open in editor.
- **Exact workload:** 3-minute window with: 60 s idle (user hands off mouse/keyboard — orthogonal idle verification), 60 s timeline scrub/play, 60 s export or render preview. During window run read-only 1 s process sampler tagging process roles by executable name and command line (`Get-CimInstance Win32_Process` or Win32 snapshot — **no Python**; Rust sampler preferred).
- **Input parameters:** Roles = `rust_shell`, `webview2_renderer`, `webview2_gpu`, `webview2_utility`, `node_next_dev`, `rustc_cargo`, `ffmpeg_children`, `other`.
- **Steps:** Start MDS session (baseline or active) → run role sampler → execute window → stop MDS → group `processes` by role → compare against `ShellProbe` `child_processes` and `self_process`.
- **Instrumentation required:** Role-aware process sampler (Win32 Toolhelp snapshot + PEB command line via WMI/CIM once per 5 s to limit cost; names every 1 s); MDS environment record.
- **Measurements collected:** `process_role_cpu_mem` (RSS, private bytes, CPU%) per role per phase, `dev_env_signature` (`NODE_ENV`, `debug_build`, `TAURI_ENV_DEBUG`), MDS `environment` JSON.
- **Correctness assertions:** Every significant process (> 50 MB or > 1% CPU — reporting threshold for grouping, disclosed) assigned to a role or explicitly labelled `unclassified`; sum of process private bytes reported alongside system total (never double-counted as "app private bytes" — shared pages overlap).
- **Performance metrics:** CPU% and memory per role per phase; background idle CPU% of dev runtime (idle baseline).
- **Repetition and warm-up:** 30 s settle after opening project before window; 2 runs.
- **Failure criteria:** None for performance (attribution scenario); `harness_error` if role sampler fails to read process list.
- **Expected evidence:** `role_resources.json` + role-grouped summary table + MDS environment.
- **Dependencies:** Role sampler module (new small test utility, not product code).

### TC-DEV-02 — React/main-thread responsiveness and HMR contamination check
- **Level / mode:** L5 / **actual editor in dev runtime**.
- **Objective:** Detect main-thread stalls (long tasks) and verify whether HMR/dev recompiles or React dev renders overlap measured interaction windows so contaminated runs are excluded or labelled.
- **Preconditions:** `CP-COMMON`; MDS active session; opt-in `PerformanceObserver("longtask")` diagnostic snippet active (terminal-driven or temporary diagnostic module — not permanent UI).
- **Fixture:** Large 2,000-clip project open in timeline.
- **Exact workload:** 50 preset/panel interactions and 50 timeline selection/dispatch interactions per block over three blocks: (A1) quiet dev server, (B) passive observation window that is retained only if HMR/recompile naturally occurs during the observation period (flagged via dev-server log), (A2) quiet dev server after settle; (C) 60 s idle observation.
- **Input parameters:** `actions_per_block = 50`, `idle_seconds = 60`; optional passive HMR observation extended up to 10 min by operator doing normal development work if natural HMR is desired. **Default design uses passive HMR detection only — zero repo file edits to provoke HMR.**
- **Steps:** Mark `A1_start`/`A1_end` → run block A1 → passively observe window B (marked by natural HMR events read from Next.js dev-server log, or skipped with `HMR_NOT_OBSERVED` status if no HMR occurs naturally — never edit repo files to force HMR) → mark `A2_start`/`A2_end` → run block A2 → mark idle window C → record long tasks and MDS dispatch latencies → compare A1/A2 with HMR-overlapping sub-windows excluded.
- **Instrumentation required:** MDS frontend interaction + IPC spans, `longtask` observer, Next.js dev server log timestamps (passive read), `window.performance.getEntriesByType("navigation")` for reload detection.
- **Measurements collected:** `long_task_ms` count/duration per window, interaction-to-command latency p50/p95, HMR/recompile overlap count, React commit count if narrow hook enabled.
- **Correctness assertions:** Any run window overlapping an HMR/reload event is flagged `dev_runtime_contaminated: true` and excluded from clean-baseline aggregates automatically; report never presents contaminated numbers as clean baseline.
- **Performance metrics:** Long tasks per minute, p95 main-thread block ms, clean vs HMR-adjacent latency delta (`inferred` cause unless corroborated by CPU profile).
- **Repetition and warm-up:** 20 warm clicks; 3 clean windows.
- **Failure criteria:** Missing HMR flagging when HMR observed; trace loss > threshold.
- **Expected evidence:** Long-task log + MDS span slices + `dev_runtime_contaminated` flags.
- **Dependencies:** Passive dev-server log capture and small frontend longtask hook (opt-in).

---

## 12. Long-session stability and repeated workflows (Domains 12)

### TC-LNG-01 — Headless repeated edit/project/export-cancel soak (hours-scale configurable)
- **Level / mode:** L6 / automatic (`stress_campaign` extension or new example driver in `octavius-app`/`runtime`).
- **Objective:** Track OAMR categories, private bytes, history composition and subprocess counts across repeated bounded workflows and distinguish cache warming from leak.
- **Preconditions:** `CP-COMMON` + **PF-4** (Free RAM ≥ 3.0 GiB stable for 5 min, pre-start commit < 70%, AC power, `SetThreadExecutionState` keep-awake; if any 12-stream concurrency arm is included, that cell upgrades to PF-3 ≥ 3.5 GiB); host can dedicate 150 min soak + 60 s post-cleanup without other heavy work; MDS off on primary retention arm.
- **Fixture:** Media-bound 2,640-clip project derived from `project-4h-v3.json` structure with generated synthetic media paths bound (canonical `FX-PROJ-2640-4H-STRUCTURE` — resolves `nativePath: null` blocker recorded in `OAMR_TEST_EXECUTION_REPORT.md` §5).
- **Exact workload:** Loop cycles of 15 minutes: 3 min edit/undo/redo mix (seeded), 3 min seek/decode bursts, 2 min mask cache insert/invalidate (synthetic mattes or local model), 3 min export start → cancel at 30% → verify cleanup, 2 min project save to temp path, 2 min idle settle.
- **Canonical duration resolution (removes warm-up ambiguity):** `duration_hours = 2` denotes **measured steady-state duration only**. `total_wall_s = 9000` (150 min = 2.5 h soak window); `warmup_wall_s = 1800` (30 min = 2 warm cycles × 15 min, excluded from steady-state slope fit, retained for cache-warming curve); `measured_wall_s = 7200` (120 min = 2.0 h); `cycles_warmup = 2`; `cycles_measured = 8`; `cycles_total = 10`. Final project close, public cache release and 60 s idle settle take place **after** the 9000 s soak window (`post_cleanup_idle_s = 60`, reported separately; total run-bundle wall time 9060 s + final save/reopen check).
- **Input parameters:** `measured_hours = 2`, `warmup_hours = 0.5`, `total_soak_hours = 2.5`, `cycle_minutes = 15`, `seed = 20261225`.
- **Steps:** Warm 2 cycles (30 min) → run 8 measured cycles with 5–10 s resource sampler → after cycle 10 close project, release caches via public API, idle 60 s → take post-cleanup sample.
- **Instrumentation required:** Direct `global_resource_snapshot()` sampler (independent of MDS queue drops) at 5 s interval writing bounded JSONL (expected ~1,440 rows/h — tiny, bounded memory by writing streaming and never keeping full series in RAM); process private/working set/handles/threads; child process list; `History` push counters if Store in-process. MDS off for primary retention arm; separate short MDS diagnostic arm only if needed.
- **Measurements collected:** `metric_growth_per_hour` per resource (sliding 30-min windows + full post-warm window, with R²; moving-block bootstrap CI), `post_cleanup_retention_ratio`, OAMR category slopes, `pressure_tier_transitions`, `reclaims_triggered`, `history_snapshot_ratio` per cycle, child orphan counts per cycle, cycle success rate.
- **Correctness assertions:** All 8 measured cycles and 2 warm-up cycles complete or non-completed cycles have explicit classified failure (no silent skips); zero panics/deadlocks/orphan children; OAMR category bytes bounded below budgets at end of each cycle; project save/reopen integrity check passes on final saved project; post-cleanup OAMR owned caches return to documented retained floor.
- **Performance metrics:** Per-cycle workflow durations (trend over cycles — check slowdown with cycle index: regression slope of cycle time ms/cycle).
- **Repetition and warm-up:** 2 warm cycles + 8 measured cycles; `R-DEFAULT` not applicable to 2 h runs — policy: **1 full soak run mandatory; 2nd run required to confirm any leak/anomaly hypothesis** (soak repetition bounded by host time and memory).
- **Failure criteria:** Any crash/orphan/integrity failure; non-plateauing OAMR total growth across post-warm cycles (> 2× peak-category warm plateau or continuous positive slope in last 50% of run with R² > 0.8 — reported as `RESOURCE ANOMALY` with exact slope and values, labelled `inferred` leak vs allocator retention and requiring heap verification before calling confirmed leak).
- **Expected evidence:** Streaming resource time series JSONL + per-cycle summary CSV + post-cleanup report + final saved project hash check.
- **Dependencies:** Media-bound fixture generation (`FX-PROJ-2640-4H-STRUCTURE`); `project-4h-v3` original paths never modified.

### TC-LNG-02 — Real-editor repeated open/edit/seek/play/export/cancel session
- **Level / mode:** L6 + L5 / **actual editor operated by human** with MDS terminal session.
- **Objective:** Qualify the real desktop/WebView2 session over extended manual workflows — the only way to observe real React/WebView2/GPU process retention.
- **Preconditions:** `CP-COMMON`; L5 readiness gates satisfied; MDS verified on smoke run; free RAM ≥ 3.0 GiB; operator can perform checklist without automation (no Playwright/Playwright CLI automation per constraints).
- **Fixture:** Media-bound multi-track project (2,640 clips or scaled 1,000-clip version for initial session, resolution stated).
- **Exact workload:** Checklist repeated 6 times (~10 min per round): open project → edit 10 items + undo/redo → seek to 5 positions → play 30 s → stop → add/remove 2 effects → import and remove 1 media asset → start export and cancel at ~20 s → close project to empty state → idle 2 min with mouse untouched. Total ~60 min per session.
- **Input parameters:** MDS `baseline` profile for whole session (keeps Lifecycle/StateTransition/UserInteraction/Error/Markers, filters FrameStage/MemorySample hot events) + `snapshot` command after each round + external lightweight OS sampler (30 s interval, independent of MDS) recording process tree private bytes incl. WebView2.
- **Steps:** `octavius_mds_start` (baseline profile, `scenario_id="TC-LNG-02"`) → operator runs `mark` at round start/end (`round_1_start` … `round_6_end`) and `snapshot` at each round end → `stop` MDS → run `octavius_mds_analyze` (already on stop, re-run safe) → archive session + external OS sampler series.
- **Instrumentation required:** MDS baseline profile session + role-aware OS process sampler (from TC-DEV-01) at 30 s cadence. **Do not** use MDS `deep` profile for 60 min unbounded — `request_deep` only for a 60 s window if investigating a specific anomaly.
- **Measurements collected:** MDS transition timeline, markers, memory probe samples from MDS (adaptive interval) + cross-checked OS process role series (MS probe is independent source for verification), `round` duration, error events, `pressure_tier`, `reclaims_triggered`, working set/private bytes per role at round end after 2 min idle.
- **Correctness assertions:** All 6 rounds completed or deviations annotated; zero unrecovered `error` command outcomes; zero `Outcome::Unknown` spans left unfinished without explanation (unknowns from dropped guards investigated); final editor state clean (project closed); OAMR memory series plateau within documented cache budget after round 2–3 rather than linear growth through round 6.
- **Performance metrics:** Round workflow times (from markers), idle-transition counts and `reason` strings, interaction counts, post-idle retained private bytes per process role.
- **Repetition and warm-up:** Round 1 treated as warm-up in slope analysis (reported separately); primary slope fitted on rounds 2–6 (5 rounds; report `n` and R² — low sample count caveat stated).
- **Failure criteria:** Editor crash/hang requiring restart; MDS `write_errors > 0` (invalidates persistence completeness claim); unexplained post-cleanup process private byte growth across rounds 2–6 flagged `POTENTIAL ISSUE` with per-process breakdown.
- **Expected evidence:** Full `MDS_SESSION_*` directory + role-aware OS sampler series + operator round log (template in session guide).
- **Dependencies:** Stages 0–3 complete (instrumentation and fixture gates) and user time availability.

### TC-LNG-03 — Long-duration media-bound export (completeness + memory + throughput scaling)
- **Level / mode:** L3 / automatic headless export binary (`export_profile` or runtime job CLI with external media-bound project). **Distinct from L6 interactive soak.**
- **Objective:** Verify export over long duration does not leak memory or degrade throughput and produces correct frame count/duration; bound host time by tiered durations (10 min → 30 min → 60 min media).
- **Preconditions:** `CP-COMMON`; preflight free RAM ≥ 3.5 GiB and disk free ≥ 3× expected output size (measured after duration is known — never start 60 min export on < 20 GB free disk without checking bitrate size).
- **Fixture:** Generated media-bound projects of 10 min, 30 min, 60 min timeline duration composed of repeated known synthetic segments with deterministic timecode frames (frame number mod N drawn on frame so dropped/duplicated frames are detectable in output).
- **Exact workload:** Export each duration once as qualification run (10 min mandatory first gate; 30 and 60 min conditional on 10 min pass + RAM/disk check).
- **Input parameters:** `duration_min ∈ {10, 30, 60}`, resolution 720p (and 1080p if 720p passes), 30 fps CFR, H.264/AAC.
- **Steps:** Generate timeline referencing real media files on disk (no null paths) → run export with `OCTAVIUS_EXPORT_PROFILE=1` and external 1 s process sampler → after completion verify with `ffprobe`/`ffmpeg` and spot-check frame-counter barcode OCR/pattern at fixed intervals (or lossless segment check for exact frame identity) → verify audio stream duration and non-silence.
- **Instrumentation required:** Export stage timers + 1 s OS process memory/CPU sampler; external `ffprobe -count_frames` (run outside timed job).
- **Measurements collected:** `export_end_to_end_fps` overall and **per 5-minute sliding window** (from frame encode write completion timestamps — detects slowdown over time), `render_eval` window trend, private bytes / working set slope (bytes/hour), peak memory, `ffprobe` duration/frame count.
- **Correctness assertions:** `output_frame_count` equals exact expected `round(duration_s × fps)` (tolerance 0 for CFR container frames; audio duration tolerance per codec frame size explicitly recorded); zero decode validation failures; audio stream present with expected sample rate/channels and non-zero RMS level; frame barcode check at sampled positions matches expected frame indices (no systematic frame repeats/drops).
- **Performance metrics:** Overall FPS vs short-export baseline (amortized init effect quantified); throughput drift between first 5 min and last 5 min; memory slope bytes/hour.
- **Repetition and warm-up:** 1 full run per duration gate (long runs not repeated 5×); repeat once only to confirm a suspected leak.
- **Failure criteria:** Frame count mismatch, missing/corrupt audio stream, negative or wildly non-monotonic PTS, non-linear memory growth without plateau, throughput collapse by > noise band derived from window variance (flagged for investigation with stage data).
- **Expected evidence:** Stage profile JSON + sliding window throughput series + memory slope report + `ffprobe` format/stream/frame verification.
- **Dependencies:** 10 min gate before 30/60 min; disk space preflight.

### TC-LNG-04 — Dedicated four-hour cinematic-project OAMR qualification (final acceptance scenario)
- **Level / mode:** L6 + L3 + L5 spot-check / automatic headless core with operator-assisted L5 playback window; **dedicated final acceptance scenario consistent with the OAMR master specification** (distinct from `TC-LNG-01` 2 h headless soak and `IW-01` integrated L5 workload). Added in design reconciliation; preserves the 39 original test IDs.
- **Objective:** Qualify OAMR on the 4-hour cinematic project (`FX-PROJ-2640-4H-STRUCTURE`: 14,400,000 ms timeline, 16 tracks, 2,640 clips `{video: 912, audio: 768, caption: 960}`, 1,760 effects, 377 masks, 528 keyframes, 15 transitions, 16 media assets with verified non-null `nativePath`), across four **explicitly separate** duration dimensions.
- **Preconditions:** `CP-COMMON` + **PF-4** (Free RAM ≥ 3.0 GiB stable 5 min, commit < 70%, AC power, keep-awake); every 12-stream/concurrency arm upgrades to **PF-3** (≥ 3.5 GiB); `Gate S2.pass_for_state_integrity` or written owner waiver for `PERF-005`; Gates S3, S4 headless, S7 passed; `FIXTURE_VALIDATION` `all_passed` for `FX-PROJ-2640-4H-STRUCTURE` including `source_end_ms <= asset_duration_ms` for every clip and `Project` serde round-trip; MDS off on primary retention arm; disk per canonical formula `max(stage_floor_gib, planned_outputs_gib*1.2 + 10)`.
- **Four distinct duration dimensions (never conflated):**
  1. **Project timeline duration = 14,400,000 ms = 14,400 s = 4.000 h** at `30/1` (`432,000` timeline frames) — a fixture property, not wall-clock runtime.
  2. **Actual wall-clock playback duration:** default screening = **3 × 600 s = 1,800 s (30 min)** scripted playback windows sampled at timeline start/middle/end (includes the 12-stream cliff-edge arm only when PF-3 passes); optional owner-scheduled `4h_continuous_playback` = **14,400 s (4.000 h)** wall-clock, tagged separately in `context_key` (`playback_mode: screening_windows | 4h_continuous`). Playhead rate ratio `1.0` target applies to each measured playback window.
  3. **Actual wall-clock editing-soak duration:** `total_wall_s = 16,200 s` (4.5 h) = `warmup_wall_s = 1,800 s` (0.5 h, 2 warm cycles × 15 min) + `measured_wall_s = 14,400 s` (**4.000 h measured**, 16 measured cycles × 15 min); `cycles_warmup = 2`, `cycles_measured = 16`, `cycles_total = 18`; `post_cleanup_idle_s = 60` after the soak window (reported separately). Cycle mix: seeded `Store::dispatch` edits (delta + snapshot classes), undo/redo, seek/decode bursts, periodic save→reopen canonical state hash check via `parity_runner` replay oracle, short export start→cancel at 30%→orphan cleanup verification.
  4. **Actual wall-clock export duration:** mandatory `export_window_s = 60` (1,800 frames @30/1) excerpt export(s) with `qual_export_project` + external pinned 9.0.2 `ffprobe -count_frames` exact frame count and barcode spot check, plus optional gated 10-min excerpt; **full 432,000-frame 4-hour export is NOT a default wall-clock acceptance run** — historical 720p multilayer 40.47 ms/frame implies ~4.85 h rendering alone plus 2× audio pre-pass (`OAMR_PRODUCTION_QUALIFICATION.md:20`, `FOUR_HOUR_COMPOSITION_ROOT_CAUSE_REPORT.md:42`); classified `DEFERRED_OWNER_SCHEDULED` with exact frame estimate recorded, never claimed as passed or failed by extrapolation.
- **Instrumentation required:** `global_resource_snapshot()` at 10 s, Win32 process-tree sampler (`N-01`) at 10 s including WebView2 roles for L5 arm, `History` public counters, `preview_perf` short bursts (≤8 s segments, bounded rings), `presentation-trace` handle for L5 playback windows; MDS off for primary retention slope (separate short MDS diagnostic arm only if G-0.3 passes).
- **Measurements collected:** retention slope bytes/hour (OLS + moving-block bootstrap CI), plateau detection, `post_cleanup_retention_ratio`, cache budget invariant checks (`FrameCache`, `MatteCache`, `TemporalFrameCache`, `DecodedAudioCache`, `ReadbackRing`), `pressure_tier_transitions`, `reclaims_triggered`, `history_snapshot_ratio`, `workflow_cycle_success_rate`, playback `playhead_rate_ratio` and bounded `coalesced_count`, export excerpt `export_end_to_end_fps` and `output_frame_count`.
- **Correctness assertions:** zero panics/deadlocks/orphan children; state-hash checkpoint equality against offline `parity_runner` replay of the exact command script; project save/reopen integrity at each checkpoint; all OAMR cache byte budgets respected at hour 0 and hour 4; every exported excerpt `ffprobe -count_frames` equals expected timeline excerpt frames and sampled CRC-8 barcode matches expected frame index; 0 stale-generation frames in L5 playback windows.
- **Performance metrics:** retention slope bytes/hour, per-cycle op latency trend (regression slope vs cycle index), playback window `playhead_rate_ratio` and `canvas_painted_fps` (never `presented_fps`), excerpt export throughput trend; Axis 2 uses T1/T2/T3 only — numeric 4 h memory growth budget remains `REQUIRES_OWNER_APPROVAL` (T4).
- **Repetition and warm-up:** 2 warm cycles + 16 measured cycles; 1 full scenario run mandatory; 2nd run only to confirm a leak/anomaly hypothesis. Partial soaks labelled `INCOMPLETE_SOAK` with exact elapsed time and never compared to completed 4 h baseline.
- **Failure criteria:** any crash/orphan/state-corruption/export-excerpt frame-count mismatch → `failed_correctness`; live RAM/commit guardrail → `aborted_guardrail` (`SOAK_ABORTED_MEMORY_GUARDRAIL`); non-plateauing OAMR growth → `RESOURCE ANOMALY` (`inferred` until heap provenance).
- **Expected evidence:** streaming resource JSONL + per-cycle CSV + state-hash checkpoint log + excerpt `ffprobe` and barcode validation records + post-cleanup report + explicit recording of all four duration fields.
- **Dependencies:** `FX-PROJ-2640-4H-STRUCTURE`, `N-01`/`N-11`, `P0-2`, `G-0.2` if MDS diagnostic arm used; all under PF-4/PF-3 gates.

---

## Coverage cross-reference (17 required test fields check)

Every test case above explicitly states: test ID, objective, preconditions (`CP-COMMON` + specific), fixture/project, exact workload, input parameters, steps, required instrumentation, measurements collected, correctness assertions, performance metrics, repetition/warm-up policy, failure criteria, expected evidence, dependencies, and execution mode (automatic vs actual editor required). Each also names its testing level (`L1`–`L6`) and level-specific constraints are defined in `OCTAVIUS_QUALIFICATION_ARCHITECTURE.md` §4.3.

**Count of test cases defined:** **39 original test cases** across all 12 domains: 4 history + 4 decode + 4 render/transport/presentation + 3 pacing/VFR/seek + 3 colour + 3 audio + 3 effects/masks + 4 export + 3 memory + 3 threads/subprocesses + 2 dev runtime + 3 long-session = **39**, plus **1 dedicated four-hour cinematic-project qualification scenario (`TC-LNG-04`)** added during design reconciliation = **40 total IDs**. All 39 original IDs remain stable; `TC-LNG-04` is the final acceptance scenario and must not be confused with `TC-LNG-01` (2 h measured headless soak) or `IW-01` (L5 integrated workload).
