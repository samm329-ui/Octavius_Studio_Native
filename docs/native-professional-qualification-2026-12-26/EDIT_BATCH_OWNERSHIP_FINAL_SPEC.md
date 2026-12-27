# Edit-batch ownership — final specification

## Decision and scope

**Implementation remains on hold pending explicit authorization and the dependencies below.** This is the consolidated successor to [the focused qualification](EDIT_BATCH_OWNERSHIP_FINAL_QUALIFICATION.md). Preserve [the reproduction](NATIVE_BATCH_REPRO.md), [the earlier correction](EDIT_BATCH_OWNERSHIP_CORRECTION_SPEC.md) and [the caller plan](EDIT_BATCH_OWNERSHIP_IMPLEMENTATION_PLAN.md) as evidence. See the [patch review](EDIT_BATCH_OWNERSHIP_PATCH_REVIEW.md), [verification matrix](EDIT_BATCH_OWNERSHIP_VERIFICATION_MATRIX.md) and [handoff](EDIT_BATCH_OWNERSHIP_HANDOFF.md).

The four candidate diffs cover F1, B2, B3 and B6. They are proposals. Static applicability, targeted TypeScript checking and Rust parsing were performed. Rust compilation, tests, desktop execution and independent Save qualification were not performed. No production files or tests were changed.

## Root cause

The Rust Store holds one `batch_depth`, one `batch_before` and a LIFO checkpoint stack. Checkpoints contain project state, accumulated edits and the audio-structural flag, without caller identity. The mutex protects individual calls. A legacy begin/end/cancel across IPC calls releases the mutex while leaving the stack open. A separate caller can close the top checkpoint belonging to another gesture. The TS Store has the same nesting shape.

The established reproduction begins A and renames the project, begins B and solos a track, cancels A, then ends B. The observed result retains A's rename and loses B's solo. The intended result is the original name with B's solo retained. The existing reproduction is historical evidence. Its current-source build provenance is described in [CURRENT_SOURCE_BUILD.md](CURRENT_SOURCE_BUILD.md). It was not rerun here.

A completed fenced batch holds the Store lock for the command list, checks the epoch and revision, and uses an idempotent receipt. A single fenced dispatch and ordinary dispatch have different admission paths. The existing fence does not give a cross-IPC gesture an incremental owner. Keep one Store, its reducer, history and receipt log.

## Ownership contracts

| Operation | Contract |
| --- | --- |
| Synchronous nested helper | Hold the exclusive mutable Store borrow throughout. Nest only within the same call. Close or restore the exact level before returning. No await or IPC boundary. |
| Completed independent gesture | Submit one immutable command list with its originating fence and fresh transaction ID. Native authority owns one history entry. Reject stale input and preserve the original receipt on an exact replay. |
| Live preview | Qualify actual render and audio output before choosing deferred commit. If native preview is necessary, define owner, target, base fence, cancellation and conflict policy on the existing render path. No approved incremental API yet. |
| Long-running agent task | Decide read-after-write, abort, user-edit interleaving and task-wide undo together. Per-tool atomic commits and a task draft have different product semantics. The current task envelope spans awaits. Block B2/B3 in that envelope until its owner contract is resolved. |
| Project replacement | A new native epoch belongs to each replacement even for the same project ID. Associate the hydrated frontend generation with that exact epoch. Admit delayed work only against its originating epoch and required revision. Save and VCS owners control replacement and persistence metadata. |

## Source map and admission

