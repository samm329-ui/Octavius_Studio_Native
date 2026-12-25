# OAMR — Benchmark Readiness & Read-Only Phase 1 Preparation Report

**Date:** 2026-12-24
**Repository:** `D:\Octavius_Studio_Native`
**Branch:** `production-readiness`
**HEAD:** `580b2983ce29e351c98b5b8d2c14832e40af645a`
**Staged changes:** None (`git diff --cached --name-only` empty)
**Tracked modifications preserved:** All 17 Phase 0 / MatteCache files untouched
**Benchmark Readiness Status:** **`BLOCKED`** (`FreeRAM = 1.75 GiB / 7.84 GiB < 3.0 GiB` release-build threshold)
**Phase 1 Implementation Status:** **NOT STARTED** (read-only preparation only)

---

## 1. Benchmark Readiness Gate — `BLOCKED`

| Gate Check | Measured Value | Required | Status |
|---|---|---|---|
| Branch / HEAD / staged clean | `production-readiness` / `580b2983c` / 0 staged | Preserved | **PASS** |
| All 17 Phase 0 tracked files preserved | Intact, `git diff --check` clean | Preserved | **PASS** |
| Free physical RAM | **`1.75 GiB / 7.84 GiB`** | `>= 3.0 GiB` | **`BLOCKED`** |
| Fresh release `export_profile.exe` + SHA-256 | Not built (blocked by RAM) | Built from HEAD | **`BLOCKED`** |
| Fresh release `project_scale_bench.exe` + SHA-256 | Not built (blocked by RAM) | Built from HEAD | **`BLOCKED`** |
| Fresh release `decode_stress.exe` + SHA-256 | Not built (blocked by RAM) | Built from HEAD | **`BLOCKED`** |

No old binaries were substituted and no baseline measurements were fabricated.

### Exact Release Build & Baseline Commands (Run Once Free RAM `>= 3.0 GiB`)
```powershell
# 1. Re-verify RAM >= 3.0 GiB, branch, HEAD, and working tree before building.
# 2. Build (single-threaded jobs = 1 via .cargo/config.toml):
cargo build --manifest-path rust/export/Cargo.toml --release --example export_profile
cargo build --manifest-path rust/engine/Cargo.toml --release --example project_scale_bench
cargo build --manifest-path rust/export/Cargo.toml --release --example decode_stress

# 3. Record HEAD, git diff --stat, rustc/cargo versions, build timestamp, and SHA-256 for each .exe.
# 4. Run baselines:
#    - export_profile.exe: Rgba8Fast AND Rgba16FloatQuality (360p single, 720p single, 720p multilayer, 1440p, 4K; log pipeline_init separately).
#    - project_scale_bench.exe: --counts 100,500,1000,2000 and --mode splitcompare --counts 2000 (+ 4h fixture profile).
#    - decode_stress.exe: streams = 1,2,3,4,6,8,12 x threads = 1,2,4 on 720p30 long-GOP.
```

---

## 2. Live-Source Audit of Spec Phase 1 Items (`docs/Memory Management/details.md:38`)

Every item from the governing spec's Phase 1 list was checked directly against current HEAD (`580b2983c`) — **4 of 7 are already fixed**!

| # | Spec Phase 1 Item | Live Source Status at `580b2983c` | Exact File:Line & Owner | Existing Test / Focused Command |
|---|---|---|---|---|
| 1 | Canonical streaming busy-spin | **ALREADY FIXED (`SOURCE-CONFIRMED`)** — parks with `shared.cvar.wait_timeout(buf, Duration::from_millis(10))` on every miss including future frames. | `rust/export/crates/decoder/src/streaming/canonical.rs:70-104` | `streaming/tests.rs:1055` (`cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib await_canonical_frame`) |
| 2 | Audio-callback lock | **ALREADY FIXED (`SOURCE-CONFIRMED`)** — `record_callback_duration` uses `AtomicU64` + `DurationRecorder` (no `Mutex`). `record_block_duration` (`block_durations_1s: Mutex<...>`) runs on the **render worker thread** (`audio_session.rs:5692`), NOT the cpal callback. | `rust/engine/crates/octavius-playback/src/audio_session.rs:604-618, 5692` | `audio_session.rs:6350` (`cargo test --manifest-path rust/engine/Cargo.toml -p octavius-playback --lib audio_session`) |
| 3 | Export validation tolerance (cap 1% term) | **ALREADY FIXED (`SOURCE-CONFIRMED`)** — uses frame-derived `video_duration_tolerance_ms(frame_ms)` and sample-derived `audio_duration_tolerance_ms`. No 1% duration scaling. | `rust/export/crates/runtime/src/validate.rs:138-145, 170-180` | `validate.rs:422` (`cargo test --manifest-path rust/export/Cargo.toml -p ner-runtime --lib validate`) |
| 4 | `VideoProvider` fallback dims / `-threads` | **LIVE DEFECT (`SOURCE-CONFIRMED`)** — `default_cpu_decode_threads(8, 0)` returns `4` (treats unknown RAM `0` as `Standard`), and `cpu_decode_threads()` permanently latches it in `OnceLock` on startup race / headless CLIs. Test line `84` asserts `== 4`! | `rust/export/crates/decoder/src/video_provider.rs:31-56, 84` (`PERF-006`) | `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib cpu_decode_threads` |
| 5 | `frame_cache` range / quantization consistency | **ALREADY FIXED (`SOURCE-CONFIRMED`)** — `FrameKey::at_time` uses `.floor()`, matching `tier_at`, `scene::frame_index_at`, and `FrameRate::frame_at_ms`. | `rust/engine/crates/octavius-playback/src/frame_cache.rs:260-269, 630-647` | `frame_cache.rs:839, 879` (`cargo test --manifest-path rust/engine/crates/octavius-playback --lib frame_cache`) |
| 6 | Solid-source effect parity (CPU vs GPU vs FP16) | **PARTIAL (`SOURCE-CONFIRMED`)** — `eo08_4_effect_parity_gates` tests only 3 RGBA8 effects (`brightness`, `grayscale`, `invert`) and silently prints `UNVERIFIED` on GPU probe error. Full solid-source FP16 parity coverage requires explicit test verification. | `rust/export/crates/renderer/src/tests/eo08_4_parity_tests.rs:122-165`; `shapes_masks_tests.rs:723`; `gpu/tests/executor_test/solids_and_effects.rs` | `cargo test --manifest-path rust/export/Cargo.toml -p ner-renderer --lib eo08_4_effect_parity_gates` |
| 7 | Remaining `stderr` / subprocess lifecycle hazards | **MOSTLY FIXED; 1 LIVE HAZARD (`SOURCE-CONFIRMED`)** — `audio_provider.rs:170`, `image_provider.rs:148`, and `ffmpeg.rs:132` already use concurrent `stderr_drain` + timeout. **LIVE:** `muxer/src/lib.rs:585-611` pipes `stdin` + `stderr` with **no** `stderr_drain` thread and **no** `drop(stdin)` before `child.wait()` (pipe deadlock hazard if FFmpeg emits > pipe buffer stderr, or hangs waiting for stdin EOF!). | `rust/export/crates/muxer/src/lib.rs:585-611` | Inspect callers of line `585` function & add piped-stderr regression test (`cargo test --manifest-path rust/export/Cargo.toml -p ner-muxer --lib`) |

