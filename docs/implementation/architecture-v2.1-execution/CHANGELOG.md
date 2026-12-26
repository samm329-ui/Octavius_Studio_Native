# Change log

## Phase 1 / T6a

Files: rust/export/crates/audio/src/analysis/channel_waveform.rs, rust/export/crates/audio/src/analysis/mod.rs, rust/export/crates/audio/src/lib.rs, rust/export/crates/decoder/src/audio_provider.rs, apps/desktop/src-tauri/src/commands/audio.rs, apps/desktop/src-tauri/src/commands/waveform_store.rs, apps/desktop/src-tauri/src/tests/audio_waveform_tests.rs, apps/editor-ui/src/features/editor/bridge/native-waveform-client.ts.

Added source-frame channel statistics and weighted coarsening, bounded visible and background analysis, cancellation, persistent validated chunks and explicit decoder diagnostics. Corrected packet-aligned Symphonia output to requested sample boundaries and mapped FFmpeg output to the probed audio stream. A first comparison exposed the alignment defect. Risks include unsupported codecs, source replacement with unchanged metadata and first-use fingerprint cost. Rollback by removing the new call sites and restoring the previous paths from the prechange snapshot while retaining unrelated work.

## Phase 2 and 7 / T6b and T7

Files: rust/engine/crates/octavius-playback/src/audio_session.rs, rust/export/crates/protocol/src/resource_pressure.rs, apps/desktop/src-tauri/src/commands/audio.rs.

Added coherent epoch-bound clock observations and noncritical background reservations. Removed synchronous global reclamation from audio preparation and cache retention. Reservations are estimates and owner-local limits still apply. Verify seek, underrun and device behavior under pressure. Rollback by restoring the prior admission calls and removing the observation fields after checking callers.

## Phase 3 / T1

Files: apps/editor-ui/src/features/editor/timeline/timeline-drag-session.ts, apps/editor-ui/tests/timeline-drag-session-contract.test.ts.

Use one router mailbox operation for a drag's native batch, preserving fallback for injected routers. Reconcile failed batches. Verify concurrent gestures and undo in the UI. Rollback restores the earlier mirror path.

## Phase 4 and 5 / T2, T3, T4

Files: rust/export/crates/evaluation/src/lib.rs, rust/export/crates/evaluation/src/interval_index.rs, rust/export/crates/evaluation/src/text_renderer/font_store.rs, rust/export/crates/evaluation/src/text_renderer/skia_paint.rs.

Reuse the existing immutable interval index across equal structural inputs and update small stable span changes. Fall back for transitions and structural changes. Add bounded per-thread glyph shaping reuse. Compare against full evaluation and verify font identity. Rollback restores full index construction and direct shaping.

## Phase 6 / T5

File: apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs.

Include raster dimensions in current-frame validation. Verify resize at a fixed frame. Rollback restores frame-index-only validation.

## Phase 8 / T8a

File: rust/export/crates/runtime/src/pipeline.rs.

Check buffered audio flush errors and cancellation before output promotion. Use wider integer addition for frame timing. Verify export failure and cancellation paths. Rollback restores the prior output handling.

## Phase 9 / T8b

File: apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx.

Mount project subscriptions only while the panel is visible. Preserve the opener and panel state outside the visible component. Verify open, close and selection changes. Rollback restores the previous component boundary.

## Follow-up integration and corrections

Files: rust/engine/crates/octavius-playback/src/audio_session.rs, rust/engine/crates/octavius-playback/src/pcm_ring.rs, rust/engine/crates/octavius-playback/src/device_clock.rs, rust/engine/crates/octavius-playback/src/lib.rs, rust/vendor/cpal/src/host/wasapi/stream.rs.

Stamp queued PCM with its production rate. Estimate presentation from bounded device submission history and CPAL timestamps. Correct the WASAPI timestamp calculation to use queued frames. Track window and noncached background PCM separately from the ring and cache. Distant audio preparation can defer under pressure, while playhead-critical preparation bypasses background admission. Hardware latency and rate transitions still require device qualification. Rollback requires restoring these coupled changes together.

Files: rust/export/crates/evaluation/src/lib.rs, rust/export/crates/evaluation/src/interval_index.rs.

Clear old change descriptors when a later revision has unchanged structure. Recompute transition windows when stable clips move and include affected transition ranges in change descriptors. Topology changes retain the full rebuild fallback. Verify against full evaluation. Rollback restores the full-builder fallback.

