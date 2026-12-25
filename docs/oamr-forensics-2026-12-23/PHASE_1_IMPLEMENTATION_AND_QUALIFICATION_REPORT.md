# OAMR Phase 1 — Implementation & Qualification Report

**Date:** 2026-12-24  
**Repository:** `D:\Octavius_Studio_Native`  
**Branch:** `production-readiness`  
**HEAD:** `580b2983ce29e351c98b5b8d2c14832e40af645a`  
**Hardware:** Windows 11, Intel Core i5-10300H (4C/8T), NVIDIA GTX 1650 (4 GB VRAM), 7.84 GiB RAM  
**Free Physical RAM Observed:** `1.35 GiB` (test run) / `2.17 GiB` (final `cargo check`) — below the `3.0 GiB` release-build threshold  
**Git Hygiene:** No staging, commits, pushes, resets, cleans, stashes, or branch switches. All Phase 0 tracked modifications (17 files) and pre-existing untracked files/reports preserved intact.

---

## 1. Executive Summary

All confirmed Phase 1 correctness defects from `docs/Memory Management/details.md:38` are either verified already fixed in live source or fixed and test-verified on this branch. While adding FP16 solid-source effect parity coverage, we also uncovered and fixed a real WGSL matrix defect in `hue-rotate` affecting both RGBA8 and FP16 GPU paths (previously untested in `ner-gpu` and `ner-renderer`).

| Phase 1 Item | Status | Evidence Tag |
|---|---|---|
| Canonical streaming busy-spin (`streaming/canonical.rs`) | Already fixed at HEAD (`cvar.wait_timeout(10 ms)`) | `SOURCE-CONFIRMED` / `TEST-CONFIRMED` (`ner-decoder --lib`: 190/191 parallel; canonical tests passed) |
| Audio callback lock (`audio_session.rs`) | Already fixed at HEAD (lock-free `AtomicU64` + `DurationRecorder`) | `SOURCE-CONFIRMED` |
| Export duration tolerance (`validate.rs`) | Already fixed at HEAD (frame/sample-derived; no 1% scaling) | `SOURCE-CONFIRMED` |
| `frame_cache` quantization (`frame_cache.rs`) | Already fixed at HEAD (`.floor()`) | `SOURCE-CONFIRMED` |
| **Muxer subprocess lifecycle (`muxer/src/lib.rs`)** | **FIXED** (`run_streaming_stdin_mux`: concurrent stderr drain, explicit `drop(stdin)` before wait, kill/reap on write error or timeout, stderr surfaced on failure) | `SOURCE-CONFIRMED` / `TEST-CONFIRMED` (`ner-muxer --lib`: 31/31) |
| **`VideoProvider` fallback CPU threads (`video_provider.rs`)** | **FIXED** (unknown RAM `0` stays at `2`; `AtomicU32` avoids latching when `system_headroom()` is `None`/`0`) | `SOURCE-CONFIRMED` / `TEST-CONFIRMED` (`cpu_decode_threads_tests`: 3/3) |
| **Solid-source effect & FP16 parity (`shader.rs`, `solids_and_effects.rs`)** | **FIXED + EXTENDED** (fixed corrupted `hue-rotate` `sin_a` matrix in WGSL; added 7-effect semi-transparent solid FP16-vs-analytical-vs-RGBA8 parity test) | `SOURCE-CONFIRMED` / `RUNTIME-CONFIRMED` on GTX 1650 |
| Release builds & provenance-verified benchmarks | **BLOCKED** (Free RAM `1.35–2.17 GiB < 3.0 GiB` safety threshold) | `BLOCKED` |

---

## 2. Phase 1 Fixes Implemented (4 Tracked Files Added to Working Tree)

### 2.1 Muxer Subprocess Lifecycle — `rust/export/crates/muxer/src/lib.rs`
- **Root cause (`SOURCE-CONFIRMED`):**
  - `mux_streaming` piped `stderr` with no reader thread, never closed `stdin` before `child.wait()` (guaranteed deadlock), leaked the child on `write_all` failure, and discarded `stderr` on non-zero exit.
  - `mux_prores_streaming` piped `stderr` with no concurrent drain during the `write_all` loop (pipe-full deadlock hazard on chatty FFmpeg).
- **Fix:**
  - Added single module-scope `STREAM_MUX_TIMEOUT` (`300 s`) and `run_streaming_stdin_mux(cmd, frames, label, timeout)`:
    - Pipes `stdin` and `stderr`, sets `stdout` to `null`.
    - Spawns dedicated `ffmpeg-mux-stderr` reader thread before writing frames.
    - On `write_all` error: drops `stdin`, kills & waits child, joins stderr drain, returns error including trimmed stderr.
    - Explicitly `drop(stdin)` before wait loop so child observes EOF.
    - Polls `try_wait()` with deadline; on timeout or wait error kills & waits child, joins stderr drain, and returns error with stderr when present.
    - On non-zero exit returns error including exit status and stderr.
  - Routed both `mux_streaming` and `mux_prores_streaming` through `run_streaming_stdin_mux`.
  - Audited remaining `Stdio::piped()` sites in `ner-muxer` (`StreamHandle` at line 868 and `SequenceStreamHandle` at line 1105): both already spawn concurrent stderr drain threads and drop `stdin` before `wait()`.
  - Audited `ner-decoder` (`audio_provider.rs`, `image_provider.rs`, `ffmpeg.rs`): already drain stderr concurrently with timeout. `runtime/src/pipeline.rs:2242` is a test helper using `Stdio::null()`.
