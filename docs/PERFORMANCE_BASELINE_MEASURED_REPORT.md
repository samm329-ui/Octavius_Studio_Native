# Performance Baseline & Unified Instrumentation — Consolidated Measured Report

**Status:** instrumentation complete; measured evidence recorded; packaged-GUI matrix BLOCKED (see §7).
**Baseline commit (`BASELINE_COMMIT`):** `27ff66979d99ff4cc2709b41bfef46a271879a0e`.
**Instrumentation commits:** `b82bea86e` (Stage A), `f0d43375b` (Stage B), `8bbf1b8b5` (Stage C), `62a5ed75a` (Stage D).
**Decision boundary:** no performance optimization was performed in this phase.

## 1. Baseline decision (recorded, not re-litigated)

**Approach B — the measurement baseline INCLUDES the 1920 paused-still decode cap.**
The baseline therefore no longer represents the original full-quality decode path. The cap is on the
**decode edge** (`state/render.rs:236-241`), not the raster scale; `still_raster_scale` still returns
`1.0` for manual/seek/transport, so full-canvas raster and readback remain. A controlled before/after
would require a separate worktree at pre-cap HEAD `c6a0491cd`; **not created in this phase**.

## 2. Build identity and environment

- Rust release profile (`cargo test --release`), `profile=release` confirmed in logs.
- Windows 11, `x86_64-pc-windows-msvc`, 8 GB RAM.
- **Defender: ACTIVE (exclusion not permitted).** All subprocess-heavy timings (ffprobe/ffmpeg) are
  Defender-scanned and are labelled as such; they are not clean-machine numbers.
- Headless fixture: `verify/parity/media/clip.mp4` (320×240, 30 fps, 2 s).
- Import fixture: `D:\DrDrift\video\Camera_on_tripod_studio_e193b16c4f.mp4` (720×1280, 24 fps, 8 s,
  796,109 bytes). The plan's exact 3840×2160@25 fps source was **not present on this machine**.

## 3. What was instrumented (all four stages, behaviour unchanged)

| Stage | Registry extension | Hook sites | Tests |
|---|---|---|---|
| A import | `ner_protocol::perf::ImportSample` ring + counters | `asset_store.rs` hash/copy, `media_ops.rs` probe, `commands/media.rs` slot/commit | 4 shell + 2 protocol |
| B edit→presentation | `preview_edit_trace` feeding existing `preview_diag` `Correlation` | dispatch, hard/soft invalidation, snapshot rebuild, first ORPV send | 6 shell |
| C decoder | `ner_protocol::perf::DecodeSample` ring + counters | FFmpeg spawn site, non-blocking peek, prime, fast-path PTS mapping | 4 shell + 1 protocol |
| D presentation | `presentation-trace.ts` bounded ring + ORPV byte counter | receive, parse, row-pad, `writeTexture` enqueue, `canvas_raf_observed_us`, wire send | 5 frontend + 2 shell |

All new rings are bounded (512 / 1024 / 512 entries) and gated by a sampling switch. Correlations reuse
`Correlation` and ORPV v2 identity; no second diagnostics architecture was introduced.

## 4. Measured results

### 4.1 Stage A — import (release, 720×1280, Defender-active ffprobe)

| Stage | Cold (dedupe miss) | Warm (dedupe hit) |
|---|---|---|
| SHA-256 hash | 16,869 µs | 3,516 µs |
| `fs::copy` | 5,207 µs | 0 µs (hit) |
| ffprobe | **1,194,556 µs** | 53,987 µs |
| store commit | 185 µs | 121 µs |
| **total** | **1,217,715 µs** | **58,133 µs** |

Sample count: 2 runs (1 cold, 1 warm), 796,109 bytes, recorded from the real timed ingest path.
**Finding:** ffprobe is 98% of cold import and 93% of warm import. Hash + copy together are 22,076 µs
(1.8%) of the cold total. The `import_slot` wait was 0 here (single-threaded harness); contention was
not exercised.