Files: rust/export/crates/protocol/src/resource_pressure.rs, apps/desktop/src-tauri/src/resource_telemetry.rs, apps/desktop/src-tauri/src/resource_telemetry_platform.rs, apps/desktop/src-tauri/src/resource_governor.rs.

Sample application descendants including WebView2 and FFmpeg, exclude unrelated processes, and use private commit as a separate optional-work admission signal. Process private commit is not added to cache ownership totals. The Windows snapshot is sampled every five seconds and inaccessible processes can be missed. Rollback restores the prior process sampler and admission policy.

Files: apps/editor-ui/src/features/editor/engine/engine-provider.tsx, apps/editor-ui/src/features/editor/engine/effect-param-coalescer.ts, apps/editor-ui/tests/effect-param-coalescer.test.ts, apps/editor-ui/src/features/editor/timeline/timeline-trim-handler.ts, apps/editor-ui/src/features/editor/panels/components/text-section.tsx, apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx, apps/editor-ui/src/features/editor/panels/subtitle-edit-panel.tsx, apps/editor-ui/src/features/editor/panels/audio-lab/AudioLabWrapper.tsx.

Subscribe to selected snapshots, close effect gestures once, support keyboard gesture starts, close trim on window blur and cancel trim on Escape, and commit composed text with caption metadata together. Remount text drafts when the clip changes. Verify concurrent edits and IME input in the desktop UI. Rollback restores the affected hook and gesture boundaries while retaining other working-tree changes.

## Media execution and background follow-up

Files: rust/export/crates/gpu/src/executor/core.rs, rust/export/crates/gpu/src/executor/media.rs, rust/export/crates/gpu/src/readback_ring.rs, rust/engine/crates/octavius-playback/src/frame_cache.rs, rust/export/crates/decoder/src/gstreamer_provider.rs, rust/export/crates/decoder/src/streaming/windows.rs, rust/export/crates/decoder/src/video_provider.rs.

Optional cache retention now checks tracked pressure without invoking global reclaimers from render, readback or decode paths. Required readback allocations remain available. Existing owner-local limits, Arc ownership and GPU queue ordering remain in force. Verify GPU execution and pressure on target hardware. Rollback restores the previous admission calls at these owners.

Files: rust/export/crates/audio/src/lib.rs, rust/export/crates/decoder/src/audio_provider.rs, apps/desktop/src-tauri/src/commands/audio_lab.rs, apps/editor-ui/tests/timeline-trim-lifecycle.test.ts.

Report the selected audio stream, keep fallback on the same ordinal and explicitly map the full-file FFmpeg stream. Add a generated two-stream comparison fixture. Audio Lab decodes the requested range with its existing duration limit and holds a bounded background reservation during processing. Trim lifecycle tests cover blur and Escape. Audio Lab may request a retry under pressure. Rollback restores the prior decoder and job boundaries.

## Dependency lookup and bounded evaluation reuse

Files: rust/export/crates/evaluation/src/dependency_view.rs, rust/export/crates/evaluation/src/clip_cache.rs, rust/export/crates/evaluation/src/lib.rs, rust/export/crates/evaluation/src/interval_index.rs, rust/export/crates/evaluation/src/clip_eval.rs, rust/export/crates/evaluation/src/clip_eval/compositing.rs, rust/export/crates/evaluation/src/types/frame.rs, rust/export/crates/evaluation/src/types/compositing.rs.

The revision index retains clip, track and transition lookup tables. Indexed evaluation uses them to avoid scanning every transition and clip for each candidate. A bounded cache reuses pre-transition evaluation for unchanged video and image clips at the same sample. Its input projection includes clip, track and canvas fields. Transitions and merged content bypass the cache. The cache limits entries and estimated retained bytes and caps serialized input size. Compare against full evaluation and test changes to transforms and source identity. This does not cover general effect graph or animated text reuse. Rollback by bypassing the clip cache and indexed dependency lookups while retaining the reference evaluator.

The cache also projects effect parameters and keyframe tracks, with limits on input size and complexity. It bypasses transitions, merged clips and text. Non-finite typed keyframe values bypass reuse. The interval index updates affected segment-tree leaves and ancestors and retains transition windows when their clips did not change. Cache lock contention bypasses reuse without waiting. Verify animated parameter changes against full evaluation. Rollback restores the full tree builder and uncached evaluation.

