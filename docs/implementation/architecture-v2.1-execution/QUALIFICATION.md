# Qualification status

## Current V2.1 gates

The overall verdict is **INCOMPLETE**. The release build is reproducible from the recorded configuration. The remaining gates require the evidence below. Historical sections follow.

| Gate | State | Evidence and remaining requirement |
|---|---|---|
| Nested cancellation and scoped atomic edits | IMPLEMENTED, TESTED | Store suite and real Store JSON-lines integration pass. Independent long-lived legacy cancellation remains BLOCKED pending explicit ownership. |
| UI → native → UI | TESTED, INTEGRATION PARTIAL | Production TS facade and Rust Store pass linked moves, ripple trim, effects, rejection, undo/redo, project replacement and stale fences. Transport substitutes JSON lines. Run actual Tauri IPC and WebView controls, gesture cancellation, IME and reconciliation. |
| Timeline evaluation | IMPLEMENTED, TESTED | 479 evaluation tests pass. Synthetic 100, 2,000 and 10,000 clip measurements are recorded in the [verdict](V21_COMPLETION_VERDICT.md). Full media and input-to-presentation latency remain NOT VERIFIED. |
| Audio | OFFLINE TESTED | Decoder, device clock, resampler and callback safety fixtures pass. Full playback suite was interrupted under memory pressure. Physical loopback, callback cost, underruns, seek continuity and ±20 ms AV drift remain NOT VERIFIED. |
| GPU | HARDWARE TESTED, LIMITED | GTX 1650 FP16/RGBA8 pipeline creation passed. Readback cancellation accounting passed in a focused test. Device loss, recreation, real queue completion and shutdown with submissions remain NOT VERIFIED. GPU counter collection matched no test PID. |
| Export | TESTED, LIMITED | Real pipeline cancellation/failure fixture releases its modeled reservation. Tiny deterministic color and GPU preview/export comparisons pass. Desktop admission, full effects/caption/audio PCM parity, long GOPs, cleanup and publication remain NOT VERIFIED. |
| OAMR and scaling | TESTED, LIMITED | Offline pressure and admission tests and CPU index scaling exist. Simultaneous playback, drag, trim, typing, waveform, bake and export at all three sizes remain NOT VERIFIED. Measure reservations, evictions, cache effectiveness and project-switch cleanup. |
| Release | BUILT, NOT RELEASE QUALIFIED | Optimized executable and MSI built. NSIS failed, MSI includes the diagnostic probe, signing and install/upgrade checks remain open. Startup/shutdown are BLOCKED by the earlier launch policy restriction. |
| Preservation | TESTED | 1,127 protected paths, three previous executables, HEAD and staged patch match the baseline. See [preservation](PRESERVATION_REPORT.md). |

## Required desktop measurement protocol

Use the exact release candidate and fixed media hashes. Run cold and warm workloads at least five times for 100, 2,000 and 10,000 clips. Exercise linked moves, ripple/overwrite trim, keyframe and effect gestures, IME composition, subtitles, undo/redo, project replacement, hidden panel reopening and export cancellation while playback continues. Include long-GOP video, long multichannel audio and transitions.

Correlate input, UI paint, native receipt, evaluation, GPU completion and actual presentation. Label upload completion as a proxy when presentation cannot be observed. Report p50, p95, p99 and worst case. Track per-owner cache hits, misses, bytes, evictions and duplicate decodes. Sample host, WebView2, Chromium and FFmpeg process-tree private memory and CPU, and GPU dedicated memory separately. Record admission decisions and release after project replacement and shutdown.

On supported hardware, capture calibrated audio loopback and video presentation clocks. Measure startup offset, steady-state drift, callback and refill durations, underruns and ring depth. The existing AV gate is ±20 ms. Exercise GPU device loss, recreation, cancellation and outstanding submissions without artificially exhausting hardware. Compare decoded output frames and PCM against the reference with documented tolerances. Verify install, upgrade, uninstall, signatures and runtime dependencies on a clean system.

The candidate gates are defined in `docs/architecture-reassessment-2026-12-25/07_QUALIFICATION.md`. No release or hardware performance gate has been passed in this execution.

## Evidence obtained