### 4.2 Native frame path — headless release benchmark (5 runs, sampling OFF)

p50/p95 are medians across 5 runs of the per-run nearest-rank values; max is the median of per-run maxima.
Each run sampled ~560 frames (≥200 requirement met). Numbers are **release** and Defender-active.

| Stage | p50 (µs) | p95 (µs) | max (µs) |
|---|---:|---:|---:|
| snapshot build (once) | 2,425–3,442 (single) | — | — |
| fetch (decode, blocking `get_frame`) | 66 | 263 | ~499,803 |
| render (scene) | 22,111 | 25,593 | 73,860 |
| ├ raster | ~21,100 | ~23,600 | ~72,000 |
| │  └ composite (diagnosis ON) | 21,170 | 23,790 | 71,784 |
| │     └ **composite truth (diagnosis OFF)** | **4,182** | **5,303** | 27,792 |
| encode (PNG Fast) | 164 | 276 | 691 |
| deliver (slot) | 14 | 25 | 81 |
| per-frame total (mean) | 17,474 | — | — |

**False lead (measured):** the composite section-diagnosis instrumentation adds ~18,000 µs/frame
(diag-on loop p50 21,519 µs vs truth loop p50 4,164 µs). The "composite is 85% of the frame" reading
from the gross timing is an artefact of that pre-existing diagnostic mode, not the real composite cost.
The un-instrumented composite truth is ~4.2 ms.

### 4.3 Stage C — decoder (real samples from the headless decode run)

10 spawn samples were collected with `OCTAVIUS_PREVIEW_PERF=1`: `source_w/h = 320/240`,
`spawn_w/h = 320/240`, `max_edge = 1920`. This proves the spawn-site hook records the typed config and
computed FFmpeg output dimensions on a real decode path. No peek hit/miss or PTS-mapping samples were
produced by this benchmark because it uses the blocking `get_frame` path (not `try_peek_frame` or
`render_fast`); those hooks are unit-tested but have no runtime sample in this environment.

### 4.4 Stage D — presentation

Native ORPV wire-byte counters were 0 in the headless benchmark (no `FrameStream::send_frame` there);
the counter is proven by unit test. Frontend `canvas_raf_observed_us` is opt-in and was not enabled in a
GUI run (no GUI run — see §7).

### 4.5 Instrumentation overhead acceptance (same release build, 5 runs each)

| Metric | OFF median | ON median | Δ | Verdict |
|---|---:|---:|---:|---|
| render p50 | 22,111 µs | 22,138 µs | **+0.12%** | PASS |
| render p95 | 25,593 µs | 26,158 µs | **+2.21%** | PASS |
| per-frame total (mean) | 17,474 µs | 17,705 µs | **+1.32%** | PASS |
| fetch p50 | 66 µs | 72 µs | +9.09% | noise (see below) |
| fetch p95 | 263 µs | 282 µs | +7.22% | noise (see below) |

The fetch deltas exceed the 5% rule, so they were investigated: the blocking `get_frame` path has
**no instrumentation hook** (hooks are on `try_peek_frame`, `prime_for`, spawn and `render_fast`). The
OFF runs alone span 59–71 µs (20% natural spread); ON spans 66–74 µs — overlapping distributions. With
no causal hook and overlapping ranges, the fetch delta is classified as measurement noise, not a
regression. The hot paths that do carry hooks (render, total) are within 5%. Sampling remains opt-in
and off by default.

## 5. Confirmed bottlenecks / false leads / unknowns

- **Confirmed (measured):** ffprobe dominates import (§4.1); cold decoder spawn spikes reach ~500 ms
  in the headless path (§4.2).
- **False leads (measured):** composite cost inflated ~5× by pre-existing diagnosis instrumentation
  (§4.2); frontend liveness "black preview" is the 1,500 ms liveness UI, not a separate root cause.
- **Unknowns:** edit→first-presentation latency under real GUI; decoder hit/miss/buffer-coverage under
  playback; GPU completion vs `canvas_raf_observed_us` gap; 4K paths; sampling-on/off in the GUI.

