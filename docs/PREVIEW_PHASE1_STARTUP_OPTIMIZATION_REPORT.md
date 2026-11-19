# Phase 1 — Preview Startup Readiness (2026-11-17)

Scope: startup readiness only. Preserved the Rust GPU compositor, effect pipeline,
FrameStream/ORPV fallback, single HTML canvas (WebGPU primary / WebGL2 fallback),
existing preview-quality and transport policies, and the export/timeline/FPS contracts.

Baseline: `app-perf.log` (release, 2026-11-17 13:52 UTC, GTX 1650 / Vulkan).
After: `app-perf-phase1.out.log` and `app-perf-phase1b.out.log` (release, same
binary after Phase 1 edits, 17:11 / 17:13 UTC). Stage clocks are from the
built-in `startup_probe` and `native_preview` tracing.

## Changes

| # | File / function | Change |
|---|---|---|
| 1 | `apps/desktop/src-tauri/src/app.rs::run` | Call `state.kick_gpu_warm()` immediately after `AppState::new()`, before `manage`/`setup`, so the cold wGPU init overlaps Tauri/webview startup. Fire-and-forget, single-flight, failure-safe; later project/hydrate kicks are no-ops. |
| 2 | `preview_pipeline/snapshot.rs::SnapshotCache` + `preview_loop/warmer_and_rebuilder.rs::ensure_snapshot` | Single-flight claim (`try_begin_build`/`end_build` + RAII guard) so the rebuilder thread and a render request cannot each launch a full-budget media+font rebuild. Loser serves the last valid snapshot (existing stale-while-revalidate); coldest start briefly joins the in-flight build with a bounded 3 s poll. |
| 3 | `state/core.rs::initial_still_pending` + `state/render.rs::render_frame_with_app` | Downgrade only the first `reason=revision` still after startup to the display-need `attach` raster. Later revisions and all `seek`/`manual`/`transport` stills remain Full, so paused full-quality inspection and effect parity are unchanged. |

Warming the media transform shaders was investigated and **reverted**: the
release capture proved it does not propagate (see Limitations).

## Before / after stage timings

| Stage | Baseline (13:52) | After (17:13, phase1b) | Evidence |
|---|---|---|---|
| GPU warm **start** | ~2.96 s after process entry | **~0.05 s** after process entry | `warm start` log vs BUILD line; direct measurement of change #1 |
| Cold device init `device_us` | 2,087,583 µs (2.09 s) | 1,545,417 µs (1.55 s) | `warm done`; magnitude varies with machine load (phase1a: 2,497,119 µs) |
| `setup-enter` | 1023 ms | 878 ms | `startup_probe` |
| `workers-spawned` | 2432 ms | 2320 ms | `startup_probe` |
| `setup-exit` | 2435 ms | 2324 ms | `startup_probe` |
| `window-shown` | 2447 ms | 2338 ms | `startup_probe` |
| `ipc-ready` | 2929 ms | 6367 ms | `startup_probe`; see Limitation 1 — not attributable to these edits |
| Startup snapshot builds | 8 / 2059 / 11 / 1834 / 1801 ms | 6 / 11 / 70 / 1043 ms (providers=2 only later) | `snapshot.end`; after-capture project had no media at hydration (Limitation 2) |
| First parked still | 3840×2160, raster 72,717 µs, frame 75,370 µs | 274×487 internal, raster ~4,738 µs, frame ~5 ms | `render.scene.stages` / `render_frame.done`; different project canvases — see Limitation 1 |

The GPU device is warm well before the first render in the after-capture
(`gpu_ready=true`, `gpu_init_attempted=false` on the first still), which is the
intended effect of change #1.

## Verification

- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib` — 1069 passed / 0 failed on the first two full runs after the changes.
- Targeted: `snapshot_build_is_single_flight_and_guard_releases`, `still_raster_scale_maps_reason_to_worker_ladder`, and the three `gpu_warm*` tests all pass.
- `cargo test --manifest-path rust/export/crates/gpu/Cargo.toml` — 12 + 48 passed (run while the shader-warm experiment existed; the experiment was then fully reverted, leaving those crates byte-identical to HEAD — confirmed by empty `git diff`).
- Later full-suite runs showed 1–2 failures in `browser_perception_tests::perception_parse_runs_in_background_and_measures` and once in `benchmark_timing_tests::measure_production_preview_pipeline_at_640x360`. These are recorded as **load-sensitive flaky tests, not passes**: both pass in isolation, a clean HEAD worktree passes the full suite (1068/0), and a quiet rerun with all Phase 1/2 changes passes (1069/0). Retained raw evidence is indexed in `PREVIEW_OPTIMIZATION_ACCEPTANCE_GATES.md`.
- Line limits: `app.rs` 399, `snapshot.rs` 400 (upper warning band); other touched files were already grandfathered above 400.

## Limitations / remaining work

1. **No controlled A/B.** The baseline and after captures used different active
   projects (the after project had a 274×487 canvas, no media at hydration).
   Absolute wall-clock comparisons — especially `ipc-ready` — are therefore not
   valid. The directly attributable wins (warm start time, warm-before-first-render,
   preview-raster first still) are measured on the same binary. A controlled A/B
   with the same project on an idle machine is still owed.
2. **Single-flight not exercised with media at startup.** The claim is unit-tested,
   but the captured startup had no media in the project at hydration, so the
   baseline's three concurrent 1.8–2.0 s media-probe builds did not recur. Re-capture
   with a media-bearing project to confirm the saved wall time.
3. **Shader warm is ineffective (reverted).** `ShaderCache` is owned per
   `RenderGraphExecutor`; the warm pipeline is discarded after publishing only its
   GPU device. The capture shows `fs_transform` compiled during warm (1,047 µs)
   and again on first media use (8,797 µs). Real fix: share compiled shader modules
   and pipelines across executors bound to the same device (device-generation keyed),
   so warm compilation is inherited. Deferred — do not claim shader warming until
   that exists. The paused context likewise recompiles composite/copy on first use
   (~1.4 ms / 0.5 ms in the capture).
4. **Machine-load sensitivity.** `device_us` and the timing-test flakiness both
   varied with concurrent load; all numbers above are single-capture point values.

## Implementation state (per engineering rule §16)

- GPU warm moved earlier — Implemented · Integration-tested (release capture) · not independently audited.
- Snapshot single-flight — Implemented · Unit-tested · not yet exercised with media at startup.
- Initial still at preview raster — Implemented · Unit-tested · evidenced in release capture.
- Media shader warm — Investigated · reverted; finding recorded above.

Next: Phase 2 (preview-raster decoding and frame-copy reduction).