- **Regression tests added (4):**
  - `streaming_stdin_mux_drains_large_stderr_and_closes_stdin_without_deadlock` (>128 KiB stderr + stdin EOF read)
  - `streaming_stdin_mux_reports_stderr_on_nonzero_exit`
  - `streaming_stdin_mux_kills_and_reports_timeout`
  - `streaming_stdin_mux_handles_early_child_exit_broken_pipe`
- **Verification:** `ner-muxer --lib` → **31 passed, 0 failed**.

### 2.2 `VideoProvider` Fallback CPU Thread Policy — `rust/export/crates/decoder/src/video_provider.rs`
- **Root cause (`SOURCE-CONFIRMED`):**
  - `default_cpu_decode_threads(cores, 0)` treated unknown host RAM (`0`) as `Standard`, returning `4` threads per FFmpeg process on headless CLIs or before the governor published `system_headroom()`.
  - `CPU_DECODE_THREADS: OnceLock<u32>` permanently latched that `4` for the lifetime of the process.
- **Fix:**
  - `default_cpu_decode_threads(cores, total_ram_bytes)` returns `DEFAULT_CPU_DECODE_THREADS` (`2`) whenever `total_ram_bytes == 0` or `MemoryClass::Constrained`.
  - Added pure `resolve_cpu_decode_threads(env_override, cores, total_ram_bytes) -> (u32, bool)`.
  - Replaced `OnceLock<u32>` with `AtomicU32` (`0` = unlatched) + `LOGICAL_CORES: OnceLock<usize>`. Only latches when a valid `OCTAVIUS_CPU_DECODE_THREADS` override (`1..=4`) is set or published RAM is `> 0`.
- **Regression tests:** Updated `default_decode_threads_adapt_to_cores_and_memory_class` (`(8, 0) == 2`, `(32, 0) == 2`) and added `unknown_headroom_does_not_latch_decode_threads`.
- **Verification:** `ner-decoder --lib cpu_decode_threads` → **3 passed, 0 failed**.

### 2.3 Solid-Source Effect & FP16 Parity — `rust/export/crates/gpu/src/executor/effects/shader.rs` & `rust/export/crates/gpu/tests/executor_test/solids_and_effects.rs`
- **Audit (`SOURCE-CONFIRMED`):**
  - CPU solid-source alpha parity (`render_colormatte` and `render_shape`) already retains `color[3]` on both fast and effect paths (`renderer/src/timeline/clips.rs:803, 948`).
  - `RenderGraphExecutor::render_transform` and `render_crop` preserve `Rgba16Float` targets.
  - `RenderPipeline` rejects unsupported features in `Rgba16FloatQuality` explicitly with no silent CPU or RGBA8 fallback (`renderer/src/pipeline.rs:1226-1239, 1619-1624`).
- **New defect reproduced & fixed (`RUNTIME-CONFIRMED` on GTX 1650):**
  - Added `fp16_solid_source_effects_match_rgba8_and_preserve_alpha` covering 7 color effects (`brightness`, `contrast`, `saturate`, `grayscale`, `invert`, `sepia`, `hue-rotate`) on semi-transparent solids (`alpha = 0.5` and `0.25`, representing keyframed opacity) in `Rgba16FloatLinear` vs analytical CSS/SVG byte-space contract and `convert_fp16_for_preview` vs `Rgba8Srgb`.
  - **Initial failure (reproduction):** `hue-rotate (a=0.5) ch=0: fp16=[0.12670898, 0.5, 0.14331055, 0.5] expected_lin_premul=[0.016552381, 0.15043345, 0.0088667525, 0.5]`. All other 6 effects passed.
  - **Root cause:** In `shader.rs:151-155`, the WGSL `sin_a` matrix columns for `c.rgb * hue_mat` were corrupted by copy-paste (`(0.213, -0.715, 0.928)`, `(0.787, 0.285, -0.072)`, `(-0.213, 0.715, -0.072)`), mismatching the CSS/SVG standard matrix in `ner_effects::color_matrix::apply_hue_rotate`. Prior to this test, zero tests in `ner-gpu` or `ner-renderer` exercised `hue-rotate`.
  - **Fix:** Replaced the `sin_a` matrix columns in `shader.rs:151-155` with the standard transposed rows matching `color_matrix.rs`:
    - `vec3(-0.213, -0.715, 0.928)`
    - `vec3(0.143, 0.140, -0.283)`
    - `vec3(-0.787, 0.715, 0.072)`
- **Verification:** `fp16_solid_source_effects_match_rgba8_and_preserve_alpha` → **1 passed, 0 failed** on GTX 1650 (both alpha values, all 7 effects, analytical linear-premultiplied check, premultiplied bound `0 <= rgb <= a`, preview-vs-RGBA8 `<= 3 LSB`).