## Keyframe cancellation and audio preparation

Files: apps/editor-ui/src/hooks/use-pointer-drag-types.ts, apps/editor-ui/src/hooks/use-pointer-drag.ts, apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts, apps/editor-ui/src/features/editor/store/use-keyframe-store.ts, apps/editor-ui/src/features/editor/panels/components/keyframe-timeline-lane.tsx, apps/editor-ui/tests/native-gesture-batch.test.ts, rust/engine/crates/octavius-playback/src/audio_session.rs.

Keyframe lane drags restore their captured state on Escape, pointer cancellation or unmount. Existing pointer consumers retain their prior cancellation behavior unless they supply a cancellation handler. Session creation no longer invokes global pressure reclamation. Verify native batch ordering and simultaneous gestures in the desktop UI. Rollback restores the prior gesture handlers and session preparation boundary.

## Final integration changes

Phase 1 / T6a. Files include `rust/export/crates/decoder/src/audio_provider.rs` and `rust/export/crates/audio/src/lib.rs`. Read the decoded signal specification when container metadata omits channels. Trim FFmpeg output by decoded sample count because the pinned binary's `-t` stopped at a preceding packet boundary in the fixture. The two-stream fixture now records backend, range, peak, RMS and discontinuity metrics. See `phase1-stream-metrics.log`. Roll back the decoder changes together if a codec regression is found.

Phase 2 / T6b. Files include `rust/engine/crates/octavius-playback/src/{audio_session.rs,device_resampler.rs,device_clock.rs,pcm_ring.rs,lib.rs}`. Devices without the session rate use a bounded, precomputed polyphase filter. Its history resets on generation changes and its source-frame advance carries fractional remainder. Device timing uses the selected hardware rate. The offline filter and clock tests do not establish hardware latency or callback CPU cost. Restore the prior device adapter and clock together if device qualification fails.

Phase 3 / T1. Files include `apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts` and `apps/editor-ui/tests/native-gesture-batch.test.ts`. A failed native batch operation requests authoritative reconciliation once the gesture closes and its operations settle. Concurrent gestures across separate batch instances still need UI qualification. Roll back the failure handler and its test together.

Phase 4 / T2. File `rust/export/crates/evaluation/src/interval_index.rs`. Include track identity and order in change descriptors and expand changed transition windows to their other participants. Differential tests cover both cases. Structural topology changes still take the full-rebuild path. Roll back descriptor expansion and track-signature changes together.

Phase 7 / T7 and phase 8 / T8a. Files `apps/desktop/src-tauri/src/preview_render/worker.rs` and `apps/desktop/src-tauri/src/commands/export.rs`. Bake rendering and export preparation acquire estimated background reservations off deadline-critical paths. Cancellation is observed while waiting. Sustained denial returns a retryable failure after 30 seconds. Reservations are estimates and are released before export execution. Roll back the admission loops and retain the existing domain queues if pressure qualification fails.

Phase 9 / T8b. File `apps/editor-ui/src/features/editor/panels/video-scopes-panel/part_01.tsx`. Keep scope layout and choices in the host while unmounting frame capture, playback subscription and window listeners when hidden. A failed capture releases its in-flight flag. Verify close/reopen and resize in the desktop UI. Rollback restores the previous component boundary.

Phase 7 / T7. File `apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs`. Optional render-ahead priming now acquires an estimated transient reservation on the warmer thread. Current-frame and transition recovery retain their existing policy. Denied ahead requests are counted as pressure-suppressed. The decoder owner continues to account for retained buffers. Verify playback recovery and ahead hit rate under pressure. Rollback removes the reservation at the warmer boundary without changing live rendering or feature gates.

Phase 4 / T2. File `rust/export/crates/evaluation/src/interval_index.rs`. Small membership edits without transitions remap retained snapshot positions and insert changed spans into the existing sorted order. Tree nodes and position-based dependency lookups are rebuilt. Descriptors now distinguish inserted, removed and updated clips. Reordered survivors, duplicate IDs, transition topology and larger changes fall back to the full builder. Differential tests cover split, removal, audio candidates and repeated membership edits. Rollback removes the membership update branch and restores the prior descriptor shape.


## Correctness and resource ownership closure

### Editing

