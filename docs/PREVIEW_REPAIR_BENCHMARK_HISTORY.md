# Preview Repair — Performance Benchmark History

Append-only. Measurements from different profiles, hardware, workloads and quality modes are never compared as if equivalent.

## 2026-11-19 — Baseline status

| Field | Value |
|---|---|
| Hardware | NVIDIA GeForce GTX 1650 (610.91, 4096 MiB), Intel UHD secondary, 1536×864 display |
| Release build identity | `D:\octavius-tauri-target\release\octavius-tauri-shell.exe`, rebuilt 2026-11-19 from source with resource telemetry |
| Media | 4K 3840×2160@25, 43.8 s; 720p 720×1280@30, 30.5 s |
| Workloads executed | Release smoke launch only (startup, attach, initial still) |
| Cold/warm | Not measured |
| Sample count | GUI operations: 0 |
| p50/p95/max | **Not available** — packaged GUI matrix blocked |
| CPU/GPU/VRAM/RAM/FFmpeg | Telemetry implemented and unit-verified; no release workload samples exported yet |
| Decoder throughput / coverage | Not measured in release |
| Raster / readback | Startup still observed at 540×960 in smoke log; not a benchmark |
| Before/after | Not applicable — Phase 0 is the baseline |

**Known debug-only evidence (for hypotheses only, never release truth):** 1.6–4.2 s paused still fetch; `held-underrun` with `silent_ms≈750`; restarts 2→9; 4K raster 3840×2160 / 33,177,600 bytes for a small monitor. See `PERFORMANCE_BASELINE_MEASURED_REPORT.md`.

No performance claim can be made until the released GUI matrix runs and produces cold/warm sample counts with p50/p95/max.

## 2026-11-19 — Release-profile 4K baseline (NEW: replaces the "no numbers" status)

**Source:** `docs/evidence/AB4K_COLD_2026-11-19.out/.err` (`ab_4k_live_path`, 5 runs x 20 frames, exit 0, media `303976.mp4` 3840x2160@25/43.8s/224.8MB, edge=960) and `docs/evidence/RELEASE_CDP_4K_2026-11-19.log` (packaged PID 7256, `profile=release`, 43 s playback). All numbers below are release profile; debug-only figures above remain hypotheses only.

| Metric | n | p50 | p95 | max | Condition |
|---|---:|---:|---:|---:|---|
| Cold 4K decode (fresh window) | 8 | ~1,970,000 us | ~2,300,000 us | 2,297,961 us | 5 fresh-process samples + 3 harness cold frames |
| Warm 4K decode | 100 (80 warm) | 737 us | ~1,500 us (warm-only est.) | 1,504 us | harness runs 1-4 |
| Composite (GPU node) | 100 | 4,194 us | 5,969 us | 37,751 us | harness |
| ORPV message copy | 100 | 124 us | 363 us | 508 us | harness (49.4 MiB) |
| Delivery total | 100 | 309 us | 829 us | 1,416 us | harness (100/100 delivered, 0 drops) |
| GPU Media upload | 12 | 58,000 us | 89,000 us | 186,000 us | packaged `NODE_TIMING` |
| GPU execute (full pipeline) | 16 | 71,000 us | 138,000 us | 266,000 us | packaged `PIPELINE_TIMING` |
| Decoder prime (reposition) | 12 | ~330,000 us | ~1,000,000 us | 2,504,141 us | packaged `prime_us` |
| Live tick interval | 35 | 302 ms | 1,414 ms | 3,525 ms | packaged `[TICK]` (target 40 ms) |

**Interpretation:** cold 4K acquisition/seek is 0.74-2.5 s (1000x warm); live playback had `hits=0` over 202 ticks and 13 restarts; compositor/transport/readback are NOT bottlenecks. Unmeasured: interactive request-to-presentation age, per-operation GUI p50/p95, resource-telemetry export for this workload, NVDEC-vs-software 4K A/B. See `PREVIEW_DIAGNOSIS_FINAL_REPORT.md`.

## 2026-11-19 — Phase 2 still-raster before/after (deterministic, release-relevant)

Measured by the pure raster policy plus `raster_size` under the new test `still_raster_scale_uses_contained_delivered_geometry` (no GUI required; geometry is deterministic). 4K canvas 3840x2160, delivered 725x408, RGBA.

| Policy | Raster | RGBA bytes | Source |
|---|---|---:|---|
| Before (cover `max()` + MIN_RASTER_SCALE=0.4 floor) | 3840x2160 | 33,177,600 | E8 baseline measurement; old `state/core.rs:873-876` |
| After (contain `min()`, Delivered) | 725x408 | 1,183,200 | new test assertion |

Reduction: 28x fewer raster bytes for the same delivered geometry. This is a deterministic geometry result, not a presentation-timing claim. Physical import/presentation timing and GPU upload before/after remain **NOT MEASURED** (packaged GUI acceptance excluded by directive); the contributing GPU Media upload (58 ms p50) was measured on the old raster path and is expected to fall with the smaller upload but is not claimed as measured here.
