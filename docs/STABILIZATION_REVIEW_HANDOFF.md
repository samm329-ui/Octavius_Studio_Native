# Octavius Studio Native — Stabilization Review Handoff

## Executive assessment

The v2.1 migration is partially implemented. The final recorded candidate is a successful **debug** build with focused test evidence. It is not a qualified release. Editing coordination, dependency invalidation, GPU ownership and accounting, and export parity remain incomplete or unverified. Physical audio timing and integrated interactive performance have not been established.

This handoff reports existing evidence and read-only inspection. No application code was changed and no tests or builds were rerun for this report. The only workspace write made for this handoff is this report.

## Repository and evidence boundaries

The current branch is `production-readiness` at `b48757c94b56c7bf84d8af3a6b9149dbc9fe3595`. The tree contains pre-existing and migration changes. Attribution of every dirty line to a particular author is unavailable. The staged and unstaged inventory and all nonignored untracked paths are listed in the appendices. The binary patches in the preserved snapshot reproduce the current tracked diffs against this HEAD.

The preserved snapshot is `C:/Users/jishu/AppData/Local/Temp/octavius-stabilization-baseline-uybtkuc5`. It contains `staged.patch`, `unstaged.patch`, `status.porcelain-z`, `manifest.json`, nonignored untracked copies and the candidate executable. Its recorded scope excludes ignored workspace files. The snapshot predates the stabilization directive and this handoff. The source comparison below identifies changes since capture.

The initial migration inventory in `docs/implementation/architecture-v2.1-execution/CHANGED_FILES.md` compares against the earlier pre-migration backup. Its list is not an attribution of all current Git changes to the migration.

### Concurrent writers

A read-only Windows process query found no matching Cargo, Rust compiler, Node, Python, Git, FFmpeg or Octavius process with a command line referencing this workspace or its build target. The matching PowerShell process was the inspection command. This is a point-in-time observation. Other agents, editors, processes with unrelated command lines, and future writes cannot be ruled out. Recheck before acting.

## Implementation evidence

The following entries describe source behavior recorded in the migration journal and inspected in the current tree. Complete means the stated narrow change is implemented. It does not mean the entire architectural contract or its runtime qualification is complete.

### Editing and dependency correctness

| File and symbol | Previous behavior → current behavior | Contract and status | Risk or limit |
|---|---|---|---|
| `apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts::createGestureBatch` | Native failures could be swallowed → request reconciliation after the batch closes and pending operations settle. | T1, partial | Separate batch instances do not share a gesture identity. Reconciliation during overlapping edits remains unqualified. |
| `apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts::mirrorGestureToNativeWithDeps` | Individual native operations could interleave → prefer one mailbox batch, inspect results and hydrate on failure. | T1, partial | Fallback and cross-control ordering still require interactive checks. |
| `apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts::startClipTrimDrag`; `apps/editor-ui/src/hooks/use-pointer-drag.ts::usePointerDrag` | Trim and pointer teardown had incomplete cancellation → handle Escape, blur or cancellation at their respective boundaries. | T1, partial | Linked edits and concurrent cancellation are unverified. Pointer consumers retain their existing defaults unless they opt in. |
| `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts::useKeyframeStore`; `apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx` | Keyframe drag teardown → restore captured state on cancellation or unmount. | T1, partial | Shared undo and simultaneous controls remain unverified. |
| `apps/editor-ui/src/features/editor/engine/effect-param-coalescer.ts::EffectParamGesture`; `apps/editor-ui/src/features/editor/engine/engine-provider.tsx` | Frequent updates and broad subscriptions → coalesce parameter changes and select stable snapshots. | T1, partial | Final values and keyboard gestures need interactive regression coverage. |
| `apps/editor-ui/src/features/editor/panels/components/text-section.tsx`; `apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx`; `apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx` | Text draft and metadata commits could diverge → commit composed text with caption metadata and reset drafts on clip changes. | T1, partial | IME, focus and undo behavior are unverified in the desktop UI. |
| `rust/export/crates/evaluation/src/interval_index.rs::TimelineIntervalIndex::try_update`, `try_update_membership`, `TimelineChangeDescriptor` | Revision changes could rebuild the index → update stable spans, remap small membership edits and report old and new ranges including transition partners. | T2, partial | Membership path excludes transitions and reordered survivors. Larger changes rebuild. Tree and lookup tables still rebuild on membership edits. |
| `rust/export/crates/evaluation/src/lib.rs::EvaluationEngine::index_for`; `rust/export/crates/evaluation/src/dependency_view.rs::DependencyView` | Repeated scans → revision-bound lookup tables for clips, tracks and transitions. | T2/T3, partial | Store-originated descriptors and complete dependency expansion remain absent. |
| `rust/export/crates/evaluation/src/clip_cache.rs::ClipEvaluationCache::evaluate`; `rust/export/crates/evaluation/src/clip_eval.rs`; `rust/export/crates/evaluation/src/clip_eval/compositing.rs` | Reevaluate unchanged candidates → bounded pre-transition reuse for eligible clips with projected input keys. | T3/T4, partial | Text, merged clips and transitions bypass this cache. General effect graph, adjustment and routing invalidation are incomplete. |
| `rust/export/crates/evaluation/src/text_renderer/font_store.rs::shape_text_cached`; `rust/export/crates/evaluation/src/text_renderer/skia_paint.rs::shape_word` | Repeated shaping → bounded shaping reuse keyed by font and text metrics. | T4, partial | Animated text and font changes need rendered-output comparison. |

### Resource ownership and OAMR admission

| File and symbol | Previous behavior → current behavior | Contract and status | Risk or limit |
|---|---|---|---|
| `rust/export/crates/protocol/src/resource_pressure.rs::try_reserve_background`, `check_memory_budget_no_reclaim`, `SubsystemAccounting` | Optional work could trigger global reclamation → noncritical estimated reservations and pressure checks without invoking reclaimers. | T7, partial | Estimates and tracked bytes do not bound total RAM or VRAM. |
| `apps/desktop/src-tauri/src/resource_telemetry.rs::start_sampler`, `process_tree_private_bytes`; `apps/desktop/src-tauri/src/resource_telemetry_platform.rs`; `apps/desktop/src-tauri/src/resource_governor.rs::run` | Host-only visibility → sample descendant private memory separately for admission. | T7, partial | Sampling can miss inaccessible or short-lived processes. Shared allocations are not additive. |
| `apps/desktop/src-tauri/src/commands/audio.rs::visible_waveform_job`; `apps/desktop/src-tauri/src/commands/audio_lab.rs::reserve_lab_work` | Background analysis had less coordinated pressure handling → bounded analysis and estimated reservations. | T6a/T7, partial | Denial can defer or reject optional work. Estimates need measurement. |
| `apps/desktop/src-tauri/src/preview_render/worker.rs::bake_chunk`; `apps/desktop/src-tauri/src/commands/export.rs` export preparation | Bake and preparation could compete without the new permit → cancellable noncritical reservation with a bounded wait. | T7/T8a, partial | Reservations are estimates and export preparation releases its permit before execution. |
| `apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs::background_warm_estimate`, `spawn_decode_warmer` | Optional render-ahead used tier checks → also attempt a transient reservation. Current-frame and transition recovery keep their existing policy. | T7, narrow change complete | Suppression can reduce ahead readiness. No pressure-session measurement. |
| `rust/export/crates/gpu/src/executor/core.rs::execute_to_textures`, `pool_try_insert`; `rust/export/crates/gpu/src/executor/media.rs` | Optional retention could invoke global reclamation → owner-local retention and pressure checks. | T5/T7, partial | Existing GPU submission and Arc ownership are retained. Fence, residency and device-loss recovery are unqualified. |
| `rust/export/crates/gpu/src/readback_ring.rs::ReadbackRing`, `ReadbackLease`; `rust/engine/crates/octavius-playback/src/frame_cache.rs` | Retention checks could use global reclamation → local bounded retention and accounting. | T5/T7, partial | Lease mapping and in-flight ownership must be checked on a real GPU. |
| `rust/export/crates/decoder/src/gstreamer_provider.rs`; `rust/export/crates/decoder/src/streaming/windows.rs`; `rust/export/crates/decoder/src/video_provider.rs` | Decoder cache retention could request global reclamation → owner-local limits and pressure checks. | T5/T7, partial | Independent cursor and cancellation behavior under concurrent preview and export remain unqualified. |

The GPU executor owns texture pools and held media. Pool reuse depends on matching resources and ownership checks such as sole Arc ownership. Readback leases track in-flight and free buffers and mapped state, with release through the ring. These are source-level contracts, not measured GPU completion evidence. Device-loss detection exists at `RenderGraphExecutor::is_device_lost`. End-to-end recovery was not tested. GPU bytes are owner estimates, process private commit is sampled, and complete child/GPU allocation accounting is unavailable. Background decode and other optional jobs do not all share the new admission boundary.

| `apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs::FrameScheduler::publish`, `is_current` | Frame index alone determined currency → validate the full key, including raster dimensions, under a short lock. | T5, narrow change complete | Resize at the same frame is covered by a source test; live presentation and lock contention remain unqualified. |
| `apps/desktop/src-tauri/Cargo.toml` | Tokio features previously omitted explicit `sync` → enable it explicitly. | Supporting dependency, complete | Feature unification may change the build graph. Debug compilation is recorded. |

### Audio and playback

| File and symbol | Previous behavior → current behavior | Contract and status | Risk or limit |
|---|---|---|---|
| `rust/export/crates/audio/src/analysis/channel_waveform.rs::ChannelWaveformBuilder`, `decode_range_to_channel_waveform`; `rust/export/crates/audio/src/analysis/mod.rs` | Combined-channel peaks → source-frame per-channel extrema and energy with weighted coarsening. | T6a, narrow change complete | Partial range and lossy codec behavior need broader fixtures. |
| `apps/desktop/src-tauri/src/commands/waveform_store.rs::load_or_analyze`; `apps/desktop/src-tauri/src/commands/audio.rs::octavius_audio_waveform_peaks`, `octavius_audio_waveform_prepare`; `apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts` | Memory-only reuse and repeated work → validated persistent chunks, bounded queue/cache and cancellation with visible-range priority. | T6a, partial | Source fingerprint cost and long-source behavior are unmeasured. |
| `rust/export/crates/decoder/src/audio_provider.rs`; `rust/export/crates/audio/src/lib.rs::decode_audio_range_on_stream_with_policy` | Packet-aligned output and missing channel metadata could misalign ranges → inspect decoded geometry, trim by sample count and retain selected stream through fallback. | T6a, narrow change complete | One generated AAC comparison passed. Other codecs and layouts remain unverified. |
| `rust/engine/crates/octavius-playback/src/audio_session.rs::drain_ring`, `fill_f32`, `prepare_audio_window`; `rust/engine/crates/octavius-playback/src/pcm_ring.rs`; `device_clock.rs::DeviceClock`; `device_resampler.rs::DeviceResampler` in the same directory | Device consumption and rate mapping → epoch-bound stamped PCM, bounded clock history and precomputed rate conversion. | T6b, partial | Offline tests cannot establish device latency, callback cost, underruns or AV drift. Whole-clip versus bounded DSP parity is incomplete. |
| `rust/vendor/cpal/src/host/wasapi/stream.rs`; `apps/desktop/src-tauri/src/playback_clock.rs`; `apps/desktop/src-tauri/src/state/transport.rs` | WASAPI queued-frame timing and transport clock handling corrected to use the new observations. | T6b, partial | Physical endpoint and seek races remain unqualified. |

### Export parity

`rust/export/crates/runtime/src/pipeline.rs::run_export_job` now checks buffered audio flush errors and cancellation before promotion and uses wider frame-timing arithmetic. `apps/desktop/src-tauri/src/commands/export.rs::spawn_export_worker` adds cancellable admission for preparation, replacing immediate preparation with a bounded wait and a preflight-blocked result on exhaustion. The reservation ends after preparation. T8a remains partial. A cancellation fixture passed. There is no recorded paired preview/export parity fixture, frozen snapshot identifier, source hash, pixel tolerance or aligned PCM comparison. Independent cursor parity, transitions, captions, animated effects, routing and automation remain unverified. Risks include timing or output differences and destination handling on untested failure paths.

### Integrated qualification and release preparation

`apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx` and `apps/editor-ui/src/features/editor/panels/video-scopes-panel/part_01.tsx` release panel-only work while hidden and retain host state. T8b is partial. Reopen, resize and interactive resource effects are unverified. The recorded debug build and TypeScript checks passed. No release build or integrated qualification was performed. No source change in this handoff implements those activities.

### Supporting changes and test definitions

| File and symbol | Previous behavior → current behavior | Contract and status | Risk or limit |
|---|---|---|---|
| `apps/editor-ui/src/hooks/use-pointer-drag-types.ts::IPointerDragOptions` | No distinct cancel callback → optional `onCancel`, defaulting to the existing end behavior. | T1, narrow change complete | Existing consumers retain their default behavior. |
| `rust/engine/crates/octavius-playback/src/lib.rs` | Device clock and resampler were not registered as modules → register both private modules. | T6b, narrow change complete | Compilation does not establish device timing. |
| `rust/export/crates/evaluation/src/types/compositing.rs::EvaluatedTransform`, `EvaluatedCompositing`, `EvaluatedEffect`; `rust/export/crates/evaluation/src/types/frame.rs::MergedClipEntry`, `EvaluatedClip`, `Crop`, `MediaRef` | Types lacked derived cloning → derive Clone to support cached evaluation results. | T3/T4, narrow change complete | Cloned values must still be invalidated when their inputs change. |
| `apps/editor-ui/tests/native-gesture-batch.test.ts`, `effect-param-coalescer.test.ts`, `timeline-drag-session-contract.test.ts`, `timeline-trim-lifecycle.test.ts` in the same directory | Add regression definitions for batch closure, reconciliation, coalescing, drag mirroring and trim cancellation. | T1, definitions complete | Test execution is recorded separately in Appendix B. These are not interactive desktop tests. |
| `apps/desktop/src-tauri/src/tests/audio_waveform_tests.rs` | Extend cache checks for identity, eviction, active readers and concurrent insertion. | T6a, definitions complete | Coverage is cache-level, without physical playback. |

## Editing correctness evidence

