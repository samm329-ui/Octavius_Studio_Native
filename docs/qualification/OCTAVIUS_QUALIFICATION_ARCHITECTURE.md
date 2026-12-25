# OCTAVIUS OAMR — Unified Qualification Architecture

**Status:** Design and gap-analysis deliverable. **Not** implemented. No broad implementation has begun.
**Date:** 2026-12-24 · **Branch:** `production-readiness` · **HEAD:** `fad4551e5` (working tree carries pre-existing uncommitted work; nothing staged, committed or reset).

---

## 1. Objective and non-negotiable principle

Build one coordinated engineering qualification system for Octavius Studio and OAMR that answers three questions with evidence for every scenario:

1. **How well does it work?** (latency distributions, throughput, frame-budget misses, resource footprint)
2. **Is the output correct?** (independent correctness assertions on pixels, state, audio, containers and lifecycle — never inferred from speed)
3. **Where, exactly, is time or memory spent or lost?** (stage boundaries, queue residence, CPU↔GPU copies, lock/contention evidence, decoder process behaviour, cause class with confidence)

Guiding rule (from the OAMR governing plan): **complete and tighten existing OAMR subsystems and existing instrumentation — zero parallel architectures, zero quality downgrades, zero weakened validation.** This design therefore **reuses** the existing benchmark drivers, stage profilers and telemetry rings wherever they already exist, and uses MDS for what MDS is actually good at.

### Separation of the three systems (never conflated)

| System | Role | Existing implementation in this repo | What it must NOT do |
|---|---|---|---|
| **Observability (MDS + native telemetry)** | Record what happens inside the running app without driving it | MDS (`rust/export/crates/mds`, shell `mds.rs`); `ner_protocol::perf` (`FrameSample`, `FrameTimings`), `perf_decoder` (`DecodeSample`), `preview_perf.rs`, `preview_diag.rs`, `presentation-trace.ts`, `runtime/profile.rs` (`StageGuard`) | Drive test workloads; decide pass/fail; claim unmeasured boundaries (e.g. physical display presentation) |
| **Qualification harness (testing system)** | Construct deterministic workloads, drive them, run independent correctness oracles, apply pass/fail rules, write machine-readable run records | **New thin harness layer** reusing existing Rust example drivers and test suites | Become a second telemetry framework or a UI dashboard |
| **Analysis / diagnostic layer** | Correlate timing + resource + correctness evidence, classify failures, attribute bottlenecks to stage/boundary/cause with explicit confidence | Existing MDS `analysis.rs` concepts, extended by a standalone offline report generator over harness run records | Promote correlation to root cause without corroborating evidence; mix debug and release numbers |

---

## 2. Source material examined (A)

| # | Required source | Actual repository location | Status / finding |
|---|---|---|---|
| 1 | OAMR Master Architecture Implementation Specification | No file with that literal title exists. Prior repository discovery (`PRE_IMPLEMENTATION_CONTEXT_REVIEW.md:13`) resolved the authoritative equivalents: **`docs/oamr-forensics-2026-12-23/OAMR_IMPLEMENTATION_PLAN.md`** (3-pass plan, live status updated 2026-12-24, governing principle in header line 8) and **`docs/Memory Management/details.md`** ("Master Spec" cross-reference, master-spec phases 0–7 and ownership rules). | Used as governing constraints. Note `details.md` is a point-in-time review snapshot (some defects it lists as open, such as canonical busy-spin and audio-callback lock, are recorded as fixed in `OAMR_IMPLEMENTATION_PLAN.md` §0 — this design verifies code status before asserting defects). |
| 2 | Existing MDS implementation + 5 final audits | `rust/export/crates/mds/src/{lib,schema,clock,buffer,activity,session,visual,registry,analysis}.rs` (5,678 lines); shell `apps/desktop/src-tauri/src/mds.rs` (930), `commands/mds.rs` (275, 20 commands); frontend `bridge/mds-client.ts` (921), `mds-visual.ts` (450). Audits: `docs/mds/OCTAVIUS_MDS_FINAL_AUDIT.md`, `_REQUIREMENT_COVERAGE_MATRIX.md`, `_MEASUREMENT_ACCURACY_AUDIT.md`, `_MISSING_INSTRUMENTATION.md`, `_MANUAL_SESSION_READINESS.md` | Audited. Decision was **READY WITH DOCUMENTED LIMITATIONS** with D1–D13 defects. Coverage gate in `OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md`. |
| 3 | Media pipeline and performance instrumentation | `rust/export/crates/protocol/src/perf.rs` (`FrameSample` with 12 stage fields, `FrameTimings` 6 timestamps keyed by `(frame_index, generation)`, `PerfRing`, `stage_stats`, `nearest_rank`); `perf_decoder.rs` (`DecodeSample` with requested/returned PTS, buffer coverage/depth, `prime_us`, `fetch_us`, `stall_count`, `restart_count`, `fallback_count`); shell `preview_perf.rs` (620 lines), `preview_diag.rs` (1,504 lines), `frame_stream.rs`, `preview_loop/render.rs`, `preview_loop/delivery.rs`; frontend `player/presentation-trace.ts`, `webgpu-preview-canvas.tsx`, `preview-blit-renderers.ts`; export `runtime/src/profile.rs` (`StageGuard`, `OCTAVIUS_EXPORT_PROFILE=1`) and `pipeline.rs` stage timers | Rich and already wired at real sites. Key caveat: `FrameSample.presented` is passed hard-coded `true` on ring publish (`preview_loop/render.rs:1677`) — it means *published*, not presented. `gpu_complete_us` is `0` and `canvas_raf_observed_us` is a rAF proxy (`presentation-trace.ts:10–13, 51–54`). |
| 4 | Previous performance measurement baseline | `docs/oamr-forensics-2026-12-23/PERFORMANCE_MEASUREMENT_BASELINE.md`, `OAMR_TEST_EXECUTION_REPORT.md`, `PHASE_1_BENCHMARK_READINESS_REPORT.md`, `docs/30_PREVIEW_PERFORMANCE/preview-performance/PERFORMANCE_BASELINE_MEASURED_REPORT.md` | Historical baseline preserved (§3). Binary provenance of prebuilt `.exe` examples recorded as **unproven** in `OAMR_IMPLEMENTATION_PLAN.md` §1. |
| 5 | Previous OAMR implementation / architecture analysis | `PERFORMANCE_ROOT_CAUSE_REGISTER.md` (`PERF-001`..`011`), `OAMR_IMPLEMENTATION_PLAN.md`, `docs/architecture-forensics-2026-12-23/{MASTER_DEEP_ARCHITECTURE,MASTER_DATAFLOW_BREAKPOINTS,TEST_ANALYSIS,MASTER_ATLAS}.md` | Phase 0 P0 fixes + `PERF-011` + `PERF-006` Part A + `PERF-001`/`002`/`003` marked **DONE**; `PERF-004`, `PERF-005`, `PERF-006` Part B, `PERF-007`–`010` marked **PENDING**. Qualification must re-verify current source status, not trust doc labels alone. |
| 6 | Decoder, preview, renderer, GPU, audio, export, history, cache, memory subsystems | Real modules listed in `OCTAVIUS_SUBSYSTEM_MEASUREMENT_MATRIX.md` | Mapped with source, threads, ownership, tests and telemetry from code census. |
| 7 | Historical results in this conversation | Reproduced verbatim in §3 | Preserved as regression references only. |