The previous shared batch and whole-project restore could absorb or overwrite unrelated edits. ProjectionTransactions now records target, generation, base/draft revision, commit identity and receipt, and reads canonical native state after active drafts settle. Drag, trim and curve staging use scoped drafts and atomic fenced batches. The native Store holds its lock for the batch, rejects an existing unowned batch, restores on decline and records an idempotent receipt. TextSection buffers IME pre-edit and suppresses duplicate completion changes.

Contracts addressed are native authority, stable interaction identity and ordered reconciliation. Existing commands and project formats remain in use. Tests cover injected overlapping and stale outcomes, Store atomicity/history, composition and existing interaction contracts. Legacy effect/agent batching remains a risk, and native preview follow needs verification. Roll back only these closure changes using the captured patches and untracked-source copies as references, retaining preexisting work.

### Evaluation

The interval index verifies structural identity even across equal revision numbers. The existing clip cache uses bounded exact dependency inputs for supported media and falls back to full evaluation for unsupported cases. Export holds an immutable evaluation session so index and dependency views can be reused. Tests compare the incremental route with full reconstruction across edited and unaffected samples, including source, effects, text, transitions, routing and timing. This preserves the canonical evaluator and independent decoder ownership. Structural signatures may still be costly in interactive preview. Roll back the evaluation/session integration as a unit, using the prechange copies for the previously untracked clip cache.

### Resources

OAMR now accounts for concurrent background reservations and exposes a separate foreground reservation path. Export retains its guard during canonical execution. Audio Lab probes source geometry and estimates overlapping whole-buffer allocations before admission, with bounded arithmetic and explicit denial. Its main decode path uses in-memory PCM through Symphonia or FFmpeg fallback; WAV is used for Lab preview/output and subsequent WAV analysis. The callback is unchanged and guarded by a source test. Estimates are not measured memory and DSP cancellation remains coarse. Roll back resource policy, callers and Audio Lab estimate together. GPU ownership was inspected and retained without introducing a global reclaimer.

### Verification and preservation

The desktop debug build used an isolated target directory. All command logs and available metadata are retained, including failed attempts. No project schema migration or feature enablement was introduced. The baseline backup is for targeted recovery only; a whole-tree patch reversal would discard unrelated changes.

### Contract boundaries and verification

- `ProjectionTransactions`, `commitProjectionBatch`, `dispatchEditorCommand` and the native content router coordinate draft identity and receipt recovery. `Store::dispatch_batch_fenced` applies supported content commands under one Store lock and records one receipt. Previously, a shared batch could join unrelated edits. The focused UI and native Store tests exercise supersession, decline, idempotency and history independently. The full desktop round trip remains unverified. Rollback the bridge and native batch endpoint together.
- The timeline drag and trim handlers retain existing snapping, linked-move and overwrite logic. Curve staging writes local drafts and commits the final track. The native path avoids a shared local history batch. Legacy effect and agent batches remain a separate ownership risk. The focused UI tests and TypeScript check passed. Rollback the affected gesture integration alongside the bridge contract.
- `TextCompositionSession` keeps pre-edit local and deduplicates the change after composition end. TextSection is also used by the subtitle panel. The deterministic tests cover composition, cancellation and empty edits. Platform IME behavior still requires desktop testing. Rollback the helper and TextSection binding together.
- `TimelineIntervalIndex`, `ClipEvaluationCache` and `EvaluationSession` retain the existing index and evaluator. Exact bounded input projections protect supported media reuse; merged clips, transitions and other clip types take the reference path. Export borrows an immutable project session. The differential suite compares evaluated composition at changed and unaffected times, including source replacement and numeric revision collisions. It does not compare rendered pixels or establish complete routing propagation. Roll back the cache and session integration together.
- `try_reserve_background`, `try_reserve_foreground` and their RAII counters bound estimated concurrent work. The background cap is 128 MiB. Export holds its guard through the canonical call. Audio Lab uses rate, channel count and duration with a 12-fold PCM allowance and 16 MiB overhead, bounded at 16 GiB before the shared policy is applied. Its decoded PCM originates in Symphonia or the FFmpeg fallback. WAV is used for Lab output and subsequent analysis. Pressure tests use isolated counters; export cancellation tests cover output cleanup separately. Actual peak memory, waiting cancellation and whole-buffer DSP interruption remain open. Roll back policy and callers together.
- `audio_session` retains the existing callback and adds a source-level guard for blocking and global admission calls. The offline device-rate test passed. This check cannot establish physical callback timing. GPU submission/readback owners remain responsible for retention; hardware completion and device loss remain unverified.