| Area | Existing evidence | Missing evidence |
|---|---|---|
| Overlap and identity | `phase3-gesture-reconciliation.log` tests batch lifecycle and failed native operations. | Shared identity and overlapping controls are incomplete. No interactive overlap test. |
| Commit, decline, cancel, supersession | Same log, `phase3-keyframe-cancel.log`, `phase3-trim-lifecycle.log`, `phase3-drag-final.log`. | Full native receipt races and superseded commits under concurrent editing remain unverified. |
| Undo, linked edits, snapping, ripple, overwrite | Drag contract and interval undo/redo-like restoration tests provide narrow evidence. | No end-to-end linked, snapping, ripple or overwrite transaction matrix. |
| IME | Text composition handling is present in source. | No recorded IME session or composition test. |
| Incremental evaluation | `phase4-membership-random.log` reports 34 interval tests passed, including 100 small membership edits against full index reconstruction. `phase5-expanded-dependencies.log` reports 31 tests before the final membership change. | Full rendered output and all project mutations are not covered. |
| Adjustment, text, effects, routing, remapping | Bounded clip cache and shaping code exist. Earlier dependency tests exercise selected clip, transform and keyframe inputs. | No complete differential matrix for these dependency classes. |
| Transitions and source replacement | Interval tests cover transition windows and partner ranges. Clip-cache inputs include source identity. | End-to-end source replacement and stale rendered frame rejection remain unverified. |

## Audio and playback evidence

The generated fixture in `rust/export/crates/audio/src/lib.rs::selected_audio_stream_matches_across_decoders` uses two 0.5-second mono AAC streams at 44,100 Hz, generated from 440 Hz and 880 Hz sine inputs. Container duration and source SHA-256 were not recorded. The fixture is removed after the test, so its exact hash is unavailable.

`phase1-stream-metrics.log` records Symphonia, FFmpeg and automatic selection for each stream. Auto selected Symphonia. Both forced decoders returned 8,820 frames starting at frame 4,410 for a 100 ms start and 300 ms end. Stream 0 RMS was approximately 0.088552 and 0.088378. Stream 1 RMS was approximately 0.088550 and 0.088572. Both reported zero nonfinite samples. The test checks peak, RMS and zero-crossing tolerances. It does not establish sample-by-sample PCM equality or general fallback behavior.

`phase1-waveform-integration-final.log` reports 14 cache tests passed. `phase1-store-final.log` reports persistent chunk corruption recovery passed. `phase2-device-filter.log` reports three offline resampler tests passed. `phase2-device-clock-final.log` reports one offline session clock test passed.

Repeated physical seeks, long-source waveform behavior and whole-clip versus bounded DSP parity are unverified. Physical endpoint, device driver, loopback method, callback and refill cost, ring depth, underruns, startup offset and steady-state AV drift are **UNAVAILABLE**. The ±20 ms target remains a candidate gate.

## Export parity evidence

`phase8-export-cancel.log` reports one cancellation test passed. Its fixture uses a 64 × 64, 30 fps export and checks that cancellation leaves neither final output nor temporary part files. The log shows a one-second output sequence during fixture processing. It does not compare preview and export. Frozen snapshot hash, source hashes, paired rendering profile, pixel and PCM tolerances, independent cursor comparison and coverage of transitions, captions, effects, routing and automation are **UNAVAILABLE**. Output-promotion safety outside this fixture remains unverified.

## Integrated and release qualification

The 100-, 2,000- and 10,000-clip simultaneous workload matrix was not run. No cold/warm repetition series, p50/p95/p99 or worst-case input-to-presentation measurements were recorded. No correlated actual-presentation trace was recorded. Cache hit/miss, eviction, duplicate decode and stale-rejection measurements across owners are unavailable for the integrated workload. Process-tree sampling code exists, but a representative host, WebView2, Chromium, FFmpeg and GPU resource trace was not collected.

The recorded build command was `cargo build --bin octavius-tauri-shell` in `apps/desktop/src-tauri`. It exited 0 with warnings. The build was unoptimized debug. The candidate is `D:/octavius-tauri-target/debug/octavius-tauri-shell.exe`, last written 2026-12-26 00:32:41 IST, SHA-256 `4df84b445c267daa65f6e7f685ffdd13efc27b979f6665f97a321a6d1618dde7`. The final build log is `docs/implementation/architecture-v2.1-execution/phase9-app-membership-final.log`. Release build command, output, timestamp and hash are **UNAVAILABLE**.

## Qualification gate matrix

Candidate thresholds below come from `docs/architecture-reassessment-2026-12-25/07_QUALIFICATION.md`. PASS applies only to the named narrow fixture or check. No release gate has passed.

| Gate | Status | Evidence and remaining work |
|---|---|---|
| Waveform decoder selection and range | PASS for fixture | `phase1-stream-metrics.log`. Extend codec, layout, long-source and fallback coverage. |
| Waveform persistence | PASS for fixture | `phase1-store-final.log`. Verify reopen, replacement and zoom in UI. |
| Timeline input to paint p95 ≤ 16.7 ms, p99 ≤ 33.3 ms on 2,000 clips | UNVERIFIED | No interactive trace. Measure local paint and commit separately. |
| Edit to correct preview p95 ≤ 100 ms for warm simple 720p | UNVERIFIED | No correlated presentation trace. |
| Frame delivery p95 inter-present ≤ 40 ms at 30 fps | UNVERIFIED | No actual presentation measurements. |
| Warm seek p95 ≤ 150 ms, cold p95 ≤ 500 ms | UNVERIFIED | No matched cold/warm session. |
| Playback continuity, ten minutes without unexplained stalls | UNVERIFIED | Physical session not performed. |
| Audio continuity and ±20 ms steady-state AV synchronization | UNVERIFIED | Offline clock tests passed. No device loopback or calibrated presentation evidence. |
| Keyframe/effect local response p95 ≤ 16.7 ms | UNVERIFIED | No UI latency trace. |
| Subtitle typing to paint p95 ≤ 50 ms | UNVERIFIED | No IME or typing trace. |
| Cache correctness and bounded growth | UNVERIFIED | Interval and cache fixtures are narrow. Run repeated mixed edits and measure each owner. |
| Memory, CPU and GPU under mixed load | UNVERIFIED | No process-tree and GPU workload series. |
| Export timing, PCM and pixel parity | UNVERIFIED | Cancellation fixture passed. Paired comparisons unavailable. |
| Export cancellation and partial output | PASS for fixture | `phase8-export-cancel.log`. Expand failure and destination-promotion coverage. |
| Project compatibility and undo/redo | UNVERIFIED | Narrow restoration and batch tests passed. No full compatibility or overlapping-edit matrix. |
| Release build and qualification | UNVERIFIED | Only debug build recorded. Build release and run the workload matrix. |

### Additional v2.1 qualification checks

| Gate | Status | Evidence and remaining work |
|---|---|---|
| Embedded audio without mandatory WAV | UNVERIFIED | Native decode paths exist and explicit WAV export remains available. No end-to-end ordinary import and playback capture of file creation was recorded. |
| Analytic silence, impulse, left-only and right-only waveform fixtures | UNVERIFIED | Channel waveform unit tests passed for selected cases in `phase1-channel-tests.log`. A complete multi-rate analytic matrix is not established. |
| Warm zoom, reopen and source replacement | UNVERIFIED | `phase1-waveform-integration-final.log` and `phase1-store-final.log` cover cache reuse and corruption recovery. Desktop reopen, zoom and source replacement remain unverified. |
| Split, trim and reverse waveform timing | UNVERIFIED | Source-relative tests and trim lifecycle tests are narrow. No paired UI and playback trace for all three operations. |
| Long automated clip memory and DSP parity | UNVERIFIED | No recorded whole-clip versus bounded boundary comparison or complete dry, rendered, window, scratch and ring residency trace. |
| Seek, structural edit and project-switch races | UNVERIFIED | Offline clock reset tests exist. No integrated stale-session, audible onset and parameter-order trace. |
| Mixed playback, waveform and export | UNVERIFIED | No calibrated physical device or interactive mixed-load session was used. Collect underruns, blocking-path and AV drift evidence. |
| Source audition and program mutual exclusion | UNVERIFIED | No recorded integrated test in this handoff. |
| Disk artifact identity and corruption | PASS for fixture | `phase1-store-final.log` covers persistent waveform chunk validation. Preview artifact identity and full replacement matrix remain unverified. |
| Scheduling, fairness and permit lifetime | UNVERIFIED | `phase7-warm-test.log` checks admission classification. No mixed-load queue, fairness or resume trace. |
| Resource release and device loss | UNVERIFIED | No GPU completion, device-loss recovery, repeated cancellation or process-exit trace. |
| Paired release baseline on target hardware | UNVERIFIED | No release builds or target-machine sessions are available in the recorded evidence. Record power mode, drivers, endpoints, display and media hashes before comparison. |

## Ranked remaining blockers

1. **Correctness and data integrity** — Separate gesture batches can overlap without a shared identity or receipt fence. Add deterministic overlap, decline, cancel and undo tests, then coordinate reconciliation without overwriting newer edits.
2. **Correctness and stale output** — Dependency expansion is incomplete for adjustment, text, routing and time remapping. Compare incremental evaluation with full reconstruction and rendered output before enabling more reuse.
3. **Project and export compatibility** — Preview/export parity has no paired evidence. Build a frozen-snapshot fixture with aligned pixels and PCM, including cancellation and promotion.
4. **Runtime stability** — GPU release and device-loss behavior and full resource accounting remain unqualified. Exercise owner lifetimes and pressure with GPU completion evidence on target hardware.
5. **Audio stability** — Physical timing and long-session DSP behavior are unknown. Run calibrated loopback and seek tests with representative media and a physical endpoint.
6. **Performance and qualification** — Interactive and release workload traces are missing. Build the release candidate and collect the specified mixed-load matrix with process-tree and GPU measurements.

The cause of the historical 480-second timeout is **UNKNOWN** because the command association was lost. The command must not be counted as passed or assigned to a test by inference.

## Appendix A — Exact repository inventory

Inspection time `2026-12-26T00:59:23.819631+05:30`. Git optional locks were disabled for inspection.
Staged binary patch matches snapshot: **True**. Unstaged binary patch matches snapshot: **True**. Candidate executable hash matches snapshot: **True**.
Snapshot untracked content mismatches `0`. Newly untracked paths since snapshot `2`. Missing paths `0`.
Full line-level patches are preserved at `C:\Users\jishu\AppData\Local\Temp\octavius-stabilization-baseline-uybtkuc5\staged.patch` and `C:\Users\jishu\AppData\Local\Temp\octavius-stabilization-baseline-uybtkuc5\unstaged.patch`. These are binary-capable Git patches. The snapshot is external to the repository.

### Staged changes

Count 0.

None.

### Unstaged changes

Count 80.

- `M  apps/desktop/src-tauri/Cargo.toml`
- `M  apps/desktop/src-tauri/src/app.rs`
- `M  apps/desktop/src-tauri/src/commands/audio.rs`
- `M  apps/desktop/src-tauri/src/commands/audio_lab.rs`
- `M  apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs`
- `M  apps/desktop/src-tauri/src/commands/clipping_import.rs`
- `M  apps/desktop/src-tauri/src/commands/dispatch.rs`
- `M  apps/desktop/src-tauri/src/commands/export.rs`
- `M  apps/desktop/src-tauri/src/commands/media.rs`
- `M  apps/desktop/src-tauri/src/commands/project.rs`
- `M  apps/desktop/src-tauri/src/commands/vcs.rs`
- `M  apps/desktop/src-tauri/src/models.rs`
- `M  apps/desktop/src-tauri/src/playback_clock.rs`
- `M  apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs`
- `M  apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs`
- `M  apps/desktop/src-tauri/src/preview_render/worker.rs`
- `M  apps/desktop/src-tauri/src/resource_governor.rs`
- `M  apps/desktop/src-tauri/src/resource_telemetry.rs`
- `M  apps/desktop/src-tauri/src/resource_telemetry_platform.rs`
- `M  apps/desktop/src-tauri/src/state/transport.rs`
- `M  apps/desktop/src-tauri/src/tests/audio_waveform_tests.rs`
- `M  apps/desktop/src-tauri/src/tests/transport_tests.rs`
- `M  apps/editor-ui/src/features/editor/bridge/native-audio-transport.ts`
- `M  apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts`
- `M  apps/editor-ui/src/features/editor/bridge/native-revision-mirror.ts`
- `M  apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts`
- `M  apps/editor-ui/src/features/editor/editor.tsx`
- `M  apps/editor-ui/src/features/editor/engine/effect-param-coalescer.ts`
- `M  apps/editor-ui/src/features/editor/engine/engine-provider.tsx`
- `M  apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx`
- `M  apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx`
- `M  apps/editor-ui/src/features/editor/panels/components/text-section.tsx`
- `M  apps/editor-ui/src/features/editor/panels/session-health-notice.tsx`
- `M  apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx`
- `M  apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx`
- `M  apps/editor-ui/src/features/editor/panels/video-scopes-panel/part_01.tsx`
- `M  apps/editor-ui/src/features/editor/player/native-audio-driver.ts`
- `M  apps/editor-ui/src/features/editor/store/use-keyframe-store.ts`
- `M  apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx`
- `M  apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts`
- `M  apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts`
- `M  apps/editor-ui/src/hooks/use-pointer-drag-types.ts`
- `M  apps/editor-ui/src/hooks/use-pointer-drag.ts`
- `M  apps/editor-ui/src/store/upload-store.ts`
- `M  apps/editor-ui/tests/effect-param-coalescer.test.ts`
- `M  apps/editor-ui/tests/native-audio-split-contract.test.ts`
- `M  apps/editor-ui/tests/native-gesture-batch.test.ts`
- `M  apps/editor-ui/tests/native-revision-mirror-contract.test.ts`
- `M  apps/editor-ui/tests/timeline-drag-session-contract.test.ts`
- `M  docs/70_ULTIMATE_STRESS_TEST/tools/launch_tauri.bat`
- `M  docs/performance-investigation/09_AUDIO_ENGINE_AUDIT.md`
- `M  rust/engine/crates/octavius-app/src/changed_slices.rs`
- `M  rust/engine/crates/octavius-app/src/dispatch.rs`
- `M  rust/engine/crates/octavius-app/src/dispatch_fenced.rs`
- `M  rust/engine/crates/octavius-playback/src/audio_session.rs`
- `M  rust/engine/crates/octavius-playback/src/engine.rs`
- `M  rust/engine/crates/octavius-playback/src/frame_cache.rs`
- `M  rust/engine/crates/octavius-playback/src/lib.rs`
- `M  rust/engine/crates/octavius-playback/src/pcm_ring.rs`
- `M  rust/export/crates/audio/src/analysis/mod.rs`
- `M  rust/export/crates/audio/src/lib.rs`
- `M  rust/export/crates/audio/tests/audio_mixer_test.rs`
- `M  rust/export/crates/decoder/src/audio_provider.rs`
- `M  rust/export/crates/decoder/src/gstreamer_provider.rs`
- `M  rust/export/crates/decoder/src/streaming/windows.rs`
- `M  rust/export/crates/decoder/src/video_provider.rs`
- `M  rust/export/crates/evaluation/src/clip_eval.rs`
- `M  rust/export/crates/evaluation/src/clip_eval/compositing.rs`
- `M  rust/export/crates/evaluation/src/interval_index.rs`
- `M  rust/export/crates/evaluation/src/lib.rs`
- `M  rust/export/crates/evaluation/src/text_renderer/font_store.rs`
- `M  rust/export/crates/evaluation/src/text_renderer/skia_paint.rs`
- `M  rust/export/crates/evaluation/src/types/compositing.rs`
- `M  rust/export/crates/evaluation/src/types/frame.rs`
- `M  rust/export/crates/gpu/src/executor/core.rs`
- `M  rust/export/crates/gpu/src/executor/media.rs`
- `M  rust/export/crates/gpu/src/readback_ring.rs`
- `M  rust/export/crates/protocol/src/resource_pressure.rs`
- `M  rust/export/crates/runtime/src/pipeline.rs`
- `M  rust/vendor/cpal/src/host/wasapi/stream.rs`