## 6. Decision classification (every candidate, evidence-cited)

| Candidate | Decision | Evidence / reason |
|---|---|---|
| One-pass hash + copy | **DEFER** | Measured hash+copy = 22,076 µs (1.8% of 1.22 s cold import); ffprobe is 98%. Little to win. |
| Dependency-aware cache invalidation | **BENCHMARK FURTHER** | Headless snapshot build 2.4–3.4 ms; no measured edit→presentation latency (GUI blocked). Need the Stage B chain in a running app. |
| Still/parked raster at delivered size | **BENCHMARK FURTHER** — promoted evidence | 4K GUI (§8b) shows a **separate** downstream cost: paused frames rasterize at `3840×2160` with `rgba_bytes=33,177,600` readback and `comp=118 ms` (debug) even though decode is capped at 1920×1080. The cap does not touch raster/readback. Needs an A/B at delivered raster size, in release. |
| Decoder throughput / respawn | **BENCHMARK FURTHER** — promoted evidence | 4K GUI (§8b) shows the **1.6–4.2 s paused/still fetch** (cold ffmpeg seek+decode) plus repeated `held-underrun`, `silent_ms≈750`, and restarts 2→9 within ~10 s — the first runtime proof of starvation. Needs Stage C ring samples in release to separate buffer coverage from compositor backpressure. |
| Composite pooling / single submit | **BENCHMARK FURTHER** | Truth composite ~4.2 ms p50; diag-on 21 ms. Real GPU submission cost unmeasured; no compositor change authorised. |
| Governor hysteresis | **DEFER** | No measured governor-related regression; no evidence to justify a change. |

No decision is based on source-code suspicion alone; where evidence is insufficient the decision is
explicitly `BENCHMARK FURTHER` with the missing measurement named.

## 7. Blocked: packaged release GUI matrix (Section 7 not executed)

Scenarios 1–10 (4K and 720×1280, cold/warm, ≥5 runs, ≥200 frames) were **not run**. Reasons, each
independently sufficient:

1. **No distributable release binary** — `docs/bench/BENCHMARK_NOTES.md` documents that
   `tauri.conf.json` points `frontendDist` at a non-existent `../../editor-ui/out` (the UI is a Next
   server app, not a static export) and the Tauri CLI fails `cargo metadata`. Resolving this is an
   architecture decision (local Next server / static-export port / defer), explicitly out of scope.
2. **4K source — RESOLVED** — the specified 3840×2160@25 fps file was located and imported during the manual dev-shell acceptance (§8b). It is available for the packaged-release matrix.
3. **GUI automation forbidden** — the engineering standard forbids Playwright/browser automation; the
   10 scenarios require driving the packaged GUI.

Headless release benchmarks (§4) were run as the maximum feasible substitute and are labelled as such.
The sampling-on/off A/B (§4.5) used that same headless workload, not the packaged GUI.

## 8. Reporting state (per engineering standard §16)

`Implemented · Unit-tested · Contract-tested · Independently audited (source inspection of all four
stage diffs) · Not E2E/GUI-tested · Partially measured (headless release) · Blocked (packaged GUI matrix)`.

All commits are local on `fix/preview-and-performance-issues`; no push/PR/merge was made.

## 8b. Runtime evidence — manual dev-shell acceptance with the 4K source (2026-11-18)

**Correction to §2/§7:** the specified source **is available** — `3840×2160 @25 fps, 43.8 s`
(provider log `Video (streaming): 3840x2160 @ 25.00fps, 43.8s`). The user imported it and manually ran
import → timeline → play → pause → seek in the **dev shell** (`profile=debug`, NOT the release binary).
This is real runtime evidence, but **debug-profile** and without the new sampling rings exported.

Stage-by-stage correlation (all numbers verbatim from the attached log):