| Area | Evidence | Limit |
|---|---|---|
| Audio decode | `phase1-stream-metrics.log` compares both streams of a generated AAC fixture through Symphonia, FFmpeg and automatic selection. Both return 8,820 mono frames starting at frame 4,410. | One short fixture. Other codecs, layouts and long sources remain unqualified. |
| Audio clock | `phase2-device-filter.log` covers rate conversion, generation reset and anti-alias rejection. `phase2-device-clock-final.log` covers session-level source advancement. | No physical endpoint, loopback, callback cost or AV drift measurement. |
| Editing | `phase3-gesture-reconciliation.log` covers batch lifecycle and failed native operations. Earlier phase 3 logs cover drag, trim, effects and keyframe boundaries. | No interactive linked-edit, IME or overlapping-gesture session. |
| Timeline | `phase5-expanded-dependencies.log` compares indexed and reference evaluation. `phase4-membership-random.log` checks 100 small membership edits against full index reconstruction. | No large-project latency or full random edit qualification. |
| Export | `phase8-export-cancel.log` verifies cancellation leaves no partial output in the tested fixture. | No complete pixel or PCM parity matrix. |
| Shell | `phase9-panel-types.log` verifies TypeScript types. | No WebView2 process-tree or actual presentation measurement. |

## Required runtime session

Use the same release build, media hashes and settings for baseline and candidate. Record cold and warm runs separately, at least five repetitions. Include 100, 2,000 and 10,000 clips, linked AV, transitions, animated effects and captions, long-GOP media and long audio.

Exercise playback with drag, trim, keyframes, subtitle typing, waveform zoom, bake and export together. Include seeks, undo/redo, cancellation, project switches and hidden-panel reopening. Record command receipts and compare final project state and rendered output against the reference path.

Correlate input, local paint, native receipt, evaluation, GPU completion, delivery and actual presentation. Label upload completion as a proxy when presentation cannot be observed. Report p50, p95, p99 and worst case. Measure cache hits, misses, bytes, evictions, duplicate decodes and stale rejections per owner.

Capture device loopback and video presentation on calibrated clocks. Measure startup offset and steady-state drift separately. The candidate steady-state AV gate is ±20 ms. Record callback and refill duration, underruns and ring depth. Sample host, WebView2, Chromium and FFmpeg process-tree memory and CPU alongside GPU memory and execution. Keep tracked ownership bytes separate from process commit and shared allocations.


## Correctness and resource ownership closure

| Gate | Implementation | Test evidence | Runtime qualification |
|---|---|---|---|
| Scoped gesture receipts and reconciliation | Partial | Coordinator and native atomic batch tests pass | Desktop interaction unverified |
| IME and subtitle composition | Buffered composition shared by TextSection | Deterministic lifecycle tests pass | Platform IME unverified |
| Linked, snap, ripple and overwrite | Existing algorithms retained; scoped drag/trim integration | Focused lifecycle and structural tests pass | Full native round trip unverified |
| Evaluation and cache | Bounded reuse; reference fallback | Differential interval suite passes | Large workload and pixel parity unverified |
| OAMR and Audio Lab | Aggregate admission and estimated working set | Pressure/accounting and estimate tests pass | Actual peak memory unmeasured |
| Export lifetime | Guard retained through canonical execution | Cancellation fixture recorded separately | Full desktop admission lifecycle unverified |
| Audio callback | Existing bounded path retained | Source guard and offline device-clock test pass | Physical endpoint and underruns unverified |
| GPU lifetime | Existing owner-local retention retained | Source inspection only | Device loss and physical fence completion blocked on hardware |
| Desktop candidate | Isolated debug build | Build passed | Release and interactive qualification unverified |

## Integrated follow-up

| Gate | Evidence | Remaining limit |
|---|---|---|
| Editor to Store | Production TS dispatch and mailbox with a real Rust Store passed linked move, ripple trim, rejected batch, effect, undo/redo and replacement checks. A stale epoch was rejected. | JSON-lines transport substitutes for Tauri. WebView events, actual controls and presentation remain unverified. |
| Legacy ownership | Shared-batch cancellation restored another control's change in the Store fixture. | Independent effect and agent ownership remains open. |
| Export reservation | Real pipeline cancellation during rendering and missing-source failure released the enclosing background reservation. Concurrent over-cap admission was denied. | The fixture models the shell guard scope. Shell admission waiting, cancellation and publication remain untested. |
| Preservation | Both preserved executable hashes matched their recorded values. The staged patch hash matched the follow-up snapshot. | Nine caption-style paths also changed since the snapshot. The user has identified these as intentional external work and protected them. |