### Repository test and harness census (source-verified)

- Engine crates under test: `octavius-core` (~64,398 src lines, 351 `#[test]` in src + integration tests), `octavius-app` (~17,688 lines, 311), `octavius-playback` (~27,058 lines, 308 + integration), `octavius-vcs` (27,939 lines, 47), `octavius-preview-cache` (6,111 lines, 88), `craft-media` (395), `craft-audio` (301).
- Export runtime crates: `ner-evaluation` (463 tests), `ner-renderer` (492), `ner-decoder` (193 src + 16 integration test files including `color_metadata_test.rs`, `streaming_test.rs`, `integrity_failure_test.rs`, `live_coverage_4k.rs`), `ner-audio` (142 src + 11 integration files), `ner-gpu` (27 src + `gpu` tests; historically 47–49 lib tests with integration on GPU), `ner-runtime` (61 src + `lifecycle`/`parity` tests), `ner-color` (65), `ner-protocol` (68), `ner-muxer` (40), `ner-mask-intel` (51), `ner-preflight` (3 — thin test coverage), `render-graph` (1 — thin test coverage), `ner-mds` (32). Prior recorded run: **2,184 unit tests passed** across 10 crates with 3 `ner-audio` parallel-race failures later closed by `PERF-011` (`OAMR_TEST_EXECUTION_REPORT.md` §3, plan §0).
- Shell tests: `apps/desktop/src-tauri/src/tests/` has 33 test modules (`preview_pipeline_tests.rs`, `preview_correctness_tests.rs`, `presentation_instrumentation_tests.rs`, `monitor_presentation_integration_tests.rs`, `decoder_instrumentation_tests.rs`, `matte_cache_deadlock_tests.rs`, etc.), plus `apps/desktop/src-tauri/tests/` (5 integration files). **Note:** several `src/tests/*instrumentation_tests.rs` are source-string assertion tests (`include_str!` checking hooks exist — see `presentation_instrumentation_tests.rs:7–33`), **not** runtime timing tests. They must be labelled `structural_wiring_only`, never cited as measurement evidence. Shell test-binary builds currently risk LLVM OOM on 8 GB RAM and are avoided except single targeted runs.
- Frontend tests: `apps/editor-ui/tests/` (386 `.test.ts` files, run via `node --import tsx --test tests/*.test.ts`).

### Reusable Rust example harnesses (already exist)

| Binary target | Crate | What it already measures / does | Known gaps |
|---|---|---|---|
| `project_scale_bench` | `octavius-app` (`examples/project_scale_bench.rs`) | Forks a fresh child process per clip count (`--child`) to avoid allocator cross-talk; modes `scale`, `history`, `multitrack`, `splitcompare`; tracks working set/private bytes via Win32 `ProcessMemoryCounters`; `--counts`, `--reps` | Debug-profile historical numbers; `splitcompare` only compares split vs split+move; no effect/keyframe/roll matrix; no allocation count |
| `decode_stress` | `ner-decoder` (`examples/decode_stress.rs`) | Real `StreamingVideoProvider` (spawns real `ffprobe`/`ffmpeg`); open latency, time-to-first-frame, per-frame sequential latency, seek-to-frame latency, requested-vs-returned timestamp delta, PTS regressions, synthetic frames, decode errors, respawns/timeouts, stall summary; 100 ms process-tree sampler for per-process CPU, thread counts, working set, private bytes, child count, page-fault struct present; `--streams`, `--seeks`, `--seek-mode simultaneous\|staggered`, `--seed`, `--out` JSON | No queue-residence decomposition inside `StreamingVideoProvider` (only `get_frame` envelope); headless (no `system_headroom` governor tick in CLI — affects `cpu_decode_threads` unless fixed); CPU decode path |
| `export_profile` | `ner-runtime` (`examples/export_profile.rs`) | Env-driven `OCTAVIUS_PROFILE_W/H/FPS/FRAMES/RUNS`, `MULTILAYER=1`, `RENDERING` profile, `OVERLAY8`, `SETTLE_MS`; uses `OCTAVIUS_EXPORT_PROFILE=1` stage timers: `pipeline_init`, `build_provider_map`, `audio_mix`, `graph_eval`, `render_eval` (+ `raster.media_fetch`, `media_fetch_only`, `media_upload`, `composite`, `effects`, `grading`, `readback`, `other_nodes`), `frame_encode_write`, `mux_and_encode`, `ffprobe_validate`, `readback_bytes` | Fixed small fixture shapes; needs external media input control for codec matrix; stage timers are diagnostic (`profile.rs` opt-in) and must be exported as machine-readable JSON in a single canonical format if not already |
| `stress_campaign` | `octavius-app` (`examples/stress_campaign.rs`) | Long-horizon mixed timeline editing campaign (`OFS-...` runs produced 4h/2,640-clip evidence) | Confirm CLI options and fixture media paths before reuse; historical `project-4h-v3.json` has `nativePath: null` (media unbound) |
| `bitdepth_probe` | `ner-decoder` (`examples/bitdepth_probe.rs`) | Bit-depth decode probing | Extend for matrix verification; not a full colour oracle |
| `media_ingest_bench` | `octavius-app` (`examples/media_ingest_bench.rs`) | Media ingest timing | Reuse for import/metadata tests |

---

## 3. Historical benchmark observations (preserved verbatim + provenance context)

Hardware for historical baseline: **i5-10300H (4C/8T), 7.84 GiB RAM, GTX 1650 (4 GB VRAM, driver 32.0.16.1091) + Intel UHD, Windows 11 (10.0.26300)** (`PERFORMANCE_MEASUREMENT_BASELINE.md`).

