# Preview Reliability Workstream — Completion Ledger

Branch: `fix/preview-and-performance-issues`.
Baseline HEAD before this workstream: `8a82ab9f7`.

## Step 3 — Generation and cancellation ownership

Status: Implemented · Tested · Independently audited · Remediated · Accepted.

Commit: `fix(preview): isolate generation and cancellation ownership`.

Main changes:
- Live and still cancellation tokens are separate; a new still supersedes only the previous still token.
- Still generation moves use a coordinated bump that invalidates armed preroll and wakes workers.
- Publish-time identity revalidation is serialized with generation/revision transitions by a shared publish gate; analysis tap occurs only after the publish decision.
- Provider cancellation injection is restricted to private-provider contexts (historical preview).

Verification: targeted `worker_clock_tests` 30/30; full shell library 1083 passed, 0 failed, 1 ignored. Independent audit: no BLOCKER/HIGH/MEDIUM findings after remediation.

## Step 4 — Rational FPS and time consistency

Status: Implemented · Tested · Independently audited · Accepted (no BLOCKER/HIGH/MEDIUM findings).

Commit: `fix(preview): unify rational frame time quantization`.

Main changes:
- `PreviewFrameKey::at_time` delegates to the exact rational `at_time_rate`; all active preview identity sites (live, prime, still, historical, cached-segment reader, PNG cache key) now quantize through the project timebase.
- `render_frame_cancellable` takes an explicit `FrameRate`; speculative priming uses exact `compute_time_for_frame_rate`.
- Historical transport ticker and frame stepping use the exact rational frame grid instead of a hardcoded 33 ms.

Verification: preview-pipeline targeted tests 61/61; historical transport 4/4; full shell library 1084 passed, 0 failed, 1 ignored. Audit found only LOW/INFORMATIONAL items (dead-code f64 helpers, NTSC wall-pacing drift).

## Step 5 — Stream lifecycle and decoder configuration

Status: Implemented · Tested · Independently audited · Remediated · Accepted.

Commit: `fix(preview): harden stream lifecycle and decoder ownership`.

Main changes:
- Canvas teardown detaches the native channel and clears frontend authority; shutdown detaches the stream and ends historical sessions.
- `FrameStream` keeps one channel lock across send, so an old attachment cannot replace a newer one; fresh context ids per attach and stale-frame rejection retained.
- Process-global `OCTAVIUS_PREVIEW_MAX_EDGE` writes removed. `PreviewDecodeConfig` is a typed value captured once from the environment for the default, and each provider carries an immutable snapshot. `FrameProvider::set_decode_config` lets live apply its governed raster edge and stills apply Full (`u32::MAX`) per operation; only future streams observe changes.

Verification: decoder typed-config test 1/1; detach authority test deterministic; full shell library 1084 passed, 0 failed, 1 ignored; editor UI 3595 passed. Two pre-existing `ner-decoder` child-kill test failures (`bounded_runner_*`, ~29 s timeouts) reproduced independently and unrelated. Audit: no BLOCKER/HIGH/MEDIUM findings after remediation.

## Step 6 — Playback diagnostics and analysis synchronisation

Status: Implemented · Tested · Independently audited · Remediated · Accepted.

Commit: `fix(preview): synchronize playback diagnostics and analysis`.

Main changes:
- `playback-diagnostics.ts` tracks requested/completed render, published, received, admitted, rejected-stale, uploaded, presented, dropped, detached and frozen states. Hooks wired at real production lifecycle points (scrub drain, native mirror publish, canvas receipt/admission/upload/presentation, liveness expiry, detach, historical mode, native failure).
- Analysis readback now carries ORPV v2 context identity end-to-end (native tap → DTO → `DecodedPreviewFrame`) and rejects stale generation/revision and cross-context frames while preserving memoised throttle behavior and exposing readback lag.

Verification: diagnostics/analysis tests 17/17; editor UI 3602 passed; shell library 1084 passed, 0 failed, 1 ignored; typecheck clean. Audit: no BLOCKER/HIGH/MEDIUM findings after remediation.

## Workstream conclusion

Steps 3–6 satisfy their acceptance criteria. Packaged-application GUI and 4K performance acceptance have NOT been executed and remain outside this workstream.

## Performance baseline commit (post-workstream)

Status: Implemented · Unit-tested · Independently audited · Accepted.

Commit: `27ff66979d99ff4cc2709b41bfef46a271879a0e` — `Fix preview performance: typed decode config and publish-gate contention` (recorded as **BASELINE_COMMIT**).

Main changes (each independently identifiable in the commit body):
- Publish gate narrowed to the identity snapshot; released before the WebView2 IPC `send_frame`, with a lock-free re-check before delivery.
- Typed `PreviewDecodeConfig` stamped on providers at open via `MediaProviderCache`, replacing process-global env mutation; future streams decode at the governed raster.
- Paused-still **decode edge** clamped to the canvas/display size capped at 1920. This changes decode/upload dimensions only; `still_raster_scale` remains `1.0`, so the full-canvas composite and readback are unchanged. Export untouched.
- Regression test `typed_decode_config_is_applied_before_decode`.

Baseline decision: **Approach B** — the measurement baseline INCLUDES the 1920 still cap and therefore no longer represents the original full-quality decode path. A controlled before/after, if later required, uses a separate worktree at pre-cap HEAD `c6a0491cd` (not created in this phase).

Verification (2026-11-18, verbatim result lines):
- Targeted `worker_clock_tests`: 31 passed; 0 failed.
- Full shell library: 1085 passed; 0 failed; 1 ignored.
- Engine crates (`octavius-vcs` / `octavius-core` / `octavius-format`): all suites green, 0 failed.
- Frontend `npm run typecheck`: clean (exit 0). Frontend `npm test`: 3602 passed; 0 failed.

Audit: publish-gate ordering, decode-config stamping, 1920 still cap and regression test all match stated purposes; no BLOCKER / HIGH / MEDIUM findings.

## Performance instrumentation phase (2026-11-18)

Status: Implemented · Unit-tested · Independently audited · Measured (headless release) · Packaged-GUI matrix BLOCKED.

Committed stages (behaviour unchanged): Stage A `b82bea86e`; Stage B `f0d43375b`; Stage C `8bbf1b8b5`; Stage D `62a5ed75a`. All extend the shared `ner_protocol::perf` registry / `preview_diag` / ORPV identity; no parallel diagnostics system.

Verification: full shell suite 1101 passed / 0 failed; frontend 3607 passed / 0 failed; typecheck clean. Known pre-existing failures reproduced and classified: decoder `bounded_runner_*` child-kill tests; playback DSP/GPU environment tests (219 others passed); one flaky timing test (`the_clock_reports_each_paused_span`) passes in isolation.

Measured (release, Defender-active, headless): import (720×1280) cold 1,218 ms of which ffprobe 1,195 ms (98%), hash+copy 22 ms (1.8%); native frame path p50 render 22.1 ms with composite diagnosis ON vs 4.2 ms truth (pre-existing diagnosis inflates ~18 ms/frame); 10 real decoder spawn samples with typed config. Overhead A/B (5 runs each): render p50 +0.12%, render p95 +2.21%, total +1.32% (all <5%); fetch delta classified as noise (no hook on that path, overlapping distributions).

Blocked: packaged release GUI matrix — no distributable binary (frontendDist/Tauri CLI), no 4K media, GUI automation forbidden. Full evidence and decision classification in `docs/PERFORMANCE_BASELINE_MEASURED_REPORT.md`. No performance optimization performed.