### Untracked paths by subsystem

All nonignored untracked paths at inspection, including this report. Directory grouping is for navigation.

#### Desktop shell (1)

- `apps/desktop/src-tauri/src/commands/waveform_store.rs`

#### Documentation and evidence (80)

- `docs/MDS_Documentation/Sessions/5pm_Session_1798155711737/Artifacts/samples.jsonl`
- `docs/OCTAVIUS_NATIVE_ENGINE_ASSESSMENT.md`
- `docs/architecture-reassessment-2026-12-25/01_CURRENT_ARCHITECTURE.md`
- `docs/architecture-reassessment-2026-12-25/02_DIAGRAM_RECONCILIATION.md`
- `docs/architecture-reassessment-2026-12-25/03_PROBLEM_REGISTER.md`
- `docs/architecture-reassessment-2026-12-25/04_TARGET_ARCHITECTURE.md`
- `docs/architecture-reassessment-2026-12-25/05_BEFORE_AFTER.md`
- `docs/architecture-reassessment-2026-12-25/06_MIGRATION_ROADMAP.md`
- `docs/architecture-reassessment-2026-12-25/07_QUALIFICATION.md`
- `docs/architecture-reassessment-2026-12-25/08_WORKFLOW_TRACES.md`
- `docs/architecture-reassessment-2026-12-25/README.md`
- `docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/out-0.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/out-1.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/out-2.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/source.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/source.wav`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/out-0.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/out-1.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/out-2.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/source.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/source.wav`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/out-0.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/out-1.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/out-2.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/source.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/source.wav`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/out-0.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/out-1.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/out-2.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/source.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/source.wav`
- `docs/architecture-replacement-audit/execution-03/tepa-a/part-c-720p/out-0.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/part-c-720p/source.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/part-c-720p/source.wav`
- `docs/architecture-replacement-audit/execution-03/tepa-a/smoke-640x360/out-0.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/smoke-640x360/source.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/smoke-640x360/source.wav`
- `docs/architecture-replacement-audit/execution-03/tepa-a/variance-720p/out-0.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/variance-720p/source.mp4`
- `docs/architecture-replacement-audit/execution-03/tepa-a/variance-720p/source.wav`
- `docs/implementation/architecture-v2.1-execution/BLOCKERS.md`
- `docs/implementation/architecture-v2.1-execution/CHANGED_FILES.md`
- `docs/implementation/architecture-v2.1-execution/CHANGELOG.md`
- `docs/implementation/architecture-v2.1-execution/IMPLEMENTATION_STATUS.md`
- `docs/implementation/architecture-v2.1-execution/QUALIFICATION.md`
- `docs/implementation/architecture-v2.1-execution/STABILIZATION_AGENT_DIRECTIVE.md`
- `docs/implementation/architecture-v2.1-execution/TEST_EXECUTION_LOG.md`
- `docs/implementation/architecture-v2.1-execution/VERIFICATION_SUMMARY.md`
- `docs/implementation/architecture-v2.1-execution/phase1-stream-metrics.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase1-waveform-integration-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase2-device-clock-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase2-device-clock-integration.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase2-device-filter.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase3-gesture-reconciliation.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-random.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase4-membership-recheck.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase5-expanded-dependencies.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase7-warm-build.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase7-warm-test.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase8-export-cancel.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-app-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-app-membership-final.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-panel-types.resources.jsonl`
- `docs/implementation/architecture-v2.1-execution/phase9-types-final.resources.jsonl`
- `docs/performance-investigation/19_AUDIO_ARCHITECTURE_FORENSIC_AUDIT.md`
- `docs/performance-investigation/19_REMEDIATION_STATUS.md`
- `docs/performance-investigation/19_RUNTIME_VERIFICATION_WORKFLOW.md`
- `docs/performance-investigation/19_STAGE0_AUDIO_CAPTURE.md`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/12_CINEMATIC_PRODUCTION/OFS-20261223-AUDIO-MIX-10S-01-mix.wav`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/12_CINEMATIC_PRODUCTION/OFS-20261223-AUDIO-MIX-60S-02-mix.wav`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/audio_48k_stereo_10s.wav`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_1080p60_shortgop_5s.mp4`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_720p30_300s.mp4`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_720p30_intra_5s.mp4`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_720p30_longgop_10s.mp4`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/ramp10_ffv1.mkv`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/ramp10_hevc.mkv`
- `docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/ramp8_ffv1.mkv`
- `docs/performance-investigation/tools/mds_cdp_control.mjs`

#### Editor UI (945)