| Observation | Measured evidence | Correlates to |
|---|---|---|
| 4K import | provider open 16:40:55 → ffprobe 16:41:38 → `ADD_MEDIA_ASSET` 16:41:39 | Stage A ffprobe dominance (§4.1) confirmed on the real source. |
| **Paused/still fetch** | `fetch_us=2,833,497 / 1,627,822 / 4,206,679 / 2,239,168 / 2,492,416 / 1,899,483 / 1,760,500` µs (1.6–4.2 s), all tagged `PAUSED still (a blocking decode is expected here)` | **The "no preview for 1–2 s" and "black screen on seek" the user saw.** Decode is `1920x1080 bytes=8,294,400` (cap working); raster is still `3840x2160` with `rgba_bytes=33,177,600` (33 MB) readback. |
| First play delay | `play armed preroll 16:42:03.84` → `slow media fetch fetch_us=4,206,679` at 16:42:07 → frames published | The user's "first play took 4–7 s then started at lower FPS". Direct correlation. |
| **Playback starvation** | Repeated `held-underrun` outcomes at playhead 920/1800/9280/11320/15760… ms; `video.stream-stall-no-arrival silent_ms≈750` | The user's "lagging more; 4–5 s nothing; black screen". Decoder cannot keep up. |
| **Restart churn** | `video.prime-stream-ready … restarts=2,3,4,6,7,9` within ~10 s of playback | Each restart re-spawns ffmpeg; a real, measured cause of underruns. |
| Live overruns (debug) | `total=270.6/276.2/299.7 ms`, `comp=118.2/145.3/167.9 ms` vs 40 ms budget | **Not** transferable to release: §4.2 measured release truth composite ≈4.2 ms. Debug profile inflates this. |
| `present_interval_ms` | values ~1000–1600 ms (one 66115 ms at startup) | This is the **once-per-second log throttle**, not a frame-presentation gap — do not read it as latency. |

Frontend evidence from `apps/editor-ui/.next/dev/logs/next-development.log` (verified: 0 ERROR-level
lines — all "error" matches are field names such as `decodeErrors`/`lastError`):
- `req=18 reason=transport done age=2509ms … 3840x2160 skipped=0 PUBLISHED` — a **2.5 s** frontend
  request-to-publish age on the 22,400 ms seek, matching the native 1.9–4.2 s still-fetch class.
- `native-preview-stage {"stage":"worker-wait","stageMs":2840}` and
  `native-preview-perf {"workerState":"waiting","workerMsSinceProgress":24710,"workerLoops":192,
  "renderRequest":180,"renderCompleted":58}` — worker observed waiting with heavy supersession
  (180 requests / 58 completed), consistent with the native underrun/restart picture.
- `native-preview-delivery {"arrived":9,"delivered":9,"decoded":0,"sharedBridge":false}` — no error
  path; the shortfall is timing, not a broken transport. Long tasks are minor (53–99 ms, count 1 each).

**What this establishes:** paused/still fetch (1.6–4.2 s) and live decoder underruns/restarts are real
runtime bottlenecks in the dev shell, and the 1920 cap changes decode dimensions but not the 4K raster
or 33 MB readback — confirming the §1 technical correction. The compositor numbers here are debug-only
and must not be used to authorise compositor changes.

**What it does not establish:** release-profile timings, buffer-coverage samples from the new Stage C
ring, or frontend `canvas_raf_observed_us` (the new rings were not enabled in this run). Therefore no
optimisation is authorised from this evidence alone.

## 9. Remaining work (outside this phase)

1. Release binary is now built (Approach A — see `PACKAGING_BUILD_HANDOFF.md`); run the packaged GUI
   matrix with the exact 4K media and ≥5 repeated runs per scenario. The dev-shell run (§8b) is
   **debug-profile** evidence and does not substitute for release acceptance.
2. Enable `OCTAVIUS_PREVIEW_PERF=1` and the frontend presentation trace during those runs; export the
   unified `PerfReport` (now containing `import_samples`, `decode_samples`, ORPV byte counters and the
   frontend trace) as the measurement artefact.
3. Re-run decision classification with GUI evidence; only then authorise any targeted fix as a
   separate, evidence-based task.
