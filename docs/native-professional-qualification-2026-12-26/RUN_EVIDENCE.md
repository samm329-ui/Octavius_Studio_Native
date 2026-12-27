# Reproduction guide

The [native audio suite](native-audio-tests.log) passed 149 tests, failed two
and ignored one. The [AAC priming trace](AUDIO_DECODER_PRIMING.md) separates a
stale version assertion from a measured decoded-sample timing discrepancy.

The [media relink probe](verify-media-relink-retry.ts) uses the real UI reducer
with injected dispatch outcomes. The [matched color probe](FOOTAGE_PRECISION_QUALIFICATION.md#matched-bt709-color-patches)
compares native FFmpeg and GStreamer payloads at PTS 0 and the FP16 working
conversion. These checks stop before physical presentation.

The [media and persistence contract run](media-persistence-contracts.log)
passed 85 tests across ten files, including relink, reconciliation, media
capabilities, native client and save ordering. These tests use controlled
boundaries. The separate relink reproduction exercises failure and retry cases
outside the normal success tests, with a native save/reopen probe.

The [HDR transfer trace](FOOTAGE_PRECISION_QUALIFICATION.md#tagged-hdr-transfer-and-working-units) checks tagged PQ and HLG source patches through native canonical and FP16 conversion. The separate transform comparison records working-unit differences.

The [mixed footage export](FOOTAGE_PRECISION_QUALIFICATION.md#mixed-format-timeline-export) tests 8-bit H.264, 10-bit FFV1 and RGB16 PNG in one native timeline. The video-only FP16 run completes and the RGB16 still is explicitly rejected in the mixed FP16 run.

## Current export and preview contract checks

From `apps/editor-ui`, the six files
`export-canonicalize.test.ts`, `export-formats.test.ts`,
`export-workspace-contract.test.ts`, `native-export-driver-contract.test.ts`,
`preview-quality.test.ts` and `native-preview-live-gpu-contract.test.ts`
passed 70 tests with `node --import tsx --test --test-concurrency=1`.
These test source contracts and frontend behavior. They do not run a native
encoder or display a GPU frame. The separate
[footage probes](FOOTAGE_PRECISION_QUALIFICATION.md) exercise native
decoders and export.

The [interaction contract run](interaction-contracts.log) passed 56 tests
across source monitor, source insertion, timeline authority, overwrite,
trim, keyframe rollback and rehydration, and export-save contracts.
The tests include controlled state and bridge behavior. The native
counterexamples remain relevant to overlapping operations and project switches.

The audit harnesses demonstrate observed behavior. Some deliberately assert the current defective result, so a passing harness does not mean the product passes qualification. Rework those assertions into correct acceptance tests when the owners implement the corrections.

## Source and TypeScript checks

From the repository root, run the Python Cargo graph inventory and the JavaScript audit scripts described in their linked reports. The graph uses offline metadata without compiling. The control and IPC scans describe syntax and cannot establish runtime reachability.

From `apps/editor-ui`, the following scripts use the installed `tsx` loader.

```powershell
node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-actual-time-remap.mjs
node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-keyframe-reconciliation.mjs
node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-source-replay.mjs
node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-overwrite-reverse.mjs
node --import tsx --test tests/preview-canvas-backing.test.ts
```

The reconciliation and source replay harnesses use controlled native outcomes. They do not execute Tauri IPC. The geometry tests do not exercise a browser or GPU.

## Native checks

The native harnesses linked pre-existing Windows debug rlibs with rustc 1.97.1. The reports record artifact hashes and source provenance limitations. Use matching artifacts built from the intended checkout for a new qualification. Link the Rust source files with their matching `--extern` crates and `-L dependency=<cargo target>/debug/deps`. The time-remap harness also needs the Skia native library search path. The batch harness needs the GStreamer SDK library path and its DLLs on PATH. Write executables to a unique temporary directory.

The native executions recorded here covered the time-remap function, legacy batch ownership, reverse overwrite and resource admission. Each process used synthetic in-memory state. No project files or media were modified. Desktop presentation, physical audio, full export and device-loss behavior remain unverified in these runs.

Additional native harnesses cover keyed and animated splits, time grids, PCM split boundaries and waveform statistics. The [audio and waveform runner](run-audio-waveform-evidence.ps1) links the recorded Windows debug artifacts and retains generated fixtures in a unique temporary directory. Supply the matching target and GStreamer paths if they differ. Rebuild and update the artifact names before using a different checkout as release evidence.
# Native preview and device overlap follow-up

The [overlap measurements](RESOURCE_OVERLAP_MEASUREMENTS.md#preview-under-contention)
record CPU and live-policy GPU preview runs with a silent WASAPI session,
plus concurrent export and waveform work. The debug shadow build uses
production render and device code. The headless loop replaces desktop
scheduling and presentation.

The [live memo](LIVE_FRAME_MEMO_IDENTITY.md) and [fast preview
trace](FAST_PREVIEW_FRAME_AGE.md) add source-PTS evidence. The
[composition comparison](PREVIEW_COMPOSITION_PARITY.md) uses blocking
acquisition and separately decoded reference frames. The initial independent
blocking-reference attempt failed on a GStreamer seek, and the first raw
reference conversion failed with the pinned FFmpeg's default threading.
The successful reference run constrains decode and filter threads.

The first fast-path attempt lacked explicit layout dimensions and correctly
fell back to the generic renderer. The matched fixture supplies the source
dimensions and reaches the fast path. The trace wrapper delegates the live
peek and records the returned timestamp.

