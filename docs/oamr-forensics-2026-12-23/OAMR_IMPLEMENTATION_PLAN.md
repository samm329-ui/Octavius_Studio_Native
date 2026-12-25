# Octavius Studio — OAMR Implementation Plan (3-Pass Cross-Verified)

> [!IMPORTANT]
> **Status:** Active implementation plan — **Phase 0 (P0), Step 3 (`PERF-011`), and Master Spec Phase 1 correctness defects are COMPLETE and test-verified.** Performance optimization items (`PERF-004`, `PERF-005`, `PERF-006` Part B, `PERF-007`, `PERF-008`, `PERF-009`, `PERF-010`) and provenance-verified release benchmarks remain pending.
> **Repository:** `D:\Octavius_Studio_Native` · **Branch:** `production-readiness` · **Current HEAD:** `580b2983ce29e351c98b5b8d2c14832e40af645a` *(plan originally drafted at `344eaf7564ac96c6d505cf8ae53c99f10cfe602a`; 13 docs-only commits landed externally touching zero source files)*
> **Prior Forensic Evidence:** [docs/oamr-forensics-2026-12-23/](file:///D:/Octavius_Studio_Native/docs/oamr-forensics-2026-12-23/) (10 forensic reports + 3 phase reports)
> **Live Execution Reports:** [PHASE_0_CLOSURE_REPORT.md](file:///D:/Octavius_Studio_Native/docs/oamr-forensics-2026-12-23/PHASE_0_CLOSURE_REPORT.md) · [PHASE_1_BENCHMARK_READINESS_REPORT.md](file:///D:/Octavius_Studio_Native/docs/oamr-forensics-2026-12-23/PHASE_1_BENCHMARK_READINESS_REPORT.md) · [PHASE_1_IMPLEMENTATION_AND_QUALIFICATION_REPORT.md](file:///D:/Octavius_Studio_Native/docs/oamr-forensics-2026-12-23/PHASE_1_IMPLEMENTATION_AND_QUALIFICATION_REPORT.md)
> **Governing Principle:** Complete and tighten existing OAMR subsystems (`resource_pressure`, `FrameProvider`, `WindowLimiter`, `RenderGraphExecutor`, `ReadbackRing`, `SharedGpuDevice`, `FrameCache`, `TemporalFrameCache`, `DecodedAudioCache`, `MatteCache`, `Store`/`History`, `AudioMixer`). **Zero parallel architectures, zero quality downgrades, zero weakened validation.**

---

## 0. Live Implementation Status (Updated 2026-12-24)

Two tracks exist in the repo docs and are reconciled here so nothing is ambiguous:
1. **Master Spec Phase 1 (Correctness Defects — `docs/Memory Management/details.md:38`)** — **COMPLETE**
2. **This Plan's P0–P3 Optimization Roadmap (`PERF-001`..`PERF-011`)** — **P0 & P3 COMPLETE; `PERF-006` Part A COMPLETE; remaining P1/P2 optimizations PENDING**

| Track / ID | Work Item | Status | Verification / Key Files |
|---|---|---|---|
| **Baseline** | Clean release rebuild & provenance-verified benchmarks (`export_profile`, `project_scale_bench`, `decode_stress`) | **BLOCKED** | Free physical RAM `1.35–2.17 GiB / 7.84 GiB` (`< 3.0 GiB` safety threshold). No release builds forced; no unverified gains claimed. |
| **P0 — `PERF-001`** | 1440p & 4K export validation (`set_decode_config(with_output_box)`) | **DONE (CLOSED: PASS)** | `rust/export/crates/runtime/src/validate.rs` — real 1440p & 4K H.264 decode tests (`ner-runtime --lib validate`: 12/12). |
| **P0 — `PERF-002`** | `roll_edit` & `slide_edit` clamp/NaN/infinity safety | **DONE (CLOSED: PASS)** | `octavius-core/src/timeline_ops.rs` + `timeline_ops_tests.rs` (22/22). |
| **P0 — `PERF-003`** | `MatteCache` byte budget, pre-insert admission, LRU, pressure reclaimer, shared `AppState` ownership, targeted invalidation, `Arc`-aware eviction, render-cache coherency | **DONE (CLOSED: PASS)** | `mask-intel/src/{cache.rs, lib.rs, provider_dir.rs}` + `apps/desktop/src-tauri/src/{state/core.rs, state/preview_matte.rs, commands/mask_intel.rs, commands/mattes.rs}` — `ner-mask-intel` 51/51, desktop matte 13/13 incl. 7-step Arc-aware regression test. |
| **P0 — `ReadbackRing`** | `in_flight_bytes` accounting, RAII `ReadbackLease`, error-path release, never park mapped buffers, monotonic `POLL_BACKOFF` clamp | **DONE (CLOSED: PASS)** | `gpu/src/{readback_ring.rs, lib.rs, executor/passes.rs, executor/tests.rs}` — `ner-gpu --lib`: 49/49 on GTX 1650. |
| **P3 — `PERF-011`** | Unify `ner-audio` global-cache test mutexes | **DONE (CLOSED: PASS)** | `audio/src/lib.rs` — `global_audio_cache_test_lock()` + `serial_lock()` on 9 tests (144/144 parallel × 4 consecutive runs). |
| **Spec P1 — Already Fixed** | Canonical streaming busy-spin, audio callback lock, export duration tolerance, `frame_cache` `.floor()` quantization | **CONFIRMED FIXED** | `SOURCE-CONFIRMED` at HEAD `580b2983c`. |
| **Spec P1 — Muxer** | Streaming stdin mux lifecycle (concurrent stderr drain, `drop(stdin)` before wait, kill/reap on write error/timeout, stderr reporting) | **DONE** | `muxer/src/lib.rs` — `run_streaming_stdin_mux` + 4 tests (`ner-muxer --lib`: 31/31). |
| **Spec P1 / `PERF-006` Part A** | `VideoProvider` fallback CPU threads (`total_ram == 0` stays `2`, `AtomicU32` avoids premature `OnceLock` latching) | **DONE** | `decoder/src/video_provider.rs` — `cpu_decode_threads_tests`: 3/3. (`ner-decoder --lib`: 190/191 parallel; 1 pre-existing `still_memo` global-pressure flake passed 1/1 solo.) |
| **Spec P1 — Solid/FP16 Parity** | Solid-source effect & keyframed-opacity FP16 parity + WGSL `hue-rotate` `sin_a` matrix fix | **DONE** | `gpu/src/executor/effects/shader.rs` + `solids_and_effects.rs` — fixed corrupted `sin_a` columns affecting both RGBA8 & FP16; 7-effect semi-transparent solid test passes on GTX 1650 (`ner-gpu --lib`: 49/49; `executor_test`: 75/77 parallel + 2/2 `cold_start` serial; `ner-renderer`: 22/22). |
| **P1 — `PERF-005`** | History compact deltas (`ADD`/`REMOVE`/`TOGGLE_EFFECT`, keyframes, `ROLL`/`SLIP`/`SLIDE`), `float_roundtrip`, lazy `begin_batch` snapshot | **PENDING (NEXT)** | Not yet started (`octavius-core/src/history.rs`, `octavius-app/src/dispatch.rs`, `Cargo.toml`). |
| **P1 — `PERF-006` Part B** | Hardware-aware `global_live_stream_ceiling_for(...)` in `WindowLimiter` + thread/stream calibration sweep | **PENDING** | Not yet started (`decoder/src/streaming/types.rs`). |
| **P1 — `PERF-007`** | `SharedGpuDevice` reuse in export (Part A) + bounded 2-frame render→write pipeline (Part B) | **PENDING** | Not yet started (`runtime/src/pipeline.rs`). |
| **P1 — `PERF-004`** | Conditional skip of duplicate `ClipVoice::new` `DryVoice` pre-pass | **PENDING** | Not yet started (`audio/src/lib.rs`). |
| **P2 — `PERF-008`** | Precompute `unrenderable_spans` / `missing_sources` on `RenderSnapshot` + single-lock `FrameCache` (`Arc<[u8]>`) | **PENDING** | Not yet started. |
| **P2 — `PERF-009`** | Zero-copy `Arc` hits in `TemporalFrameCache` and `DecodedAudioCache` | **PENDING** | Not yet started. |
| **P2 — `PERF-010`** | Single-serialize `save_project_atomic` + gated native `localStorage` autosave | **PENDING** | Not yet started. |
| **Re-Qualification** | Live Tauri/WebView2 playback + 4h media-backed playback/export | **PENDING** | Needs `>= 3.0 GiB` free RAM and real media bound to `project-4h-v3.json`. |

**Working-tree totals (2026-12-24):** `21 files changed, 2086 insertions(+), 224 deletions(-)` (17 Phase 0 files + 4 Phase 1 files). `git diff --check` exit `0`. No staging, commits, or pushes.

---

## 1. Executive Summary & Binary Provenance

### Target Hardware Baseline
- **OS:** Windows 11 Home Single Language (`10.0.26300`)
- **CPU:** Intel Core i5-10300H (4 physical cores / 8 logical threads)
- **RAM:** 7.84 GiB physical (`8,221,704 KB`)
- **GPU:** NVIDIA GeForce GTX 1650 (4 GB VRAM, driver `32.0.16.1091`) + Intel UHD Graphics (`30.0.100.9805`)
- **Cargo config:** `CARGO_TARGET_DIR=D:\octavius-tauri-target`, `jobs = 1`, `runner = tools/cargo-gst-runner.ps1`

### Pre-Built Benchmark Binary Provenance (Gap Disclosed)

| Binary | Size (bytes) | Build Timestamp | SHA-256 | Provenance vs HEAD |
|---|---:|---|---|---|
| `export_profile.exe` | 26,456,576 | `2026-12-23T01:20:42+05:30` | `9F5897BFDAAE63EC818A87DAA6AA453FB99430A9C997AD63232DC0574204F32` | **Unproven** — built before commits `d47fabbe4` (`pipeline.rs`, `22:12:15`), `500dd4327` (`streaming/types.rs`, `22:12:00`), `a3cd35b7d` (`validate.rs`, `19:32:53`). |
| `project_scale_bench.exe` | 4,529,152 | `2026-12-23T00:22:15+05:30` | `45B8011C72DEBB55C8845427E30F86CD93DD71DB0C50D0058DE5974CF391ADF9` | **Unproven** — no embedded git SHA; newer than `history.rs` commit `474ef6ac5` (`2026-12-22T23:26:35`). |
| `stress_campaign.exe` | 4,808,192 | `2026-12-23T01:57:26+05:30` | `B8A0AFBD50AC6EDC7A4C56D11EEF458904BE69EB1CA876D506A08EC00AE3499E` | **Unproven** — no embedded git SHA. |
| `decode_stress.exe` | 1,450,496 | `2026-12-23T01:03:50+05:30` | `AFE4E18021858713CAB55A1A25E7A2CC38A6A4528326D4D47C907E6B596DF32F` | **Unproven** — built before `500dd4327` (`streaming/types.rs`). |

> [!WARNING]
> **Action required before claiming post-fix deltas:** Rebuild the benchmark binaries cleanly from HEAD (when available RAM ≥ 3.0 GiB) to establish baseline numbers with exact HEAD provenance, then rebuild again after each phase.

### Corrections & New Catches vs Turn 1 Forensic Reports

| Item | Turn 1 Report Statement | Verified Live Source Reality (Turn 2 Audit) |
|---|---|---|
| **`PERF-006` (`cpu_decode_threads`)** | "Each decoder process can use 2 decoding threads" | **BUG:** `video_provider.rs:31-56` caches `cpu_decode_threads()` in a `OnceLock<u32>`. When `system_headroom()` is `None` (`0` bytes — before first 500 ms governor tick, or **forever** in headless CLIs like `decode_stress.exe`), `machine_memory_class(0)` returns `MemoryClass::Standard`, so `default_cpu_decode_threads(8, 0)` latches **`(8/2).clamp(2, 4) = 4` threads**! Twelve streams can spawn up to **`12 × 4 = 48`** decoder threads on 8 logical cores. |
| **`PERF-011` (`ner-audio` tests)** | "Tests mutate a process-global cache concurrently" | **Exact mechanism:** Two **separate** `#[cfg(test)]` mutexes exist — `DECODE_CACHE_TEST_MUTEX` (`audio/src/lib.rs:3380`) in `mod tests` and `serial_lock()` (`audio/src/lib.rs:4556`) in `mod decoded_cache_accounting_tests` — allowing both suites to mutate `DECODED_AUDIO_CACHE` simultaneously. |
| **`PERF-009` (`TemporalFrameCache::get`)** | "Clones a full `VideoFrame` twice on cache hit" | **Correction:** `renderer/src/types.rs:470-478` performs **1 redundant full-frame clone on cache hit** (`self.entries.push_back(entry.clone())`), plus 1 full-frame clone on miss (`renderer/src/timeline/core.rs:55,69`). |
| **`PERF-002` (`slide_edit`)** | Only flagged `roll_edit` panic | **Adjacent identical panic:** `timeline_ops.rs:818` (`slide_edit`) calls `delta_ms.clamp(min_d, max_d)` without checking `min_d > max_d`, and line `795` calls `.partial_cmp(...).unwrap()` (panics on `NaN`). Three inconsistent min-duration constants/rules also exist. |
| **`PERF-003` (`commands/mask_intel.rs`)** | Only flagged `MatteCache` unbounded memory | **Adjacent no-op defect:** `commands/mask_intel.rs:384-396` (`octavius_mask_invalidate_range`) constructs a brand-new empty `MatteCache::new()` and calls `invalidate_for_direction` on it — invalidating nothing. |
| **`ReadbackRing` + `passes.rs`** | Flagged missing in-flight accounting only | **Two extra bugs:** `passes.rs:1004` and `1010` bail on disconnect/timeout without releasing the checked-out buffer, and `passes.rs:1016` wraps `POLL_BACKOFF` via `% POLL_BACKOFF.len()` back from `5000 µs` to `50 µs` at attempt 32. |
| **`PERF-001` (`validate.rs`)** | General proposal to pass explicit config | **Minimal 2-line fix confirmed:** `AssetStore::get_provider` opens `StreamingVideoProvider` lazily (`validate.rs:369-374`). `FrameProvider::set_decode_config` already exists (`decoder/src/types.rs:830`), and `PreviewDecodeConfig::with_output_box(w, h)` sets `max_edge: w.max(h)` (`decoder/src/types.rs:141-146`). No `AssetStore` signature break needed. |

---

## 2. Current ("Bleeding") Architecture vs Target OAMR Architecture

```mermaid
flowchart TD
    subgraph BLEEDING["Current Bleeding Paths (Bypassing / Violating OAMR)"]
        E1["dispatch.rs: begin_batch / fallback"] -->|"full Project::clone + JSON snapshot"| E2["history.rs: serde_json without float_roundtrip"]
        P1["preview_loop/render.rs: cache hit"] -->|"O(N) clip scan per frame"| P2["collect_skipped (2,640 clips)"]
        P1 -->|"try_reserve_exact + full RGBA copy"| P3["cached_frame_rgba"]
        D1["WindowLimiter: Normal=16"] -->|"cpu_decode_threads OnceLock=4 on None headroom"| D2["Up to 48 ffmpeg threads on 4C/8T"]
        M1["MatteCache"] -->|"No byte cap / no LRU / no reclaimer"| M2["Unbounded retention"]
        R1["ReadbackRing"] -->|"Only parked slots accounted; error paths leak"| R2["Under-reported GPU bytes"]
        X1["runtime/pipeline.rs: serial frame loop"] -->|"render_frame_timed -> blocking readback -> write_frame"| X2["No CPU/GPU/encode overlap + cold GPU init"]
        A1["audio/ClipVoice::new"] -->|"Full DryVoice pre-pass even without norm effects"| A2["2x decode + resample"]
        V1["validate.rs: decode_check_frame"] -->|"Default 1920px preview cap"| V2["Rejects 1440p / 4K exports"]
    end
```

```mermaid
flowchart TD
    subgraph TARGET["Target Integrated OAMR Paths (Same Subsystems, Tightened Contracts)"]
        T1["Store/dispatch + History"] -->|"float_roundtrip + effect/keyframe deltas + lazy batch clone"| T2["O(touched) undo/redo, exact parity"]
        T3["RenderSnapshot"] -->|"Precomputed unrenderable intervals + Arc<[u8]> FrameCache"| T4["O(k) skip check + 0-copy hit"]
        T5["WindowLimiter + cpu_decode_threads"] -->|"Live headroom query + aggregate CPU thread budget"| T6["Bounded ffmpeg threads matched to 4C/8T"]
        T7["MatteCache"] -->|"Byte budget + admission + LRU + Weak reclaimer + owner handle"| T8["Bounded & pressure-responsive"]
        T9["ReadbackRing + ReadbackLease"] -->|"parked + in_flight accounting + Drop release + clamped backoff"| T10["Exact GPU accounting & zero leak"]
        T11["runtime/pipeline.rs"] -->|"SharedGpuDevice + bounded 2-frame pipeline (decode/render/write)"| T12["Overlapped execution, strict order, Rgba16FloatQuality intact"]
        T13["audio/ClipVoice::new"] -->|"Conditional pre-pass (analysis only when norm/LUFS active)"| T14["1x decode when unnormalized, AU-3 parity intact"]
        T15["validate.rs"] -->|"set_decode_config(with_output_box(exp.w, exp.h))"| T16["Full-res 1440p/4K validation"]
    end
```

---

## 3. Phase 0 — P0 Correctness & Resource Safety

### 3.1 `PERF-001` — High-Resolution Export Validation Rejects 1440p & 4K

**File:** [validate.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/runtime/src/validate.rs#L367-L396)
**Supporting APIs verified:**
- [asset_store.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/asset_store.rs#L216): `pub async fn get_provider(&mut self, src: &str) -> Result<Arc<dyn FrameProvider>>`
- [types.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/types.rs#L141-L146): `PreviewDecodeConfig::with_output_box(width, height)` sets `max_edge: width.max(height), output_box: Some((width, height))` (no 1920 cap!).
- [streaming/provider.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/streaming/provider.rs#L203-L205): `set_decode_config` writes `*self.decode_config.lock().unwrap() = config`.
- [streaming/process.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/streaming/process.rs#L142-L144) & [L459-L488](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/streaming/process.rs#L459-L488): both `spawn_stream` and the fallback `VideoProvider` read `self.decode_config` lazily when decoding begins.
- [video_provider.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/video_provider.rs#L1229-L1231): `VideoProvider::set_decode_config` updates its config identically.

**Bleeding causal chain:**
`validate.rs:369` constructs a fresh `AssetStore` → `get_provider` creates a provider inheriting process-default `PreviewDecodeConfig` (1920 px edge cap) → `provider.dimensions()` returns native `(2560, 1440)` or `(3840, 2160)` → `get_frame(t_ms)` spawns FFmpeg scaled to `1920×1080` (`8,294,400` B) → byte-length check at line 387 compares against `w * h * 4` (`14,745,600` B for 1440p; `33,177,600` B for 4K) → rejects and deletes valid export.

**Exact Before (`validate.rs:371-386`):**
```rust
    let provider = store
        .get_provider(&key)
        .await
        .map_err(|e| format!("cannot open exported file for decode check: {e}"))?;
    let (w, h) = provider.dimensions();
    if w != exp.width || h != exp.height {
        return Err(format!(
            "decoded frame is {w}x{h}, requested {}x{}",
            exp.width, exp.height
        ));
    }
    // Mid-timeline: frame 0 can be encoder priming; the middle must be real.
    let t_ms = (exp.total_ms / 2.0).max(0.0);
    let frame = provider
        .get_frame(t_ms)
        .map_err(|e| format!("cannot decode frame at {t_ms:.0}ms: {e}"))?;
```

**Exact After:**
```rust
    let provider = store
        .get_provider(&key)
        .await
        .map_err(|e| format!("cannot open exported file for decode check: {e}"))?;
    let (w, h) = provider.dimensions();
    if w != exp.width || h != exp.height {
        return Err(format!(
            "decoded frame is {w}x{h}, requested {}x{}",
            exp.width, exp.height
        ));
    }
    // Validate at the exact requested output geometry; never inherit the live
    // preview decoder's 1920 px edge cap. `store` is local and freshly created,
    // so no streaming child has been spawned yet when this config is installed.
    provider.set_decode_config(ner_decoder::PreviewDecodeConfig::with_output_box(
        exp.width,
        exp.height,
    ));
    // Mid-timeline: frame 0 can be encoder priming; the middle must be real.
    let t_ms = (exp.total_ms / 2.0).max(0.0);
    let frame = provider
        .get_frame(t_ms)
        .map_err(|e| format!("cannot decode frame at {t_ms:.0}ms: {e}"))?;
```

**Invariants & edge cases:**
- `store` is created inside `decode_check_frame` (`validate.rs:369`), so `provider` has no spawned child yet.
- `PreviewDecodeConfig::with_output_box` preserves exact aspect and raises `max_edge` to `exp.width.max(exp.height)`.
- If a decoder backend also checks `still_decode_config`, `validate.rs` is unaffected because `store` never calls `set_still_decode_config`.
- **Does NOT weaken validation:** pixel byte-length check (`w * h * 4`) and black-frame oracle remain strict.
- **Note:** Re-verify 1440p and 4K export end-to-end (Turn 1 did not re-run 1440p/4K).
- **Acceptance test:** Add a `validate.rs` unit/integration test asserting a 2560×1440 (and 3840×2160) synthetic MP4 passes `decode_check_frame` and returns exact `w * h * 4` bytes; also re-run export integration tests for 1440p and 4K.

---

### 3.2 `PERF-002` — `roll_edit` & `slide_edit` Panic on Short Clips / `NaN` + Min-Duration Divergence

**Files:**
- [timeline_ops.rs](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/timeline_ops.rs#L712-L825)
- [reducer/clips.rs](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/reducer/clips.rs#L109) (`pub(crate) const MIN_CLIP_MS: f64 = 100.0;`)
- [ripple_delete/types.rs](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/ripple_delete/types.rs#L5) (`pub const MIN_CLIP_MS: f64 = 100.0;`)

**Bleeding causal chain:**
When `left_dur < min_clip` or `right_dur < min_clip` (e.g., after a short-clip split — `split_clip_with_temp_ids` allows clips shorter than 1 frame), `min_delta = -(left_dur - min_clip) > 0` and `max_delta = right_dur - min_clip < 0`. So `min_delta > max_delta`, and `delta_ms.clamp(min_delta, max_delta)` panics inside Rust `core::num::f64::clamp` (`debug_assert` / panic). The **exact same bug** exists in `slide_edit` at line `818`, plus `a.display.from.partial_cmp(&b.display.from).unwrap()` at line `795` panics on `NaN`.

**Exact Before (`timeline_ops.rs:734-742` & `795, 805-821`):**
```rust
    // roll_edit (lines 734-742)
    let min_clip = sequence_min_clip_ms(project);
    let min_delta = -(left_dur - min_clip);
    let max_delta = right_dur - min_clip;
    let clamped_delta = delta_ms.clamp(min_delta, max_delta);

    if clamped_delta.abs() < 1e-4 {
        return Ok(0.0);
    }
```
```rust
    // slide_edit (lines 795, 805-821)
    sorted_clips.sort_by(|a, b| a.display.from.partial_cmp(&b.display.from).unwrap());
    ...
    let min_clip = sequence_min_clip_ms(project);
    let min_d = if let Some(p) = prev {
        -(p.display.to - p.display.from - min_clip)
    } else {
        -target.display.from
    };
    let max_d = if let Some(n) = next {
        n.display.to - n.display.from - min_clip
    } else {
        f64::MAX
    };
    let clamped = delta_ms.clamp(min_d, max_d);
```

**Exact After (zero-panic helper + finite guard):**
```rust
/// Clamp a requested edit delta into `[min_delta, max_delta]` without panicking.
/// Returns `None` when the interval is empty (`min_delta > max_delta`) or any
/// bound/input is non-finite (e.g. a clip already shorter than `min_clip`).
fn clamp_edit_delta(delta_ms: f64, min_delta: f64, max_delta: f64) -> Option<f64> {
    if !delta_ms.is_finite() || !min_delta.is_finite() || !max_delta.is_finite() {
        return None;
    }
    if min_delta > max_delta {
        return None;
    }
    Some(delta_ms.clamp(min_delta, max_delta))
}
```
In `roll_edit`:
```rust
    let min_clip = sequence_min_clip_ms(project);
    let min_delta = -(left_dur - min_clip);
    let max_delta = right_dur - min_clip;
    let Some(clamped_delta) = clamp_edit_delta(delta_ms, min_delta, max_delta) else {
        return Ok(0.0); // Wait: confirm contract — see Open Decision #1 (Ok(0.0) vs Err)
    };
    if clamped_delta.abs() < 1e-4 {
        return Ok(0.0);
    }
```
In `slide_edit`:
```rust
    sorted_clips.sort_by(|a, b| a.display.from.total_cmp(&b.display.from));
    ...
    let min_d = if let Some(p) = prev {
        -(p.display.to - p.display.from - min_clip)
    } else {
        -target.display.from
    };
    let max_d = if let Some(n) = next {
        n.display.to - n.display.from - min_clip
    } else {
        f64::MAX
    };
    if !delta_ms.is_finite() || !min_d.is_finite() || min_d > max_d {
        return Ok(0.0); // See Open Decision #1; note `max_d == f64::MAX` IS finite.
    }
    let clamped = delta_ms.clamp(min_d, max_d);
```
> [!NOTE]
> Follow-up invariant decision (separate from panic guard): unify `MIN_CLIP_MS` (`100.0 ms` in `reducer/clips.rs:109` & `ripple_delete/types.rs:5`) vs `sequence_min_clip_ms` (`1 frame` in `timeline_ops.rs:16`). Using `sequence_min_clip_ms` strictly as the single floor ensures short valid 1-frame edits stay legal without breaking existing `timeline_ops_tests.rs:61-73`. Do **not** change `split_clip` to reject short clips until product contract confirms whether sub-100 ms splits are allowed.

**Acceptance test:** Unit tests in `timeline_ops_tests.rs` covering: (a) `left_dur < min_clip`, (b) `right_dur < min_clip`, (c) both `< min_clip`, (d) `slide_edit` with short `prev`/`next`, (e) `delta_ms = f64::NAN` / `f64::INFINITY`, (f) `NaN` `display.from` sort stability. Verify zero panic and unchanged project state.

---

### 3.3 `PERF-003` — `MatteCache` Missing Byte Budget, Admission, LRU & Pressure Reclaimer (+ `mask_intel.rs:394` No-Op)

**Files:**
- [cache.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/mask-intel/src/cache.rs#L58-L249)
- [commands/mask_intel.rs](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/commands/mask_intel.rs#L384-L396) (adjacent no-op bug!)

**Bleeding causal chain:**
1. `MatteCache` tracks `retained_bytes` and reports to `SubsystemMemory::MatteCache` (`cache.rs:63-67`), **but** has no `byte_budget`, no `last_access` LRU sequence, no admission check before inserting, and no `register_reclaimer_guard`. Under 377 masks in `project-4h-v3.json`, retained matte allocations grow until explicit invalidation or drop.
2. **Adjacent defect:** `octavius_mask_invalidate_range` (`commands/mask_intel.rs:394-395`) does:
   ```rust
   let mut cache = ner_mask_intel::MatteCache::new();
   cache.invalidate_for_direction(&mask_id, from_micros, dir)
   ```
   It allocates a brand-new empty cache and invalidates it — returning `0` always.

**Design invariants (Pass 2 verified):**
- **No recursive lock/admission deadlock:** `reclaim_to` is called from the global `resource_pressure` reclaimer callback using `Arc::downgrade`, and performs **zero** `request_memory_admission` calls inside the reclaimer.
- **Shared `Arc<MatteFrame>` ownership safety:** Eviction removes cache entries and decrements `shared_refs`; callers already holding `Arc<MatteFrame>` keep their allocation alive cleanly without dangling references or double-subtracted bytes (exact existing contract at `cache.rs:99-120`).
- **Active-entry pin check:** An entry with `Arc::strong_count(&entry.frame) > 1` is actively referenced by a consumer/render pass. Prefer evicting unpinned (`strong_count == 1`) LRU entries first; only evict pinned cache references if still over budget (dropping the cache's ref doesn't free an active consumer's memory, which actually *reduces* retention once the consumer finishes).
- **Consistent budget target:** Default `MATTE_CACHE_BYTE_BUDGET: usize = 64 * 1024 * 1024` (64 MiB — conservative on 8 GB hosts alongside 128 MiB `FrameCache`, 128 MiB `TemporalFrameCache`, 128 MiB `DecodedAudioCache`); `Elevated` → `budget / 2` (32 MiB); `Critical` → `budget / 4` (16 MiB). Note: configurable via `MatteCache::with_budget(bytes)`.

**Exact Before (`cache.rs:58-90`):**
```rust
pub struct MatteCache {
    masks: HashMap<String, BTreeMap<i64, CacheEntry>>,
    hits: u64,
    misses: u64,
    retained_bytes: usize,
    shared_refs: HashMap<usize, usize>,
    accounting: Arc<ner_protocol::resource_pressure::SubsystemAccounting>,
}
```

**Target After (core struct + LRU + admission + Weak reclaimer):**
```rust
pub const MATTE_CACHE_BYTE_BUDGET: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub struct CacheEntry {
    pub key: String,
    pub frame: Arc<MatteFrame>,
    pub last_access: u64, // monotonic touch counter (deterministic, no clock syscall)
}

pub struct MatteCache {
    masks: HashMap<String, BTreeMap<i64, CacheEntry>>,
    hits: u64,
    misses: u64,
    touch_seq: u64,
    byte_budget: usize,
    retained_bytes: usize,
    shared_refs: HashMap<usize, usize>,
    accounting: Arc<ner_protocol::resource_pressure::SubsystemAccounting>,
}
```
> [!TIP]
> Because `MatteCache` is currently a plain owned struct (not wrapped in `Arc<Mutex<...>>`), do **not** wrap its internals awkwardly just to register a reclaimer inside `new()`. Instead, keep `MatteCache` pure with `pub fn evict_lru_to(&mut self, target_bytes: usize) -> usize` and `pub fn with_budget(byte_budget: usize) -> Self`, AND add a shared owner helper (`SharedMatteCache` or `AppState`-owned `Arc<Mutex<MatteCache>>`) that:
> 1. Registers `register_reclaimer_guard("matte_cache", ...)` with `Arc::downgrade` calling `evict_lru_to(target_for_tier(tier))` (zero deadlock).
> 2. Replaces the broken `MatteCache::new()` no-op in `commands/mask_intel.rs:394` with the shared `AppState` instance.
> 3. On `put`: calls `request_memory_admission("matte_cache_insert", delta, AdmissionPriority::NonEssential)` **before** mutating; rejects insertion on `RejectedHardCeiling`, then runs `evict_lru_to(effective_budget)`.

**Exact `evict_lru_to` logic (unpinned LRU first, deterministic `touch_seq`):**
```rust
pub fn evict_lru_to(&mut self, target_bytes: usize) -> usize {
    let before = self.retained_bytes;
    while self.retained_bytes > target_bytes {
        // Prefer entries with no external Arc consumer (strong_count == 1).
        let victim = self
            .masks
            .iter()
            .flat_map(|(mask_id, frames)| {
                frames.iter().map(move |(pts, entry)| {
                    (
                        Arc::strong_count(&entry.frame) > 1, // pinned last
                        entry.last_access,
                        mask_id.as_str(),
                        *pts,
                    )
                })
            })
            .min()
            .map(|(_, _, mask_id, pts)| (mask_id.to_string(), pts));
        let Some((mask_id, pts)) = victim else {
            break;
        };
        if let Some(frames) = self.masks.get_mut(&mask_id) {
            if let Some(entry) = frames.remove(&pts) {
                if frames.is_empty() {
                    self.masks.remove(&mask_id);
                }
                self.drop_ref(&entry.frame);
            }
        }
    }
    before.saturating_sub(self.retained_bytes)
}
```
**Acceptance test:** Unit tests verifying: (a) `retained_bytes <= byte_budget` after inserting > `2 × budget`, (b) unpinned LRU frames evicted before pinned `Arc`-held frames, (c) shared `Arc<MatteFrame>` double-entry counted once and evicted safely, (d) `RejectedHardCeiling` leaves cache unchanged, (e) `octavius_mask_invalidate_range` actually removes cached entries from the shared cache (`> 0`). Note: runtime RAM exhaustion on a real 377-mask project remains **unmeasured** until a matte-backed fixture runs.

---

### 3.4 `ReadbackRing` In-Flight Accounting, Error-Path Release & `POLL_BACKOFF` Clamp

**Files:**
- [readback_ring.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/gpu/src/readback_ring.rs#L54-L245)
- [executor/passes.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/gpu/src/executor/passes.rs#L989-L1028)

**Bleeding causal chain:**
1. `ReadbackRing::acquire_for_format` (`readback_ring.rs:145-171`) pops a slot (subtracting its bytes from `self.accounting`) OR allocates a new `wgpu::Buffer` without adding `buffer_size` to `self.accounting`. While in flight, `SubsystemMemory::ReadbackRing` **under-reports** actual GPU readback memory (e.g., 33.2 MB per 4K RGBA8 or 66.4 MB per 4K FP16 buffer).
2. In `passes.rs:1003-1013`, if `rx.try_recv()` returns `Disconnected` or hits `READBACK_TIMEOUT`, `anyhow::bail!` returns early **without calling `self.readback_ring.release(...)`** (the buffer drops, which frees VRAM eventually, or would leak `in_flight_bytes` if not guarded by RAII).
3. In `passes.rs:1016`, `POLL_BACKOFF[(attempt / 8) as usize % POLL_BACKOFF.len()]` **wraps back from `5000 µs` to `50 µs` at attempt 32**, causing periodic polling storms during slow copies.

**Exact Before (`readback_ring.rs:54-59, 145-171`):**
```rust
pub struct ReadbackRing {
    free: Arc<Mutex<Vec<ReadbackSlot>>>,
    capacity: usize,
    accounting: Arc<SubsystemAccounting>,
    _reclaimer: ReclaimerGuard,
}
```
```rust
// acquire_for_format lines 149-152 (subtracts parked bytes!)
let mut slot = free.swap_remove(idx);
if let Some(buffer) = slot.buffer.take() {
    self.accounting.set(compute_free_bytes(&free));
    return (buffer, slot.padded_row_pitch);
}
// ... lines 165-171 (fresh allocation NOT added to accounting!)
```

**Exact After (`in_flight_bytes: Arc<AtomicU64>` + `sync_accounting` + RAII `ReadbackLease`):**
```rust
pub struct ReadbackRing {
    free: Arc<Mutex<Vec<ReadbackSlot>>>,
    in_flight_bytes: Arc<std::sync::atomic::AtomicU64>,
    capacity: usize,
    accounting: Arc<SubsystemAccounting>,
    _reclaimer: ReclaimerGuard,
}

fn sync_accounting_locked(
    acct: &SubsystemAccounting,
    free: &[ReadbackSlot],
    in_flight: &std::sync::atomic::AtomicU64,
) {
    let parked = compute_free_bytes(free);
    let active = in_flight.load(std::sync::atomic::Ordering::Acquire);
    acct.set(parked.saturating_add(active));
}
```
- On `acquire_for_format` (both reuse **and** fresh allocation):
  - Increment `in_flight_bytes` by `buffer_size` (`fetch_add(buffer_size, AcqRel)`).
  - Sync `accounting = parked + in_flight`.
- On `release_for_format`:
  - Decrement `in_flight_bytes` by `buffer_size` (saturating helper, **even if** the buffer is dropped due to capacity or `RejectedHardCeiling`!).
  - Sync `accounting = parked + in_flight`.
- **Reclaimer callback (`readback_ring.rs:92-115`):** keeps `in_flight_bytes` untouched (never touches checked-out GPU buffers!) and calls `sync_accounting_locked(&acct_arc, &free, &in_flight_arc)`.
- **RAII guard (`ReadbackLease`):** holds `buffer: Option<wgpu::Buffer>`, `width`, `height`, `padded_row_pitch`, `format`, `buffer_size`, `ring: &ReadbackRing`, and `mapped: bool`. On `Drop`, decrements `in_flight_bytes` and returns the buffer to `free` **only if `!mapped`** (never parks a still-mapped buffer!). This makes `passes.rs:1004,1010` error exits leak-free automatically.
- **Lock ordering:** `free` mutex is **never** held while calling `request_memory_admission` (exact existing discipline at `readback_ring.rs:209-216`).

**Exact Before / After (`passes.rs:1016`):**
```rust
// Before (wraps back to 50 us at attempt 32!):
std::thread::sleep(POLL_BACKOFF[(attempt / 8) as usize % POLL_BACKOFF.len()]);

// After (clamps monotonically at 5000 us):
std::thread::sleep(POLL_BACKOFF[((attempt / 8) as usize).min(POLL_BACKOFF.len() - 1)]);
```

**Acceptance test:** Unit tests verifying: (a) `accounting == parked + in_flight` across acquire/park/drop-over-capacity/reclaim, (b) `accounting == 0` when lease drops without returning to `free`, (c) `POLL_BACKOFF` index clamps at `3` for `attempt >= 24`, (d) full `cargo test -p ner-gpu --lib` passes on GTX 1650.

---

## 4. Phase 1 — P1 Major Performance Bottlenecks

### 4.1 `PERF-005` — History Snapshot Fallback, `begin_batch` Eager Clone & `float_roundtrip`

**Files:**
- [rust/engine/Cargo.toml](file:///D:/Octavius_Studio_Native/rust/engine/Cargo.toml#L40) (also review [rust/export/Cargo.toml](file:///D:/Octavius_Studio_Native/rust/export/Cargo.toml#L43) and [apps/desktop/src-tauri/Cargo.toml](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/Cargo.toml#L34))
- [history.rs](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/history.rs#L427-L460) & [L965-L1035](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/history.rs#L965-L1035)
- [commands.rs](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/commands.rs#L230-L248) & [L489-L509](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-core/src/commands.rs#L489-L509)
- [dispatch.rs](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-app/src/dispatch.rs#L196-L230)

**Measured impact (Turn 1, 2,000 clips, debug):**
- Compact delta (`split`): dispatch **4.345 ms**, history **2,494 B**, undo p50 **0.317 ms**
- Snapshot fallback (`split+move`): dispatch **56.389 ms**, history **866,240 B**, undo p50 **79.745 ms**
- 4-hour project stress: `ADD_EFFECT`/`REMOVE_EFFECT`/`TOGGLE_EFFECT`/keyframes/`ROLL`/`SLIP`/`SLIDE` hit **96–152 ms median** (max **292.6 ms**), plus **1-ULP floating-point drift** on JSON undo/redo.

**Part A — Fix 1-ULP drift (`rust/engine/Cargo.toml:40`):**
```toml
# Before:
serde_json = "1"

# After (enables ryu/lexical exact round-trip for f64):
serde_json = { version = "1", features = ["float_roundtrip"] }
```
*(Keep `rust/export/Cargo.toml:43` and `apps/desktop/src-tauri/Cargo.toml:34` aligned so workspace feature unification behaves identically across standalone builds.)*

**Part B — Add exact compact deltas to `ClipEdit` (`history.rs:427`):**
Using exact verified command variants from `commands.rs:230-248, 489-509`:
```rust
#[derive(Debug, Clone)]
pub struct EffectListDelta {
    pub clip_id: String,
    pub before: Vec<crate::model::AppliedEffect>,
    pub after: Vec<crate::model::AppliedEffect>,
}

#[derive(Debug, Clone)]
pub struct KeyframeTracksDelta {
    pub clip_id: String,
    pub before: Option<std::collections::HashMap<String, crate::model::KeyframeTrack>>, // match exact field type in Project.keyframes_by_clip
    pub after: Option<std::collections::HashMap<String, crate::model::KeyframeTrack>>,
}
```
Cover: `ApplyEffect`, `RemoveEffect`, `ToggleEffect`, `SetKeyframeTrack`, `RemoveKeyframeTrack`, `SetKeyframeTracks`, `RemoveKeyframeTracks`, `ClearKeyframesForClip`.
*(Note: Before editing `KeyframeTracksDelta`, inspect `Project::keyframes_by_clip`'s exact value type in `octavius-core/src/model.rs` — do not guess `HashMap` vs `BTreeMap` vs `Value`.)*
- Capture cost: **O(1 clip's effects/keyframes)** instead of `Project::clone()` + 3.25 MB JSON serialization.
- For `Roll`/`Slip`/`Slide`: reuse `ClipPatch` (only touched 2–3 clips' `display`/`trim`!).

**Part C — Lazy snapshot inside `begin_batch` (`dispatch.rs`):**
Currently `dispatch.rs:196-230` falls back to cloning the full `Project` on batch fallback or non-delta commands, and `begin_batch` eagerly snapshots the whole `Project` even when every command in the batch is a delta (`MoveClip`, `TrimClip`, `UpdateEffect`).
- **Change:** Only capture `batch_fallback_snapshot: Option<Project>` lazily — the moment a batch encounters a command that has no delta representation (or when `capture_clip_edit` returns `None`).
- Wait — **Subtle Pass 2 invariant:** If command #1 in a batch IS delta-supported (`MoveClip`) and command #2 is NOT (`RemoveTrack`), by the time command #2 arrives, `self.project` has already been mutated by command #1!
  - **Correct fix:** Rewind `self.project` using the accumulated `self.batch_edits` (`edit.apply(&mut restored, false)`) *if and only if* a non-delta command arrives mid-batch, take `restored` as the batch snapshot, then replay command #2 — **OR** only trigger fallback rollback on the rare non-delta command! That keeps 100% of common drag/slider/split+move batches at **O(touched)** while remaining 100% exact on mixed batches.
- **No silent loss:** Preserve existing `dispatch.rs:184-190` invariant that mixing `MoveClip → UpdateEffect` never drops the effect change on undo.

**Acceptance criteria:**
- `project_scale_bench.exe --mode splitcompare --counts 2000`: `split+move` dispatch < 10 ms (from 56.4 ms), undo p50 < 2 ms (from 79.7 ms), history < 10 KB (from 866 KB).
- 4-hour fixture (`2,640` clips): `ADD_EFFECT`/`REMOVE_EFFECT`/`TOGGLE_EFFECT`/keyframes/`ROLL`/`SLIP`/`SLIDE` p50 < 5 ms, p95 < 16.7 ms.
- Zero 1-ULP drift across snapshot undo/redo round-trip test.

---

### 4.2 `PERF-006` — `cpu_decode_threads` `OnceLock` Latching Bug & CPU-Aware `WindowLimiter`

**Files:**
- [video_provider.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/video_provider.rs#L21-L56)
- [streaming/types.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/streaming/types.rs#L549-L558)
- [streaming/process.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/streaming/process.rs#L225-L243)
- [gstreamer_provider.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/decoder/src/gstreamer_provider.rs#L1055-L1061)

**Measured bottleneck (Turn 1, 720p30 long-GOP, debug):**
- 1 stream: seq p50 `13.5 ms` / p95 `18.5 ms`, seek p50 `297 ms`
- 4 streams: seq p50 `30.9 ms` / p95 `64 ms`, seek p50 `959 ms`
- 8 streams: seq p50 `39 ms` / p95 `142 ms`, seek p50 `2,484 ms`
- 12 streams: seq p50 `85.1 ms` / p95 **`3,577 ms`**, seek p50 `2,790 ms`

**Root cause A — Newly discovered `OnceLock` latching bug (`video_provider.rs:31-56`):**
```rust
// Exact live code:
pub(crate) fn default_cpu_decode_threads(cores: usize, total_ram_bytes: u64) -> u32 {
    if ner_protocol::resource_pressure::machine_memory_class(total_ram_bytes)
        == ner_protocol::resource_pressure::MemoryClass::Constrained
    {
        return DEFAULT_CPU_DECODE_THREADS;
    }
    ((cores / 2) as u32).clamp(DEFAULT_CPU_DECODE_THREADS, MAX_CPU_DECODE_THREADS)
}

pub(crate) fn cpu_decode_threads() -> u32 {
    *CPU_DECODE_THREADS.get_or_init(|| {
        ...
        let total_ram = ner_protocol::resource_pressure::system_headroom()
            .map(|h| h.total_physical_bytes)
            .unwrap_or(0);
        default_cpu_decode_threads(cores, total_ram)
    })
}
```
On this 8-logical-core, **7.84 GiB** machine:
- Before the governor's first 500 ms tick — or **forever** in headless/CLI tools that never call `resource_governor::start()` — `system_headroom()` returns `None` → `total_ram = 0`.
- `machine_memory_class(0)` treats unknown RAM as `MemoryClass::Standard` (comment at line 30)!
- So `default_cpu_decode_threads(8, 0)` returns **`4`**, and `CPU_DECODE_THREADS: OnceLock<u32>` **permanently freezes it at `4` threads per `ffmpeg.exe`**.
- **Consequence:** 12 streams × 4 threads = **48 decoder threads** (+ 12 reader threads + 12 swscale contexts) fighting over **4 physical cores / 8 logical threads**.

**Exact Fix A (`video_provider.rs:31-56`):**
1. Treat `total_ram_bytes == 0` (unpublished) **conservatively** as `DEFAULT_CPU_DECODE_THREADS` (`2`) — **never** assume Standard before RAM is known!
2. Do **not** permanently latch the fallback inside `OnceLock` if `system_headroom()` was `None` (cache only the env override and `available_parallelism()`, recompute from live `system_headroom()` until known).
```rust
pub(crate) fn default_cpu_decode_threads(cores: usize, total_ram_bytes: u64) -> u32 {
    if total_ram_bytes == 0
        || ner_protocol::resource_pressure::machine_memory_class(total_ram_bytes)
            == ner_protocol::resource_pressure::MemoryClass::Constrained
    {
        return DEFAULT_CPU_DECODE_THREADS;
    }
    ((cores / 2) as u32).clamp(DEFAULT_CPU_DECODE_THREADS, MAX_CPU_DECODE_THREADS)
}
```
*(Bonus: evaluate `threads = 1` per child under high concurrency or constrained 4C/8T hosts during calibration benchmark — 1 thread per stream avoids FFmpeg internal frame-threading latency and keeps 4–6 streams cleanly inside 8 logical threads!)*

**Root cause B — Static `global_live_stream_ceiling` (`streaming/types.rs:549-558`):**
```rust
// Exact live code:
pub(crate) fn global_live_stream_ceiling(
    pressure: ner_protocol::resource_pressure::ResourcePressureTier,
) -> usize {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    match pressure {
        ResourcePressureTier::Normal => 16,
        ResourcePressureTier::Elevated => 8,
        ResourcePressureTier::Critical => 4,
    }
}
```
**Exact Fix B (Hardware-aware aggregate budget — do NOT blindly hardcode `8`!):**
Replace the hardcoded `16 / 8 / 4` with a pure helper that takes `(pressure, logical_cores, per_stream_threads, memory_class)`:
```rust
/// Hardware-aware aggregate ceiling on simultaneously live streaming windows.
/// Caps total decode threads at ~1x logical cores in Normal, ~0.75x in Elevated,
/// and ~0.5x in Critical (and tighter on Constrained-RAM hosts), leaving CPU
/// headroom for UI, audio, GPU submission, and swscale reader threads.
pub(crate) fn global_live_stream_ceiling_for(
    pressure: ner_protocol::resource_pressure::ResourcePressureTier,
    logical_cores: usize,
    threads_per_stream: u32,
    memory_class: ner_protocol::resource_pressure::MemoryClass,
) -> usize {
    use ner_protocol::resource_pressure::{MemoryClass, ResourcePressureTier};
    let cores = logical_cores.max(1);
    let t = (threads_per_stream as usize).max(1);
    let raw = (cores / t).max(2);
    let class_cap = match memory_class {
        MemoryClass::Constrained => raw.min(4),
        MemoryClass::Standard => raw.min(8),
        MemoryClass::Large => raw.min(16), // keep existing test ceiling compatibility on >=large hosts
    };
    match pressure {
        ResourcePressureTier::Normal => class_cap,
        ResourcePressureTier::Elevated => (class_cap / 2).max(2),
        ResourcePressureTier::Critical => (class_cap / 4).max(1),
    }
}
```
- On this **4C/8T, 7.84 GiB (Constrained)** machine with `t = 2`: `Normal = 4`, `Elevated = 2`, `Critical = 1`.
- **CRITICAL calibration note:** Update `streaming/tests.rs:115-129` (`global_live_stream_ceiling_shrinks_under_pressure`) to test `global_live_stream_ceiling_for(...)` across `Constrained`, `Standard`, and `Large` profiles explicitly instead of asserting `16` unconditionally.
- **Note on long-term GPU decode:** Enabling FFmpeg HW decode alone measured **0.21×** speed because frames are still read back as CPU RGBA pipes (`streaming/process.rs:259-262`). True HW decode requires a GPU-resident surface path inside `FrameProvider` — separate future milestone, **not** part of this fix.

**Acceptance criteria:**
- Rebuild `decode_stress.exe` from HEAD, sweep `streams = 1, 2, 3, 4, 6, 8, 12` × `threads = 1, 2, 4` (with `OCTAVIUS_CPU_DECODE_THREADS`), record seq p50/p95/p99 and seek p50/p95.
- Confirm zero tail-latency cliff at the admitted ceiling and confirm `cpu_decode_threads()` returns `2` (not `4`) when `system_headroom()` is `None` or Constrained.

---

### 4.3 `PERF-007` — Serial Export Loop & Per-Export Cold GPU Initialization

**Files:**
- [runtime/src/pipeline.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/runtime/src/pipeline.rs#L600-L618) & [L869-L964](file:///D:/Octavius_Studio_Native/rust/export/crates/runtime/src/pipeline.rs#L869-L964)
- [renderer/src/pipeline.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/renderer/src/pipeline.rs#L64-L235) (`SharedGpuDevice` already exists!) & [L707-L729](file:///D:/Octavius_Studio_Native/rust/export/crates/renderer/src/pipeline.rs#L707-L729) (`with_device_profile` already exists!)
- [muxer/src/lib.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/muxer/src/lib.rs#L801-L833) (`StreamHandle`: owns `Child`, `ChildStdin`, `JoinHandle<Vec<u8>>`, `PathBuf`, `usize` — all `Send`!)

**Measured baseline (Turn 1, release, `Rgba8Fast`, H.264/AAC/MP4):**
- 1280×720 multilayer + effects + grading: **`40.47 ms/f`** (24.7 FPS render stage; `media_fetch 15.48ms`, `upload 7.98ms`, `composite 8.86ms`, `readback 5.71ms`, `other_nodes 5.65ms`).
- Cold `pipeline_init`: **`649.4 – 1,534.7 ms`** per export.
- **Note on quality:** Turn 1 benchmarks used `Rgba8Fast`. **Do NOT switch to `Rgba8Fast` as a substitute for `Rgba16FloatQuality`!** Add an explicit `Rgba16FloatQuality` benchmark pass alongside `Rgba8Fast`.

**Part A — Reuse existing `SharedGpuDevice` (`runtime/src/pipeline.rs:602`):**
`RenderPipeline::with_device_profile(width, height, device, profile)` (`renderer/src/pipeline.rs:724`) and `SharedGpuDevice::get_or_init_blocking` (`renderer/src/pipeline.rs:211`) **already exist** and are already used by preview (`preview_surface/mod.rs:209, 636`).
1. Add optional `pub shared_gpu: Option<ner_renderer::SharedGpuDevice>` to `PipelineInput` (`runtime/src/pipeline.rs:44-60`; `None` preserves existing CLI/legacy behavior).
2. In `runtime/src/pipeline.rs:602`, if `shared_gpu` is `Some(slot)` and `!matches!(prefer_backend, Some(Backend::Cpu))`:
   - Acquire via `slot.get_or_init_blocking(|| block_on_gpu_device())` (or `get()` if already warm).
   - Construct via `RenderPipeline::with_device_profile(settings.width, settings.height, device, rendering_profile)?`.
   - On device loss error during rendering, retire/invalidate the slot so the next job re-initializes cleanly.
3. Also emit sub-stage timings inside `pipeline_init` (adapter probe vs device create vs shader/pipeline compile) so savings are measured, not guessed.

**Part B — Bounded 2-Frame Overlap Between Render & Encode/Write (`runtime/src/pipeline.rs:869-964`):**
Because `StreamHandle` (`muxer/src/lib.rs:801-809`) is `Send`, offload `frame_conversion` (`to_rgba8_srgb_straight`) + `handle.write_frame(rgba8)` onto **one dedicated writer thread** fed by a **bounded channel of capacity 2** (`std::sync::mpsc::sync_channel::<EncodedWork>(2)`).
- **Strict frame ordering:** single FIFO channel guarantees frame `N` is always written before `N+1`.
- **Bounded memory:** at most 2 frames in flight in the channel (e.g., 16.6 MB at 1080p RGBA8; 66.4 MB at 4K RGBA8; 132.8 MB at 4K FP16 — gate capacity to `1` when frame bytes > 20 MB on Constrained-RAM hosts!).
- **Cancellation & error propagation:**
  - Writer checks `cancel_token.is_cancelled()` before writing; on error sends `Err` back via `writer_err` or closes receiver so the render loop fails immediately at the offending `frame_idx`.
  - Always `drop(tx)` and `join()` the writer handle before `stream.finish()` or abort cleanup.
- **Note:** This overlaps `frame_conversion` + `pipe write_all` (encoder backpressure) with `render_eval` of frame `N+1`. A further stage overlapping **decode prefetch** with **GPU render/readback** is a clean Phase 1b follow-up *after* measuring Phase 1a gains — keep changes incremental so each gain is isolated and proven!

**Acceptance criteria:**
- Measure `pipeline_init` cold vs warm (2nd consecutive export) — expected major drop on adapter/device creation.
- Measure steady-state render+encode FPS separately from `pipeline_init` and `ffprobe_validate` on 600+ frame runs (both `Rgba8Fast` AND `Rgba16FloatQuality`).
- Verify output frame count, timestamps, audio sync, and `validate.rs` pass identically to serial baseline.

---

### 4.4 `PERF-004` — Duplicate Audio Decode Pre-Pass in `ClipVoice::new`

**File:** [audio/src/lib.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/audio/src/lib.rs#L1337-L1410) & [L1665-L1710](file:///D:/Octavius_Studio_Native/rust/export/crates/audio/src/lib.rs#L1665-L1710)

**Bleeding causal chain:**
For every clip in export, `ClipVoice::new` opens `DryVoice`, decodes and resamples the **entire** clip solely to compute `post_rate_len`, `peak_l`, `peak_r`, and `lufs` (`audio/src/lib.rs:1382-1404`), discards that `DryVoice`, then opens a second decoder during streaming `fill_window` (`audio/src/lib.rs:1685`). This executes **even when no normalization / loudness-normalization effect is present**.

**Pass 2 Edge-Case Audit (critical!):**
Who consumes `post_rate_len` / `mix_len`?
1. `effective_duration = source_duration_secs.min(trimmed_duration_secs)` (`audio/src/lib.rs:1409`)
2. `max_mix` / `self.mix_len` (`audio/src/lib.rs:1410`)
3. `apply_fades_block(..., self.mix_len, self.fade_in_ms, self.fade_out_ms, sr)` (`audio/src/lib.rs:1668-1676`) — **`fade_out_ms` depends on exact `mix_len`!**
4. `fill_window` clamping `need_hi = (start + self.mix_len).min(win_end)` (`audio/src/lib.rs:1697`)
5. Mid-stream decode errors (`Err(e)` at line `1395`) skip the clip and avoid partial output (`AU-3`).

**Safe Conditional Skip Rule:**
Only skip the full sample measurement loop (`lines 1382-1404`) when **ALL** of the following hold:
1. No `normalize` or `loudness-normalize` effect is enabled on the clip (or track rack requiring peak/LUFS).
2. `fade_out_ms <= 0.0` (so `apply_fades_block` does not require exact EOF length beyond `source_duration_secs`).
3. Playback-rate and time-remap automation are static (so `source_duration_secs = (clip.trim.to - clip.trim.from) / 1000.0 / static_effective` is exact — unless source is shorter than trim!).
4. Keep the `DryVoice::new(...)` open check (`lines 1337-1363`) so `AU-3` missing/undecodable failures still fail/warn identically!
5. When skipping, set `max_mix = (source_duration_secs * sr).floor() as u64` and reuse that **already-opened `dry`** directly as the streaming `DryVoice` instead of discarding and reopening it!

> [!WARNING]
> **Parity check:** If a clip has `trim.to` past actual container audio EOF AND `fade_out_ms <= 0.0`, `gen_chunk` stops cleanly at `Ok(None)` EOF. Add a unit test verifying sample-by-sample parity against the pre-pass path for: (a) trimmed clip, (b) clip shorter than `trim.to`, (c) `fade_out_ms > 0.0` (still runs pre-pass), (d) `normalize` active (still runs pre-pass), (e) corrupt audio file (`AU-3` failure/warning preserved). Also guard `group.rack_active_until` if used when `trim.to` exceeds actual EOF.

---

## 5. Phase 2 — P2 Hot-Path Inefficiencies

### 5.1 `PERF-008` — `collect_skipped` Full `O(N)` Clip Scan & `FrameCache` Double-Lock / Full RGBA Copy

**Files:**
- [preview_pipeline/render.rs](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/preview_pipeline/render.rs#L602-L633)
- [preview_pipeline/snapshot.rs](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L73-L79) & [L118-L155](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L118-L155)
- [preview_loop/render.rs](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/preview_loop/render.rs#L689-L760)
- [commands/preview.rs](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/commands/preview.rs#L781-L813)

**Part A — Precompute unrenderable clip intervals on `RenderSnapshot`:**
Currently `collect_skipped` (`preview_pipeline/render.rs:615-631`) scans all `snapshot.project.clips.values()` (2,640 clips on 4h fixture) on **every frame**, including `FrameCache` hits (`preview_loop/render.rs:758`).
- Add field to `RenderSnapshot` (`snapshot.rs:118-155`):
  ```rust
  /// Precomputed `(from_ms, to_ms, label)` for clips the native renderer cannot
  /// paint (built once in `build_snapshot`). Eliminates the per-frame O(N) scan
  /// over all project clips in `collect_skipped`.
  pub unrenderable_spans: Vec<(f64, f64, String)>,
  ```
- Precompute `missing_sources: Vec<String>` in `build_snapshot` too (since both `required_sources` and `providers` are immutable on a `RenderSnapshot`!).
- New `collect_skipped(snapshot: &RenderSnapshot, time_ms: f64) -> Vec<String>`:
  ```rust
  pub(crate) fn collect_skipped(snapshot: &RenderSnapshot, time_ms: f64) -> Vec<String> {
      let mut out = snapshot.missing_sources.clone();
      for (from, to, label) in &snapshot.unrenderable_spans {
          if time_ms >= *from && time_ms < *to {
              out.push(label.clone());
          }
      }
      out
  }
  ```
  Preserves exact `[from, to)` half-open semantics and reduces per-frame work from `O(2,640)` to `O(unrenderable_count)` (often `0`!).

**Part B — `FrameCache` single lock acquisition (`preview_loop/render.rs:689-738`):**
Currently acquires `state.frame_cache.lock()` twice on every cache hit: once for `set_profile + contains`, then drops the lock, then calls `cached_frame_rgba` (`commands/preview.rs:781`).
- Combine into a single `lock()` probe returning `Option<RgbaFrame>` (only checking `is_current(desired)` before allocating/serving!).
- **Blast-radius note for `Arc<[u8]>`:** `preview_pipeline::RenderedFrame.rgba` (`snapshot.rs:78`) and `preview_pipeline::tap` (`tap.rs:28`) are `Vec<u8>`, used across ~25 struct-literal sites. Changing `FrameCache` storage to `Arc<[u8]>` gives zero-copy `cached_frame_rgba` hits while keeping the fallible `try_reserve_exact` on initial insert/conversion (avoiding `panic=abort` under OOM, preserving `commands/preview.rs:784-788` contract). Do this in a dedicated mechanical commit after Part A.

---

### 5.2 `PERF-009` — Redundant Deep Copies in `TemporalFrameCache` & `DecodedAudioCache`

**Files:**
- [renderer/src/types.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/renderer/src/types.rs#L444-L540)
- [renderer/src/timeline/core.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/renderer/src/timeline/core.rs#L35-L71)
- [audio/src/lib.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/audio/src/lib.rs#L86-L106) & [L2575-L2599](file:///D:/Octavius_Studio_Native/rust/export/crates/audio/src/lib.rs#L2575-L2599)

**Part A — `TemporalFrameCache` (`Arc<ner_decoder::VideoFrame>`):**
- Exact Before (`renderer/src/types.rs:445, 470-478`):
  ```rust
  pub(crate) entries: std::collections::VecDeque<((String, i64), ner_decoder::VideoFrame)>,
  ...
  pub(crate) fn get(&mut self, key: &(String, i64)) -> Option<ner_decoder::VideoFrame> {
      let idx = self.entries.iter().position(|(k, _)| k == key)?;
      let entry = self.entries.remove(idx)?;
      self.entries.push_back(entry.clone()); // 1 redundant full-frame clone!
      Some(entry.1)
  }
  ```
- Exact After:
  ```rust
  pub(crate) entries: std::collections::VecDeque<((String, i64), std::sync::Arc<ner_decoder::VideoFrame>)>,
  ...
  pub(crate) fn get(&mut self, key: &(String, i64)) -> Option<std::sync::Arc<ner_decoder::VideoFrame>> {
      let idx = self.entries.iter().position(|(k, _)| k == key)?;
      let entry = self.entries.remove(idx)?;
      let out = std::sync::Arc::clone(&entry.1);
      self.entries.push_back(entry); // zero frame payload clone!
      Some(out)
  }
  ```
  - On miss (`timeline/core.rs:55, 69`): wrap once in `Arc::new(frame)` and `cache.put(key, Arc::clone(&arc))` — **eliminates both the hit clone and the miss clone**!
  - Accounting invariant: `evicted.data.capacity()` still matches unique cached entry capacity.

**Part B — `DecodedAudioCache::lookup` (`audio/src/lib.rs:86-93`):**
- Exact Before:
  ```rust
  fn lookup(&mut self, path: &Path, fingerprint: (SystemTime, u64)) -> Option<DecodedAudioData> {
      let entry = self.entries.get_mut(path)?;
      if entry.fingerprint != fingerprint {
          return None;
      }
      entry.last_access = Instant::now();
      Some((*entry.data).clone()) // deep-clones Vec<f32> despite storing Arc!
  }
  ```
- Exact After:
  - Return `Option<Arc<DecodedAudioData>>` via `Some(Arc::clone(&entry.data))`!
  - Add `pub fn decode_audio_file_shared(&self, path: &Path) -> Result<Arc<DecodedAudioData>>` alongside `decode_audio_file`, and migrate read-only internal callers (`audio/src/lib.rs:2575` onward) to avoid deep copies.
  - Also on cache miss (`audio/src/lib.rs:2595`), pass `Arc::new(decoded)` to `insert_data` directly instead of calling `insert_decoded` (which calls `Arc::new(decoded.clone())` at line `105`!).

---

### 5.3 `PERF-010` — Duplicate Project Serialization on Save & Synchronous Native `localStorage` Autosave

**Files:**
- [commands/project.rs](file:///D:/Octavius_Studio_Native/apps/desktop/src-tauri/src/commands/project.rs#L179-L184)
- [persistence_ops.rs](file:///D:/Octavius_Studio_Native/rust/engine/crates/octavius-app/src/persistence_ops.rs#L61-L83)
- [editor-storage.ts](file:///D:/Octavius_Studio_Native/apps/editor-ui/src/features/editor/layout/editor-storage.ts#L118-L124)

**Part A — Eliminate double serialization on save (`commands/project.rs:179-184`):**
`persistence_ops::save_project_atomic` **already exists** and returns `Result<Vec<u8>>` (`persistence_ops.rs:66-83`)!
- Exact Before (`commands/project.rs:180-183`):
  ```rust
  persistence_ops::save_project_to_file(&project, &path_for_io)
      .map_err(|e| format!("{e:#}"))?;
  let len = serde_json::to_string(&project).map(|s| s.len()).unwrap_or(0);
  Ok(len)
  ```
- Exact After (zero new helpers, reuses existing `save_project_atomic`):
  ```rust
  let written = persistence_ops::save_project_atomic(&project, &path_for_io)
      .map_err(|e| format!("{e:#}"))?;
  Ok(written.len())
  ```
  Saves an entire second `serde_json` pass over 3.25 MB+ projects and reports the **exact** written file byte length (after `prune_dangling_clip_refs` / `synthesize_missing_media_assets`)!

**Part B — Native `localStorage` autosave (`editor-storage.ts:119`):**
```ts
localStorage.setItem(PROJECT_STORAGE_KEY, JSON.stringify(project));
```
- In WebView2, `localStorage.setItem` is synchronous on the UI thread and capped around ~5–10 MB (4-hour project is already 3.25 MB JSON; UTF-16 in WebView2 doubles storage pressure to ~6.5 MB).
- **Policy requirement (do not blindly delete!):** Keep `localStorage` for browser/web mode and verify whether Tauri native `RecoverySession` (`commands/project.rs:197-199`) covers **both** unsaved new projects (no `current_project_path` yet) AND saved projects on crash/reload before gating `saveProjectToStorage` in native Tauri mode. See **Open Decision #2** below.

---

## 6. Phase 3 — P3 Test Reliability

### 6.1 `PERF-011` — Unify Duplicate `#[cfg(test)]` Mutexes in `ner-audio`

**File:** [audio/src/lib.rs](file:///D:/Octavius_Studio_Native/rust/export/crates/audio/src/lib.rs#L3380-L3384) & [L4556-L4561](file:///D:/Octavius_Studio_Native/rust/export/crates/audio/src/lib.rs#L4556-L4561)

**Exact root cause:**
Two independent test mutexes protect the single process-global `DECODED_AUDIO_CACHE`:
- `mod tests`: `static DECODE_CACHE_TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());` (`line 3380`)
- `mod decoded_cache_accounting_tests`: `static LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();` (`line 4557`)

Because they are distinct statics, `cargo test -p ner-audio --lib` (default parallel) runs tests from both modules simultaneously, causing the 3 deterministic failures observed in Turn 1:
- `decoded_cache_accounting_tests::global_accounting_reconciles_with_entries`
- `decoded_cache_accounting_tests::pressure_tier_targets_scale_and_reclaim_reconciles` (`PoisonError`)
- `tests::test_decoded_audio_cache_hit_and_eviction`

**Exact Fix:** Promote a single `#[cfg(test)]` mutex to crate-level inside `audio/src/lib.rs`:
```rust
#[cfg(test)]
pub(crate) fn global_audio_cache_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}
```
Replace both `decode_cache_test_lock()` (`line 3382`) and `serial_lock()` (`line 4556`) to delegate to `crate::global_audio_cache_test_lock()`.
*(Long-term alternative: keep unit tests on local `DecodedAudioCache::new()` instances and reserve the global lock strictly for global-counter / reclaimer tests.)*

**Acceptance test:** `cargo test -p ner-audio --lib` (default parallel, 10 consecutive runs) → **144/144 passed, 0 failed**.

---

## 7. Three-Pass Cross-Verification Matrix

| Pass | Scope Checked | Verified Results / Corrections Caught |
|---|---|---|
| **Pass 1 — Source Accuracy** | Exact file paths, line numbers, struct definitions, method signatures, Cargo features, binary provenance | Verified every snippet against live files via `read_file` / `git grep`. Caught `serde_json = "1"` across all 3 `Cargo.toml` files; caught `save_project_atomic` already existing; caught `SharedGpuDevice` & `with_device_profile` already existing; caught `PreviewDecodeConfig::with_output_box` sets `max_edge: width.max(height)`; disclosed unproven binary provenance. |
| **Pass 2 — Invariants, Lock Order, Lifetimes & Edge Cases** | Deadlocks, RAII cleanup, error paths, panic guards, accounting consistency, semantic parity, adjacent defects | Caught **`cpu_decode_threads` `OnceLock` bug** (`total_ram == 0` → `4` threads forever on headless/early tick); caught **`slide_edit` identical clamp panic + `NaN` `.unwrap()`**; caught **`commands/mask_intel.rs:394` no-op `MatteCache::new()`**; caught **`passes.rs:1004,1010` error-path buffer leak** and **`POLL_BACKOFF` modulo wrap**; caught **`fade_out_ms` / `AU-3` / `trim > EOF`** constraints for `PERF-004`; caught **mid-batch mixed-command fallback** for `PERF-005`; caught **`Arc<[u8]>` blast radius** (~25 sites) in `FrameCache`; caught **2 separate test mutexes** in `ner-audio`; confirmed `ReadbackRing` never holds `free` mutex across `request_memory_admission`. |
| **Pass 3 — OAMR Alignment, Quality & Acceptance Gates** | No parallel architecture, no silent quality downgrade, preserve validation & contracts, measurable gates | Every fix modifies an existing OAMR subsystem. Zero weakening of `validate.rs` (keeps byte-length + black-frame checks). Preserves `Rgba16FloatQuality` explicitly alongside `Rgba8Fast` benchmarking. Preserves fallible `try_reserve_exact` on `FrameCache`. Corrects 3 Turn 1 report imprecisions (`PERF-006` threads, `PERF-009` clone count, `PERF-011` two mutexes). Explicit phase-by-phase gates require clean rebuild from HEAD first. |

---

## 8. Execution Sequence, Risk Matrix & Qualification Gates

| Phase | Items | Dependencies | Primary Risk | Verification Gate (Required Before Next Phase) |
|---|---|---|---|---|
| **Baseline** | Clean rebuild of benchmark binaries at HEAD (needs ≥ 3 GiB free RAM) | None | Low RAM on host | Record new SHA-256 + HEAD commit + baseline numbers (`Rgba8Fast` & `Rgba16FloatQuality`). |
| **Phase 0 (P0)** | `PERF-001`, `PERF-002` (+ `slide_edit`), `PERF-003` (+ `mask_intel.rs:394`), `ReadbackRing` + `POLL_BACKOFF` | Baseline | `roll_edit`/`slide_edit` contract (`Ok(0.0)` vs `Err`) | 1440p & 4K export validate cleanly; `roll_edit`/`slide_edit` short-clip/`NaN` tests pass; `MatteCache` stays ≤ budget & invalidation > 0; `ner-gpu --lib` passes on GTX 1650. |
| **Phase 1 (P1)** | `PERF-005`, `PERF-006`, `PERF-007` (Part A `SharedGpuDevice` then Part B 2-frame writer), `PERF-004` | Phase 0 | `PERF-004` EOF/fade parity; `PERF-005` mixed-batch rollback; `PERF-006` test expectation update | `split+move` 2k-clip < 10 ms; 4h edit p50 < 5 ms; zero 1-ULP drift; `decode_stress` sweep shows no tail cliff; warm `pipeline_init` drop + steady-state FPS gain measured; audio sample parity test passes. |
| **Phase 2 (P2)** | `PERF-008`, `PERF-009`, `PERF-010` | Phase 1 | `FrameCache` `Arc<[u8]>` refactor scope; native autosave recovery coverage | `collect_skipped` zero full-clip scan on cache hits; `TemporalFrameCache` / `DecodedAudioCache` 0-copy hit test; `save_project_atomic` single serialize verified. |
| **Phase 3 (P3)** | `PERF-011` | Independent (can land anytime) | None (test-only) | `cargo test -p ner-audio --lib` passes 10/10 parallel runs. |
| **Re-Qualification** | Live Tauri/WebView2 playback + 4h media-backed playback & export | Phases 0–3 | Unbound `mediaAssets` in `project-4h-v3.json` | Real media bound to fixture; continuous RAM/VRAM/CPU/GPU/frame-delivery trace recorded. |

---

## 9. Open Decisions Needed Before Implementation

1. **`PERF-002` impossible `roll_edit` / `slide_edit` contract:** Should an edit where `min_delta > max_delta` (already shorter than `sequence_min_clip_ms`) return `Ok(0.0)` (no-op, matching existing `clamped_delta.abs() < 1e-4 => Ok(0.0)`) or `Err(...)`? And should `split_clip` enforce `sequence_min_clip_ms`?
2. **`PERF-010` Part B (`localStorage` autosave in native mode):** Confirm that Tauri's `RecoverySession` fully covers unsaved new projects (no file path yet) before disabling synchronous `localStorage.setItem` in WebView2.
3. **`PERF-007` quality qualification target:** Confirm target hardware/FPS expectations for `Rgba16FloatQuality` vs `Rgba8Fast` exports (currently only `Rgba8Fast` was benchmarked in Turn 1).
4. **Phase execution scope:** Proceed with **Phase 0 (P0)** first, or include **Phase 3 (`PERF-011`)** in the same batch for clean parallel `ner-audio` tests?