- `apps/editor-ui/.next.cold-build-audit/BUILD_ID`
- `apps/editor-ui/.next.cold-build-audit/app-path-routes-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/cache/.previewinfo`
- `apps/editor-ui/.next.cold-build-audit/cache/.rscinfo`
- `apps/editor-ui/.next.cold-build-audit/diagnostics/build-diagnostics.json`
- `apps/editor-ui/.next.cold-build-audit/diagnostics/framework.json`
- `apps/editor-ui/.next.cold-build-audit/diagnostics/route-bundle-stats.json`
- `apps/editor-ui/.next.cold-build-audit/export-marker.json`
- `apps/editor-ui/.next.cold-build-audit/fallback-build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/images-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/next-minimal-server.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/next-server.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/package.json`
- `apps/editor-ui/.next.cold-build-audit/prerender-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/required-server-files.js`
- `apps/editor-ui/.next.cold-build-audit/required-server-files.json`
- `apps/editor-ui/.next.cold-build-audit/routes-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.html`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.meta`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/__PAGE__.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_full.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_head.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_index.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_tree.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/next-font-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/react-loadable-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/server-reference-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page_client-reference-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.html`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.meta`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_full.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_head.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_index.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_not-found.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_not-found/__PAGE__.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_tree.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/next-font-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/react-loadable-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/server-reference-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page_client-reference-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.html`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.meta`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_full.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_head.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_index.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_tree.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/edit.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/edit/__PAGE__.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/next-font-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/react-loadable-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/server-reference-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page_client-reference-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page/next-font-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page/react-loadable-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page/server-reference-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/edit/page_client-reference-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.html`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.meta`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_full.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_head.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_index.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_tree.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.segments/export.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/export.segments/export/__PAGE__.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page/next-font-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page/react-loadable-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page/server-reference-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/export/page_client-reference-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/icon.png.body`
- `apps/editor-ui/.next.cold-build-audit/server/app/icon.png.meta`
- `apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.html`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.meta`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.segments/__PAGE__.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_full.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_head.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_index.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_tree.segment.rsc`
- `apps/editor-ui/.next.cold-build-audit/server/app/page.js`
- `apps/editor-ui/.next.cold-build-audit/server/app/page.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/app/page.js.nft.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/page/app-paths-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/page/build-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/page/next-font-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/page/react-loadable-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/page/server-reference-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/app/page_client-reference-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/[externals]_next_dist_0iuj5m_._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/[externals]_next_dist_0iuj5m_._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/[root-of-the-server]__20siq8-._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/[root-of-the-server]__20siq8-._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/[turbopack]_runtime.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/[turbopack]_runtime.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/apps_editor-ui__next-internal_server_app_icon_png_route_actions_1m0j9fg.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/apps_editor-ui__next-internal_server_app_icon_png_route_actions_1m0j9fg.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0-87azu._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0-87azu._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0_ywog_._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0_ywog_._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_0twmp-n._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_0twmp-n._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_0k_fmus._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_0k_fmus._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_forbidden_1kq4xk2.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_forbidden_1kq4xk2.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_global-error_1598ilt.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_global-error_1598ilt.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_unauthorized_0etvk0y.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_unauthorized_0etvk0y.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0-d8h7e.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0-d8h7e.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_09sadqb.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_09sadqb.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0ahpql3.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0ahpql3.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0oqr1n9.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0oqr1n9.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1bpwk-d.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1bpwk-d.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1oc4cpz.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1oc4cpz.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0-abz2h._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0-abz2h._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__05-58-r._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__05-58-r._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0_j3_2r._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0_j3_2r._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0krc5uu._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0krc5uu._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0uc_zox._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0uc_zox._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0xq_nbd._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0xq_nbd._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0zodqqx._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0zodqqx._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__111bg0j._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__111bg0j._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__13alwya._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__13alwya._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1hxfjm4._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1hxfjm4._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1pfz-89._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1pfz-89._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[turbopack]_runtime.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[turbopack]_runtime.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_0ltr-ys._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_0ltr-ys._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1mn69h8._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1mn69h8._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1zx5r1s._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1zx5r1s._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__global-error_page_actions_0pd7fm7.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__global-error_page_actions_0pd7fm7.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__not-found_page_actions_01idgp_.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__not-found_page_actions_01idgp_.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_[___id]_page_actions_0w837rj.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_[___id]_page_actions_0w837rj.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_page_actions_1ujt0ft.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_page_actions_1ujt0ft.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_export_page_actions_0rf1c9k.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_export_page_actions_0rf1c9k.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_page_actions_1wwpvbn.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_page_actions_1wwpvbn.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_app_export_page_tsx_02qoduq._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_app_export_page_tsx_02qoduq._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_diagnostics_ts_0ilkjuc._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_diagnostics_ts_0ilkjuc._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_132-8im._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_132-8im._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_1owwapd._.js`
- `apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_1owwapd._.js.map`
- `apps/editor-ui/.next.cold-build-audit/server/functions-config-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/interception-route-rewrite-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/middleware-build-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/middleware-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/next-font-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/next-font-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/pages-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/server/pages/404.html`
- `apps/editor-ui/.next.cold-build-audit/server/pages/500.html`
- `apps/editor-ui/.next.cold-build-audit/server/prefetch-hints.json`
- `apps/editor-ui/.next.cold-build-audit/server/server-reference-manifest.js`
- `apps/editor-ui/.next.cold-build-audit/server/server-reference-manifest.json`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0-0ms0xswktcz.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0-_nuzr7co1kn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/00a2psdoj5i2g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/00agcd--k4_20.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/01bfrykvontu2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/01v9aqvdwawvm.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/02g04896brrml.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/031o9qbnsi7qe.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/03el7kcx3_esv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/04jboaykiwcpx.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/04wrwvdjbsh6x.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/069a67surbs5_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/06p-soesk8ibz.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/07bfzl6k0rsvr.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/082i5koq5dca3.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/08sby4oyydn59.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0920auram8t19.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0bdn3gwsxvonq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0bik76m3tkm7r.css`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0byjb28ck237k.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0cz1d0mv5g_q7.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0d0x1jc3re2y2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0d0xe5elhg404.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0d5hwpe-srvvu.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0d69r0qzv-w6l.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0dew57bickox1.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0e62x55mkv0sf.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0e7qdf10y-2cc.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0ebwjbhgvz3e2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0ekc6wsxeuv53.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0erxnft7-r4pu.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0f7k7hz8zuums.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0f9jx8rvs-fvk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0fyw7cl67ipvb.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0gg0ey0-ls1cv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0gmxqyl7-5wji.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0go1wk-l100v1.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0h5hmf8e1f597.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0h_hi682zbd4r.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0hczy87rdf4g6.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0hjg4wb_8o_c1.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0hpjnhi9xe6b5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0kg9jgmxl14n-.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0kgndy4dumh__.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0kiiup-ks7_74.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0klpt0apaaffp.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0kp_tnsd00768.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0kz8dteb9sbpz.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0lj1g38qs77qc.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0lmf9_y2azyt4.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0m1ekjpqza2lk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0m65lhf-fayet.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0mqd2pqxilwse.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0nioz3qeh6ax4.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0p4of1mj9d5vi.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0plrbj9j864f_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0pthp2nn-xoix.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0qhvysxar720b.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0qumea0o3rup3.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0qyqpta-1mq7s.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0r_nny90zunbb.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0rj_8pmw8_pjm.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0s5-9sh_ys_9q.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0si3demjcalam.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0srbnuxxec0pz.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0srs-9aire89k.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0sswqa-bsbtal.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0stmb5s8g414p.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0tbh-dk4q64w6.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0ui04jily3s29.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0v0zpqpie8bjk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0v9ub4r7mtd1q.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0vbgwnhfq8g_v.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0vvg6-qj71oe0.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0w8bavhqb7u5_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0wetj9aig8omg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0x-x-5brv5r7j.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0xejuctj5cxmo.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0xnjcy6vy8rmf.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0y95af5_p39z5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0ye2xr049ujmx.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0zuvp8b-we9pv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/0zwtx3fxinnkj.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1-2a9posluqe-.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1-36750-_0q7i.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/10rkk8arz9mi5.css`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/111gqcos7gepc.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/136tdnpjq76av.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/13yre6bkf19uq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/14fiyv-3h19ib.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/14kza7ff1fzjd.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/152n49zg-6k1g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/159xaakrk_5l6.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/15qw26bb7_p7a.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/17eoit4ux9tfu.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/17rrx3bjgfui-.css`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/18-a6s6k3qjji.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/185fnm6lec2tw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/18hqzk460pe4e.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1989g1_42ls4i.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/19h4o2ct448cv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/19jhqe2og__5z.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/19s_mzb6odtug.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1_1q9frqlvf5m.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1_5dtnzbn-aaj.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1_xwxqfrxdvnm.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1ar3_33ktenft.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1b2icsvxsjdd1.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1bw_z7fzxuik4.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1cd_-w4vvl1tt.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1d5y7t0pptj9y.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1d8pnpfg5qtl6.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1dcubakwv7cg8.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1e4efourpf3jl.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1egw5kw0j2znc.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1er4x31w9_ph5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1fdqx6yupo8yb.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1flrdy41ieufn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1fnbkzorur47u.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1h282jadu5x10.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1hkrqsxdj48qh.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1hyvggeqbyld2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1ke4bunfme9wr.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1khz5vaeowymk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1kv5gj_yuy1g9.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1l9hkhchduwmg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1lkbz78q2ca17.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1mq536_cyy5ue.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1mx20712vspw2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1nrvoi4asplo2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1owm9zl-qkr8_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1puget04p5edr.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1pv9z9upzip86.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1q0a7kiw-91ge.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1q9nzkp-v1d-d.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1qaw_s0hewy81.css`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1qmt26ezajm8w.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1qmyomcvd5cw1.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1r96ehf_29mx2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1rjadfnyngee_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1rof_-lklph9q.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1squ504-3_w7s.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1t6gx7cb_e--g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1tmxv1xa8haxr.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1tu6ugli5y8q5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1u2z75_4gddf5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1v11r7wcbl7g-.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1vf3u9ne0a226.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1virb1y4fma9r.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1vy99po2w6mkc.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1wjg2jb487w7c.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1x6cnc0tmlklg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1y_xag438bmyp.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1yfv2k99i4d6g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1yghcocx5jw2k.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1ysx4uk2b861m.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1z4l8a1xbkqbu.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1zcc4y35d9ukk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/1ze_6fs2mn8ym.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/20gdzyiode3wu.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/20hm6toc5yns3.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/210snpdxp3004.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/21xn7lxnrwr5p.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/21xtfhpuubpvg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/22y18hwip758w.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/23nnbbtwpj9dl.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/252vvdfsvn_z5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/257hm6uhiqfto.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/25d7gqiruc8cw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/25n5ho7gsvyu8.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/25som2tk_-n7g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2732r5nus93aw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/274k45kf14kgw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/276l6m7m-t7wq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/27jfxvp55hzsv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/28-nugevqjnfr.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/28apaomatpknk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/29chj3r2e5bmv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/29rqb29d5nxcs.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2_i-bj2ot8wfr.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2_znpqs74di-0.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2a-4udrt21zh1.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2bfo6n0cpz0os.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2bllif0cxg1k1.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2c06y64r0zp63.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2d50yo_5le3tm.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2d9n7_o1vfih-.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2dp-ggp2f33_l.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2fidyf2bz67hl.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2ft2g2py7c7j4.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2g7bkejwff0mb.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2gup8tk8gi7ml.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2h-shzwlw_eyp.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2hcx06kqqa30s.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2hh5abgcn-u2s.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2hi6hupzfej9w.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2hjdekhim8b3p.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2iqmm-j0t5nig.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2ivv4g0xjer5l.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2j4n9rfd2t33m.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2j5zbi4zpc2id.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2j9dsqzbm_fsv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2jf3tcs9ovhm3.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2jp1f0cfr3pf2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2jqivjkbbxl8v.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2jzm-7uuao1--.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2ketv9jfhcu86.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2l2wo8tjqfxat.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2l52k8cl102ti.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2lh-eq0quw2pu.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2lopl743zr3r2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2mcawchzx25wb.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2nfp832pa6hiq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2nyaz3o1cb448.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2oj0-72-t_s7o.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2p06cv_0oz7iu.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2p8jyfj506b0j.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2pl6ww1s_i8vk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2q_wqjnw85__-.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2r8u5es33selg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2r_7qtnfywc8o.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2ro3yn-_occa9.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2s256v1yfosgw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2sh812077t2pg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2sj57iibzoux7.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2sky_df93_5w2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2sn9tfy903p4b.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2tk1a9fg4a-wi.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2toerwrny7uol.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2uofj8o1rtpuk.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2v1kpt1inv5l9.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2v7nzu-x6j531.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2vu00uoh0vhqc.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2w54k9ho5996_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2wxunswkza6qo.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2yw05uamy1-du.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2z3sh82dl8glu.js.map`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2z6g4mfim56nn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2zbznfqoba09a.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2zhez-rmqv887.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/2zmup3i0jo7fz.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3-13cctviby18.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3-7crrr6q0khw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3-hjsjnxxevfg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/30ixp7ryqp-3s.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/30mfluvgndcmn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/31zlsx-mh1pk9.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3254xnc8qhi-g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/32uh6lev69-7a.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/33-xs3ffr4ddn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/334b8_d_dwr5q.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/34-lcxpwqw93m.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/34cvzimoexlde.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/35m0jrblcms9q.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/35ssan6exz_3g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/36fkd5nnph_eq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/36iktp38j2tix.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/36qtq681igsgs.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/375oye5urfqrm.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/37ey4sy8otdtt.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/38lvf-w9v-8yt.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/38pjmd-88j17w.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/392nbmqt37k-t.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/39d1bcomo3has.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/39qjh51-o0c9l.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3_abwjoidkxo2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3_n7y61p90968.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3adwsubof-ec9.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3amxdpzmw0ewq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3b1o1xjzf58sh.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3b9pt7zvk21pp.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3btarhpdqwv_h.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3d6_mzmwe6son.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3f05aflv8z-7-.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3gf35ywnyver9.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3gfbsfrqcq_j9.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3gidvecu7u73g.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3h453f16i09sq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3j-x8n7e-ns04.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3j_kzk5-i_b8_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3jt4_t9beiece.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3jv_83molv1w2.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3kp88ax9kny2j.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3kza3w0u84ibt.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3l3ct67i3h4mw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3ldcjsqnq5evn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3llcs7xn0c20x.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3mdj4eyuqip35.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3mn-abc3eorfa.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3mpzm6371053f.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3na62nfyssfbw.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3nbnc_g761qtn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3nz7n5ucf5snq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3ohf48p1ji4xg.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3p6v-3rcmlcip.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3qd0lfb2ienyz.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3qzx1fknwo3wl.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3r86sc46aagyq.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3snovh3n1f-ah.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3swzps12d-5oy.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3tjb-a41be1cv.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3trxnxu4l6-ln.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3u6pd-wducu4p.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3vfdt03bwpp5a.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3vihs709s80us.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3vlvigsjqcdh5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3w0es9__9nfzb.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3w4tiokbg06n7.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3y7nf3bwtxut5.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/3zvcddhxio9wz.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/40-dkr2v49se3.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/407fei3dzdup_.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/40c1atbnz52ud.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/40ca3ajm4ne80.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/40j_td35noct-.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/40z2xtyk9sjmn.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/41-uyf4w8p_s8.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/419syv9wcsia3.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/41bmqlaa1pmi0.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/41ep7ncqn4ddh.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/41wgqqw8wa62d.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/42334as8dzu59.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/44806smzvdgjc.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/44s5a6f42lk8o.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/turbopack-1k59hefwbua1e.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/turbopack-21ue20ijgyv64.js`
- `apps/editor-ui/.next.cold-build-audit/static/chunks/turbopack-worker-2gqdcwp7k90ea.js`
- `apps/editor-ui/.next.cold-build-audit/static/ib9nlnZL031LWFqvbBLOy/_buildManifest.js`
- `apps/editor-ui/.next.cold-build-audit/static/ib9nlnZL031LWFqvbBLOy/_clientMiddlewareManifest.js`
- `apps/editor-ui/.next.cold-build-audit/static/ib9nlnZL031LWFqvbBLOy/_ssgManifest.js`
- `apps/editor-ui/.next.cold-build-audit/static/media/1bffadaabf893a1e-s.3fktc8x8zr9e8.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/2bbe8d2671613f1f-s.40nt-n84502dc.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/2c55a0e60120577a-s.374pt361uf0i1.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/4fa387ec64143e14-s.2tuy5pz7dlieh.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/5476f68d60460930-s.0l8w208wxq0b6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/5ce348bf30bf5439-s.31988l_ccedte.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/6306c77e7c8268e4-s.2dbetqa9o8jxf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/797e433ab948586e-s.p.0r6juujl39pe6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/7d817b4c03b0c5f1-s.1uyisp29ctx0d.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/83afe278b6a6bb3c-s.p.27fa3ydrbgk29.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/9c72aa0f40e4eef8-s.40cuxcnm0oaf2.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/ad66f9afd8947f86-s.32x6y39z_3rlw.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/anek-bangla-bengali-wght-normal.1qhttg1m_baex.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/anek-bangla-latin-ext-wght-normal.3i1qlz49-o8tb.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/anek-bangla-latin-wght-normal.23wgwz-v5o1km.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-400-normal.2a1s7hed12h_4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-400-normal.2akgy_ujbqx8_.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-ext-400-normal.117w6x8apt-q4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-ext-400-normal.1qjavg414ib1u.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/bangers-vietnamese-400-normal.0ydlhtrs56m1v.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/bangers-vietnamese-400-normal.3ic2mxw_yxsiu.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/bbc41e54d2fcbd21-s.1rgnod-3esatf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-400-normal.2cmc76j2knfd_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-400-normal.366o6889yliib.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-ext-400-normal.13ygg3_i4iws_.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-ext-400-normal.1qm60_xdo907k.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-400-normal.04p2b1377vle2.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-400-normal.2vfkyx_ufxehh.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-700-normal.1fa8ivsk7jg7u.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-700-normal.3ox17telc49nw.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-400-normal.0iceskwztskd2.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-400-normal.368id_i9pi269.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-700-normal.01jrdi3u_l767.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-700-normal.3e0pryymw5k5y.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-400-normal.058ck91smx8lk.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-400-normal.3r_2tlsk65eum.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-700-normal.05jlb5hscku72.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-700-normal.0r62mwb8etlhp.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-400-normal.2phajxqihfssk.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-400-normal.3huf8t1qmhq8o.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-700-normal.20roc3v3t_opq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-700-normal.2xkeu7jqe_l5j.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-400-normal.1j66mrznmjy8v.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-400-normal.3inys_a6icas8.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-600-normal.1zkzb5qdusjzm.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-600-normal.2fmgmbkm8z7r7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-700-normal.2ubedi6y8ncwh.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-700-normal.3uyk_n-6xa-3k.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-400-normal.13-qxyt2ndsce.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-400-normal.2cm1lmmxgyuzi.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-600-normal.17rt44mbdjop9.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-600-normal.2s_8-y3ia5w_g.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-700-normal.0lsjtbf3ea4im.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-700-normal.3dvvxx0dk7dkz.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-400-normal.1fm7t8dmldrtt.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-400-normal.38f0-_0_stt74.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-600-normal.0ya_yl54k7n41.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-600-normal.2k7r9iymu8ux8.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-700-normal.0ehq3873lu_8h.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-700-normal.1-5xu_6todx-o.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-400-normal.3e1hzg9uz-984.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-400-normal.3l9zym-e3q4nf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-600-normal.17ydyk694bdhw.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-600-normal.3xa3r62iod_40.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-700-normal.1atdc8eh-vcv3.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-700-normal.3zn7gp99h80d6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-400-normal.2nfyw9kszoq2g.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-400-normal.3jk2oynaxz96y.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-600-normal.0zks6pg0392kd.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-600-normal.2qj53-v7i4ih5.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-700-normal.1t499zri-ajec.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-700-normal.3-wx8s8fdmu8e.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-400-normal.00j-u3_4nefv7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-400-normal.04ut155c_0ygm.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-700-normal.23rzxyq__ds_4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-700-normal.3bfdrn-qpvdqt.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-400-normal.0af5e1ds6jel3.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-400-normal.227ctyvfxxw6d.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-700-normal.2clv94l3v4d3y.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-700-normal.2tv-fchtcpj--.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-400-normal.0j80f-og7a8bv.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-400-normal.2l3h51b774cpw.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-700-normal.16jaayni9wzd-.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-700-normal.3r0mxe094kjyd.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dm-sans-latin-ext-wght-normal.0hiocdn10l05a.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/dm-sans-latin-wght-normal.0tm8u-h63rec8.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-400-normal.3hpg-8-i0_7bh.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-400-normal.3p-4fft8y4ne4.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-600-normal.1d7tkf5zsq1q2.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-600-normal.3be88ba8ov1h9.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-400-normal.1udv00yu_q9lg.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-400-normal.3o174edr_29j4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-600-normal.2c9joz2zdxsax.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-600-normal.2n0hbt579u4dq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-400-normal.12gh_gtugyahw.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-400-normal.21boiyw7hfouf.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-600-normal.1vq6ocvr57cpk.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-600-normal.2wzoasplqh-1m.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-400-normal.0uqonoyu0l63v.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-400-normal.42enyq82atj1s.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-600-normal.14mxnlk1qt207.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-600-normal.21isa_vezzl87.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-400-normal.1ze2dss3phfym.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-400-normal.2oexgdqe2k8tz.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-600-normal.380y9kjzobf7l.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-600-normal.3v-jid9olj94i.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-400-normal.12x1gduvj9qad.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-400-normal.3h4x_9wldil76.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-600-normal.0v-e3h7i6x6y0.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-600-normal.0zetrp516je5n.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-400-normal.2i3odeo153e--.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-400-normal.3z8_bpm14xquk.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-600-normal.3086p4zgr5uzb.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-600-normal.3fjzom7hv8dp3.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-400-normal.2t-5urx-uliyl.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-400-normal.3kza-gh19kva7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-ext-400-normal.3ck5-xpyz-bqq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-ext-400-normal.3nyrbfxv7m586.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-greek-ext-400-normal.16db7z_qeb9vm.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-greek-ext-400-normal.19kojqyk5mtzk.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-400-normal.3nz511_qzx7bj.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-400-normal.3sgi49med5vai.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-ext-400-normal.2o-lmz_li7gzd.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-ext-400-normal.3wj082otg2fyg.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-vietnamese-400-normal.1c1id-dg-a5eo.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-vietnamese-400-normal.3oyo3yforrt6a.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/icon.3c33w1jt699te.png`
- `apps/editor-ui/.next.cold-build-audit/static/media/inter-cyrillic-ext-wght-normal.20g3-bbbhdq0_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/inter-cyrillic-wght-normal.2cxlyxah-fd35.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/inter-greek-ext-wght-normal.0mkxydxl0e43d.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/inter-greek-wght-normal.1rx9vjatjkdar.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/inter-latin-ext-wght-normal.3gdi_th3seg1n.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/inter-latin-wght-normal.0gsaq8ukbf34m.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/inter-vietnamese-wght-normal.2kcj5i_8uff48.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-cyrillic-ext-wght-normal.1ladf10s224e1.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-cyrillic-wght-normal.0x7cg5h5x34js.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-greek-wght-normal.1k07jbkicvzf3.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-latin-ext-wght-normal.3rxtet6g9i1k3.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-latin-wght-normal.2rmhnsrc80fag.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-vietnamese-wght-normal.0a13tgqsi9z78.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jost-cyrillic-wght-normal.0q-st8qq75k6v.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jost-latin-ext-wght-normal.3hwlhy-7zi3w2.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/jost-latin-wght-normal.2_4ymh7gr-8lu.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-400-normal.1auyvic40g0h2.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-400-normal.1u9d3hhjcqy44.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-700-normal.066296j0mdg9u.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-700-normal.1dei8wbf0seoq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-400-normal.0c2u9btsv1byy.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-400-normal.1-9e4vl8a8-if.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-700-normal.2iuhv1zyq6zeb.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-700-normal.41yr755lkswx3.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-400-normal.0-ppf4drhx8la.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-400-normal.2tuah9gsb36-i.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-700-normal.1anzhv-4dr2sa.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-700-normal.1zkm6x8i5obgk.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-400-normal.06xm0acgp3nvl.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-400-normal.379-vtpl7qgg-.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-700-normal.333d3z2fu_wmp.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-700-normal.3q8ipc2b_3lty.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-400-normal.3bwqxuvpybzko.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-400-normal.44-ypts28fi-j.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-700-normal.2qrlwv60u10a4.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-700-normal.3qg-baw7e5--u.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-400-normal.1-4ct5qbhf4z7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-400-normal.13b_ftw9bw7xn.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-ext-400-normal.2p0jnq8fhnyg6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-ext-400-normal.2u9jyfbrx1585.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-400-normal.2cu6uy4mrurem.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-400-normal.3o-rzwsc5buca.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-ext-400-normal.07i42s7y_c0vi.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-ext-400-normal.2vl5-ch-mx4-1.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-vietnamese-400-normal.0p64rrnx-iipv.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/lobster-vietnamese-400-normal.1go8d8eg_adgo.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-400-normal.22hvy4ngl06j5.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-400-normal.2o1ovqic9mkua.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-ext-400-normal.13pg_2y-aa3gw.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-ext-400-normal.272v8ai0oc3aj.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/manrope-cyrillic-ext-wght-normal.1dtltwig2y3wh.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/manrope-cyrillic-wght-normal.1hmx3sz6swr8m.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/manrope-greek-wght-normal.37b2k1x9f-55d.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/manrope-latin-ext-wght-normal.0-hru0xfwhnbp.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/manrope-latin-wght-normal.1p_a2k8qd5zhp.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/manrope-vietnamese-wght-normal.3xvzy9_grgcx4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-400-normal.1cd4mtzhyp-g4.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-400-normal.2vcx07kpo63_y.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-700-normal.37xx9fp589ls1.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-700-normal.43j0ybps8q_l7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-400-normal.0mwnw2eknexjc.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-400-normal.3rw8ourc0l8rq.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-700-normal.0en8ggkw2_ko8.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-700-normal.10cy-0ziocsr_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-400-normal.15i_apm7eo5q0.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-400-normal.29_1cypd4-_1g.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-700-normal.1_6dc2uj3h-ao.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-700-normal.2i4ve5-s38qas.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-400-normal.0bq-v3zp3u6w-.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-400-normal.3q985d6h018q6.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-700-normal.07r6_54-o-qb3.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-700-normal.2l9_iklmmt9v1.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-400-normal.26csx_srxwcdv.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-400-normal.36ohs5bviavpj.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-700-normal.0o5wggltbi3qw.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-700-normal.0z1_cq3er2rou.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/montserrat-cyrillic-ext-wght-normal.31kzpg2b0a5rp.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/montserrat-cyrillic-wght-normal.34sqywawp5ooo.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/montserrat-latin-ext-wght-normal.0qrnuj2_50brc.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/montserrat-latin-wght-normal.0s216eisv2o7-.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/montserrat-vietnamese-wght-normal.3-nce-jb_9bxk.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-400-normal.33g-_b0h_3fql.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-400-normal.3pa3x4ggliuha.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-700-normal.0_dm2kchmpv0g.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-700-normal.0h-vtmeqmkcd5.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-400-normal.2w9_h5074rn2l.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-400-normal.437vy_zxyx1tq.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-700-normal.07kro3hclbw_q.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-700-normal.317ayjhhk-n3f.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-400-normal.2obqsa4kv314j.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-400-normal.3jwrp19zusu2-.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-700-normal.0p_gmk05koavs.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-700-normal.37b6-q5pkrnk7.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-400-normal.2xqq0_4u1iee9.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-400-normal.33mld4ujprgfn.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-600-normal.04qbk902l428p.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-600-normal.0fkysucbnyalt.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-700-normal.21l9819n87tz5.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-700-normal.2nesg71bhpi6_.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-400-normal.1i6zdaa700em1.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-400-normal.3irlv02bsrure.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-600-normal.2no-q5dbt0s8u.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-600-normal.3lv0basytg0t4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-700-normal.1l8o0t_ozib-q.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-700-normal.3po0x89pdz_3l.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-400-normal.0glj47g98k-3p.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-400-normal.2axrm3niuufvy.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-600-normal.0h-c9bf4-ezfq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-600-normal.1a40513b5yil5.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-700-normal.071jv-ngpmj-3.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-700-normal.3lz4bdh9-kea_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-400-normal.1vynidhnjriyy.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-400-normal.2zxw1930j2lx4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-600-normal.1d8d6bwjo887w.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-600-normal.2_zj4e1kp-kcs.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-700-normal.18b449nd-vdu6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-700-normal.2frur6id5o_-n.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-400-normal.1e8x0qftjf_hl.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-400-normal.39_-3f2mo9-up.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-600-normal.034qbhmix8ydp.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-600-normal.1jfee_x13l5qm.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-700-normal.0sx7hjdolf88g.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-700-normal.0ujmw4iz2y3n4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-400-normal.331jqme-8yluc.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-400-normal.34xmh-n4wgyp6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-600-normal.2lsxlfoxurs3n.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-600-normal.34baavpivw_qg.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-700-normal.1uxvf9mj3xor1.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-700-normal.3ljhf88d9rj6y.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-400-normal.0arxegv-90tg6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-400-normal.3gvg114s0iw_6.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-600-normal.1jx48i2d13d1b.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-600-normal.23w0e2qf7ti4d.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-700-normal.04r92qrn0d8j_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-700-normal.1ut0xxaouhvi2.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-400-normal.0dfkb1k6z3zim.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-400-normal.0mufra3xtozri.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-600-normal.0j5ilyimq8zc8.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-600-normal.3_g44v34ud0mj.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-700-normal.1qepln3rvq5w_.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-700-normal.3j-nv4x68r66w.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-400-normal.0ksxhl1-1fxwu.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-400-normal.34xb4v3c5atvz.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-600-normal.1-2qplkmj6gh8.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-600-normal.1mgzcocbtxeqt.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-700-normal.0xo47gvndkyvq.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-700-normal.2akq-syy9akly.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-400-normal.1xfx23c07hkgq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-400-normal.42w7s1ctjtmet.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-600-normal.0j1c63lucj2yf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-600-normal.30trm4behnia8.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-700-normal.0dpaxhvp56d6s.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-700-normal.209d28spbz1q6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/oswald-cyrillic-ext-wght-normal.27d5fqdwirrc7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/oswald-cyrillic-wght-normal.0hrvobmxxmrlj.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/oswald-latin-ext-wght-normal.2n73w3fm9s7u8.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/oswald-latin-wght-normal.01c2-di5e_1xz.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/oswald-vietnamese-wght-normal.3nj0pa0cpiiwd.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/outfit-latin-ext-wght-normal.3tnx94v3g9ied.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/outfit-latin-wght-normal.3l9rzm26h_u0r.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-400-normal.0582-rdfsb6t5.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-400-normal.3jza_b43k_k3m.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-ext-400-normal.1z4d_logag_a-.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-ext-400-normal.26xqeuueow433.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-400-normal.0wjlr_z8cki_v.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-400-normal.14y50tihzqebd.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-ext-400-normal.1g5y56w5-qble.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-ext-400-normal.2wn_0jzan17d7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-vietnamese-400-normal.203mi494-jzos.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/pacifico-vietnamese-400-normal.3ht0iew7zl-oi.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-cyrillic-wght-normal.2k45saqu94y7o.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-latin-ext-wght-normal.35b9e1hr6h5k1.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-latin-wght-normal.1izqcz-wkfvza.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-vietnamese-wght-normal.1uspqum1g73ck.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-400-normal.00hnp78sc5kb3.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-400-normal.1zudn0idao2xf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-500-normal.24jkpbk8cc_p_.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-500-normal.3lk4qg1ffz9fs.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-600-normal.1gdysnd3hwybd.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-600-normal.21r_bxb3vzlmx.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-700-normal.0b_a_2_q6uss_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-700-normal.3cojj70chwa-9.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-400-normal.26axoheojcvao.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-400-normal.3ljb2hz1-w8db.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-500-normal.01tiwsu2c6vk3.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-500-normal.2oe8cx0p3dt__.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-600-normal.112z-3ilvt19k.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-600-normal.14nztc_w4mkh_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-700-normal.2_x1nd8dnflsk.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-700-normal.3raw8inii9jva.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-400-normal.3cid9bjc4mem4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-400-normal.3qnto_os8e_o_.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-500-normal.1bd884zhjda8t.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-500-normal.2bhmv-ax4l2ym.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-600-normal.0yfcb6wtd1b1y.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-600-normal.3akwhu8439i8g.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-700-normal.1x6ewect_y6lb.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-700-normal.2ytdket2kj8xv.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-400-normal.22_rcy8kzb80r.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-400-normal.3lh88y2ul26no.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-500-normal.03vgs_9u90ybh.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-500-normal.1_nnrihbvuqu6.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-700-normal.12mdecfqx_cch.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-700-normal.2u0235bnw72ex.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-400-normal.2b_t_gng0uazr.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-400-normal.2fpt8mvzrrlj3.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-500-normal.2-7vmy9pf6-cm.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-500-normal.2k6uelhkw2pqg.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-700-normal.0-vtri8lzaaz-.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-700-normal.3axk300e_b8cn.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-400-normal.1yxjqivlqt6dh.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-400-normal.34ssg49-ia-1e.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-500-normal.2e_g0q9f_ckaa.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-500-normal.2n445yg1f7o73.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-700-normal.1ac3dosyjiczf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-700-normal.28q-cuohysapm.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-400-normal.0v5to2hh589f5.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-400-normal.0wl6hrck7nqdx.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-500-normal.0bne002wwukcq.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-500-normal.2ba7hju77sa25.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-700-normal.0agh_an354u3s.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-700-normal.1c-_xd8tnb9tq.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-400-normal.3748bjrmw_ck7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-400-normal.3jabhztqv7kn0.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-500-normal.02dq5aaovc5rh.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-500-normal.43162ka3da5dh.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-700-normal.25zm6111a02b_.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-700-normal.2atvad8fcocya.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-400-normal.1e7ss92pq4-d9.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-400-normal.37_vrwx_7lfmf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-500-normal.2z62v66tmcnyq.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-500-normal.407pgiuyayl77.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-700-normal.14nm1q636sw29.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-700-normal.26jf9n7wltccx.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-400-normal.34n7o2-tawz94.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-400-normal.3kt52j7_-7z83.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-500-normal.19jqerp-9fz7-.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-500-normal.3b8zqsq7ah6nh.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-700-normal.06hzp4cfxz0rf.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-700-normal.3jzi-87kixbce.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-400-normal.0e_mk9a9zcw9r.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-400-normal.2d_024w8rgmvq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-500-normal.0k_5kp5u-71be.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-500-normal.3ufgy23syykw_.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-700-normal.1vxd7aewf-ejz.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-700-normal.3kafyqzxgmcu2.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-400-normal.0el3w1f323_ft.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-400-normal.3yjogq51r79bs.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-500-normal.1dukhg-6a9_ds.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-500-normal.1ebuu7in76si4.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-700-normal.15rw8no6bdg-7.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-700-normal.2dskjprrc59sq.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/rotoscope.worker.0-hmitkq55t37.ts`
- `apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-400-normal.1rqqvv-tpuy10.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-400-normal.2sq_ap69xq50f.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-ext-400-normal.06wtbre84qwrx.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-ext-400-normal.1-w4l54-r-_iw.woff2`
- `apps/editor-ui/.next.cold-build-audit/static/media/vt323-vietnamese-400-normal.1pijyhuxtu0rd.woff`
- `apps/editor-ui/.next.cold-build-audit/static/media/vt323-vietnamese-400-normal.330sr21t4yt_e.woff2`
- `apps/editor-ui/.next.cold-build-audit/trace`
- `apps/editor-ui/.next.cold-build-audit/trace-build`
- `apps/editor-ui/.next.cold-build-audit/turbopack`
- `apps/editor-ui/.next.cold-build-audit/types/cache-life.d.ts`
- `apps/editor-ui/.next.cold-build-audit/types/routes.d.ts`
- `apps/editor-ui/.next.cold-build-audit/types/validator.ts`
- `apps/editor-ui/src/features/editor/timeline/items/waveform-envelope.ts`
- `apps/editor-ui/tests/native-audio-structure-invalidation.test.ts`
- `apps/editor-ui/tests/timeline-trim-lifecycle.test.ts`
- `apps/editor-ui/tests/waveform-scale-invariance.test.ts`

