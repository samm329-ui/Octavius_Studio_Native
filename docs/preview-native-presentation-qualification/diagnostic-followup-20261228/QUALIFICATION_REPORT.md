# Preview diagnostic follow-up

## Result

Native-only Preview remains in place. The production traces identify decoder acquisition as the dominant measured cost in the slow examples. A cancellation-reporting race was corrected and regression-tested. No decoder performance, audio, Timeline, caption, animation, fullscreen composition or transport redesign was made.

**Release gate remains open.** This run does not establish GPU execution or scanout latency, an exact physical A/V offset, or a latency improvement from the cancellation correction. The targeted desktop test demonstrated a visible paused flash and sampled playback flashes alongside output loopback. It was not an exhaustive interactive qualification.

## Baseline and preservation

- Repository `D:\\Octavius_Studio_Native`, branch `production-readiness`, HEAD `b060c35b300ba9984ab069a138880ba8d59f2e64`.
- [Full initial status](baseline-status.txt) and [tracked/staged baseline patch](baseline-tracked.patch) preserve the pre-existing state. The tree already contained modified files and numerous untracked artifacts. [Final status](final-status.txt) was captured without resetting, stashing, cleaning, switching branches or pushing.
- Existing fullscreen implementation and its ownership rules were left unchanged. The test project and generated media were created under the temporary directory, separate from existing projects.

## Evidence and reproduction

- [First production trace analysis](first-trace-analysis/summary.json) and [request rows](first-trace-analysis/requests.csv) reproduce raster p50 26.505 ms, p95 371.772 ms, max 613.645 ms. Native admission p50 was 0.131 ms and scheduler queue p50 0.046 ms. IPC p50 was 28.315 ms and p95 372.641 ms. The first trace predates the scene-timing payload.
- [Existing production trace](existing-production-trace.jsonl), [request stages](existing-analysis/requests.csv), [acquisitions](existing-analysis/acquisitions.csv) and [summary](existing-analysis/summary.json) contain the later instrumented run. Its 13 requests are a different sample. Old parent IDs are **inferred by generation/revision**, clearly marked in the acquisition table. They are not explicit correlations.
- [Post-change trace](post-change-trace.jsonl), [request stages](post-change-analysis/requests.csv), [acquisitions](post-change-analysis/acquisitions.csv), [cancellation checkpoints](post-change-analysis/cancellations.csv) and [summary](post-change-analysis/summary.json) come from the newly built native application. All 13 recorded decoder acquisitions have explicit parent IDs, separate still IDs, acquisition IDs, generation and revision. There were no dropped diagnostic events in this trace.
- Run `python analyze_followup.py TRACE.jsonl OUTPUT_DIRECTORY` from this directory to regenerate the tables. Times in CSV stage columns are microseconds unless the column says milliseconds. Percentiles use nearest rank. The JSONL retains the original stage markers and outcomes.

## Stage attribution

| Observation | Evidence | Responsible path |
|---|---|---|
| First trace, request 4 | Raster 613.645 ms, acquisition 515.961 ms, build 430.978 ms, preroll 198.914 ms, present CPU 1.308 ms | `gstreamer_provider.rs:2395`, `:1128`, `:1268`, `:1310` |
| Later trace, request 1 | Raster 291.710 ms, decode/media span 246.565 ms, fetch-only 241.738 ms, composite 28.572 ms, upload 3.052 ms, eval 0.469 ms, present CPU 2.805 ms | Provider acquisition plus GPU scene composition |
| Later trace, request 7 | Raster 265.479 ms, decode 252.947 ms, fetch-only 250.063 ms, composite 7.299 ms, upload 1.782 ms | Provider wait within scene rendering |
| New trace, request 1 | Raster 288.712 ms, decode 250.354 ms, fetch-only 244.981 ms, composite 25.891 ms, upload 3.793 ms, eval 0.241 ms, present CPU 2.656 ms | Cold acquisition again dominates |

These are wall-clock spans observed by CPU code. Fetch-only, allocation and upload are subspans of the media/decode span. Build, preroll and initial seek can be nested. Do not add the nested spans to obtain total latency. The difference between raster and recorded subspans includes uninstrumented work. GPU command execution and physical presentation completion were not measured. GPU upload and present timings measure CPU-side work or submission. The GPU backend label does not establish the absence of all GPU stalls.