| Domain | Historical observation | Profile / build provenance | Source |
|---|---|---|---|
| History split — compact delta | Dispatch **4,345 µs** (~4 ms); history size **2,494 B**; snap 0 / delta 1; undo p50 **317 µs** (p95 383); redo p50 **315 µs** (p95 491) | `project_scale_bench.exe` **debug**, 2,000 clips; binary provenance **unproven** | Baseline doc §2.2 |
| History split — snapshot fallback | Dispatch **56,389 µs** (~56 ms, 13×); history size **866,240 B** (347×); undo p50 **79,745 µs** (251×, p95 94,460); redo p50 **77,319 µs** | Same as above (`split+move` case) | Baseline doc §2.2 |
| Project scale (clip count 100 → 2,000) | `add_clip` p50 54 → 431 µs (8×); `build_ms` 6 → 1,008 ms (168×); undo p50 47 → 64 µs; serialize 2 → 57 ms; reopen 5 → 132 ms | Debug, fresh process per count | Baseline doc §2.1 |
| 4-hour editing ops (2,640 clips) | Delta ops (`MOVE`, `SPLIT`, `DELETE`, `TRANSFORM`, `UPDATE_EFFECT`) p50 **0.99–1.41 ms**; snapshot-fallback ops (`ADD_EFFECT`, `REMOVE_EFFECT`, `TOGGLE_EFFECT`, `KEYFRAMES`, `ROLL`, `SLIP`, `SLIDE`) p50 **96.0–152.2 ms**, max **292.6 ms** | Debug stress campaign `OFS-20261223-CINEMATIC-4H-01` | Baseline doc §3; Root cause PERF-005 |
| Decoder concurrency (720p30 long-GOP, CPU software decode) | 1 stream: seq p50/p95 **13.5 / 18.5 ms**, seek p50 **297 ms** · 4 streams: **30.9 / 64.0 ms**, seek p50 **959 ms** · 8 streams: **39.0 / 142 ms**, seek p50 **2,484 ms** · 12 streams: **85.1 / 3,577 ms** (p95 cliff), seek p50 **2,790 ms** (max **7,549 ms**) | Debug `decode_stress` (`OFS-20261223-DECODE-*`); pre-fix `global_live_stream_ceiling` Normal=16, `cpu_decode_threads` latching up to 4 threads/stream on missing headroom | Baseline doc §3; PERF-006 |
| 720p multilayer rendering | `render_eval` avg **40.47 ms/frame** (24.7 fps) vs **33.33 ms** 30 FPS budget (excess **7.14 ms**); `render_eval` max **204.85 ms**; breakdown avg: `media_fetch_only` 5.57 ms, `media_upload` **7.98 ms**, `composite` 8.86 ms, `effects` 3.17 ms (max 50.38), `grading` 1.17 ms (max 32.51), `readback` **5.71 ms**, `other_nodes` 5.65 ms → CPU↔GPU copies **13.69 ms** (33.8%) | **Release** `export_profile.exe` (`OCTAVIUS_PROFILE_W=1280 H=720 MULTILAYER=1`, 60 frames, 2 video layers + 10-bit FFV1 + brightness + global grading, `Rgba8Fast`, H.264/AAC/MP4); binary SHA `9F5897…` provenance **unproven** | Baseline doc §1; PERF-007 |
| Export throughput / wall / overhead | 360p single (60f): wall **3,430.6 ms** → **17.5 FPS** end-to-end; `render_eval` 11.28 ms avg; peak WS 138.8 MB · 720p single (120f): wall **5,293.6 ms** → **22.7 FPS**; `render_eval` 25.46 ms; peak WS 151.0 MB · 720p multilayer (60f): wall **5,237.4 ms** → **11.5 FPS**; `render_eval` 40.47 ms; peak WS 198.9 MB. Fixed overheads per job: `pipeline_init` 649–1,535 ms + `build_provider_map` 187–397 ms + `ffprobe_validate` 524–744 ms = **1.56–2.33 s/job**; `audio_mix` 92.6 / 127.7 / 218.7 ms (2× decode pre-pass suspected, `PERF-004` pending) | Release `export_profile.exe` | Baseline doc §1; `OAMR_TEST_EXECUTION_REPORT.md` §4 |
| Frame stage attribution (1080p, 16 decoders) | `project_to_state` 72 ms; non-media render 572 ms; media render 2,049 ms (media acquisition/decode 1,477 ms = **72%**) | Debug, `BRANCH_PERFORMANCE_DIAGNOSIS.md` | Baseline doc §3 |
| Defects now marked closed (regression guards) | `PERF-001` 1440p/4K validation failed with 1080p-capped decode (`8,294,400 != 14,745,600` bytes); `PERF-002` roll/slide `clamp` panic on short clips; `PERF-003` `MatteCache` unbounded; `ReadbackRing` leak/backoff wrap; `PERF-011` audio cache test races | Marked fixed in source/plan; must be re-proved in this campaign | Plan §0 |

### Actual machine state discovered now (2026-12-24)

- OS: Windows 11 Home Single Language `10.0.26300`.
- CPU: Intel Core i5-10300H @ 2.50 GHz, 4 physical cores / 8 logical processors.
- RAM: 7.84 GiB total; **Free physical RAM measured at discovery: 0.76 GiB** — far below the 3.0 GiB threshold required for release builds and heavy benchmarks.
- GPUs: NVIDIA GeForce GTX 1650 (4 GB VRAM, driver `32.0.16.1091`) + Intel UHD Graphics (1 GB shared, driver `30.0.100.9805`).
- Disk D free: **55.66 GB** (earlier baseline recorded 27.52 GB — disk free is a variable to record per run).
- FFmpeg resolution — **two versions coexist on this machine by call path (verified on disk during design):**
  - **Pinned engine FFmpeg 9.0.2 exists on disk and its SHA-256 matches source constants exactly:** `ffmpeg.exe` = `D:\Octavius_Studio_Native\rust\export\crates\decoder\ffmpeg-9.0.2-essentials_build\bin\ffmpeg.exe` (also staged at `apps\desktop\src-tauri\ffmpeg-9.0.2-essentials_build\bin\ffmpeg.exe`), SHA-256 `3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec` == `PINNED_FFMPEG_HASH` (`decoder/src/ffmpeg/resolver.rs:26–27`), `ffprobe.exe` SHA-256 `f0d36ecbbdd3bcfac3efa078c96c7271c2e68b3810595552ac3b7f17e9a65c52` == `PINNED_FFPROBE_HASH`, banner `ffmpeg version 9.0.2-essentials_build-www.gyan.dev` (`gcc 16.2.0`). `ner_decoder::find_ffmpeg()`/`find_ffprobe()` (`ffmpeg.rs:297–308` → `validated_runtime()` → `default_pinned_build()`, `resolver.rs:48–96`) finds this 9.0.2 pair via the compile-time `CARGO_MANIFEST_DIR` candidate (`resolver.rs:89–91`) and validates hashes — and it is the exact same binary SHA as the historical 2026-12-23 baseline. Callers using it: `StreamingVideoProvider` (`streaming/process.rs:189,245`), `ner-muxer` (`muxer/src/lib.rs:22–23`, lines 539/635/884/1113/1340) and `export_profile` (`line 340`).
  - **PATH FFmpeg 8.1.2** = `C:\ffmpeg\ffmpeg-8.1.2-essentials_build\bin\ffmpeg.exe` (SHA-256 `1326dde4c84ff1f96fe6b8916c5bed29e163e9b5dccf995f6f3db069d143ec5e`) is used by **bare `"ffmpeg"`/`"ffprobe"` PATH lookups**: `octavius-preview-cache/src/encoder.rs:182–214` and `reader.rs:423` (`Path::new("ffmpeg")`), `decoder/src/video_provider.rs:157,170` (`StdCommand::new("ffmpeg")`), and any external shell/script calling bare `ffprobe`/`ffmpeg`.
  - **Stale doc/override trap:** `ffmpeg.rs:294–295` comment says `OCTAVIUS_FFMPEG` override is honored, but `validated_runtime()` uses `default_pinned_build()` (`resolver.rs:48–96`) which **never reads `OCTAVIUS_FFMPEG`** (only `resolver::resolve_tool` at `resolver.rs:210–215` reads it, not the top-level `find_ffmpeg()`); selection is cached in `OnceLock` `VALIDATED_RUNTIME` (`ffmpeg.rs:311`) for process lifetime.
  - **Qualification rule:** record `engine_pinned_ffmpeg_sha256`, `engine_pinned_ffprobe_sha256` and `child_path_ffmpeg_sha256` separately in the comparability key; set the harness child `PATH` to prepend the verified 9.0.2 `bin` directory so both pinned lookups and bare `Path::new("ffmpeg")` modules resolve the same 9.0.2 binary, and use the explicit full-path 9.0.2 `ffprobe.exe` for all harness validation (never bare PATH `ffprobe` 8.1.2). Historical runs did not record ambient child PATH FFmpeg, so mark `historical_child_path_ffmpeg: unverified` (irrelevant for `export_profile`/`StreamingVideoProvider`+`ner-muxer` which never call bare PATH, noted as a limitation for preview-cache paths). Record `ffmpeg -version` and identify exact decoder/encoder paths (`StreamingVideoProvider` args, GStreamer caps, muxer selection in `muxer/src/profiles.rs`).