#### Other (6)

- `.acl-recovery/acl-backup-37de17dbb4c649cbb3f16ce4ec402955.json`
- `.acl-recovery/acl-backup-37de17dbb4c649cbb3f16ce4ec402955.json.ps1`
- `.acl-recovery/acl-report-b5316c70d9214e629ce176089cffb8e8.jsonl`
- `STABILIZATION_REVIEW_HANDOFF.md`
- `packaging/output.msi`
- `run-tauri-gstreamer.ps1`

#### Rust engine (4)

- `rust/engine/crates/octavius-playback/src/device_clock.rs`
- `rust/engine/crates/octavius-playback/src/device_resampler.rs`
- `rust/engine/crates/octavius-playback/tests/audio_session_structural_delete_test.rs`
- `rust/engine/crates/octavius-playback/tests/wasapi_loopback_test.rs`

#### Rust export (4)

- `rust/export/crates/audio/src/analysis/channel_waveform.rs`
- `rust/export/crates/evaluation/src/clip_cache.rs`
- `rust/export/crates/evaluation/src/dependency_view.rs`
- `rust/export/test_output.txt`

New paths since snapshot
- `STABILIZATION_REVIEW_HANDOFF.md`
- `docs/implementation/architecture-v2.1-execution/STABILIZATION_AGENT_DIRECTIVE.md`

## Appendix B — Recorded command executions

Source is `docs/implementation/architecture-v2.1-execution/TEST_EXECUTION_LOG.md` and the adjacent log files. Times are as recorded, without a timezone offset. An end marked unavailable has no unambiguous timestamp. A recorded elapsed time can support an approximate end, not an exact one. Commands and exit codes are historical observations. No command was rerun for this handoff.
Unless noted, these runs preceded the final candidate source state. The logs lack per-run source hashes, so exact source equivalence is unavailable. The final desktop build followed the last recorded source change. The membership test preceded formatting and the final build. Passing results cover only the executed test filter. Counts below come from log output where present.

### Legacy summaries