---

## 3. OAMR Performance Phase 1 Items (Dependency Order & File Conflicts)

From [OAMR_IMPLEMENTATION_PLAN.md](file:///C:/Users/jishu/.gemini/antigravity/brain/2d0c0e41-c469-4ef0-b3d4-e55e345bd372/OAMR_IMPLEMENTATION_PLAN.md) (after release baseline capture):

| Order | Item | Target Files | Conflicts / Overlap | Focused Test Command |
|---|---|---|---|---|
| **1** | **Subprocess `stderr` + `drop(stdin)` fix** | `rust/export/crates/muxer/src/lib.rs:585-611` | Independent of decoder/engine/audio. Overlaps later `PERF-007` if muxer changes. | `cargo test --manifest-path rust/export/Cargo.toml -p ner-muxer --lib` |
| **2** | **`PERF-006` (`cpu_decode_threads` + `WindowLimiter`)** | `rust/export/crates/decoder/src/video_provider.rs:31-56,84`; `streaming/types.rs:549-558`; `streaming/tests.rs:115-129` | Independent. Calibrate against `decode_stress.exe` baseline sweep FIRST! | `cargo test --manifest-path rust/export/Cargo.toml -p ner-decoder --lib` |
| **3** | **`PERF-005` (`float_roundtrip` + compact deltas + lazy `begin_batch`)** | `rust/engine/Cargo.toml:40` (align `rust/export/Cargo.toml:43`, `apps/desktop/src-tauri/Cargo.toml:34`); `octavius-core/src/history.rs`; `octavius-app/src/dispatch.rs` | Separate crate (`rust/engine`); Cargo feature change triggers wide rebuild. | `cargo test --manifest-path rust/engine/Cargo.toml -p octavius-core --lib history` |
| **4** | **`PERF-004` (conditional audio pre-pass)** | `rust/export/crates/audio/src/lib.rs:1337-1410, 1665-1710` | Touches `audio/src/lib.rs` (already modified in Phase 0 Step 3 — non-overlapping lines, test-only vs `ClipVoice`). Must keep `fade_out_ms`, `AU-3`, and EOF parity! | `cargo test --manifest-path rust/export/Cargo.toml -p ner-audio --lib` |
| **5** | **`PERF-007` (`SharedGpuDevice` reuse first, then bounded 2-frame writer)** | `rust/export/crates/runtime/src/pipeline.rs:44-60, 600-618, 869-964` | Depends on `PERF-006` / `muxer` stability and release `export_profile.exe` baseline. Do NOT touch `Rgba16FloatQuality` contract! | `cargo test --manifest-path rust/export/Cargo.toml -p ner-runtime --lib` |
| **6** | **Solid-source FP16 parity audit** | `rust/export/crates/renderer/src/tests/eo08_4_parity_tests.rs`; `gpu/tests/executor_test/solids_and_effects.rs` | Independent test coverage gate (uses GTX 1650). | `cargo test --manifest-path rust/export/Cargo.toml -p ner-renderer --lib eo08_4_effect_parity_gates` |

*(No file conflicts with Phase 0's `validate.rs`, `timeline_ops.rs`, `mask-intel`, `readback_ring.rs`, or `commands/mattes.rs` except `audio/src/lib.rs` where Step 3 only touched `#[cfg(test)]`.)*

---

## 4. Exact Stop Status

- **Benchmark readiness:** **`BLOCKED`** — awaiting free physical RAM `>= 3.0 GiB` (currently `1.75 GiB`).
- **Source files modified in this turn:** **None** (only this new report file was created).
- **Phase 1:** **NOT started** — requires baseline completion and separate explicit authorization.
