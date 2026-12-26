# Migration roadmap

The governing direction remains [the target architecture](04_TARGET_ARCHITECTURE.md). This is a proposed sequence. No implementation is authorized or performed by this assessment. T6a covers waveform and decoder correctness, T6b covers clock and PCM, and T8a and T8b separate export and shell ownership.

## Phase 0 — Protect the tree and reproduce audio defects

- **Scope** Record branch, HEAD, tracked and staged binary diffs, untracked files, build identity, flags, device and source fingerprints. Preserve an external backup before implementation. Never reset, clean or discard existing work.
- **Sequence** Reproduce the reported waveform and playback issues on that exact build. Capture backend selection, stream, sample ranges, callback consumption and clock drift. Audit callback and deadline-critical refill paths for blocking I/O, locks, allocation and global reclamation immediately.
- **Evidence** Start with the failing source and minimal fixtures. Record unavailable device or source evidence explicitly. The full release matrix belongs to later gates.
- **Risk and rollback** Read-only capture and bounded tracing first. Disable tracing if it perturbs timing. Any urgent safety fix requires its own reversible change and approval.

## Phase 1 — Audio correctness and waveform

- **Scope** T6a. Compare Symphonia-only, FFmpeg-only and automatic decode on the same stream and sample ranges. Establish canonical PCM coordinates before changing peak analysis.
- **Sequence** Fix the evidenced layer. Build per-channel peak analysis, source-relative multiresolution reuse, memory LRU and validated persistent waveform storage. Then correct UI mapping, zoom, split and trim behavior.
- **Risk and dependency** Wrong stream selection or rounding can masquerade as a rendering defect. Preserve automatic fallback and independent analysis ownership.
- **Verify** Synthetic silence, sine, impulses, left-only and right-only fixtures, multiple rates, nonzero offsets, reopen and zoom reuse. Compare lossy output with documented tolerances.
- **Rollback** Retain the current memory-only waveform and automatic decode path. Reject incompatible disk entries.

## Phase 2 — Playback timing and PCM preparation

- **Scope** T6b. Audit consumed-sample mapping, epoch fencing, structural session replacement and live parameter sequencing.
- **Sequence** Establish audio clock evidence and bounded video correction. Account for dry, rendered, windowed, scratch and ring buffers. Extend window processing to rate and automation only where state and context can be reproduced correctly.
- **Risk and dependency** Device latency differs from callback consumption. Stateful DSP may need checkpoints or admitted whole-clip fallback. Keep callback and refill protected from global admission.
- **Verify** Device loopback, seek and edit races, PCM parity at boundaries, long automated clips, underruns, startup offset and steady drift.
- **Rollback** Restore the current session route with readiness gates. Preserve independent 96 MiB window and 128 MiB decoded cache policies.

## Phase 3 — Interactive editing runtime

- **Scope** T1. Consolidate gesture lifecycle for timeline, keyframes, effects and text.
- **Sequence** Preserve ordered commits, undo groups, final values, text composition and authoritative reconciliation.
- **Verify and rollback** Compare native/UI state and full input-to-present latency under playback. Restore current facade and per-control handlers on failure.

## Phase 4 — Timeline Runtime

- **Scope** T2. Extend the existing `TimelineIntervalIndex` and `index_for` with revision-bound views, old/new ranges and source mapping.
- **Sequence** Cover move, trim, split, ripple, overwrite, transitions, links and time remapping. Unknown changes rebuild fully.
- **Verify and rollback** Compare index queries and undo/redo with full reconstruction. Disable incremental updates on mismatch.

## Phase 5 — Dependency evaluation and cache reuse

- **Scope** T3–T4. Separate topology and parameter versions, expand dependencies and retain owner-local caches.
- **Sequence** Introduce precise keys, budgets, invalidation and pinning. Reuse source data across compatible moves and preserve graph topology for scalar changes.
- **Verify and rollback** Compare evaluated output with full evaluation and test stale keys. Bypass incremental reuse on mismatch.

## Phase 6 — Preview and media execution

- **Scope** T5. Bound obsolete requests, preserve independent cursors and qualify GPU resource reuse and presentation.
- **Verify and rollback** Compare pixels, frame age, copy bytes and device-loss behavior. Restore existing decode, readback and ORPV paths.

## Phase 7 — Background resource coordination

- **Scope** T7. Integrate waveform, decode, bake, AI and export preparation with noncritical admission. Retain domain schedulers.
- **Verify and rollback** Test pressure, fairness, resource release and absence of critical-path reclamation. Disable the adapter if needed.

## Phase 8 — Export alignment

- **Scope** T8a. Align frozen snapshot evaluation and output semantics with playback while retaining independent decode and mux lifetimes.
- **Verify and rollback** Compare timing, PCM, pixels, cancellation and safe output promotion. Restore previous caller routing.

## Phase 9 — Shell and panel lifecycle

- **Scope** T8b. Measure WebView2 and Chromium together, then stop unused panel-only work.
- **Verify and rollback** Preserve tabs, explicit jobs, layouts and disabled features. Restore previous subscriptions if reopen or state tests fail.

## Release qualification

Apply [qualification criteria](07_QUALIFICATION.md) on constrained and workstation hardware after targeted correctness gates. Each phase updates ownership, connections, dependencies, measurements, regression evidence and migration status. Stop on stale output, audio discontinuity, data loss or project incompatibility. The full clip-scale and hardware matrix is a release gate.