- `cargo test -p ner-audio --lib channel_waveform` in `rust/export` with recorded timestamp `2026-12-25T22:30:54.840754`, exact start/end and budget UNAVAILABLE, exit 0, elapsed 27.7 s. `phase1-channel-tests.log`. `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 148 filtered out; finished in 0.01s`. `Finished 'test' profile [unoptimized] target(s) in 23.67s`.
- `cargo check --lib` in `apps/desktop/src-tauri` with recorded timestamp `2026-12-25T22:34:49.716851`, exact start/end and budget UNAVAILABLE, exit 0, elapsed 49.1 s. `phase1-shell-check.log`. `UNAVAILABLE`. `Finished 'dev' profile [unoptimized] target(s) in 48.80s`.

- `cargo test -p ner-audio --lib channel_waveform` in `rust/export` with recorded timestamp `2026-12-25T22:37:43.850754`, exact start/end and budget UNAVAILABLE, exit 0, elapsed 8.7 s. `phase1-integrated-audio.log`.
- `cargo check --lib` in `apps/desktop/src-tauri` with recorded timestamp `2026-12-25T22:38:27.360907`, exact start/end and budget UNAVAILABLE, exit 0, elapsed 43.5 s. `phase1-integrated-shell.log`.
- `pnpm.cmd exec tsc --noEmit` in `apps/editor-ui` with recorded timestamp `2026-12-25T22:38:39.745225`, exact start/end and budget UNAVAILABLE, exit 0, elapsed 12.4 s. `phase1-ui-typecheck.log`.

### Individually recorded runs

#### 1. `phase1-decoder-policy.log`

- Command `cargo test -p ner-audio --lib decoder_policy_reports_backend_and_preserves_pcm`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 180 s.
- Start `2026-12-25T22:40:45.295738`. End `UNAVAILABLE`. Elapsed `20.0` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 150 filtered out; finished in 3.27s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 13.86s / failures: / thread 'tests::decoder_policy_reports_backend_and_preserves_pcm' (26812) panicked at crates\audio\src\lib.rs:3560:13: / failures:`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-decoder-policy.log`.
#### 2. `phase4-index-contracts.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480 s.
- Start `2026-12-25T22:41:05.327747`. End `UNAVAILABLE`. Elapsed `473.8` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `error[E0422]: cannot find struct, variant or union type 'Effect' in crate 'ner_snapshot' / error: could not compile 'ner-evaluation' (lib test) due to 1 previous error; 7 warnings emitted`.
- Log `docs/implementation/architecture-v2.1-execution/phase4-index-contracts.log`.
#### 3. `phase3-drag-contract.log`

- Command `node --import tsx --test tests/timeline-drag-session-contract.test.ts`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T22:47:06.971778`. End `2026-12-25T22:47:08.980672`. Elapsed `2.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `ℹ tests 8; ℹ pass 8; ℹ fail 0; ℹ cancelled 0; ℹ skipped 0; ℹ todo 0`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-drag-contract.log`.
#### 4. `phase9-ui-typecheck.log`

- Command `pnpm.cmd exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T22:47:09.097582`. End `2026-12-25T22:47:25.155677`. Elapsed `16.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-ui-typecheck.log`.
#### 5. `phase1-waveform-store.log`

- Command `cargo test --lib persisted_chunks_validate_and_recover_corruption`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 720 s.
- Start `2026-12-25T22:48:59.106684`. End `UNAVAILABLE`. Elapsed `350.2` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `error[E0425]: cannot find function 'try_reserve_background' in module 'ner_protocol::resource_pressure' / error: could not compile 'octavius-tauri-shell' (lib test) due to 1 previous error; 150 warnings emitted`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-waveform-store.log`.
#### 6. `phase1-decoder-policy-recheck.log`

- Command `cargo test -p ner-audio --lib decoder_policy_reports_backend_and_preserves_pcm`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 180.0 s.
- Start `2026-12-25T22:56:04.841482`. End `2026-12-25T22:56:28.865269`. Elapsed `24.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 150 filtered out; finished in 1.21s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 21.50s`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-decoder-policy-recheck.log`.
#### 7. `phase4-index-recheck.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T22:56:28.965441`. End `2026-12-25T22:57:32.023945`. Elapsed `63.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 27 passed; 0 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.06s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 58.78s`.
- Log `docs/implementation/architecture-v2.1-execution/phase4-index-recheck.log`.
#### 8. `phase2-clock-contract.log`

- Command `cargo test -p octavius-playback --lib clock_observation_resets_output_count_on_seek`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-25T22:57:32.450068`. End `UNAVAILABLE`. Elapsed `UNAVAILABLE` s.
- Exit `UNAVAILABLE`. Command classification **UNKNOWN**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-clock-contract.log`.
#### 9. `phase3-text-typecheck.log`

- Command `pnpm.cmd exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T22:58:28.070161`. End `2026-12-25T22:58:50.106298`. Elapsed `22.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-text-typecheck.log`.
#### 10. `phase3-drag-final.log`

- Command `node --import tsx --test tests/timeline-drag-session-contract.test.ts`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T22:58:50.350169`. End `2026-12-25T22:58:52.371955`. Elapsed `2.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `ℹ tests 8; ℹ pass 8; ℹ fail 0; ℹ cancelled 0; ℹ skipped 0; ℹ todo 0`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-drag-final.log`.
#### 11. `phase3-effect-gesture.log`

- Command `node --import tsx --test tests/effect-param-coalescer.test.ts`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T23:04:11.328557`. End `2026-12-25T23:04:13.341631`. Elapsed `2.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `ℹ tests 7; ℹ pass 7; ℹ fail 0; ℹ cancelled 0; ℹ skipped 0; ℹ todo 0`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-effect-gesture.log`.
#### 12. `phase9-selector-typecheck.log`

- Command `pnpm.cmd exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T23:04:13.913252`. End `2026-12-25T23:04:56.009328`. Elapsed `42.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-selector-typecheck.log`.
#### 13. `phase1-shell-recheck.log`

- Command `cargo check --lib`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 360.0 s.
- Start `2026-12-25T23:05:33.364205`. End `2026-12-25T23:07:13.424843`. Elapsed `100.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Finished 'dev' profile [unoptimized] target(s) in 1m 39s`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-shell-recheck.log`.
#### 14. `phase2-clock-format.log`

- Command `rustfmt --edition 2021 rust/engine/crates/octavius-playback/src/device_clock.rs`
- Working directory `D:\Octavius_Studio_Native`. Budget 120.0 s.
- Start `2026-12-25T23:06:48.610275`. End `2026-12-25T23:06:49.619937`. Elapsed `1.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-clock-format.log`.
#### 15. `phase1-store-recheck.log`

- Command `cargo test --lib persisted_chunks_validate_and_recover_corruption`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 720.0 s.
- Start `2026-12-25T23:07:13.555119`. End `2026-12-25T23:12:39.896200`. Elapsed `326.3` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `error[E0599]: no method named 'add' found for struct 'SubsystemAccounting' in the current scope / error: could not compile 'octavius-playback' (lib) due to 1 previous error`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-store-recheck.log`.
#### 16. `phase9-shell-final.log`

- Command `cargo check --lib`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 480.0 s.
- Start `2026-12-25T23:14:23.024949`. End `2026-12-25T23:16:26.105498`. Elapsed `123.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Finished 'dev' profile [unoptimized] target(s) in 2m 01s`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-shell-final.log`.
#### 17. `phase3-trim-typecheck.log`

- Command `pnpm.cmd exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T23:14:51.572014`. End `2026-12-25T23:15:10.613259`. Elapsed `19.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-trim-typecheck.log`.
#### 18. `phase9-app-build.log`

- Command `cargo build --bin octavius-tauri-shell`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 1200.0 s.
- Start `2026-12-25T23:16:26.217251`. End `2026-12-25T23:24:08.610381`. Elapsed `462.4` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Finished 'dev' profile [unoptimized] target(s) in 7m 41s`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-app-build.log`.
#### 19. `phase3-trim-lifecycle.log`

- Command `node --import tsx --test tests/timeline-trim-lifecycle.test.ts`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T23:21:43.511468`. End `2026-12-25T23:21:45.520395`. Elapsed `2.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `ℹ tests 2; ℹ pass 2; ℹ fail 0; ℹ cancelled 0; ℹ skipped 0; ℹ todo 0`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-trim-lifecycle.log`.
#### 20. `phase4-transition-recheck.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T23:24:08.760653`. End `2026-12-25T23:25:01.792570`. Elapsed `53.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 28 passed; 0 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.03s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 50.51s`.
- Log `docs/implementation/architecture-v2.1-execution/phase4-transition-recheck.log`.
#### 21. `phase2-clock-recheck.log`

- Command `cargo test -p octavius-playback --lib clock_observation_resets_output_count_on_seek`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 720.0 s.
- Start `2026-12-25T23:25:01.883305`. End `2026-12-25T23:31:17.175801`. Elapsed `375.3` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 305 filtered out; finished in 0.92s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 6m 11s`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-clock-recheck.log`.
#### 22. `phase3-keyframe-cancel.log`

- Command `node --import tsx --test tests/native-gesture-batch.test.ts tests/native-gesture-batch-contract.test.ts`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T23:28:28.891423`. End `2026-12-25T23:28:30.901258`. Elapsed `2.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `ℹ tests 12; ℹ pass 12; ℹ fail 0; ℹ cancelled 0; ℹ skipped 0; ℹ todo 0`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-keyframe-cancel.log`.
#### 23. `phase1-store-final.log`

- Command `cargo test --lib persisted_chunks_validate_and_recover_corruption`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 720.0 s.
- Start `2026-12-25T23:31:17.291678`. End `2026-12-25T23:37:06.543712`. Elapsed `349.2` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1425 filtered out; finished in 0.02s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 5m 46s`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-store-final.log`.
#### 24. `phase9-final-typecheck.log`

- Command `pnpm exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T23:31:39.426408`. End `UNAVAILABLE`. Elapsed `UNAVAILABLE` s.
- Exit `UNAVAILABLE`. Command classification **FAIL** for launch. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`. No typecheck ran.
- Output `Empty output log`. The journal records a PowerShell shim launch failure. The separate `pnpm.cmd` retry passed.
- Log `docs/implementation/architecture-v2.1-execution/phase9-final-typecheck.log`.
#### 25. `phase9-final-typecheck-retry.log`

- Command `pnpm.cmd exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-25T23:31:48.348549`. End `2026-12-25T23:32:15.384872`. Elapsed `27.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-final-typecheck-retry.log`.
#### 26. `phase5-dependency-cache.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T23:37:06.074562`. End `2026-12-25T23:37:41.098552`. Elapsed `35.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 29 passed; 0 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.03s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 33.41s`.
- Log `docs/implementation/architecture-v2.1-execution/phase5-dependency-cache.log`.
#### 27. `phase1-stream-selection.log`

- Command `cargo test -p ner-audio --lib selected_audio_stream_matches_across_decoders`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T23:37:41.220895`. End `2026-12-25T23:38:04.255434`. Elapsed `23.0` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 151 filtered out; finished in 1.57s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 20.11s / failures: / thread 'tests::selected_audio_stream_matches_across_decoders' (38860) panicked at crates\audio\src\lib.rs:3709:13: / failures:`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-stream-selection.log`.
#### 28. `phase2-device-clock.log`

- Command `cargo test -p octavius-playback --lib device_clock::tests`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-25T23:38:04.333143`. End `2026-12-25T23:40:53.413797`. Elapsed `169.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 305 filtered out; finished in 0.00s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 2m 46s`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-device-clock.log`.
#### 29. `phase5-new-files-format.log`

- Command `rustfmt --edition 2021 rust/export/crates/evaluation/src/dependency_view.rs rust/export/crates/evaluation/src/clip_cache.rs`
- Working directory `D:\Octavius_Studio_Native`. Budget 120.0 s.
- Start `2026-12-25T23:39:51.416950`. End `2026-12-25T23:39:52.432006`. Elapsed `1.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase5-new-files-format.log`.
#### 30. `phase2-ring-rates.log`

- Command `cargo test -p octavius-playback --lib pcm_ring::tests`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-25T23:40:53.506274`. End `2026-12-25T23:43:59.578882`. Elapsed `186.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 8 passed; 0 failed; 0 ignored; 0 measured; 298 filtered out; finished in 0.00s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 3m 03s`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-ring-rates.log`.
#### 31. `phase1-stream-diagnose.log`

- Command `cargo test -p ner-audio --lib selected_audio_stream_matches_across_decoders`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T23:43:58.710490`. End `2026-12-25T23:44:07.722426`. Elapsed `9.0` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 151 filtered out; finished in 1.19s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 6.79s / failures: / thread 'tests::selected_audio_stream_matches_across_decoders' (22032) panicked at crates\audio\src\lib.rs:3709:13: / failures:`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-stream-diagnose.log`.
#### 32. `phase5-cache-final.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T23:44:07.800599`. End `2026-12-25T23:44:39.818711`. Elapsed `32.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 30 passed; 0 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.03s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 30.69s`.
- Log `docs/implementation/architecture-v2.1-execution/phase5-cache-final.log`.
#### 33. `phase1-stream-geometry-final.log`

- Command `cargo test -p ner-audio --lib selected_audio_stream_matches_across_decoders`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T23:47:34.562028`. End `2026-12-25T23:47:52.576783`. Elapsed `18.0` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 151 filtered out; finished in 1.20s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 15.63s / failures: / thread 'tests::selected_audio_stream_matches_across_decoders' (30360) panicked at crates\audio\src\lib.rs:3716:13: / failures:`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-stream-geometry-final.log`.
#### 34. `phase1-stream-sample-trim.log`

- Command `cargo test -p ner-audio --lib selected_audio_stream_matches_across_decoders`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-25T23:48:50.862239`. End `2026-12-25T23:49:06.897804`. Elapsed `16.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 151 filtered out; finished in 1.24s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 13.60s`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-stream-sample-trim.log`.
#### 35. `phase2-device-resampler.log`

- Command `cargo test -p octavius-playback --lib --features audio-device device_resampler`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-25T23:52:54.015952`. End `2026-12-25T23:56:12.138003`. Elapsed `198.1` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `error[E0061]: this function takes 5 arguments but 3 arguments were supplied / error[E0061]: this function takes 5 arguments but 3 arguments were supplied / error[E0061]: this function takes 5 arguments but 3 arguments were supplied / error[E0061]: this function takes 5 arguments but 3 arguments were supplied`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-device-resampler.log`.
#### 36. `phase2-device-resampler-recheck.log`

- Command `cargo test -p octavius-playback --lib --features audio-device device_resampler`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-25T23:56:22.492637`. End `2026-12-25T23:57:33.532077`. Elapsed `71.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 307 filtered out; finished in 0.00s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 1m 09s`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-device-resampler-recheck.log`.
#### 37. `phase2-device-filter.log`

