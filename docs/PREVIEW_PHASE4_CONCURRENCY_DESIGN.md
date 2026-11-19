# Phase 4 — Asynchronous, generation-safe still acquisition: concurrency design review

**Status:** DESIGN COMPLETE; implementation gated (v13 Phase 4 "Gate — design before code").
**Specification:** `docs/PREVIEW_REPAIR_IMPLEMENTATION_PLAN.md` v13, Phase 4.
**Date:** 2026-11-19.

## 1. Current acquisition path (source-inspected, verified)

- `octavius_render_frame` (`commands/preview.rs:538`) runs `render_frame_with_app` inside `tauri::async_runtime::spawn_blocking` — the **UI thread is not blocked** by a still request today.
- `state/render.rs:354-360`: the still's own token is passed to `render_frame_cancellable`; it is **deliberately NOT injected into the snapshot's shared providers** (`state/core.rs:721-733`), so still supersession does not call `park_stream()` and does not kill playback's ffmpeg child via that route.
- `renderer/src/timeline/clips.rs:69-71,120`: the still (non-live) path calls `provider.get_frame(media.local_time_ms)` — **blocking** — on the SHARED `StreamingVideoProvider` from `MediaProviderCache` (`media_providers/slots.rs:182-185`). Cancellation is only checked at stage boundaries around the call, not inside it.
- `decoder/src/streaming/provider.rs:249-607`: `get_frame` can wait `STREAM_READ_TIMEOUT = 5 s` (dead zone 800 ms) and then run a `single_frame_fallback` ladder bounded by `FFMPEG_DECODE_TIMEOUT = 15 s`. The `cancel_flag` path that aborts this wait (`provider.rs:540,547`) calls `park_stream()`, which kills the **shared** child — forbidden for stills.
- Therefore the defect is: an obsolete in-flight blocking still decode monopolises a blocking worker (up to ~20 s), newer stills queue behind it, and the only in-decoder cancellation primitive would destroy playback's decoder. This matches plan §Phase 4 "obsolete in-flight blocking operation".

## 2. Design (selected, compatible with the existing provider)

### 2.1 Request identity
`StillRequest { request_id, generation, revision, provider_key, source_ref: StillSourceRef, quality: StillQuality, cancel: Arc<AtomicBool>, correlation }`.
Obsolescence uses `request_id` (newest wins), `generation`+`revision` (stable epochs), `provider_key`, and `StillSourceRef`. `sequence` is used ONLY for publication ordering, never for obsolescence (plan requirement).

### 2.2 Ownership and the one blocking path
- **Shared lookup is strictly non-blocking:** `try_get_frame_for(&provider_key, source_ms)` on the warm shared provider. Covered → publish; not covered → immediately private fallback. A still never blocks on the shared provider's `get_frame`.
- **Private fallback is the only blocking path:** a private, cancellable one-shot `VideoProvider` (`from_parts_with_last_pts` + `set_cancel_flag`, `run_ffmpeg_bounded` 10 ms poll, `kill_child_tree` on supersede). The still's `Arc<AtomicBool>` is installed ONLY on this private provider. The shared playback child is never touched.
- **No secondary shared-wait path** (would need to abort at the 250 ms cvar slice without `park_stream()`; not permitted by default — requires separate justification).

### 2.3 Bounded executor
- Dedicated single-consumer queue, maximum **one** concurrent blocking operation. Queue capacity bounded; newest-wins on full (drop oldest superseded pending; drop incoming and bump `cancelled_requests` if all pending are newer). Render thread never blocks on the queue.
- Priority: live playback is served first; the still consumer parks while a live underrun is active.
- Worker ownership: a worker is released only after its blocking call ended AND its private child was confirmed terminated and reaped (`child.wait()`), never on flag-set alone. Cleanup exceeding the bound marks the worker `Quarantined`/`Unavailable` and does not reuse it; recovery requires confirmed reaping or `StillAcquisitionUnavailable`.

### 2.4 Cancellation layers (all four)
1. Pending request: removed from the bounded queue; `cancelled_requests`.
2. In-flight logical render: existing `render_frame_cancellable` token, checked at stage boundaries (unchanged).
3. Decoder operation: private provider's flag → 10 ms poll → `kill_child_tree`; never the shared `cancel_flag`/`park_stream()`.
4. Publication: newest-wins gate by `request_id`/`generation`/`revision`/`provider_key`/`source_ref`; obsolete results rejected, no stale frame published.

### 2.5 Cancellation completion bound — instrumentation
Record `cancel_requested_us`, `cancel_observed_us`, `child_terminated_us`, `child_reaped_us`, `worker_released_us`, `worker_quarantined_us`, `next_request_start_us`; report `cancel_to_worker_release_us`. Bound provisional from Phase 0/1 evidence and must be far below the 15 s outer timeout. Bounded join (`JOIN_SLICE=10 ms`, `JOIN_BUDGET=3 s` precedent, `warmer_and_rebuilder.rs:190-201`), no unbounded `join()`/pipe wait.

### 2.6 Invariants (all must be tested)
1. Only newest request can publish. 2. Obsolete request cannot overwrite newer. 3. Cancellation cannot terminate the shared playback decoder. 4. Failed seek retains last valid frame. 5. New media asset invalidates old presentation identity. 6. `InspectRaster` can be acquired without blocking the render thread.

## 3. Adversarial review — what silent loss is still possible?

- **Shared-child kill via a leaked flag:** prevented by installing the still flag only on the private provider; test asserts `kill_stream`/`kill_child_tree` never called on the shared child during cancellation.
- **Zombie private child:** prevented by mandatory reap before worker release; test with a child that ignores termination must produce `Quarantined`, never reuse.
- **Stale publication after generation change:** prevented by the Layer-4 newest-wins gate; test with adversarial completion ordering (A finishes last → rejected).
- **Worker monopolisation by obsolete work:** bounded by the private flag + 10 ms poll + single-flight; test rapid A→B→C seeks asserting `cancel_to_worker_release_us` within bound.
- **Frame loss on failed seek:** last valid frame retained by the existing presentation path (Phase 5 makes validity observable); test asserts no blank on failure.
- **Deadlock:** single consumer, no locks held across the blocking decode, bounded joins.

## 4. Implementation scope and gate

The full subsystem spans: a new bounded still-executor module; a `FrameProvider` API extension for the non-blocking-peek/private-fallback path; renderer caller migration; per-request identity propagation from `state/render.rs`; cancellation-timestamp counters in `perf`; and the six-invariant test suite including fresh-process reaping. This is a **multi-module, high-risk concurrency change** that v13 requires to be reviewed and verified as a whole before it can be accepted. The six invariants, the cancellation completion bound, and the quarantine/reaping behaviour must all be demonstrably tested before any of it is claimed complete.

**Recorded before code, as required by the gate.**