Scene evaluation is timed in `rust/engine/crates/octavius-playback/src/scene/context.rs:700–766`. The renderer returns its stage counters through `apps/desktop/src-tauri/src/preview_pipeline/render.rs:111` and `preview_production_diag.rs:44`. Native still rendering and stage emission are in `state/render.rs:590–609`. Presentation blit, queue submit and present are in `rust/export/crates/gpu/src/surface.rs:260–386`.

## Decoder costs

The first trace reproduces the originally reported operation medians. Its sample sizes are small and these are different operations, not controlled paired benchmarks.

| Operation | First trace count | p50 | p95 | New trace count | p50 | p95 |
|---|---:|---:|---:|---:|---:|---:|
| Rebuild | 3 | 211.197 ms | 515.961 ms | 2 | 202.196 ms | 244.057 ms |
| Reuse | 5 | 199.016 ms | 343.786 ms | 1 | 46.683 ms | 46.683 ms |
| Seek | 4 | 62.999 ms | 76.365 ms | 3 | 22.883 ms | 24.923 ms |
| Memo | 10 | 1.481 ms | 5.649 ms | 7 | 0.816 ms | 2.518 ms |

`ensure_still_window` at `gstreamer_provider.rs:2395` reuses a covering window or seeks an existing one, and retires and rebuilds an unusable window. `build_window_path` waits for pipeline state, real video preroll and, for a nonzero start, an accurate flushing initial seek at lines 1268–1321. `decode_still_for` at line 2830 polls the leased queue, with 2 ms sleeps at line 2943. Reuse means a pipeline was reusable, not that the requested frame was already available. Repeated reuse markers can occur during polling. Acquisition duration includes waits and is not pure decoder CPU time. Memo hits avoid that pipeline wait. The trace does not separate every decoder thread's compute from queue/preroll waiting.

## Supersession and correction

The first trace has eight IPC superseded outcomes. Matching by generation/revision, six of those eight have a raster-return event. Two additional cancelled scheduler jobs have no superseded IPC outcome. `raster_complete.success` historically means `Result::is_ok`, which also includes `Ok(None)`. The trace cannot establish the exact cancellation instant or prove that six requests finished a full raster after cancellation. In particular, request 19 spent 371.772 ms in raster and 343.786 ms in acquisition before its superseded outcome.

The later trace gives a reproducible reporting error. Request 6, generation 17, source 5702.224 ms, had a cancelled acquisition with `stream wait cancelled: preview generation superseded mid-wait`. The fetch failure was surfaced as `DecodeError` and IPC returned a preview fetch failure. The native scheduler already knew it was cancelled. At `state/render.rs:615–640`, the completed raster's fetch errors were interpreted before the post-raster cancellation check.

The correction checks cancellation immediately after releasing the raster context and before interpreting provider failures. Genuine current-request errors still propagate. Existing pre-snapshot, pre-raster and pre-presentation validity checks remain. The renderer also checks cancellation before and after its timed raster, and the decoder checks before memo lookup and each polling iteration. A blocking GStreamer seek/preroll can still run until it returns. There is no separate cancellation check inside `ensure_still_window` between a failed seek and rebuild. This is a remaining risk, not a proven reason for the historical six cases.

The new trace shows three cancellations at `PreRaster` (requests 7, 13, 15), all reported as superseded and none presented. It did not reproduce the specific post-raster error race. The new unit test covers cancellation versus a genuine provider error at that boundary. No comparable paired latency measurement exists, and no speedup is claimed.

## Live playback and frame identity

The first trace has 617 presentation events, 37 positive index gaps and 39 missing indices within a generation/revision. Median submission interval was 34.044 ms, p95 46.071 ms and max 255.496 ms. These counts describe the CPU-observed presentation stream. They do not prove 39 physical display drops. Seeks and generation boundaries are excluded from the within-epoch gap calculation.