- Command `cargo test -p octavius-playback --lib --features audio-device device_resampler`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-25T23:58:59.582395`. End `2026-12-26T00:00:19.855120`. Elapsed `80.3` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 307 filtered out; finished in 0.00s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 1m 13s`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-device-filter.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase2-device-filter.resources.jsonl`.
#### 38. `phase2-device-clock-integration.log`

- Command `cargo test -p octavius-playback --lib --features audio-device device_rate_conversion_uses_device_clock`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-26T00:01:17.467234`. End `UNAVAILABLE`. Elapsed `UNAVAILABLE` s.
- Exit `UNAVAILABLE`. Command classification **UNKNOWN**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-device-clock-integration.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase2-device-clock-integration.resources.jsonl`.
#### 39. `phase2-device-clock-final.log`

- Command `cargo test -p octavius-playback --lib --features audio-device device_rate_conversion_uses_device_clock`
- Working directory `D:\Octavius_Studio_Native\rust\engine`. Budget 480.0 s.
- Start `2026-12-26T00:02:23.525688`. End `2026-12-26T00:05:34.127245`. Elapsed `190.6` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 310 filtered out; finished in 0.00s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 3m 02s`.
- Log `docs/implementation/architecture-v2.1-execution/phase2-device-clock-final.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase2-device-clock-final.resources.jsonl`.
#### 40. `phase5-expanded-dependencies.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-26T00:07:04.738855`. End `2026-12-26T00:07:54.891119`. Elapsed `50.2` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 31 passed; 0 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.03s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 43.53s`.
- Log `docs/implementation/architecture-v2.1-execution/phase5-expanded-dependencies.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase5-expanded-dependencies.resources.jsonl`.
#### 41. `phase3-gesture-reconciliation.log`

- Command `node --import tsx --test tests/native-gesture-batch.test.ts tests/native-gesture-batch-contract.test.ts`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-26T00:08:11.718315`. End `2026-12-26T00:08:21.746501`. Elapsed `10.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `ℹ tests 13; ℹ pass 13; ℹ fail 0; ℹ cancelled 0; ℹ skipped 0; ℹ todo 0`.
- Output `See original log`.
- Log `docs/implementation/architecture-v2.1-execution/phase3-gesture-reconciliation.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase3-gesture-reconciliation.resources.jsonl`.
#### 42. `phase9-types-final.log`

- Command `pnpm.cmd exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-26T00:08:30.018622`. End `2026-12-26T00:08:50.115149`. Elapsed `20.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-types-final.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase9-types-final.resources.jsonl`.
#### 43. `phase1-stream-metrics.log`

- Command `cargo test -p ner-audio --lib selected_audio_stream_matches_across_decoders -- --nocapture`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-26T00:08:58.893349`. End `2026-12-26T00:09:18.948517`. Elapsed `20.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 151 filtered out; finished in 1.69s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 8.34s`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-stream-metrics.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase1-stream-metrics.resources.jsonl`.
#### 44. `phase9-panel-types.log`

- Command `pnpm.cmd exec tsc --noEmit`
- Working directory `D:\Octavius_Studio_Native\apps\editor-ui`. Budget 180.0 s.
- Start `2026-12-26T00:10:00.603359`. End `2026-12-26T00:10:10.632459`. Elapsed `10.0` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Empty output log`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-panel-types.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase9-panel-types.resources.jsonl`.
#### 45. `phase8-export-cancel.log`

- Command `cargo test -p ner-runtime --lib cancelled_matte_export_leaves_no_partial_output -- --nocapture`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-26T00:10:20.783341`. End `2026-12-26T00:11:31.025617`. Elapsed `70.2` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 74 filtered out; finished in 3.05s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 1m 01s`.
- Log `docs/implementation/architecture-v2.1-execution/phase8-export-cancel.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase8-export-cancel.resources.jsonl`.
#### 46. `phase9-app-final.log`

- Command `cargo build --bin octavius-tauri-shell`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 1200.0 s.
- Start `2026-12-26T00:11:46.654104`. End `2026-12-26T00:17:07.745551`. Elapsed `321.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Finished 'dev' profile [unoptimized] target(s) in 5m 19s`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-app-final.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase9-app-final.resources.jsonl`.
#### 47. `phase7-warm-build.log`

- Command `cargo build --bin octavius-tauri-shell`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 1200.0 s.
- Start `2026-12-26T00:19:35.996792`. End `2026-12-26T00:21:16.369178`. Elapsed `100.4` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `UNAVAILABLE`.
- Output `Finished 'dev' profile [unoptimized] target(s) in 1m 38s`.
- Log `docs/implementation/architecture-v2.1-execution/phase7-warm-build.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase7-warm-build.resources.jsonl`.
#### 48. `phase7-warm-test.log`

- Command `cargo test --lib only_optional_render_ahead_uses_background_reservations`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 720.0 s.
- Start `2026-12-26T00:21:20.892104`. End `2026-12-26T00:22:51.150050`. Elapsed `90.3` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1426 filtered out; finished in 0.00s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 1m 18s`.
- Log `docs/implementation/architecture-v2.1-execution/phase7-warm-test.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase7-warm-test.resources.jsonl`.
#### 49. `phase1-waveform-integration-final.log`

- Command `cargo test --lib audio_waveform_tests`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 480.0 s.
- Start `2026-12-26T00:23:03.755597`. End `2026-12-26T00:24:34.043504`. Elapsed `90.3` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 14 passed; 0 failed; 0 ignored; 0 measured; 1413 filtered out; finished in 0.03s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 1m 22s`.
- Log `docs/implementation/architecture-v2.1-execution/phase1-waveform-integration-final.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase1-waveform-integration-final.resources.jsonl`.
#### 50. `phase4-membership-final.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-26T00:26:20.037845`. End `2026-12-26T00:27:00.163238`. Elapsed `40.1` s.
- Exit `101`. Command classification **FAIL**. Source Earlier working-tree run.
- Test counts `test result: FAILED. 32 passed; 1 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.02s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 30.12s / failures: / thread 'interval_index::tests::undo_redo_like_restoration_agrees' (12904) panicked at crates\evaluation\src\interval_index.rs:1210:9: / failures:`.
- Log `docs/implementation/architecture-v2.1-execution/phase4-membership-final.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase4-membership-final.resources.jsonl`.
#### 51. `phase4-membership-recheck.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-26T00:27:19.061594`. End `2026-12-26T00:27:49.141199`. Elapsed `30.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 33 passed; 0 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.03s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 27.29s`.
- Log `docs/implementation/architecture-v2.1-execution/phase4-membership-recheck.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase4-membership-recheck.resources.jsonl`.
#### 52. `phase4-membership-random.log`

- Command `cargo test -p ner-evaluation --lib interval_index::tests`
- Working directory `D:\Octavius_Studio_Native\rust\export`. Budget 480.0 s.
- Start `2026-12-26T00:28:11.899640`. End `2026-12-26T00:28:41.974335`. Elapsed `30.1` s.
- Exit `0`. Command classification **PASS**. Source Earlier working-tree run.
- Test counts `test result: ok. 34 passed; 0 failed; 0 ignored; 0 measured; 439 filtered out; finished in 0.03s`.
- Output `Finished 'test' profile [unoptimized] target(s) in 27.18s`.
- Log `docs/implementation/architecture-v2.1-execution/phase4-membership-random.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase4-membership-random.resources.jsonl`.
#### 53. `phase9-app-membership-final.log`

- Command `cargo build --bin octavius-tauri-shell`
- Working directory `D:\Octavius_Studio_Native\apps\desktop\src-tauri`. Budget 1200.0 s.
- Start `2026-12-26T00:29:08.378682`. End `2026-12-26T00:32:48.987896`. Elapsed `220.6` s.
- Exit `0`. Command classification **PASS**. Source Final candidate build.
- Test counts `UNAVAILABLE`.
- Output `Finished 'dev' profile [unoptimized] target(s) in 3m 35s`.
- Log `docs/implementation/architecture-v2.1-execution/phase9-app-membership-final.log`.
- Resource samples `docs/implementation/architecture-v2.1-execution/phase9-app-membership-final.resources.jsonl`.

### Unassociated and interrupted records

The historical 480-second timeout is **UNKNOWN**. The log records PID 2580, termination and 480.7 s elapsed. Its command association is lost. No test result is assigned to it.
The interrupted device-clock integration run has no test result. The later device-clock test is a separate run. The failed PowerShell pnpm shim launch has no test result. The pnpm.cmd invocation is a separate run.
Legacy Result exit records were associated using elapsed time and the surrounding timestamps where the command and output agree. Some historical exit lines have no reliable matching start or have no end timestamp. The original execution log is reproduced below to preserve those records without inferring associations. Test counts are unavailable for builds, type checks and commands with no recorded test output.

<details><summary>Original execution journal</summary>

```text
# Test execution log

Tests have not yet been run. Each entry records command, elapsed time, result and log location.

- 2026-12-25T22:30:54.840754 — cargo test -p ner-audio --lib channel_waveform (rust/export): exit 0, 27.7s. Log phase1-channel-tests.log.

- 2026-12-25T22:34:49.716851 — cargo check --lib (shell): exit 0, 49.1s. Log phase1-shell-check.log.

- 2026-12-25T22:37:43.850443 — ['cargo', 'test', '-p', 'ner-audio', '--lib', 'channel_waveform'] (rust/export): exit 0, 8.7s. Log phase1-integrated-audio.log.

- 2026-12-25T22:38:27.360907 — ['cargo', 'check', '--lib'] (apps/desktop/src-tauri): exit 0, 43.5s. Log phase1-integrated-shell.log.

- 2026-12-25T22:38:39.745225 — ['pnpm.cmd', 'exec', 'tsc', '--noEmit'] (apps/editor-ui): exit 0, 12.4s. Log phase1-ui-typecheck.log.

- 2026-12-25T22:40:45.295738 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'decoder_policy_reports_backend_and_preserves_pcm'], cwd D:\Octavius_Studio_Native\rust\export, budget 180s, expected test results, log phase1-decoder-policy.log.
  PID 39584.
  Watchdog 0.0s, PID 39584 alive, log 0 bytes.
  Result exit 101, 20.0s.

- 2026-12-25T22:41:05.327747 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480s, expected test results, log phase4-index-contracts.log.
  PID 21660.
  Watchdog 0.0s, PID 21660 alive, log 0 bytes.
  Watchdog 30.1s, PID 21660 alive, log 148 bytes.
  Watchdog 60.3s, PID 21660 alive, log 148 bytes.
  Watchdog 90.3s, PID 21660 alive, log 148 bytes.
  Watchdog 120.4s, PID 21660 alive, log 175 bytes.
  Watchdog 150.4s, PID 21660 alive, log 676 bytes.
  Watchdog 180.4s, PID 21660 alive, log 676 bytes.
  Watchdog 210.5s, PID 21660 alive, log 704 bytes.
  Watchdog 240.5s, PID 21660 alive, log 704 bytes.
  Watchdog 270.5s, PID 21660 alive, log 728 bytes.
  Watchdog 300.6s, PID 21660 alive, log 793 bytes.
  Watchdog 330.6s, PID 21660 alive, log 1119 bytes.
  Watchdog 360.7s, PID 21660 alive, log 3452 bytes.

