# Phase 2 — Live Playback and Frame-Copy Reduction (2026-11-17)

Scope: per-frame workload in the active preview path. Preserved the Rust GPU
compositor, effect pipeline, FrameStream/ORPV fallback, single HTML canvas,
preview-quality/transport policies, and full-quality paused inspection.
No export, timeline or FPS changes.

## Changes

| # | File / function | Change |
|---|---|---|
| 1 | `apps/desktop/src-tauri/src/preview_loop/render.rs::render_worker_main` (pre-existing working-tree change, verified, left intact) | Publishes `OCTAVIUS_PREVIEW_MAX_EDGE = max(raster_w, raster_h)` each live tick, so the streaming decoder clamps its output to the governed preview raster instead of the 1920 default. This is the "decoder output follows transport quality" item — already present in the working tree; no duplicate implementation was added. |
| 2 | `rust/export/crates/decoder/src/streaming/windows.rs::try_peek_frame` | Removed `memoize(frame_idx, frame.clone())` on the normal live-hit path. Live playback is monotonic, so the index is never re-requested; the full RGBA payload (~2–4 MB at the governed edge) was copied per delivered frame for zero reuse. Dead-tail / EOF memoization (`windows.rs:128`, `tail.rs`) is unchanged, so seek/dead-zone handling and hold-last-frame behaviour are preserved. |
| 3 | `apps/desktop/src-tauri/src/preview_pipeline/tap.rs::LastFrameTap` | The tap now stores `Arc<TappedFrame>`; `snapshot()` returns an `Arc` clone instead of deep-copying the entire RGBA buffer. Scopes/AI/eyedropper readback is O(1) per call instead of one full-frame memcpy; the single copy from the delivered frame into the tap remains (required — the ring slot is released immediately after). |

## Evidence / measured impact

- Change 2 removes one full-frame `Vec<u8>` clone per delivered live frame. At
  the baseline's 1920-edge decode that is ~8.3 MB per frame; at the Phase 1
  governed raster it is proportionally smaller. Not yet re-measured in a
  media-bearing capture (see Limitations).
- Change 3 removes one full-frame clone per `octavius_preview_readback` call.
  Analysis consumers (video scopes) poll at frame rate, so this was a repeated
  ~2–8 MB copy on the IPC thread.
- Change 1's effect is already visible in the existing logs: live
  `raster_media_us` tracks the governor's smaller raster.

## Verification

- `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --lib` —
  1069 passed / 0 failed on a quiet rerun with all Phase 1/2 changes. Earlier
  loaded runs showed 1–2 failures in `browser_perception_tests::perception_parse_runs_in_background_and_measures`
  and `benchmark_timing_tests::measure_production_preview_pipeline_at_640x360`;
  these are recorded as **load-sensitive flaky tests, not passes** — retained
  raw evidence (including a clean HEAD worktree run) is indexed in
  `PREVIEW_OPTIMIZATION_ACCEPTANCE_GATES.md`. All tap tests (including
  `snapshot()` equality checks) pass with the `Arc` return type.
- `cargo test --manifest-path rust/export/crates/decoder/Cargo.toml` —
  49 passed, 2 failed: `bounded_runner_aborts_a_slow_child_when_superseded` and
  `bounded_runner_kills_a_hung_child_and_names_the_source`. Both are Windows
  `ping -n 30` child-kill timing tests, reproduced identically with change 2
  temporarily reverted **and** in a clean HEAD worktree (raw artifact
  `TEST_EVIDENCE_HEAD_decoder_ping.txt`): pre-existing failures, not regressions.
  They are still recorded as failures, not counted as passing.
- Full quality paused inspection untouched: `still_raster_scale`'s Full base
  for `seek`/`manual`/`transport`/later revisions is unchanged in Phase 2.

## Limitations / deferred

1. **No media-bearing A/B capture.** The current active project had no media at
   hydration in the available captures, so the removed per-frame copies were not
   directly timed. The savings are structural (one fewer full `Vec<u8>` clone per
   live frame and per readback) and will be quantified with a controlled capture
   using the 4K media project.
2. **Reader buffer reuse is deferred.** `ffmpeg-stream-reader` allocates
   `vec![0u8; frame_bytes]` per frame. A safe pool requires the buffer to be
   returned when the consumer drops `VideoFrame`; `VideoFrame.data` is a
   `Vec<u8>` with unique ownership across many crates, so this needs a
   cross-crate `Arc<Vec<u8>>` ownership change, not a local edit.
3. **ORPV message assembly still copies.** `frame_stream.rs:149-155` builds the
   wire buffer with `extend_from_slice(pixels)`; changing the wire shape would
   break the pinned single-canvas contract. Deferred to the GPU-resident phase.
4. **Tap-from-frame copy remains** (one per delivered frame) because the ring
   slot is released immediately. Eliminating it requires the delivered frame to
   carry shared pixel ownership end-to-end — same cross-crate change as item 2.

## Implementation state (per engineering rule §16)

- Decode-follows-quality — pre-existing in working tree, verified in source (not independently audited in this phase).
- Live-hit memo clone removal — Implemented · decoder crate tests exercised (2 pre-existing environment failures) · not yet measured in a media capture.
- Tap Arc snapshot — Implemented · Unit-tested (existing tap tests pass) · not independently audited.

Next: Phase 3 — GPU-resident presentation (stall reduction first, then Windows GPU texture sharing).