---

## 3. Qualification Test & Check Results

| Command | Result | Notes |
|---|---|---|
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-muxer --lib` | **31 passed, 0 failed** | Includes 4 new streaming stdin mux lifecycle tests |
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib cpu_decode_threads` | **3 passed, 0 failed** | Focused `VideoProvider` fallback & latching tests |
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib` | 190 passed, 1 failed (2 ignored) | `gstreamer_provider::still_memo_accounting_tests::accounting_drops_with_the_provider` failed under parallel execution (`weak.upgrade().unwrap().get() > 0`) |
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib still_memo_accounting_tests::accounting_drops_with_the_provider` | **1 passed, 0 failed** | Passes in isolation (pre-existing parallel global `resource_pressure` interaction, unrelated to Phase 1 edits) |
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-gpu --lib` | **49 passed, 0 failed** (0 ignored) | Includes `every_effect_kind_generates_valid_wgsl` and all `ReadbackLease` tests |
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-gpu --test executor_test` | 75 passed, 2 failed (1 ignored) | Two `media_streaming::cold_start_*` wall-clock timing checks exceeded thresholds under 78-test parallel GPU contention |
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-gpu --test executor_test cold_start -- --test-threads=1` | **2 passed, 0 failed** | Both pass serially in `1.39s` (all 77 runnable `executor_test` cases pass) |
| `cargo test --manifest-path rust/export/Cargo.toml -p ner-renderer --lib -- eo08_4 shapes_masks_tests::` | **22 passed, 0 failed** | Includes `eo08_4_effect_parity_gates`, `eo08_4_transition_parity_gates`, `colormatte_alpha_survives_effect_stack`, `colormatte_evaluated_opacity_applies_with_effects`, `shape_alpha_survives_effect_stack`, `media_alpha_reference_with_effects` |
| `cargo check --manifest-path rust/export/Cargo.toml -p ner-runtime -p ner-muxer -p ner-decoder -p ner-gpu -p ner-renderer --lib` | **Exit 0** (`dev` profile) | Zero errors across all affected export crates |
| `git diff --check` | **Exit 0** | Clean whitespace (2 CRLF-only Git warnings on untouched line endings) |

---

## 4. Working-Tree Diff Summary

`21 files changed, 2086 insertions(+), 224 deletions(-)` (17 Phase 0 files + 4 Phase 1 files):

- **Phase 1 files:**
  - `rust/export/crates/decoder/src/video_provider.rs` (`101 lines changed` in `git diff --stat`)
  - `rust/export/crates/gpu/src/executor/effects/shader.rs` (`+3 / -3`)
  - `rust/export/crates/gpu/tests/executor_test/solids_and_effects.rs` (`+165 / -0`)
  - `rust/export/crates/muxer/src/lib.rs` (single `run_streaming_stdin_mux` + 4 tests; 3 earlier duplicate insertions removed)
- **Phase 0 files (preserved untouched):** `apps/desktop/src-tauri/src/{commands/mask_intel.rs, commands/mattes.rs, state/core.rs, state/preview_matte.rs, tests/preview_matte_tests.rs}`, `rust/engine/crates/octavius-core/src/{timeline_ops.rs, timeline_ops_tests.rs}`, `rust/export/crates/{audio/src/lib.rs, gpu/src/executor/passes.rs, gpu/src/executor/tests.rs, gpu/src/lib.rs, gpu/src/readback_ring.rs, mask-intel/src/cache.rs, mask-intel/src/lib.rs, mask-intel/src/provider_dir.rs, mask-intel/src/provider_dir_tests.rs, runtime/src/validate.rs}`.

---

## 5. Remaining Limitations & Blockers

1. **Release build & benchmark baseline (`BLOCKED`):** Physical free RAM remained at `1.35–2.17 GiB`, below the `3.0 GiB` safety threshold. No release builds or benchmark executables were rebuilt; no performance improvements are claimed without measurements.
2. **Pre-existing parallel test-isolation flake (`ner-decoder`):** `gstreamer_provider::still_memo_accounting_tests::accounting_drops_with_the_provider` failed once under parallel execution because `still_memoize` calls global `request_memory_admission`, and passed immediately when run solo.
3. **Parallel GPU timing sensitivity (`ner-gpu`):** `media_streaming::cold_start_*` exceeded wall-clock bounds under 78-test parallel GPU load and passed cleanly with `--test-threads=1` (`1.39s`).
4. **Live desktop / 4-hour export qualification:** Not run in this phase; remains deferred until host RAM permits release builds and media-bound integration runs.

## 6. Verdict

- **Phase 1 correctness implementation:** **COMPLETE** (all confirmed Phase 1 correctness defects closed and verified with focused & regression tests, plus newly discovered WGSL `hue-rotate` matrix defect fixed and verified on GTX 1650).
- **Release build / benchmark qualification:** **BLOCKED** (insufficient free physical RAM `< 3.0 GiB`).
- **No staging, commits, or pushes performed.**