Paths are repository relative. The [prior qualification inventory](EDIT_BATCH_OWNERSHIP_FINAL_QUALIFICATION.md#native-mutation-inventory-and-admission) and its [80-command appendix](EDIT_BATCH_OWNERSHIP_FINAL_QUALIFICATION.md#source-inventory-appendix) remain the detailed entry-point map. Its 24 fingerprints matched this checkout. The registration screen covered 296 registered names and their definitions, including 216 outside that inventory. The screen cannot prove macros, trait dispatch or all platform configurations. Recheck compiled registrations and indirect calls before B1.

| Source | Evidence and policy |
| --- | --- |
| `rust/engine/crates/octavius-app/src/dispatch.rs` | `begin_batch`, `end_batch`, `cancel_batch` and `replace_project`. A nested cancel consumes one level. An outer restoring cancel advances content and audio revisions. Replacement advances epoch and clears history and receipts. Keep synchronous nesting. |
| `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` | `dispatch_batch_fenced` checks receipt identity before fence and open-batch admission; holds one lock for all commands. A declined member rolls back project and restores prior revision metadata. `dispatch_fenced` needs separate open-legacy-batch admission. `transaction_status` is bounded and epoch-local. |
| `apps/desktop/src-tauri/src/commands/dispatch.rs` | Ordinary dispatch, `dispatch_content`, fenced dispatch, legacy begin/end/cancel, history and clipboard wrappers. Guard independent content under the same lock. Preserve genuine internal nesting. Remove IPC batch endpoints only after every caller migrates. |
| `apps/desktop/src-tauri/src/commands/media.rs`, `audio_lab.rs` | Import, drop, extraction and audio-lab worker commits include direct asset name/probe writes. Capture origin before asynchronous work, verify it under the commit lock, and include metadata in revision/history publication. |
| `apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs`, `browser_cmd/media.rs` | Staged import and browser add-to-timeline. Bind delayed import to origin, guard direct mutation, roll back partial synchronous imports. B6 addresses the local rollback path only. |
| `apps/desktop/src-tauri/src/commands/clipping_import.rs` | Import candidates and nested drops under one lock. Existing cancellation on failure needs the same depth, notification, ownership and file tests as B6. |
| `apps/desktop/src-tauri/src/commands/project.rs` and `vcs.rs` | New, load, hydrate and VCS replacement directly replace Store state. Save captures a revision then writes asynchronously; completion metadata is separately owned. Do not alter these files. |
| `apps/desktop/src-tauri/src/state/transport.rs`, `playback_clock.rs` | Transport and background clock write playhead/playing/rate. Do not blanket-block playback. Qualify rollback and clock behavior before changing admission. |
| `apps/editor-ui/src/features/editor/bridge/native-content-driver.ts` | Mailbox, native receipt delivery, status lookup and originating fence. F1 binds recovery to the same payload and base. |
| `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts` | Optimistic local dispatch and native projection tracking. F1 adds an authoritative-only path for completed operations. It never writes local history before native confirmation. |
| `apps/editor-ui/src/features/editor/engine/engine-core/store.ts` | Local batch snapshots and past/future. `endBatch` can push a local entry and clear redo. Native authority disables local history at editor boot. F1 adds a read-only batch-open query. |
| `apps/editor-ui/src/features/editor/engine/silence-apply.ts`, `timeline/auto-cut-silence-panel.tsx`, `ai/tools/ai-tools.ts` | Auto Cut has both panel and AI callers. B2 captures before analysis and revalidates after waits, then plans from one snapshot. Both callers must migrate together. |
| `apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts` | B3 resolves once, verifies against the captured canonical primary, computes all deltas from that primary, and checks every linked identity and range after the receipt. |
| `apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts`, `native-projection-transactions.ts`, `project-switch.ts` | Existing hydration resets local history. Projection tracking protects registered drafts. The new conservative reconciliation also checks all local state except playhead before applying. Project-switch generation alone does not identify native replacement. |

## F1 receipt contract

The Rust batch command returns `applied`, `fence` and `receipt`. A receipt contains transaction, tag, digest, base, result and outcome. F1 freezes required commands, copies the originating fence and uses the same ID through the mailbox. A required command filtered by preview or UI scope must never be silently omitted.

The native response or a request-bound status lookup supplies one receipt. The callback is invoked once after validation, outside the transport catch. A callback exception is logged and cannot trigger another lookup or delivery. A matching replay delivers the original receipt once for that invocation. A missing receipt delivers zero callbacks. A structured pre-execution stale-fence, open-batch or invalid-input rejection is confirmed not committed. A timeout, unrecognized error, expired receipt or failed lookup remains unknown. The lookup checks transaction, tag, base and native canonical payload digest. The wrapper allocates a fresh UUID for a new intent. Never allocate a new ID to retry an unknown intent.

The native receipt log is bounded and cleared on replacement. Unknown lookup does not prove non-execution. The source digest is an existing idempotency check, not a cryptographic identity guarantee. An exact replay uses the same frozen commands, base and ID. A changed request with the same ID must fail.

## B2 Auto Cut and history

The previous B2Q ended a local batch before native confirmation. When history recording is enabled, `endBatch` pushes a snapshot or parameter entry and clears future. Existing canonical hydration resets both local stacks, which can erase unrelated web history and is not itself a safe ownership repair. Native authority normally disables local history at boot. The proposal requires that mode and never optimistically dispatches the cut locally. Native success creates the single native history entry. A rejected or unknown submission creates no local history entry. The web helper, when supplied a valid plan, uses one synchronous local batch with no await, checks each command and postcondition, and cancels to the immediate checkpoint before ending on failure. It requires history recording and no open batch.

Capture the project generation, full clip and all planning collections before measurement. Compare the local and native snapshot conservatively, retain the native fence and reject changed inputs after measurement, analysis and every audition wait. Compare all clip fields, tracks, transitions, keyframes, media, uploads and effects. The native fence is checked at execution. A same-ID replacement requires the lifecycle correlation below.

The old ClipSlice rebuilt clips from a partial object and could drop asset identity, transform and metadata. Deleting clips also removes native keyframe bags and transitions. B2 copies the full clip for each retained segment, adjusts display and source ranges and creates explicit linked groups. It deliberately refuses unqualified effects, keyframes, transitions, matte/merged clips, non-unit speed, reversed media, incomplete source duration, non-aligned linked clips and linked ripple targets. The native analysis adapter measures the source file, so B2 limits application to full-source 1:1 clips. Unsupported cases need a separately qualified remap and source-window contract. Do not silently strip dependencies.

After a native commit, check the matching result fence and every created/deleted/moved clip and link group. A later revision or read failure yields committedUnverified. Unknown and committedUnverified prohibit replay. Reconciliation reads native truth and applies it only if the local state still matches the capture except for playhead movement, the epoch and generation match, no local batch is open and native authority is active. It preserves the current playhead. If any guard fails, leave the local state untouched and let the normal projection owner resolve the conflict. Do not restore an old project snapshot after an await. The normal projection owner must also qualify concurrent untracked edits and event ordering.

## B3 linked trim

Resolve the intended target, capture one canonical snapshot and require the resolved clip to match it. Derive all deltas from its primary. Verify each companion's ID, track, asset, display, source trim and link group, plus complete group membership when syncLinked is enabled. Check the receipt result fence against the readback. On web, stage and verify before publishing a single local history entry. If a subscriber changes the result after publication, report committedUnverified and preserve the later edit.

| Result | Meaning |
| --- | --- |
| committedVerified | Receipt confirms commit and all postconditions match the same revision. |
| notCommitted | A precondition refused submission or native supplied a definitive rejection/no-op. |
| committedUnverified | Native confirmed commit but the readback advanced, failed or did not match. Do not repeat. |
| unknown | No definitive receipt or pre-execution rejection. Do not repeat. Inspect the same transaction and timeline. |

The tool descriptions and result include no-replay guidance. Agent lifecycle integration must preserve these statuses and must not turn them into a retry. The task envelope currently opens a local/native legacy batch; B3 stays blocked there until the task owner migrates it. A single completed linked trim must produce one undo entry.

## B6 browser import

Hash failure occurs before begin. Capture the native fence before hashing, then check it and the optional revision under the lock. Guard residual legacy batches. Import and drop run synchronously while holding that lock. The helper `commit_external_drop` returns failures before its own begin at source lines 404–453. After begin at 459, the current path reaches end at 542 and returns success. It has no current post-begin failure return. An import can fail before registration. The rollback contract must also cover injected partial mutations.

At depth 0 the outer begin captures the project. A successful helper opens depth 2, closes to 1, then the outer end produces one entry. Failure before the helper begins leaves depth 1. A leaked nested checkpoint is cancelled first, followed by the outer checkpoint. The proposal checks depth, progress and equality with the captured project. `cancel_batch` returns unit, so there is no error result to inspect. A restoring outer cancel advances content/audio revisions even when the project is equal; nested restoration can advance them too. Publish the resulting revision and invalidate caches on rollback. No failed outer gesture may add history.

An unexpected depth of zero after a helper has already closed the outer batch cannot be repaired by cancel. Report IMPORT_ROLLBACK_FAILED when the checkpoint differs, invalidate caches and treat this as an invariant breach requiring owner intervention. The current helper has no such path. Runtime fault injection must establish the actual behavior and a quarantine policy before allowing any future helper that can close the outer level. A panic is not a recoverable Result path in this proposal.

The input path is an existing download. The import helper probes/hashes it and registers an asset. Do not delete input, existing downloads or shared content-addressed files. The staging owner alone may delete a newly created, unreferenced temporary file. The current helper hashes again during import and can hold the lock while probing. Qualify latency and file-change races. Clipping uses the same nested helper and needs its own guard and fault matrix before cutover.

## Project identity and Save integration

`replace_project` advances the native epoch and clears receipts. New, load, hydrate and VCS paths call it. The frontend `runProjectSwitch` increments its generation and fences work only for transitions that use it. `hydrateFromNativeProject` fences the mailbox but does not itself establish a native epoch-to-generation binding. A matching project ID can recur. The candidate's snapshot equality and native fence do not alone prove that the frontend was hydrated from that epoch.

The Save/lifecycle owner must return or read a project envelope under the same replacement lock, publish its epoch and revision with the hydrated project, and bind that epoch to the new frontend generation before lifting the switch barrier. Every replacement path, including VCS and same-ID reload, must use this protocol. A delayed import must carry the original epoch to the locked commit, reject mismatches before any Store write, and release only its own staging. The candidate checks a fence during browser hashing. It does not retrofit every asynchronous import caller. Those callers remain blocked until the lifecycle owner supplies the integration.

Save must capture project, epoch and revision together, order writes per destination, and update current path, dirty state, recovery and VCS metadata only for the matching owner and persisted revision. A save of R followed by an edit to R+1 leaves R+1 dirty. A completion from A cannot affect B. Concurrent saves to the same path must not let an older file overwrite a newer one. Define whether an open gesture is rejected or saved from a committed snapshot. Keep file save and VCS saved_revision semantics distinct. Independently verify crash recovery and failed post-replacement sync. No Save-owned file is proposed for modification.

## Remaining decisions

B1 is held until the mutation inventory and all callers close, transport behavior is qualified, and the Save owner signs off. B4 descriptor ambiguity rejection is defensive only. The batch receipt does not map generated IDs. For dependent split/paste commands, choose a proven shared-ID contract or command-indexed references resolved within the existing atomic batch. Include base/payload identity and replay. Do not select descriptor matching as identity.

For effect, keyframe and mask gestures, compare the same media, frame/sample position, dimensions, format, color space, scale and backend at input, local draft, native evaluated parameters, actual render execution, monitor/device output, commit and undo/redo. Deferred commit is acceptable only if actual output remains correct during interaction. Otherwise specify an owner-aware native preview with cancellation and conflict rules. Preserve live preview until measured.

The task owner must demonstrate read-after-write and task-wide undo/abort in the presence of an unrelated user edit. A draft requires draft-aware reads. Incremental commits require conflict-aware compensation. Per-tool commits change task-wide undo semantics. Choose the product contract explicitly.

See the handoff for ordering and classifications. The mandatory diagnostic rule remains stage-by-stage verification of equivalent outputs. A receipt alone cannot prove a rendered frame or device sample.


## Native admission detail

The following retained source inventory was verified against the 24 recorded source fingerprints in the prior qualification. It is source inspection evidence. The unresolved compiled and dynamic paths remain a B1 gate.

### Policy by entry point

| Entry point and path | Mutation and ownership | Required admission |
| --- | --- | --- |
| commands/dispatch.rs octavius_dispatch, dispatch_content | External Store::dispatch under lock. dispatch_content is also called by the clipboard, keyframe, mask and shape endpoints listed below. | Reject independent content while a residual legacy batch is open, under the same lock. Keep internal Store::dispatch unguarded for synchronous nesting. Require originating fence for queued work. |
| commands/dispatch.rs octavius_dispatch_fenced, octavius_dispatch_batch_fenced | Calls the fenced Store methods under lock. A batch owns its lock for the complete list. | Reject an open foreign batch for new requests after checking matching receipt replay. Keep atomic internal dispatch permitted. Verify failure metadata and receipt. |
| commands/dispatch.rs octavius_batch_begin/end/cancel | Identity-free cross-IPC stack manipulation. | Remove only at coordinated cutover after all callers and test seams migrate. During migration the defect remains possible. |
| commands/dispatch.rs octavius_undo/redo | Store::undo/redo reject nonzero batch depth. | Keep refusal and expose a real applied result. Check fenced history's unchanged-fence case. |
| commands/dispatch.rs octavius_clipboard_copy, octavius_effect_copy, octavius_effect_copy_all | Mutate Store clipboard state without changing project history. | Permit only as clipboard operations; prove rollback and project switch cannot reuse stale clipboard state. Never classify these as content writes. |
| commands/dispatch.rs octavius_clipboard_paste/cut, octavius_effect_paste, octavius_keyframe_add/update/remove/move, octavius_mask_add/update/remove, octavius_shape_add | All call dispatch_content. | Same content admission as dispatch_content. Preserve synchronous paste's internal nested batch. |
| commands/media.rs register_prepared_media | commit_import_as dispatches an asset and directly updates its name. expected_project is optional and compares project ID only. | Capture epoch before async work; check it under the commit lock, plus batch state. Route metadata changes through a revision-aware operation. |
| commands/media.rs octavius_import_media, octavius_ingest_blob_finish | Reach register_prepared_media through import_stored_media_as helpers. Import may stage files before commit. | Carry originating epoch through every helper, including paths with no expected_project. Reject a changed epoch; clean up only owned unreferenced staging. |
| commands/media.rs octavius_extract_audio | Async import followed by a direct media_assets.iter_mut probe write at 1273. | Validate epoch at registration and again at provenance write. Publish provenance with the asset in one owned edit, or use a fenced metadata command. Verify revision and notifications. |
| commands/audio_lab.rs octavius_audio_lab_apply | Worker imports audio then directly modifies probe at 395. May return a deduplicated asset. | Carry epoch through worker and metadata commit. Validate asset identity and avoid writing into a replacement project; include provenance in history/revision contract. |
| commands/media.rs octavius_drop_media | commit_external_drop opens a synchronous nested batch and directly grows sequence duration. | Guard external entry under lock. Allow nested helper under exclusive borrow. Verify complete drop outcome and one history entry. |
| commands/browser_cmd/research_acquisition.rs commit_staged_import | import_media_file_with_provenance ultimately dispatches an asset. Optional expected_revision only. | Guard and bind to originating epoch; never accept a delayed completion on a replacement project. |
| commands/browser_cmd/media.rs octavius_media_fetch; commands/browser_cmd/research_acquisition.rs octavius_browser_research_acquire, octavius_browser_import_download | Async callers of commit_staged_import. The first passes None for expected revision. | Propagate origin identity from before download/await to the locked commit. File staging is independently owned. |
| commands/browser_cmd/research_acquisition.rs octavius_browser_add_to_timeline | Synchronous import and nested drop under one lock. Hash can fail before close in the baseline; import failure ends the batch. | Guard entry, hash before begin, roll back on import or drop failure. Publish rollback revision and preserve failure result. See B6. |
| commands/clipping_import.rs octavius_clipping_import | Synchronous import/drop loop and relationship validation under one lock. | Guard entry, validate origin, cancel on failure and publish rollback revision. Check file ownership separately. |
| commands/project.rs octavius_new_project, octavius_project_load, octavius_project_hydrate | Direct replace_project, with separate path/recovery/cache updates. | Save owner must fence replacement and completion metadata. Define open-batch policy and advance epoch; no stale close may affect the new project. |
| commands/vcs.rs hydrate_and_broadcast | Direct replace_project then fallible asset/matte sync and event publication. | Same lifecycle ownership gate. Account for post-replacement failure and avoid reporting an uncommitted replacement. |
| commands/vcs.rs octavius_vcs_switch_branch, octavius_vcs_restore_version, octavius_vcs_combine_branches, octavius_vcs_rollback_branch, octavius_vcs_recover_candidate, octavius_vcs_revert_commit, octavius_vcs_cherry_pick, octavius_vcs_abandon_conflict, octavius_vcs_resolve_conflict | Reach hydrate_and_broadcast directly or through apply_delta_response. Several also update saved_revision. | Check originating project, branch and revision before publish and metadata update. Blocked on Save/VCS owner review. |
| state/transport.rs transport_play_checked, transport_play_prepared, transport_pause, transport_stop, transport_seek_with_origin, transport_step_frame, transport_set_rate, transport_tick, transport_sync_from_store | Internal clock and command routes dispatch SetPlayhead, SetPlaying and SetPlaybackRate. | Treat transport separately. Do not blanket-block playback without qualification. A residual batch snapshot can otherwise roll back UI transport. After cutover no batch may span locks. |
| commands/playback.rs octavius_playback_play/pause/stop/seek/step_frame/set_rate/tick/sync_from_store | Calls the transport methods above. | Verify playback, seeking, clock cadence, audio and pause while a residual batch is present. Decide explicit transport policy before enabling guards. |
| playback_clock.rs playback_clock_main | Background clock dispatches SetPlaying and SetPlayhead directly at transitions and throttled cadence. | Keep clock live; qualify snapshot/rollback interaction. Never route this through a blocking UI guard. |
| rust/engine/crates/octavius-app/src/dispatch.rs Store::paste_at_playhead, Store::dispatch_store_local; timeline_ops/drop.rs commit_external_drop; text_ops.rs add_text/add_caption | Synchronous helpers may nest while holding exclusive &mut Store. Other helpers in media_ops, keyframe_ops, audio_ops, color_ops, source_ops and timeline_ops use the same Store. | Preserve legitimate nesting inside one lock. Audit any direct project field writes and all external callers of mutable helpers. No caption/text changes are proposed. |

Read-only snapshots, render evaluation, status queries and audio-session controls are not automatically Store content writes. Some audio-session controls change live playback independently of project state. Their preview equivalence still needs runtime measurement.



## Caller migration decisions

UI paths below are relative to `apps/editor-ui/src/features/editor/`. The linked source map retains the detailed caller and callback locations. The common rule is to preserve synchronous nesting only within one lock or synchronous local operation.

| Caller | Ownership and proposed direction |
| --- | --- |
| `bridge/native-gesture-batch.ts`, `player/effect-drag.ts` | Independent live effect gesture. Keep preview until actual render equivalence is measured. Migrate only with an owner-aware preview contract or qualified deferred commit. |
| `store/use-keyframe-store.ts`, `curves/use-curve-staging.ts` | Independent keyframe draft and fallback. Preserve cancellation, reset, unmount, keyboard and wheel behavior. Resolve preview and target conflicts first. |
| `player/mask-overlay-host.tsx`, `control-item/common/mask-editor.tsx`, `rotoscope/bridge/matte-revision.ts` | Mask interaction and grouped mutations. Distinguish live drag from synchronous delete. Retain matte and caption/text ownership boundaries. |
| `panels/effect-controls-panel.tsx`, `panels/effect-controls/effect-controls-inner.tsx`, `panels/components/` effect panels | Propagated effect gesture callbacks. Audit the source list in the caller plan and qualify actual native preview for every control family. |
| `curves/graph/curve-tab.tsx`, `panels/components/effect-keyframe-control.tsx`, `keyframe-timeline-lane.tsx`, `selected-keyframe-detail.tsx`, `transform-section.tsx`, `audio-fx/rotary-control.tsx` | Keyframe and parameter controls inherit ownership through callbacks. Verify pointer cancel, Escape, wheel, keyboard and unmount. |
| `timeline/timeline-drag-session.ts`, `timeline/timeline-trim-handler.ts` | Native fenced draft and web local batches already differ. Keep the qualified native path, guard project identity, close local groups synchronously. Remove legacy fallback only after test migration. |
| `timeline/timeline.tsx` | Paste grouping and transition resize. Group completed commands; transition handles need preview qualification. Resolve generated IDs before dependent paste commands. |
| `timeline/track-headers/part_02.tsx` | Grouped track commands. Collect a synchronous list, verify all targets and one history entry. |
| `menu-bar.tsx`, `panels/source-monitor/source-edit.ts` | Paste and source insert/overwrite. Migrate native begin/end to one completed list only after ID and dependent command handling is proven. |
| `engine/audio-range-replay.ts` | Dependent replay requires authoritative ID resolution within the atomic batch. Block migration until the ID contract closes. |
| `timeline/auto-cut-silence-panel.tsx`, `ai/tools/ai-tools.ts` | B2 migrates both silence removal callers. Capture before analysis, revalidate after awaits and submit without optimistic native history. |
| `ai/tools/timeline-tools.ts` | B3 linked trim uses one snapshot and one list. Its enclosing task contract must be resolved first. |
| `ai/tools/agent-tools.ts`, `track-tools.ts`, `clip-ops-tools.ts`, `render-tools.ts`, `audio-tools/part_02.ts`, `media-tools.ts` | Speed ramp, track creation, clip enable, attribute paste, ducking/reset and movement. Preserve per-tool read-after-write and task abort semantics. Migrate each ordered list after ID and task gates. |
| `ai/runtime/agent-tasks.ts`, `bridge/dispatch-facade.ts` | Task-level batch ownership and global flag span awaited tools. Decide the product contract before removing the envelope or fallback. |
| Native clipboard, drop, clipping and browser helpers | Synchronous nesting under one lock remains valid. B6 covers browser failure. Clipping needs parity tests. Text/caption helpers remain protected. |

The [caller plan](EDIT_BATCH_OWNERSHIP_IMPLEMENTATION_PLAN.md#affected-caller-inventory) contains the individual effect control filenames and earlier line locations. Recheck direct and callback callers after each migration. These are migration decisions and gates, not authorization to edit the listed files.

## Source inventory appendix

The command inventory was generated from Rust syntax trees under apps/desktop/src-tauri/src, excluding test modules and test files. It includes direct Store lock users, explicit mutation helper paths, and listed persistence commands. Calls are matched by unique function name for the indirect walk. Line numbers identify function starts. Read / inspect means no mutable guard or known mutation helper was found in that function. Review macros, trait dispatch and platform builds separately.

| Source | Command | Classification | Source path to mutation, where found |
| --- | --- | --- | --- |
| `commands/audio.rs:271` | `octavius_audio_session_create` | read / runtime only | `octavius_audio_session_create` |
| `commands/audio.rs:1295` | `octavius_audio_waveform_bytes` | read / inspect | `octavius_audio_waveform_bytes` |
| `commands/audio.rs:1377` | `octavius_audio_waveform_peaks` | read / inspect | `octavius_audio_waveform_peaks` |
| `commands/audio.rs:1582` | `octavius_audio_waveform_prepare` | read / inspect | `octavius_audio_waveform_prepare` |
| `commands/audio.rs:1772` | `octavius_audio_analyze` | read / inspect | `octavius_audio_analyze` |
| `commands/audio_lab.rs:270` | `octavius_audio_lab_apply` | async media commit | `octavius_audio_lab_apply` |
| `commands/browser_cmd/media.rs:81` | `octavius_media_fetch` | async media commit | `octavius_media_fetch → commit_staged_import` |
| `commands/browser_cmd/research_acquisition.rs:50` | `octavius_browser_research_acquire` | async media commit | `octavius_browser_research_acquire → commit_staged_import` |
| `commands/browser_cmd/research_acquisition.rs:718` | `octavius_browser_import_download` | async media commit | `octavius_browser_import_download → commit_staged_import` |
| `commands/browser_cmd/research_acquisition.rs:793` | `octavius_browser_add_to_timeline` | synchronous import/drop | `octavius_browser_add_to_timeline` |
| `commands/cache.rs:54` | `octavius_cache_invalidate` | read / inspect | `octavius_cache_invalidate` |
| `commands/clipping.rs:111` | `octavius_clipping_start` | read / inspect | `octavius_clipping_start` |
| `commands/clipping.rs:329` | `octavius_clipping_delete` | read / inspect | `octavius_clipping_delete` |
| `commands/clipping_import.rs:20` | `octavius_clipping_import` | synchronous import/drop | `octavius_clipping_import` |
| `commands/dispatch.rs:164` | `octavius_dispatch` | content | `octavius_dispatch` |
| `commands/dispatch.rs:329` | `octavius_track_mask` | read / inspect | `octavius_track_mask` |
| `commands/dispatch.rs:451` | `octavius_undo` | history | `octavius_undo` |
| `commands/dispatch.rs:470` | `octavius_redo` | history | `octavius_redo` |
| `commands/dispatch.rs:492` | `octavius_batch_begin` | retire at cutover | `octavius_batch_begin` |
| `commands/dispatch.rs:502` | `octavius_batch_end` | retire at cutover | `octavius_batch_end` |
| `commands/dispatch.rs:524` | `octavius_batch_cancel` | retire at cutover | `octavius_batch_cancel` |
| `commands/dispatch.rs:582` | `octavius_clipboard_copy` | clipboard only | `octavius_clipboard_copy` |
| `commands/dispatch.rs:589` | `octavius_clipboard_paste` | content wrapper | `octavius_clipboard_paste → dispatch_content` |
| `commands/dispatch.rs:605` | `octavius_clipboard_cut` | content wrapper | `octavius_clipboard_cut → dispatch_content` |
| `commands/dispatch.rs:619` | `octavius_effect_copy` | clipboard only | `octavius_effect_copy` |
| `commands/dispatch.rs:628` | `octavius_effect_copy_all` | clipboard only | `octavius_effect_copy_all` |
| `commands/dispatch.rs:634` | `octavius_effect_paste` | content wrapper | `octavius_effect_paste → dispatch_content` |
| `commands/dispatch.rs:640` | `octavius_keyframe_add` | content wrapper | `octavius_keyframe_add → dispatch_content` |
| `commands/dispatch.rs:666` | `octavius_keyframe_update` | content wrapper | `octavius_keyframe_update → dispatch_content` |
| `commands/dispatch.rs:690` | `octavius_keyframe_remove` | content wrapper | `octavius_keyframe_remove → dispatch_content` |
| `commands/dispatch.rs:710` | `octavius_keyframe_move` | content wrapper | `octavius_keyframe_move → dispatch_content` |
| `commands/dispatch.rs:732` | `octavius_mask_add` | content wrapper | `octavius_mask_add → dispatch_content` |
| `commands/dispatch.rs:752` | `octavius_mask_update` | content wrapper | `octavius_mask_update → dispatch_content` |
| `commands/dispatch.rs:774` | `octavius_mask_remove` | content wrapper | `octavius_mask_remove → dispatch_content` |
| `commands/dispatch.rs:795` | `octavius_shape_add` | content wrapper | `octavius_shape_add → dispatch_content` |
| `commands/dispatch.rs:815` | `octavius_undo_redo_state` | read / inspect | `octavius_undo_redo_state` |
| `commands/dispatch.rs:835` | `octavius_dispatch_batch_fenced` | content | `octavius_dispatch_batch_fenced` |
| `commands/dispatch.rs:876` | `octavius_project_envelope` | read / inspect | `octavius_project_envelope` |
| `commands/dispatch.rs:885` | `octavius_transaction_status` | read / inspect | `octavius_transaction_status` |
| `commands/dispatch.rs:903` | `octavius_dispatch_fenced` | content | `octavius_dispatch_fenced` |
| `commands/mask_intel.rs:39` | `octavius_mask_segment_frame` | read / runtime only | `octavius_mask_segment_frame` |
| `commands/mask_intel.rs:284` | `octavius_mask_track_sequence` | read / inspect | `octavius_mask_track_sequence` |
| `commands/media.rs:640` | `octavius_import_media` | async media commit | `octavius_import_media → register_prepared_media` |
| `commands/media.rs:879` | `octavius_ingest_blob_finish` | async media commit | `octavius_ingest_blob_finish → import_stored_media_as → import_stored_media_as_with_cancel → import_stored_media_as_with_cancel_timed → register_prepared_media` |
| `commands/media.rs:1007` | `octavius_extract_audio` | async media commit | `octavius_extract_audio` |
| `commands/media.rs:1309` | `octavius_drop_media` | synchronous import/drop | `octavius_drop_media` |
| `commands/media.rs:1348` | `octavius_get_media` | read / inspect | `octavius_get_media` |
| `commands/playback.rs:150` | `octavius_playback_play` | transport | `octavius_playback_play → transport_play_checked` |
| `commands/playback.rs:181` | `octavius_playback_pause` | transport | `octavius_playback_pause → transport_pause` |
| `commands/playback.rs:194` | `octavius_playback_stop` | transport | `octavius_playback_stop → transport_stop` |
| `commands/playback.rs:205` | `octavius_playback_seek` | transport | `octavius_playback_seek → transport_seek_with_origin` |
| `commands/playback.rs:229` | `octavius_playback_step_frame` | transport | `octavius_playback_step_frame → transport_step_frame` |
| `commands/playback.rs:236` | `octavius_playback_set_rate` | transport | `octavius_playback_set_rate → transport_set_rate` |
| `commands/playback.rs:270` | `octavius_playback_tick` | transport | `octavius_playback_tick → transport_tick` |
| `commands/playback.rs:283` | `octavius_playback_sync_from_store` | transport | `octavius_playback_sync_from_store → transport_sync_from_store` |
| `commands/preview.rs:246` | `octavius_evaluate_scene` | read / inspect | `octavius_evaluate_scene` |
| `commands/preview.rs:256` | `octavius_evaluate_scene_at_playhead` | read / inspect | `octavius_evaluate_scene_at_playhead` |
| `commands/project.rs:12` | `octavius_new_project` | replacement / Save owner | `octavius_new_project` |
| `commands/project.rs:126` | `octavius_project_save` | persistence metadata / Save owner | `octavius_project_save → save_project_to_path_async` |
| `commands/project.rs:145` | `octavius_project_save_copy` | persistence metadata / Save owner | `octavius_project_save_copy → save_project_to_path_async` |
| `commands/project.rs:160` | `octavius_project_save_current` | persistence metadata / Save owner | `octavius_project_save_current → save_project_to_path_async` |
| `commands/project.rs:215` | `octavius_project_load` | replacement / Save owner | `octavius_project_load` |
| `commands/project.rs:304` | `octavius_project_hydrate` | replacement / Save owner | `octavius_project_hydrate` |
| `commands/project.rs:464` | `octavius_get_project` | read / inspect | `octavius_get_project` |
| `commands/project.rs:475` | `octavius_store_revision` | read / inspect | `octavius_store_revision` |
| `commands/system.rs:160` | `octavius_perf_snapshot` | read / inspect | `octavius_perf_snapshot` |
| `commands/track_forward.rs:21` | `octavius_track_forward_selection` | read / inspect | `octavius_track_forward_selection` |
| `commands/vcs.rs:98` | `octavius_vcs_current_state` | read / inspect | `octavius_vcs_current_state` |
| `commands/vcs.rs:135` | `octavius_vcs_save_version` | persistence metadata / Save owner | `octavius_vcs_save_version` |
| `commands/vcs.rs:226` | `octavius_vcs_compare_versions` | read / inspect | `octavius_vcs_compare_versions` |
| `commands/vcs.rs:250` | `octavius_vcs_switch_branch` | replacement / Save owner | `octavius_vcs_switch_branch → hydrate_and_broadcast` |
| `commands/vcs.rs:323` | `octavius_vcs_restore_version` | replacement / Save owner | `octavius_vcs_restore_version → hydrate_and_broadcast` |
| `commands/vcs.rs:427` | `octavius_vcs_combine_branches` | replacement / Save owner | `octavius_vcs_combine_branches → hydrate_and_broadcast` |
| `commands/vcs.rs:514` | `octavius_vcs_rollback_branch` | replacement / Save owner | `octavius_vcs_rollback_branch → hydrate_and_broadcast` |
| `commands/vcs.rs:550` | `octavius_vcs_recover_candidate` | replacement / Save owner | `octavius_vcs_recover_candidate → hydrate_and_broadcast` |
| `commands/vcs.rs:609` | `octavius_vcs_trigger_recovery_snapshot` | persistence metadata / Save owner | `octavius_vcs_trigger_recovery_snapshot` |
| `commands/vcs.rs:805` | `octavius_vcs_revert_commit` | replacement / Save owner | `octavius_vcs_revert_commit → apply_delta_response → hydrate_and_broadcast` |
| `commands/vcs.rs:821` | `octavius_vcs_cherry_pick` | replacement / Save owner | `octavius_vcs_cherry_pick → apply_delta_response → hydrate_and_broadcast` |
| `commands/vcs.rs:976` | `octavius_vcs_abandon_conflict` | replacement / Save owner | `octavius_vcs_abandon_conflict → hydrate_and_broadcast` |
| `commands/vcs.rs:1007` | `octavius_vcs_resolve_conflict` | replacement / Save owner | `octavius_vcs_resolve_conflict → hydrate_and_broadcast` |


## Final classification

See the [handoff verdict](EDIT_BATCH_OWNERSHIP_HANDOFF.md#final-classification) for every change and its gate. Only the read-only TypeScript accessor is ready after explicit authorization. The remaining proposals require source, runtime, product/API or owner qualification. No production implementation is authorized.