- 2026-12-25T22:47:06.971778 START ['node', '--import', 'tsx', '--test', 'tests/timeline-drag-session-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-drag-contract.log.

- 2026-12-25T22:47:06.976419 PID 23792.

- 2026-12-25T22:47:08.980672 exit 0, 2.0s.

- 2026-12-25T22:47:09.097582 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-ui-typecheck.log.

- 2026-12-25T22:47:09.138621 PID 29916.

- 2026-12-25T22:47:25.155677 exit 0, 16.1s.
  Watchdog 390.7s, PID 21660 alive, log 5404 bytes.
  Watchdog 420.8s, PID 21660 alive, log 5611 bytes.
  Watchdog 450.8s, PID 21660 alive, log 6103 bytes.
  Result exit 101, 473.8s.

- 2026-12-25T22:48:59.106684 START ['cargo', 'test', '--lib', 'persisted_chunks_validate_and_recover_corruption'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720s, expected test results, log phase1-waveform-store.log.
  PID 36568.
  Watchdog 0.0s, PID 36568 alive, log 0 bytes.
  Watchdog 30.0s, PID 36568 alive, log 2551 bytes.
  Watchdog 60.1s, PID 36568 alive, log 2551 bytes.
  Watchdog 90.1s, PID 36568 alive, log 5134 bytes.
  Watchdog 120.1s, PID 36568 alive, log 5134 bytes.
  Watchdog 150.1s, PID 36568 alive, log 6483 bytes.
  Watchdog 180.1s, PID 36568 alive, log 6682 bytes.
  Watchdog 210.1s, PID 36568 alive, log 8046 bytes.
  Watchdog 240.1s, PID 36568 alive, log 9856 bytes.
  Watchdog 270.2s, PID 36568 alive, log 14969 bytes.
  Watchdog 300.2s, PID 36568 alive, log 15634 bytes.
  Watchdog 330.2s, PID 36568 alive, log 41665 bytes.
  Result exit 101, 350.2s.

- 2026-12-25T22:56:04.841482 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'decoder_policy_reports_backend_and_preserves_pcm'], cwd D:\Octavius_Studio_Native\rust\export, budget 180.0s, expected test output, log phase1-decoder-policy-recheck.log.

- 2026-12-25T22:56:04.844441 PID 6472.

- 2026-12-25T22:56:28.865269 exit 0, 24.0s.

- 2026-12-25T22:56:28.965441 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase4-index-recheck.log.

- 2026-12-25T22:56:28.970305 PID 3588.

- 2026-12-25T22:57:32.023945 exit 0, 63.0s.

- 2026-12-25T22:57:32.450068 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'clock_observation_resets_output_count_on_seek'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-clock-contract.log.

- 2026-12-25T22:57:32.472025 PID 2580.

- 2026-12-25T22:58:28.070161 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-text-typecheck.log.

- 2026-12-25T22:58:28.085028 PID 23124.

- 2026-12-25T22:58:50.106298 exit 0, 22.0s.

- 2026-12-25T22:58:50.350169 START ['node', '--import', 'tsx', '--test', 'tests/timeline-drag-session-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-drag-final.log.

- 2026-12-25T22:58:50.369947 PID 38320.

- 2026-12-25T22:58:52.371955 exit 0, 2.0s.

- 2026-12-25T23:04:11.328557 START ['node', '--import', 'tsx', '--test', 'tests/effect-param-coalescer.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-effect-gesture.log.

- 2026-12-25T23:04:11.339415 PID 33708.

- 2026-12-25T23:04:13.341631 exit 0, 2.0s.

- 2026-12-25T23:04:13.913252 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-selector-typecheck.log.

- 2026-12-25T23:04:13.941513 PID 32864.

- 2026-12-25T23:04:56.009328 exit 0, 42.1s.

- 2026-12-25T23:05:32.955273 TIMEOUT PID 2580, log 10339 bytes. Terminating process tree.

- 2026-12-25T23:05:33.190709 TIMED OUT, 480.7s.

- 2026-12-25T23:05:33.364205 START ['cargo', 'check', '--lib'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 360.0s, expected test output, log phase1-shell-recheck.log.

- 2026-12-25T23:05:33.372278 PID 33720.

- 2026-12-25T23:06:48.610275 START ['rustfmt', '--edition', '2021', 'rust/engine/crates/octavius-playback/src/device_clock.rs'], cwd D:\Octavius_Studio_Native, budget 120.0s, expected test output, log phase2-clock-format.log.

- 2026-12-25T23:06:48.618313 PID 37452.

- 2026-12-25T23:06:49.619937 exit 0, 1.0s.

- 2026-12-25T23:07:13.424843 exit 0, 100.1s.

- 2026-12-25T23:07:13.555119 START ['cargo', 'test', '--lib', 'persisted_chunks_validate_and_recover_corruption'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720.0s, expected test output, log phase1-store-recheck.log.

- 2026-12-25T23:07:13.563668 PID 21920.

- 2026-12-25T23:12:39.896200 exit 101, 326.3s.

- 2026-12-25T23:14:23.024949 START ['cargo', 'check', '--lib'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 480.0s, expected test output, log phase9-shell-final.log.

- 2026-12-25T23:14:23.032999 PID 17376.

- 2026-12-25T23:14:51.572014 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-trim-typecheck.log.

- 2026-12-25T23:14:51.604714 PID 25916.

- 2026-12-25T23:15:10.613259 exit 0, 19.0s.

- 2026-12-25T23:16:26.105498 exit 0, 123.1s.

- 2026-12-25T23:16:26.217251 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test output, log phase9-app-build.log.

- 2026-12-25T23:16:26.225760 PID 30008.

- 2026-12-25T23:21:43.511468 START ['node', '--import', 'tsx', '--test', 'tests/timeline-trim-lifecycle.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-trim-lifecycle.log.

- 2026-12-25T23:21:43.519009 PID 39376.

- 2026-12-25T23:21:45.520395 exit 0, 2.0s.

- 2026-12-25T23:24:08.610381 exit 0, 462.4s.

- 2026-12-25T23:24:08.760653 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase4-transition-recheck.log.

- 2026-12-25T23:24:08.769207 PID 21116.

- 2026-12-25T23:25:01.792570 exit 0, 53.0s.

- 2026-12-25T23:25:01.883305 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'clock_observation_resets_output_count_on_seek'], cwd D:\Octavius_Studio_Native\rust\engine, budget 720.0s, expected test output, log phase2-clock-recheck.log.

- 2026-12-25T23:25:01.890321 PID 26668.

- 2026-12-25T23:28:28.891423 START ['node', '--import', 'tsx', '--test', 'tests/native-gesture-batch.test.ts', 'tests/native-gesture-batch-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase3-keyframe-cancel.log.

- 2026-12-25T23:28:28.899750 PID 17436.

- 2026-12-25T23:28:30.901258 exit 0, 2.0s.

- 2026-12-25T23:31:17.175801 exit 0, 375.3s.

- 2026-12-25T23:31:17.291678 START ['cargo', 'test', '--lib', 'persisted_chunks_validate_and_recover_corruption'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720.0s, expected test output, log phase1-store-final.log.

- 2026-12-25T23:31:17.296558 PID 32944.

- 2026-12-25T23:31:39.426408 START ['pnpm', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-final-typecheck.log.

- 2026-12-25T23:31:48.348549 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test output, log phase9-final-typecheck-retry.log.

- 2026-12-25T23:31:48.367869 PID 24928.

- 2026-12-25T23:32:15.384872 exit 0, 27.0s.

- The preceding `pnpm` launch failed before starting a process because Windows exposes the PowerShell shim. Retried with `pnpm.cmd`, which passed. No typecheck ran in the failed launch.

- 2026-12-25T23:37:06.074562 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase5-dependency-cache.log.

- 2026-12-25T23:37:06.085408 PID 27616.

- 2026-12-25T23:37:06.543712 exit 0, 349.2s.

- 2026-12-25T23:37:41.098552 exit 0, 35.0s.

- 2026-12-25T23:37:41.220895 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-selection.log.

- 2026-12-25T23:37:41.225052 PID 31588.

- 2026-12-25T23:38:04.255434 exit 101, 23.0s.

- 2026-12-25T23:38:04.333143 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'device_clock::tests'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-device-clock.log.

- 2026-12-25T23:38:04.347050 PID 21768.

- 2026-12-25T23:39:51.416950 START ['rustfmt', '--edition', '2021', 'rust/export/crates/evaluation/src/dependency_view.rs', 'rust/export/crates/evaluation/src/clip_cache.rs'], cwd D:\Octavius_Studio_Native, budget 120.0s, expected test output, log phase5-new-files-format.log.

- 2026-12-25T23:39:51.430693 PID 37500.

- 2026-12-25T23:39:52.432006 exit 0, 1.0s.

- 2026-12-25T23:40:53.413797 exit 0, 169.1s.

- 2026-12-25T23:40:53.506274 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', 'pcm_ring::tests'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-ring-rates.log.

- 2026-12-25T23:40:53.506274 PID 23744.

- 2026-12-25T23:43:58.710490 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-diagnose.log.

- 2026-12-25T23:43:58.719209 PID 27844.

- 2026-12-25T23:43:59.578882 exit 0, 186.1s.

- 2026-12-25T23:44:07.722426 exit 101, 9.0s.

- 2026-12-25T23:44:07.800599 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase5-cache-final.log.

- 2026-12-25T23:44:07.806565 PID 26556.

- 2026-12-25T23:44:39.818711 exit 0, 32.0s.

- 2026-12-25T23:47:34.562028 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-geometry-final.log.

- 2026-12-25T23:47:34.567913 PID 32028.

- 2026-12-25T23:47:52.576783 exit 101, 18.0s.

- 2026-12-25T23:48:50.862239 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test output, log phase1-stream-sample-trim.log.

- 2026-12-25T23:48:50.867805 PID 13072.

- 2026-12-25T23:49:06.897804 exit 0, 16.0s.

- 2026-12-25T23:52:54.015952 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_resampler'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-device-resampler.log.

- 2026-12-25T23:52:54.023547 PID 13216.

- 2026-12-25T23:56:12.138003 exit 101, 198.1s.

- 2026-12-25T23:56:22.492637 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_resampler'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test output, log phase2-device-resampler-recheck.log.

- 2026-12-25T23:56:22.499828 PID 37060.

- 2026-12-25T23:57:33.532077 exit 0, 71.0s.

- 2026-12-25T23:58:59.582395 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_resampler'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test/build output and process CPU activity, log phase2-device-filter.log, watchdog phase2-device-filter.resources.jsonl.

- 2026-12-25T23:58:59.593342 PID 39688.

- 2026-12-26T00:00:19.855120 exit 0, 80.3s.

- 2026-12-26T00:01:17.467234 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_rate_conversion_uses_device_clock'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test/build output and process CPU activity, log phase2-device-clock-integration.log, watchdog phase2-device-clock-integration.resources.jsonl.

- 2026-12-26T00:01:17.473230 PID 36956.

- 2026-12-26 phase2-device-clock-integration was interrupted during compilation by an accidental console interrupt. Last watchdog sample at 20.1s showed rustc CPU advancing. No test result was produced. The recorded process tree has exited. Re-run after the integration changes.

- 2026-12-26T00:02:23.525688 START ['cargo', 'test', '-p', 'octavius-playback', '--lib', '--features', 'audio-device', 'device_rate_conversion_uses_device_clock'], cwd D:\Octavius_Studio_Native\rust\engine, budget 480.0s, expected test/build output and process CPU activity, log phase2-device-clock-final.log, watchdog phase2-device-clock-final.resources.jsonl.

- 2026-12-26T00:02:23.538227 PID 11844.

- 2026-12-26T00:05:34.127245 exit 0, 190.6s.

- 2026-12-26T00:07:04.738855 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase5-expanded-dependencies.log, watchdog phase5-expanded-dependencies.resources.jsonl.

- 2026-12-26T00:07:04.746780 PID 28524.

- 2026-12-26T00:07:54.891119 exit 0, 50.2s.

- 2026-12-26T00:08:11.718315 START ['node', '--import', 'tsx', '--test', 'tests/native-gesture-batch.test.ts', 'tests/native-gesture-batch-contract.test.ts'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test/build output and process CPU activity, log phase3-gesture-reconciliation.log, watchdog phase3-gesture-reconciliation.resources.jsonl.

- 2026-12-26T00:08:11.729068 PID 33760.

- 2026-12-26T00:08:21.746501 exit 0, 10.0s.

- 2026-12-26T00:08:30.018622 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test/build output and process CPU activity, log phase9-types-final.log, watchdog phase9-types-final.resources.jsonl.

- 2026-12-26T00:08:30.058398 PID 22096.

- 2026-12-26T00:08:50.115149 exit 0, 20.1s.

- 2026-12-26T00:08:58.893349 START ['cargo', 'test', '-p', 'ner-audio', '--lib', 'selected_audio_stream_matches_across_decoders', '--', '--nocapture'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase1-stream-metrics.log, watchdog phase1-stream-metrics.resources.jsonl.

- 2026-12-26T00:08:58.899697 PID 34156.

- 2026-12-26T00:09:18.948517 exit 0, 20.1s.

- 2026-12-26T00:10:00.603359 START ['pnpm.cmd', 'exec', 'tsc', '--noEmit'], cwd D:\Octavius_Studio_Native\apps\editor-ui, budget 180.0s, expected test/build output and process CPU activity, log phase9-panel-types.log, watchdog phase9-panel-types.resources.jsonl.

- 2026-12-26T00:10:00.615233 PID 18792.

- 2026-12-26T00:10:10.632459 exit 0, 10.0s.

- 2026-12-26T00:10:20.783341 START ['cargo', 'test', '-p', 'ner-runtime', '--lib', 'cancelled_matte_export_leaves_no_partial_output', '--', '--nocapture'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase8-export-cancel.log, watchdog phase8-export-cancel.resources.jsonl.

- 2026-12-26T00:10:20.795285 PID 24840.

- 2026-12-26T00:11:31.025617 exit 0, 70.2s.

- 2026-12-26T00:11:46.654104 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test/build output and process CPU activity, log phase9-app-final.log, watchdog phase9-app-final.resources.jsonl.

- 2026-12-26T00:11:46.659303 PID 25112.

- 2026-12-26T00:17:07.745551 exit 0, 321.1s.

- 2026-12-26T00:19:35.996792 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test/build output and process CPU activity, log phase7-warm-build.log, watchdog phase7-warm-build.resources.jsonl.

- 2026-12-26T00:19:36.003589 PID 31376.

- 2026-12-26T00:21:16.369178 exit 0, 100.4s.

- 2026-12-26T00:21:20.892104 START ['cargo', 'test', '--lib', 'only_optional_render_ahead_uses_background_reservations'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 720.0s, expected test/build output and process CPU activity, log phase7-warm-test.log, watchdog phase7-warm-test.resources.jsonl.

- 2026-12-26T00:21:20.898337 PID 24308.

- 2026-12-26T00:22:51.150050 exit 0, 90.3s.

- 2026-12-26T00:23:03.755597 START ['cargo', 'test', '--lib', 'audio_waveform_tests'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 480.0s, expected test/build output and process CPU activity, log phase1-waveform-integration-final.log, watchdog phase1-waveform-integration-final.resources.jsonl.

- 2026-12-26T00:23:03.755597 PID 21704.

- 2026-12-26T00:24:34.043504 exit 0, 90.3s.

- 2026-12-26T00:26:20.037845 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase4-membership-final.log, watchdog phase4-membership-final.resources.jsonl.

- 2026-12-26T00:26:20.053713 PID 9508.

- 2026-12-26T00:27:00.163238 exit 101, 40.1s.

- 2026-12-26T00:27:19.061594 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase4-membership-recheck.log, watchdog phase4-membership-recheck.resources.jsonl.

- 2026-12-26T00:27:19.067980 PID 29868.

- 2026-12-26T00:27:49.141199 exit 0, 30.1s.

- 2026-12-26T00:28:11.899640 START ['cargo', 'test', '-p', 'ner-evaluation', '--lib', 'interval_index::tests'], cwd D:\Octavius_Studio_Native\rust\export, budget 480.0s, expected test/build output and process CPU activity, log phase4-membership-random.log, watchdog phase4-membership-random.resources.jsonl.

- 2026-12-26T00:28:11.902677 PID 34292.

- 2026-12-26T00:28:41.974335 exit 0, 30.1s.

- 2026-12-26T00:29:08.378682 START ['cargo', 'build', '--bin', 'octavius-tauri-shell'], cwd D:\Octavius_Studio_Native\apps\desktop\src-tauri, budget 1200.0s, expected test/build output and process CPU activity, log phase9-app-membership-final.log, watchdog phase9-app-membership-final.resources.jsonl.

- 2026-12-26T00:29:08.383609 PID 19060.

- 2026-12-26T00:32:48.987896 exit 0, 220.6s.
```

</details>

### Additional log files

The following log files have no individually parsed START record. They may belong to legacy summaries or missing records. Command metadata is unavailable unless present in the original journal.

- `docs/implementation/architecture-v2.1-execution/phase1-integrated-audio.log`. Test counts `test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 148 filtered out; finished in 0.00s`. Output `Finished 'test' profile [unoptimized] target(s) in 7.70s`.
- `docs/implementation/architecture-v2.1-execution/phase1-integrated-shell.log`. Test counts `UNAVAILABLE`. Output `Finished 'dev' profile [unoptimized] target(s) in 43.32s`.
- `docs/implementation/architecture-v2.1-execution/phase1-ui-typecheck.log`. Test counts `UNAVAILABLE`. Output `Empty output log`.

## Evidence file locations

- `docs/architecture-reassessment-2026-12-25/07_QUALIFICATION.md`
- `docs/implementation/architecture-v2.1-execution/IMPLEMENTATION_STATUS.md`
- `docs/implementation/architecture-v2.1-execution/BLOCKERS.md`
- `docs/implementation/architecture-v2.1-execution/QUALIFICATION.md`
- `docs/implementation/architecture-v2.1-execution/VERIFICATION_SUMMARY.md`
- `docs/implementation/architecture-v2.1-execution/CHANGELOG.md`
- `docs/implementation/architecture-v2.1-execution/CHANGED_FILES.md`
- `docs/implementation/architecture-v2.1-execution/TEST_EXECUTION_LOG.md`
- `docs/implementation/architecture-v2.1-execution/STABILIZATION_AGENT_DIRECTIVE.md`
- `C:\Users\jishu\AppData\Local\Temp\octavius-stabilization-baseline-uybtkuc5\manifest.json`
- `C:\Users\jishu\AppData\Local\Temp\octavius-stabilization-baseline-uybtkuc5\octavius-tauri-shell.exe`