The new trace has 1,009 `Ok(Presented)` CPU submissions across three generations, 62 positive gaps and 64 missing indices. Its ring dropped counter remained zero and no `live_not_presented` events were recorded. Across all 62 gaps the published counter advanced by one and the dropped counter by zero. Sixty gaps advanced the frame index by two and two advanced it by three. This supports skipped indices before ring publication in this sample, with no measured ring-level drops. Median submission interval was 34.437 ms, p95 50.366 ms and max 106.594 ms. Publication age p50 was 2.734 ms and p95 5.402 ms. The ring counter counts ring-level skips/evictions, not all frames never produced or physically displayed. The latest-target clock can advance over indices before a frame reaches the ring. Exact per-gap producer scheduling causes and actual scanout drops remain unverified.

See `preview_loop/delivery.rs:147–375` for presentation decisions and `preview_pipeline/ring.rs:584–618,719–729,818` for ring accounting. Returned source PTS and requested source time are in the acquisition tables. For example, new request 10 asked for 287.046 ms and returned PTS 300.000 ms. Frame identity is validated before presentation, but a returned PTS can be a neighboring decoded frame.

## Audio and visual evidence

The original project test videos had no audio stream. A separate 12-second 30 fps H.264/AAC fixture contains a 100 ms white flash and 1 kHz tone each second. [Fixture generator](make_av_fixture.py) and [temporary project generator](make_test_project.py) describe the setup. The test used the actual desktop application and its native presentation path. A paused white frame was directly observed in the Program Monitor. A three-second desktop-region capture was consistently white [screen-paused-white.csv](screen-paused-white.csv).

During the 12-second playback, [desktop luma](screen-luma-playback.csv) and [WASAPI output loopback RMS](loopback-envelope-3.csv) captured 12 pulses each. Audio pulse intervals ranged from 997.79 to 1002.08 ms. Video pulse intervals ranged from 931.38 to 1063.31 ms. Nearest pulse arrival differences, video minus audio, ranged from +30.34 to +158.71 ms, median +77.96 ms. Reproduce with `python analyze_av.py loopback-envelope-3.csv screen-luma-playback.csv`.

The video sampler timestamps pipe reads from GDI capture, and the audio probe timestamps callback arrival. Neither uses hardware presentation timestamps. Capture buffering, desktop composition and audio callback scheduling can contribute to the observed offset and variation. This is evidence of continuous output and a **possible** sync risk, not proof of an audible 78 ms defect. No audio architecture changes were justified. No raw audio was retained. The fixture is synthetic and short; long-form sync, multiple devices, acoustic output and optical scanout remain unqualified.

The opt-in probe source is in `loopback-probe/`. `build_loopback_probe.ps1` builds serially from a new temporary copy of the vendored CPAL source. The sampling scripts do not deliver frames to the editor.

## Changes and tests

Targeted code changes in `apps/desktop/src-tauri/src/` touched `state/render.rs`, `state/render_scheduler.rs`, `state/still_acquisition.rs`, `state/still_acquisition_provider.rs`, `state/still_acquisition_types.rs`, `tests/still_acquisition_tests.rs`, `tests/still_quarantine_tests.rs` and `preview_loop/delivery.rs`. These files already had baseline changes. The follow-up adds explicit parent correlation, snapshot and cancellation events, ring counters and the post-raster cancellation classification guard. Existing scene timing instrumentation was exercised. No files were staged or committed by this pass.

- One controlled native build, `cargo build --bin octavius-tauri-shell -j 1`, passed in 2m 40s. Existing warnings were left alone. [Build log](build.txt).
- Serial native test filters passed 18 still acquisition, 2 still quarantine, 7 render scheduler and 1 raster-completion tests. [Regression log](native-regressions.txt). The cargo test invocation also passed the raster-completion test. [Cargo test log](native-tests.txt).
- The explicit identity regression passed 1 test. [Identity log](identity-test.txt).
- `git diff --check` passed with line-ending notices.

## Remaining qualification

The new and old traces use different media and interaction sequences. They cannot establish a before/after performance improvement. The user-reported rapid-hover black initial frame was not exhaustively reproduced or fixed. Physical display completion, GPU timestamp profiling, all rapid-scrub and clip-transition combinations, and long-duration A/V synchronization remain open. A matched run with stage markers around seek, build, cancellation and actual GPU completion would be needed before authorizing a decoder optimization. Keep the native-only presentation path and current fullscreen implementation unchanged.