- Cargo config: `[build] jobs = 1` and the `powershell` test/dev runner `tools/cargo-gst-runner.ps1` (sets GStreamer runtime DLL path) live in **`.cargo/config.toml`**; the repository root `Cargo.toml` is empty (0 lines) and is **not** a `[workspace]` manifest. Historical builds used `CARGO_TARGET_DIR=D:\octavius-tauri-target`; that historical cache is **never** used for campaign benchmark builds and **never** deleted or `cargo clean`ed.

### 3.4 Canonical cross-document execution and measurement contract (reconciled 2026-12-24 — authoritative over all docs)

This block is the single normative definition for target directories, Cargo serialization, preflight gates, FFmpeg pinning, run-status vocabulary, three-way verdicts, and percentile adequacy. Documents 2–8 reference and apply it verbatim; none may override it locally.

1. **Authoritative target-directory policy (one policy):** dedicated campaign target directories:
   - `CARGO_TARGET_DIR=D:\octavius-qual-target\export` for `rust/export/Cargo.toml`;
   - `CARGO_TARGET_DIR=D:\octavius-qual-target\engine` for `rust/engine/Cargo.toml`;
   - `CARGO_TARGET_DIR=D:\octavius-qual-target\orch` for standalone `tools/qual-orchestrator` (and each crate's builds always pass `--manifest-path`, never build from repo root).
   - `D:\octavius-tauri-target` and repository-local `target/` directories are **never** used for campaign benchmark binaries, **never** cleaned or deleted, and inspected read-only at most. Never run `cargo clean` globally. All campaign target dirs are campaign-owned: only after archiving `binary_manifest.json` (binary SHA-256 + `source_fingerprint` + profile) may the orchestrator reclaim **campaign-owned** debug subdirectories (`D:\octavius-qual-target\{export,engine}\debug`) before Stage 7/8 to relieve D: disk pressure — any rebuild after reclamation produces a new recorded binary SHA and is never mixed into an earlier binary set.
   - Cargo job limits: **every** `cargo` build/test invocation passes `--manifest-path <ws>` and `-j 1`, and orchestrator sets `CARGO_BUILD_JOBS=1` explicitly. One `cargo` process at a time; no builds concurrent with timing runs. `CARGO_INCREMENTAL` and profile settings are recorded in `build_subject` and kept constant inside a comparison set.
   - Fresh provenance builds: every benchmark executable and test binary used for baseline or verdict claims is freshly built from the recorded `source_fingerprint` into the campaign target dirs (prebuilt unproven `.exe` files are quarantined for smoke comparison only, never `M0_current`). SHA-256 of each `.exe` is recorded in `binary_manifest.json` and re-verified immediately before every run; a mismatch aborts with `aborted_preflight`.
   - Disk budget on D: (55.66 GiB free at last check): campaign target footprint cap = **30 GiB** total (`export` + `engine` + `orch`, release + debug); minimum fixture pack cap < 12 GiB. Initial full release+debug two-workspace build preflight requires **≥ 45 GiB** free on D:. After builds, the runtime free-disk floor is computed per run, not a flat 40 GiB figure that fresh targets would make unreachable: `required_free_disk_gib = max(stage_floor_gib, planned_outputs_gib * 1.2 + 10)` with `stage_floor_gib = 10` (general) or `15` (heavy export/L3). Redirect child `TEMP` and `TMP` to `<run_dir>\tmp` on D: so export `audio_mix` uncompressed `.f32le` temporary files (`runtime/src/pipeline.rs:402–410`, ~1.38 GB/h stereo 48 kHz f32) land in campaign-owned scratch and are cleaned with the run bundle (and also check C: free space if a caller ignores redirected `TEMP`). Reclaim campaign-owned `out-*.mp4` intermediates only after validation + SHA/provenance recording.

2. **Canonical preflight Free-RAM / disk / commit gates (PF-1..PF-4) — every doc and stage uses these exact values:**
   - **PF-1 (L1 microbenchmark run):** Free Physical RAM ≥ **2.5 GiB**; pre-start commit charge ≤ **88%**; free disk ≥ `max(10 GiB, planned_outputs*1.2 + 5 GiB)`.
   - **PF-2 (L2 integration run or normal crate build/link):** Free RAM ≥ **3.0 GiB**; pre-start commit ≤ **88%**; free disk per formula above (floor 10 GiB).
   - **PF-3 (release large links, shell test link, 1440p/4K tests, and ALL `streams=12` / 12-provider concurrency cells in `TC-DEC-01`, `TC-DEC-02`, `TC-THR-02`):** Free RAM ≥ **3.5 GiB**; pre-start commit ≤ **88%**; free disk floor 15 GiB (formula floor `max(15, ...)`). No 12-stream or 1440p/4K scenario starts unless PF-3 passes at that exact cell; passing PF-2 (3.0 GiB) is not sufficient.
   - **PF-4 (L6 endurance / long-duration export):** Free RAM ≥ **3.0 GiB** stable for **5 min** before start; pre-start commit charge **< 70%**; free disk ≥ `planned_outputs_bytes * 1.2 + 10 GiB` (computed from measured pilot bitrate, checking both output drive and child `TEMP` drive). An L6 scenario running a 12-stream concurrency arm upgrades its RAM gate to PF-3 (≥ 3.5 GiB).
   - **Live safety guardrail (all runs, 100 ms sampler):** Free RAM < **0.8 GiB** for **10 consecutive s** OR commit charge > **92%** for **10 consecutive s** → initiate graceful cancel/stop, snapshot evidence, and after **20 s** grace terminate the harness-owned Windows Job Object tree. Record status `aborted_guardrail` (or `SOAK_ABORTED_MEMORY_GUARDRAIL` reason code), never a product correctness pass/fail from the truncated tail.
   - Idle CPU gate for timing runs: non-harness CPU < **15%** averaged over preceding 5 s, AC power connected. A preflight failure records `status = "aborted_preflight"` with `preflight_blocker` detail and reason `BLOCKED_ENVIRONMENT` (not a run on which measurements were attempted).
   - Last measured host state (read-only check 2026-12-24 during reconciliation): Free RAM **0.80 GiB** (earlier discovery 0.76 GiB), commit charge **85.49%**, D: free **55.66 GiB** — fails every RAM preflight tier right now; no build or benchmark is started under this task.

3. **Canonical FFmpeg pinning (identical for engine, fixture generator, benchmark subprocesses, and independent validators):**
   - Single pinned binary directory: `D:\Octavius_Studio_Native\rust\export\crates\decoder\ffmpeg-9.0.2-essentials_build\bin\` (`ffmpeg.exe` SHA-256 `3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec`, `ffprobe.exe` SHA-256 `f0d36ecbbdd3bcfac3efa078c96c7271c2e68b3810595552ac3b7f17e9a65c52`).
   - Engine: `ner_decoder::find_ffmpeg()` / `find_ffprobe()` (OnceLock-cached; ignores `OCTAVIUS_FFMPEG`) — verified at Stage -1/0 in a fresh process via public API printout (`--print-resolved-tools` or Stage -1 probe) before any run; SHA-256s must equal the pinned hashes.
   - Fixture generator: full-path pinned `ffmpeg.exe` and `ffprobe.exe`, fixed `-threads 4`, encoder capabilities probed (`libx264`, `libx265`, `ffv1`, etc.) and recorded — absent encoders yield `GENERATION_UNAVAILABLE`, never codec substitution under the same fixture ID.
   - Benchmark subprocesses: child environment `PATH` = `<pinned 9.0.2 bin>;<original child PATH>` so bare-PATH callers (`octavius-preview-cache` `encoder.rs`/`reader.rs`, `video_provider.rs`) also get 9.0.2 instead of ambient PATH 8.1.2; orchestrator runs `where.exe ffmpeg` and `where.exe ffprobe` inside the exact child env block at run start and stores resolved paths + SHA-256 in manifest.
   - Independent validators/oracles: **only** full-path pinned `ffprobe.exe` (and full-path pinned `ffmpeg.exe` for raw PCM/RGBA oracle decode) — never bare PATH `ffprobe` 8.1.2.

4. **Debug vs release separation:** release builds are the sole source of product-performance baselines (`M0_current` release) and product throughput claims. Debug builds are run **only** as matched-profile arms for historical debug comparisons (`H-2` project scale, `H-3` split delta vs snapshot, `H-4` 4h op latencies, `H-5` 1/4/8/12-stream decode — all debug and with incomplete binary provenance → `HISTORICAL_REFERENCE_PARTIAL_CONTEXT`, or debug-vs-debug matched-context `M0` arms). `H-1` export historical was **release**; current release runs still differ in `build_subject` (source changed) and are reported as cross-revision historical context, never pure revision-only Axis 3. `cargo_profile` (`debug` vs `release`) is a mandatory `context_key` field and never merged.

5. **Canonical run-status enum (one enum across Documents 1, 5, 6, 7 and `run_manifest.json`):**
   `status` ∈ { `completed_valid`, `failed_correctness`, `failed_measurement_incomplete`, `failed_performance`, `aborted_preflight`, `timeout`, `aborted_crash`, `aborted_guardrail`, `harness_error` }. (`BLOCKED_ENVIRONMENT` is the reason code accompanying `status = "aborted_preflight"`; earlier aliases `"completed"`, `"blocked_environment"` as status, `"crashed"`, and `"skipped_prerequisite_unavailable"` map to `aborted_preflight` / `UNVERIFIED` per this table.)
   - `completed_valid`: run completed within timeout, `correctness_verdict = PASS`, `measurement_completeness_verdict = COMPLETE` for all required metrics. Axis 2 / Axis 3 performance outcomes are carried separately on `performance_verdict` (so a statistically proven regression is a valid measurement with `performance_verdict = "REGRESSION_CONFIRMED"`, never disguised as `failed_correctness` or silently dropped).
   - `failed_correctness`: any Axis 1 correctness assertion failed (`correctness_verdict = FAIL`) → **hard stop**; no performance percentile pass claim and **no dependent scenario runs** on this cell's output.
   - `failed_measurement_incomplete`: required measurement missing/`unavailable`/`unverified` without an allowed limitation, trace wrap/overwrite in claimed-complete series, or `measurement_completeness_verdict` ∈ { `INVALID_TRACE`, `INCOMPLETE_REQUIRED` } (or `PARTIAL_CAPTURE` on a metric that this scenario requires to be complete) → **hard stop for dependent scenarios and metrics**; affected series marked `UNVERIFIED` for timing pass claims and quarantined from clean percentiles.
   - `failed_performance`: a **hard** T2/T3-hard (or explicitly owner-approved T4 hard) budget target was violated on a valid (`completed_valid`-eligible) measurement. Whether downstream scenarios continue is set by stage DAG policy (`blocks_dependents` declared in advance per stage gate — default `true` for correctness-of-output prerequisites, `false` for purely throughput-reference arms with the failure prominently reported).
   - `timeout` (hard watchdog kill; retry ≤1 only for timeout/transient OS cause, never for correctness failure), `aborted_crash` (child/process crash or unexpected signal), `aborted_guardrail` (memory/disk guardrail), `aborted_preflight` (pre-start environment/SHA/fixture gate failed), `harness_error` (orchestrator/parser/schema bug, or harness containment self-check failure). None of these produce `performance_verdict = PASS`/`MEETS_TARGET`/`EQUIVALENT_WITHIN_NOISE_BAND`.

6. **Three explicit verdict axes per run (plus optional fourth diagnostic):**
   - `correctness_verdict`: `PASS` | `FAIL` | `UNVERIFIED` (Document 7 Axis 1; any `exact_or_invariant` violation is an immediate FAIL with no statistical averaging).
   - `measurement_completeness_verdict`: `COMPLETE` | `PARTIAL_CAPTURE` | `INVALID_TRACE` | `INCOMPLETE_REQUIRED` | `UNVERIFIED` — evaluated **per metric family** from lifetime-observed counter deltas vs retained lengths and declared `required_metrics` (never assumed from event names or process exit 0).
   - `performance_verdict`: Axis 2 budget/target attainment + Axis 3 regression outcome (`MEETS_TARGET`, `BELOW_TARGET`, `BUDGET_REFERENCE_ONLY`, `TARGET_NOT_DEFINED`, `REGRESSION_CONFIRMED`, `EQUIVALENT_WITHIN_NOISE_BAND`, `IMPROVEMENT_CONFIRMED`, `INCONCLUSIVE`, `NOT_COMPARABLE`, `UNVERIFIED`). Hard gate rule in report generator: `performance_verdict` may only emit positive attainment/equivalence claims when `correctness_verdict == "PASS"` and `measurement_completeness_verdict == "COMPLETE"`; otherwise it is forced to `UNVERIFIED` (or the explicit Axis 3 outcome is emitted only alongside `status = completed_valid` for non-gating regression observations — never as a product pass). No silent continuation: orchestrator checks `dag_continue_allowed = (correctness_verdict == PASS) && (measurement_completeness_verdict == COMPLETE || allowed_partial_metrics_only)` after **every** run before scheduling the next dependent node; if false it records `blocked_by_upstream_failure` for descendants in `ledger.jsonl` and halts that DAG branch.

7. **Canonical sample-adequacy / percentile rule and hierarchical statistics:**
   - Per-run nearest-rank index `ceil(p/100*n)-1` (matches `ner_protocol::perf` and `decode_stress`). Report `p50`/`p90`/`p95` when `n >= 20` samples inside the run (`n < 20` → report median/min/max and mark `low_sample_count`, never a `p95` tail verdict). `p99` is reported only when `n >= 20` and always carries `"low_n_tail_estimate": true` for `n < 100` — `p99` below `n = 100` is descriptive only and never decision-grade; `p99` decision-grade requires `n >= 100` per run. Always print `n` next to every percentile.
   - Axis 3 never compares N=5 run-level percentiles as if they were samples: compute per-run statistic `s_j` first (median or p95 of that run's samples, `n >= 20`), then compare `{s_j}` across `N >= 5` independent process runs via median + deterministic bootstrap CI + baseline pairwise self-noise band per Document 7 §5.2.

---

## 4. Campaign architecture and shared evidence model (C)

### 4.1 Logical structure

```
Campaign (campaign_id, qualification spec version, machine fingerprint, target branch/HEAD)
 └─ Scenario (scenario_id = test_id, one domain, independently executable)
     └─ Run (run_index 1..N, warmup | measured)
         ├─ Workload parameters (fixture_sha256, seed, stream_count, layers, resolution, profile, codec...)
         ├─ Preconditions gate (free RAM >= threshold, no other cargo/bench running, fixture validated)
         ├─ Instrumentation bundle(s)
         │    ├─ Native stage profilers (runtime StageGuard, ner_protocol::perf, perf_decoder, preview_diag)
         │    ├─ Optional MDS session (scenario_id tagged with test_id/run_index; markers delimit warmup/measure)
         │    └─ External observers (Win32 process sampler, ffprobe independent verifier, FFmpeg decode check)
         ├─ Workload driver execution (existing examples / new scenario drivers / manual editor steps)
         ├─ Independent correctness oracle checks
         └─ Run bundle (immutable evidence directory + run_manifest.json)
 └─ Campaign report (JSON summary + Markdown report; baseline comparison only across comparable equivalence keys)
```

### 4.2 Evidence model (shared JSON schemas, artifact version 1)

**Campaign manifest** (`campaign_manifest.json`):

```json
{
  "schema": "octavius.qual.campaign/1",
  "campaign_id": "Q-20261225T…-<sha8>",
  "spec_version": 1,
  "machine": { "cpu_model": "Intel(R) Core(TM) i5-10300H CPU @ 2.50GHz", "physical_cores": 4, "logical_cpus": 8,
               "total_ram_bytes": 8422688768, "gpu_discrete": "NVIDIA GeForce GTX 1650", "gpu_driver": "32.0.16.1091",
               "os_build": "10.0.26300", "ffmpeg_version": "...", "ffmpeg_sha256": "...", "gstreamer_version": "..." },
  "repo": { "branch": "production-readiness", "git_head": "...", "worktree_dirty": true, "diff_sha256": "..." },
  "power": { "on_ac_power": true, "cpu_max_perf_pct": null },
  "started_at_utc": "...", "operator": "agent|user", "notes": []
}
```

**Run manifest** (`runs/<scenario_id>/run-NN/manifest.json`):

```json
{
  "schema": "octavius.qual.run/1",
  "campaign_id": "...", "test_id": "TC-DEC-03", "scenario_id": "TC-DEC-03--streams12--simultaneous-seeks",
  "run_index": 3, "phase": "measured", "level": "L3-stress",
  "execution_mode": "headless-binary", "profile": "release", "git_head": "...", "binary_sha256": "...",
  "params": { "streams": 12, "seeks": 20, "seek_mode": "simultaneous", "seed": 42 },
  "fixture_hashes": { "h264_720p30_gop120.mp4": "sha256:..." },
  "clock": { "source": "std::time::Instant", "mono_epoch_ms": 123456 },
  "preflight": { "free_ram_bytes": 4100000000, "other_heavy_processes": [], "gate_passed": true },
  "instruments": { "mds_session_dir": null, "preview_perf_report": null, "presentation_trace_json": null,
                   "native_profiler": "export_stage_profile", "external_sampler_hz": 100 },
  "status": "completed_valid | failed_correctness | failed_measurement_incomplete | failed_performance | aborted_preflight | timeout | aborted_crash | aborted_guardrail | harness_error",
  "correctness_verdict": "PASS | FAIL | UNVERIFIED",
  "measurement_completeness_verdict": "COMPLETE | PARTIAL_CAPTURE | INVALID_TRACE | INCOMPLETE_REQUIRED | UNVERIFIED",
  "performance_verdict": "MEETS_TARGET | BELOW_TARGET | BUDGET_REFERENCE_ONLY | TARGET_NOT_DEFINED | REGRESSION_CONFIRMED | EQUIVALENT_WITHIN_NOISE_BAND | IMPROVEMENT_CONFIRMED | INCONCLUSIVE | NOT_COMPARABLE | UNVERIFIED",
  "dag_continue_allowed": true,
  "evidence_refs": ["stage_timings.json", "decode_stress.json", "assertions.json", "process_series.ndjson"]
}
```

**Measurement record** — every numeric value carries its epistemic class (F requirement):

```json
{ "name": "decode_get_frame_us", "value": 38200, "unit": "us", "epistemic": "measured_direct",
  "boundary_start": "before FrameProvider::get_frame", "boundary_end": "after get_frame returns",
  "source": "decode_stress.rs get_frame wrapper", "clock_domain": "process_mono",
  "sample_count": 1200, "limitations": "envelope only; internal demux/queue/convert not separated" }
```

Allowed `epistemic` values: `measured_direct`, `calculated`, `estimated`, `inferred`, `unavailable`, `unverified`. Values that are unavailable are written as `{"epistemic":"unavailable","value":null}` — **never `0` and never omitted silently**.

**Assertion record** (`assertions.json`): `{ id, statement, expected, observed, passed, evidence_ref, oracle: "independent|self-report" }`. A test run is `failed_correctness` if any assertion fails regardless of timing.

### 4.3 Testing levels — kept separate (never mixed in one comparison)

| Level | Name | Definition | Examples | Timing trust & caveats |
|---|---|---|---|---|
| **L1** | Microbenchmark | One isolated in-process operation, fresh process per workload cell where allocator state matters | `project_scale_bench` child modes, cache lookup cost, color conversion cost | Debug vs release must be separated; never compare L1 op latency to end-to-end editor latency |
| **L2** | Subsystem integration | Exercises a real subsystem boundary with test assertions (in-process or local child processes) | `ner-runtime` validate export tests, `ner-gpu` render tests, `decode_stress` single process, audio mixer parity tests | Timing includes harness boundary (e.g. pipe read); record boundary explicitly |
| **L3** | Stress / concurrency | Many streams/processes/layers or adversarial bursts, saturation of a resource | `decode_stress --streams 4/8/12`, 8-layer effects composition, concurrent seek storms | Must record CPU thread counts, page faults, memory compression/free RAM; results valid only on same machine class |
| **L4** | Regression | Re-execution of an established L1/L2/L3 scenario with unchanged parameters under equivalence-key matching | Re-run of `decode_stress` 1/4/8/12 on identical fixture + release build + same ffmpeg SHA | Requires provenance-verified binaries and baseline equivalence key (§7 doc) |
| **L5** | Real-editor manual qualification | Human operates the real Tauri/WebView2 app (`tauri dev` dev runtime, clearly distinguished from a future production runtime; no production EXE required) | Seek/play/undo/edit/export/mask workflows with MDS + `preview_perf` + `presentation-trace` enabled | JS `performance.now()`, rAF proxies, dev-server overhead explicitly labelled; never merged with L1–L4 |
| **L6** | Long-session stability / endurance | Sustained repeated workflows over extended duration with post-cleanup retention checks | `TC-LNG-01` 2 h measured + 0.5 h warm-up headless soak; `TC-LNG-04` dedicated 4 h measured + 0.5 h warm-up media-bound cinematic-project soak (project timeline 4 h, playback windows and excerpt export wall-clock tracked separately) | Growth slopes, plateau detection and post-drop/idle retention, not peak alone |

### 4.4 Workload control requirements (built into the harness contract)

1. **Deterministic fixtures:** fixed SHA-256, fixed seed for synthetic generation and randomized operation sequences; fixture manifest records exact generator command and encoder options.
2. **Controlled workload parameters:** every parameter recorded in `params` (resolution, fps, GOP/keyint, bit depth, pix_fmt, stream count, layer count, effect count, seek positions generated from `seed`).
3. **Environment & hardware capture:** OS build, CPU model/cores, total/free RAM, commit charge, GPU names/drivers/VRAM, FFmpeg binary path+version+SHA-256, GStreamer version, power state, `CARGO_PROFILE_*`, build profile, git HEAD, dirty diff hash, binary SHA-256.
4. **Correlation:** every run gets `campaign_id`, `test_id`, `scenario_id`, `run_index`; when MDS is used for L5 (or selected L2/L3 runs), MDS session config sets `scenario_id = "<test_id>#run-<n>"`, and the harness issues `mark` events `warmup_start`, `measure_start`, `measure_end`, `cleanup_start`, `cleanup_end` so analysis slices only measured windows.
5. **Warm-up vs measurement phases:** separated explicitly and labelled; warm-up samples are excluded from percentile statistics (reported separately as warm-up cost — e.g. `pipeline_init` cold wgpu init is itself an important metric, never hidden).
6. **Repetition and statistics (canonical rule = §3.4.7):** L1/L2/L3 default `N >= 5` independent measured process runs (configurable per test case in catalog; L5 segment counts per scenario, L6/long export per explicit run count). Percentiles are computed per run by `ner_protocol::perf::nearest_rank` (`ceil(p/100*n)-1` on sorted values, deterministic, no interpolation): `p50`/`p90`/`p95` reported when `n >= 20` samples in that run; `p99` reported only when `n >= 20` with `"low_n_tail_estimate": true` for `n < 100` (never decision-grade below `n = 100`). Axis 3 compares per-run statistics `s_j` (median or p95 per run) via median across runs, deterministic bootstrap CI and baseline pairwise self-noise band (Document 7 §5.2) — never percentiles computed across N=5 run summaries. Use forked child processes (`project_scale_bench` pattern) so heap warm state does not leak between cells.
7. **Resource measurement:** existing 100 ms sampler from `decode_stress` (per-process CPU time deltas, working set, private bytes, thread counts, child process count, system available RAM, page-fault counters — Win32 `GetProcessMemoryInfo` `PageFaultCount` + `GetProcessIoCounters` for disk I/O bytes if extended) reused rather than duplicated.
8. **No new visible UI, no production EXE/MSI requirement:** L1–L4 run headless binaries/tests; L5 uses the normal development runtime manually driven by the user; MDS stays terminal-controlled.

---

## 5. Failure classification and root-cause attribution rules

Every failing or slow run is assigned exactly one primary class plus optional contributing classes:

| Class code | Name | Definition | Minimum evidence to assign |
|---|---|---|---|
| `CORRECTNESS_DEFECT` | Wrong output / crash / contract violation | Output, state parity, PTS monotonicity, frame count, colour or resource invariant violated | Failing oracle assertion with artifact reference (e.g. decoded output hash diff, panic backtrace, byte count mismatch) |
| `APP_STAGE_LATENCY` | Time spent inside an identified application stage | A named stage boundary on the critical path exceeds budget/baseline while downstream stages are idle or blocked | Per-stage timing series showing share of critical path, plus corroborating stage counters |
| `QUEUE_OR_BACKPRESSURE_BOUND` | Blocked on bounded queue / inflight gate / channel | Queue residence or condvar/channel wait dominates while producer/consumer stages have headroom | Queue residence stamps + depth/occupancy series or `worker_wait` telemetry (`preview_diag::worker_wait_exit(waited_us)`) |
| `LOCK_OR_SCHEDULER_CONTENTION` | Mutex contention, OS thread oversubscription, context switching | CPU run-queue/thread count saturates cores, thread CPU% sums exceed budget, decode threads oversubscribed | Process/thread count + CPU% series + per-thread/core metrics + stage time correlation (labelled `inferred` unless ETW/lock traces collected) |
| `MEMORY_PRESSURE_OR_RECLAIM` | OOM avoidance, pressure tier Elevated/Critical, reclamation storms, page faults | `ResourcePressureTier` transitions or hard-fault/page-fault spikes coincide with latency spikes | OAMR tier/latch log, `reclaims_triggered` deltas, page-fault deltas and free RAM series |
| `IO_OR_SUBPROCESS_BOUND` | FFmpeg pipe stall, disk throughput/latency, encoder/muxer stall, stderr/readback blockage | File/network/pipe write/read waits or child CPU near 100% of one core while main thread waits on write/send | OS process I/O counters, encoder/muxer stage timers (`frame_encode_write`, `mux_and_encode`), child CPU series |
| `DEV_RUNTIME_OVERHEAD` | Dev server, HMR, React dev build, TS worker, GC / WebView contention | Only in L5: lag spikes correlate with bundler/recompile/HMR activity or React commit work; absent or reduced outside those windows | Correlated timestamps with dev-server events (labelled `inferred` unless bundler emits explicit timing) |
| `INSTRUMENTATION_ARTIFACT` | Observer overhead or event loss changed the measurement | MDS queue drops > threshold, trace lock contention, or on/off A/B changes stage latency materially | MDS `events_dropped`/`lock_contention_drops`, `flush` counters, A/B comparison |
| `MIXED_OR_UNRESOLVED` | Multiple factors or insufficient boundary coverage | Missing instrumentation prevents separating stages | Explicit list of missing measurements (`epistemic: "unavailable"`) |

**Root-cause promotion rule:** a hypothesis is `confirmed_root_cause` only when (a) the stage boundary is directly measured on the critical path, (b) the resource bottleneck or invariant violation is independently corroborated, and (c) where practical a controlled intervention (e.g. 8 vs 12 streams, cache bypass, single stream) moves the metric in the predicted direction. Otherwise report `probable` or `unresolved`. Correlation alone never produces `confirmed_root_cause`.

---

## 6. Machine-readable and human-readable outputs

Each campaign produces:

```
docs/qualification-runs/            (or D:\octavius-qual-runs\<campaign_id>\ — external default to avoid repo bloat; path configurable)
  campaign_manifest.json
  fixtures_resolved.json            # exact fixture files + SHA-256 used
  preflight_log.json
  scenarios/
    <scenario_id>/
      runs/
        run-01/manifest.json
        run-01/assertions.json
        run-01/measurements.json    # array of Measurement records
        run-01/series/...           # native samples.jsonl, decode stress json, frame samples, stage timings, process samples
      run_summary.json              # distribution stats + variance + failures aggregated over runs
  report/
    QUALIFICATION_CAMPAIGN_REPORT.json
    QUALIFICATION_CAMPAIGN_REPORT.md
    REGRESSION_COMPARISONS.md       # only equivalence-key-matched comparisons; mismatches listed in REJECTED_COMPARISONS.md
```

The Markdown report never invents numbers: every table cell links to a scenario/run path and shows `n`, epistemic class and unit. Missing measurements print `UNAVAILABLE (reason)` or `UNVERIFIED`, not `0`.

---

## 7. Relationship to MDS and non-duplication rules

1. **MDS is optional and additive for L1–L4; primary for L5 session context.** L1–L4 prefer the precise native profilers that already exist (`StageGuard`, `FrameSample`, `DecodeSample`, `decode_stress` CSV/JSON, `project_scale_bench` JSON) because they already sit at the right boundaries. Do not route microbenchmark inner loops through MDS events.
2. **Where MDS is used in L5, bridge existing rings rather than re-instrumenting media hot paths.** The most cost-effective bridge is exporting the already-existing telemetry snapshots into the MDS session bundle (or run bundle) at scenario markers: `preview_perf` via existing Tauri commands `octavius_preview_perf_reset` / `octavius_preview_perf_export` (`apps/desktop/src-tauri/src/commands/preview.rs:769, 740` — writes `PerfReport` JSON containing `frames`, `decode_samples`, `import_samples`, lifetime counters and `resources`; reset clears sample rings without clearing lifetime counters), `preview_diag` ring, `presentation-trace.ts` via runtime handle `window.__octaviusPresentationTrace` (`apps/editor-ui/src/features/editor/player/presentation-trace.ts:88–99` — `.enable(true)`, `.reset()`, `.dump()` → `{ enabled, retained, count, dropped }`, no page reload or frontend edit needed; `localStorage["octavius.presentationTrace"]="1"` optional only for reload-time default). Remember `presentation-trace` commits samples **only after an rAF observation** (`:113, 140–147`) so `retained` is survivor-biased under load (`dropped` counts uncommitted rAF-incomplete samples, whereas ring overwrite is `count > retained.length` — see `OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md` forbidden-claim #7). Never call destructive `take_frame_timings` externally (`ring.rs:636` owns it). This avoids adding per-frame MDS overhead on the preview render thread.
3. **Before using MDS numbers in qualification, close or respect the MDS audit defects** (`OCTAVIUS_MEASUREMENT_TRUSTWORTHINESS.md` §3): D1 flush semantics, D2 overhead double count, D3 uncounted frontend/visual loss, D5 edge count/queue delay, D6 commit/placeholder fields. Qualification runs must not cite `collector_overhead_ns`, `queue_delay_ns`, `admission_rejections`, `system_commit_bytes` (as total commit) or edge `count` from MDS.

---

## 8. Operational constraints built into the architecture

- **8 GB / 4C-8T memory safety gate (authoritative = §3.4.2 PF-1..PF-4 and live guardrail):** L1 ≥ **2.5 GiB** (PF-1); L2 / normal builds ≥ **3.0 GiB** (PF-2); heavy release/shell links, 1440p/4K tests, and **all 12-stream/12-provider cells** ≥ **3.5 GiB** (PF-3 — matching prior recorded OOM/lock-failure threshold in `OAMR_TEST_EXECUTION_REPORT.md` and `OAMR_IMPLEMENTATION_PLAN.md`); L6 ≥ **3.0 GiB** stable 5 min with commit < 70% (PF-4). Pre-start commit ≤ 88% (PF-1/2/3). Live abort on Free RAM < 0.8 GiB for 10 s or commit > 92% for 10 s (`aborted_guardrail`). Current free RAM (re-measured **0.80 GiB**, commit **85.49%**, earlier discovery 0.76 GiB) fails preflight — preflight must check and report `aborted_preflight` (`BLOCKED_ENVIRONMENT`), never force-run.
- **Serial compilation and serial heavy scenarios:** `-j 1` passed explicitly and `CARGO_BUILD_JOBS=1` set on every cargo invocation, one `cargo` process at a time, `CARGO_TARGET_DIR` set per workspace to `D:\octavius-qual-target\{export,engine,orch}` per §3.4.1 (`D:\octavius-tauri-target` and repo `target/` never used for campaign builds and never cleaned). `CARGO_INCREMENTAL` / `CARGO_PROFILE_*` recorded in `build_subject` and held constant within a comparison set; never two cargo commands concurrently or concurrent with timing runs. Avoid shell test-binary linking (`apps/desktop/src-tauri`) except single targeted runs under PF-3 (Free RAM ≥ 3.5 GiB); prefer engine/export crate tests and example binaries.
- **No destructive Git, no staging/commits, no new production UI, no Python anywhere:** never run `git reset/checkout --/stash/clean/add/commit/push` on this worktree and never touch the three protected EO18-B files (`transitions.rs`, `fft_filter.rs`, `transition_eval.rs`) or implement pending `PERF-004..010` fixes as part of qualification. Fixture generation invokes **full-path pinned FFmpeg 9.0.2** from Rust (orchestrator) with child `PATH` prepended to pinned 9.0.2 `bin` for all benchmark subprocesses. **Python is not used anywhere in fixture generation, harness, orchestration, oracle comparison or analysis** (Rust + thin PowerShell 5.1 wrappers only).
