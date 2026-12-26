# Octavius Studio Native stabilization directive

Continue the approved v2.1 migration from the preserved candidate. Close the remaining correctness and resource-management gaps, then qualify the integrated editor. Preserve working functionality, project compatibility and intentionally disabled features. Do not restart the architecture assessment or repeat passing tests without a change that affects them.

## Baseline and boundaries

- Repository `D:/Octavius_Studio_Native`, branch `production-readiness`, HEAD `b48757c94b56c7bf84d8af3a6b9149dbc9fe3595` at capture.
- Candidate debug executable `D:/octavius-tauri-target/debug/octavius-tauri-shell.exe`, last written 2026-12-26 00:32:41 IST. SHA-256 `4df84b445c267daa65f6e7f685ffdd13efc27b979f6665f97a321a6d1618dde7`.
- Verified external snapshot `C:/Users/jishu/AppData/Local/Temp/octavius-stabilization-baseline-uybtkuc5` contains the executable, staged and unstaged binary patches, Git status, and 1,038 nonignored untracked entries with a manifest. Ignored workspace files are excluded. Verify the executable hash and manifest before relying on the snapshot.
- Reinspect the live branch, HEAD, staged and unstaged changes and untracked files before editing. Preserve all existing work. Never reset, clean, overwrite unrelated changes, commit or push. Use isolated output and fixture directories.
- Read `IMPLEMENTATION_STATUS.md`, `BLOCKERS.md`, `QUALIFICATION.md`, `VERIFICATION_SUMMARY.md`, `CHANGELOG.md`, `CHANGED_FILES.md` and `TEST_EXECUTION_LOG.md` in this directory. Consult the approved documents in `docs/architecture-reassessment-2026-12-25/` for contracts and candidate gates.
- Retain the native Store as authority, the existing interval index, independent decoder cursors, specialized schedulers and cache owners, and OAMR direction. Keep VCS, speculative preview priming and non-edit workspace shells disabled as currently configured. Do not introduce Python into the editor pipeline or Playwright.

## Execution order

### 1. Editing and dependency correctness

Inspect the native gesture bridge, dispatch facade, timeline drag and trim handlers, keyframe store, effect coalescer, and text and subtitle controls. Coordinate gesture identities, final native receipts and cancellation across overlapping controls. Preserve linked edits, snapping, ripple and overwrite behavior, undo grouping and IME composition. A failed or superseded commit must reconcile without overwriting a newer accepted edit.

Extend the existing Store-to-timeline change path and dependency evaluation for adjustment layers, animated text, effects, routing and time remapping. Keep source identity separate from presentation identity. Invalidate conservatively when a dependency cannot be proven. Keep full reconstruction and evaluation as the oracle and fallback.

Accept this group when deterministic tests compare final native and UI state after overlap, cancel, decline, undo and redo, and compare incremental results with full evaluation over changed and unaffected intervals. Include transitions, linked clips and source replacement. Exercise the same interactions in the desktop UI when available.

### 2. Resource ownership and protected execution

Inspect the GPU executor, readback ring, preview delivery, decoder owners and OAMR pressure and telemetry code. Define allocation ownership, byte accounting, pin and release conditions, submission completion and device-loss handling. Distinguish tracked allocations, process-tree private memory, shared allocations and GPU memory to avoid double counting.

Integrate noncritical admission at remaining background boundaries while preserving domain scheduling and cancellation. Keep the device callback and deadline-critical refill free of blocking I/O, global admission, global reclamation and unbounded work. Preserve recovery for current-frame work.

Accept this group when pressure and cancellation tests show bounded owner retention, no stale publication, and safe release after completion. Measure real GPU behavior separately. Report unavailable GPU counters or hardware as unverified.

### 3. Audio and playback qualification

Use representative long audio, multistream media, nonzero offsets, varied channel layouts and repeated seeks. Compare decoder selection and source-relative PCM and waveform statistics with independent fixtures. Test long automated clips against whole-clip reference processing where bounded DSP is supported.

With a physical endpoint, measure callback and refill cost, ring depth, underruns, startup offset and steady-state AV drift using calibrated loopback and video presentation timestamps. The candidate steady-state gate is ±20 ms. Record device and driver details. Offline clock tests cannot satisfy this gate.

### 4. Export parity

Use identical frozen project snapshots, source hashes and rendering profiles for preview and export. Compare frame count, rational timestamps, decoded pixels and aligned PCM. Include transitions, captions, animated effects, routing and automation. Define tolerances for color conversion and lossy codecs before evaluating results. Verify cancellation, failure and destination promotion without damaging existing files.

Accept this group only with fixture results for both video and audio, including independent export cursors. Preserve existing export entry points until parity is established.

### 5. Integrated and release qualification

Build the release configuration in a separate output location where practical. Record the executable hash, timestamp, build command, features and environment. Preserve the baseline executable and snapshot.

Exercise 100, 2,000 and 10,000 clip projects with playback, drag, trim, keyframes, subtitle typing, waveform zoom, bake and export together. Include long-GOP and 4K media, linked AV, transitions, project switches and hidden-panel reopening. Run cold and warm scenarios separately, with at least five repetitions where practical.

Correlate input, local paint, native receipt, evaluation, GPU completion, delivery and actual presentation. Report p50, p95, p99 and worst case. Label proxies explicitly. Record cache hits, misses, bytes, evictions, duplicate decodes and stale rejections per owner. Sample host, WebView2, Chromium and FFmpeg process-tree CPU and memory alongside GPU usage.

Use the candidate gates in `07_QUALIFICATION.md`. Record hardware, power mode, drivers, display refresh, audio endpoint, media hashes and settings. Compare like-for-like baselines. If a device, fixture or interactive session is unavailable, mark the specific gate blocked or unverified and continue independent work.

## Verification and recovery

Use three levels. Run focused tests and static checks after each meaningful change, cross-subsystem tests after each coherent group, and longer qualification at milestones. Reuse passing evidence when the relevant source and configuration remain unchanged.

Existing commands include `cargo test -p ner-evaluation --lib interval_index::tests` from `rust/export`, `cargo test -p octavius-playback --lib --features audio-device device_rate_conversion_uses_device_clock` from `rust/engine`, `pnpm.cmd exec tsc --noEmit` from `apps/editor-ui`, and `cargo build --bin octavius-tauri-shell` from `apps/desktop/src-tauri`. Consult the command log for the remaining focused tests and their prerequisites.

For every command record its exact arguments, working directory, start, budget, process tree, output, duration and exit status before proceeding. Use bounded watchdogs. Preserve failure and timeout logs. Diagnose the blocking stage before retrying with a materially changed approach. The historical 480-second timeout has no retained command association. Keep it classified as unknown and never count it as passed.

## Deliverables and completion

Update the implementation journal with changed files, decisions, risks, rollback boundaries, verification results and remaining gaps. Separate implementation status, test status and runtime qualification. Report release build identity and any unresolved failures. Preserve all prior evidence.

Do not claim completion from compilation or isolated tests. Finish each source contract or document the concrete technical blocker. Mark each qualification gate passed, failed, blocked or unverified with its evidence. Keep candidate thresholds provisional until measured. Avoid claims of Premiere parity or production readiness without the corresponding evidence.
