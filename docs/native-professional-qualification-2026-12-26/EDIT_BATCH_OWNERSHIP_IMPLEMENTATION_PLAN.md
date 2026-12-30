# Edit-batch ownership implementation plan

## Status and scope

**Confirmed defect. Planning only.** The legacy batch stack can restore the wrong checkpoint when independent edits overlap. The existing fenced batch API is the foundation for the correction. It supports atomic submission of a completed gesture, subject to the safeguards below.

This document records the read-only investigation and proposed implementation. No production code or tests were changed as part of the investigation. Implementation must wait for the Save / Project Switch ownership task to complete and for explicit authorization. Confirm the current checkout and file ownership before starting.

The scope is edit-batch ownership, its callers, and the boundaries needed to preserve history and project identity. Retain the existing Store, command reducer, history, projection transactions and receipt mechanisms. Do not introduce a second Store or transaction manager.

Primary evidence is [NATIVE_BATCH_REPRO.md](NATIVE_BATCH_REPRO.md), [the native harness](verify-native-batch-ownership.rs), [current-source build evidence](CURRENT_SOURCE_BUILD.md), [IPC and reconciliation evidence](IPC_AND_RECONCILIATION.md), and [Save ownership finding](SAVE_SWITCH_OWNERSHIP.md).

## Reproduction and evidence

The existing native harness uses `Store::new("original")` and the default video track. It opens A, renames the project, opens independent B, solos the track, cancels A with restore, then ends B.

| Boundary | Project name | Track solo | Ownership interpretation |
| --- | --- | --- | --- |
| Initial | `original` | `false` | No batch |
| A begins and renames | `gesture A` | `false` | A owns the rename |
| B begins and solos | `gesture A` | `true` | B owns the solo |
| A cancels with restore | `gesture A` | `false` | Legacy stack restores B's checkpoint |
| B ends | `gesture A` | `false` | Legacy stack publishes A's rename |
| Required final state | `original` | `true` | Only B's accepted edit survives |

The harness exits successfully by asserting the defective behavior. The December 26 current-source application build reproduced it. The present `dispatch.rs` SHA-256 matches the recorded `40BC1398A409342295E18DFF5378D5C9B6BA075EA96686C4E5889F5B9DCFC427`. The investigation reused this evidence and inspected current source. It did not rebuild or rerun the harness. Desktop frequency and actual pointer scheduling remain unverified.

For regression, use the same starting project and distinct operations. Assert both the final project and history, revision and receipt state. Exercise the opposite close order and cancellation without restore separately.

## Root cause and invariants

The native Store has a single `batch_depth`, an outer `batch_before`, and a LIFO `batch_checkpoints` stack. Checkpoints include the project, accumulated clip edits and audio-structure flag. None identifies an independent caller. The Store mutex serializes individual IPC calls while leaving a batch open between calls. A close or cancel therefore acts on whichever batch is currently on top.

Synchronous helpers that hold exclusive `&mut Store` and close in reverse order have genuine nesting. Independently scheduled gestures and tasks have no such guarantee. A local boolean per gesture wrapper cannot establish ownership of the shared native stack. Reusing the same effect singleton also permits one control to end another control's gesture.

Nested `cancel(true)` restores the latest checkpoint and its edit bookkeeping. Outer `cancel(true)` restores the outer snapshot and bumps the revision. Nested `cancel(false)` keeps changes in the enclosing batch. Outer `cancel(false)` retains changes while discarding bookkeeping without the normal history entry or revision bump. Define and test the replacement contract explicitly before removing this behavior.

The outer `end_batch` attempts a reversible clip or parameter diff, checks that it reproduces the complete project, and otherwise uses a snapshot. It records one undo entry and bumps revision when the project differs. Incorrect ownership can therefore corrupt history and dirty-state tracking even if the visible result looks plausible.

`replace_project` clears the batch stack, history and receipts and advances the epoch. A late identity-free close is harmless only if no new batch exists. If B has started a new batch, a close from A can operate on B. The guarded `replace_project_lifecycle` rejects an open batch, but several production lifecycle paths call `replace_project` directly.

## Source map

Paths below are relative to the repository root. Line numbers describe the inspected checkout and should be checked again after the Save task.

| Source | Entry points and responsibility |
| --- | --- |
| `rust/engine/crates/octavius-app/src/dispatch.rs` | Store fields at 26–85, dispatch at 123, begin at 472, end at 490, cancel at 621, undo/redo at 670, replacement at 730 |
| `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` | Fence and receipt types at 24–85, atomic batch at 158, receipt lookup at 256, single-command dispatch at 284, fenced history at 447, rollback and guarded replacement at 474–495 |
| `apps/desktop/src-tauri/src/commands/dispatch.rs` | Legacy begin/end/cancel at 492–528, history endpoints at 451–473, fenced batch and receipt status at 830–883 |
| `apps/editor-ui/src/features/editor/engine/engine-core/store.ts` | Local batch snapshots, end and cancellation at 443–567 |
| `apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts` | Per-instance open flag and legacy native endpoints at 45–50 and 70–133 |
| `apps/editor-ui/src/features/editor/bridge/native-content-driver.ts` | Fenced batch submission at 595, legacy endpoints at 637–657, mailbox and receipt recovery |
| `apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts` | `commitProjectionBatch` submits a completed draft and records its receipt |
| `apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts` | Local identity, project generation, latest-target checks, settlement and guarded reconciliation |
| `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts` | Native task batch flag at 191–207, command and batch routing at 255–550 |
| `apps/editor-ui/src/features/editor/bridge/project-switch.ts` | Frontend switch barrier and generation |
| `apps/editor-ui/src/features/editor/bridge/native-history-actions.ts` | Shared keyboard, menu and toolbar undo/redo, native result hydration |
| `apps/desktop/src-tauri/src/commands/project.rs` | New, load, hydrate and asynchronous save ownership at 23, 169–204, 239 and 315 |
| `apps/desktop/src-tauri/src/commands/vcs.rs` | Replacement through `hydrate_and_broadcast` at 62 |

## Fence sufficiency and limits

`dispatch_batch_fenced` validates the expected epoch and revision, checks the transaction UUID and payload digest, refuses an already open legacy batch, and runs the command list under one native lock. A failed member cancels the batch and restores the prior revision and change metadata. Successful changes use one history boundary. A repeated matching request returns the recorded receipt. Reuse with a different payload or base is rejected.

This is sufficient for a completed, supported command list. It does not provide an identity for an incremental legacy batch that remains open across IPC calls.

Migration must account for the following limits.

1. `dispatch_fenced` currently allows content to enter an open legacy batch. A successful single-command receipt can therefore describe an edit that a different caller later rolls back. Legacy `dispatch` also permits unrelated content to enter the batch.
2. The batch receipt currently has no entity ID mappings. The single-command path has split-specific mappings. Preserve dependent command identity when migrating split or other ID-generating flows.
3. The receipt log holds at most 256 entries and is cleared on project replacement. An unknown receipt cannot prove non-execution. Query the same ID, then reconcile if the outcome remains unknown.
4. The frontend filters UI-only and preview-blocked commands before submission. A receipt covers the submitted commands only. Validate the intended list and surface any blocked required command.
5. Projection transactions retain a starting revision and frontend generation, while the router submits its confirmed fence when the mailbox runs. A queued stale draft must be checked against its originating project and relevant preconditions. Reject or explicitly re-plan conflicts before applying them.
6. A fenced history method can return the unchanged fence when undo or redo refuses an open batch. Expose an affirmative result for an actual history action.
7. `rollback_batch` restores the outer snapshot and preserves the fence. It is appropriate for the atomic operation that owns the lock. It cannot safely roll back an arbitrary independent caller.

## Affected caller inventory

The UI paths in this section are relative to `apps/editor-ui/src/features/editor/`. Direct callers and wrapper clients are listed separately. Other content commands can also be absorbed while a legacy batch is open, even when they never call a batch API themselves.

### Gesture owners and controls

| Source | Use |
| --- | --- |
| `bridge/native-gesture-batch.ts` | Legacy begin/end/cancel wrapper and shared effect instance |
| `player/effect-drag.ts` | Effect begin, preview tick and end |
| `store/use-keyframe-store.ts` | Separate keyframe gesture instance and begin/end/cancel exports |
| `curves/use-curve-staging.ts` | Native draft path plus legacy fallback, reset, revert and unmount |
| `player/mask-overlay-host.tsx` | Mask deletion and drag begin/end |
| `control-item/common/mask-editor.tsx` | Grouped mask deletion |
| `rotoscope/bridge/matte-revision.ts` | Matte revision uses the shared effect gesture instance |

Effect gesture clients include `panels/effect-controls-panel.tsx`, `panels/effect-controls/effect-controls-inner.tsx`, and the following files under `panels/components/`.

- `asccdl-panel.tsx`, `camera-blur-panel.tsx`, `color-balance-panel.tsx`
- `color-controls/part_01.tsx` through `color-controls/part_04.tsx`
- `directional-blur-panel.tsx`, `extract-panel.tsx`, `gaussian-blur-panel.tsx`
- `reduce-flicker-panel.tsx`, `tint-panel.tsx`, `unsharp-mask-panel.tsx`

Keyframe gesture clients include `curves/graph/curve-tab.tsx`, `panels/effect-controls-panel.tsx`, and `panels/components/effect-keyframe-control.tsx`, `keyframe-timeline-lane.tsx`, `selected-keyframe-detail.tsx` and `transform-section.tsx`. `panels/components/audio-fx/rotary-control.tsx` receives gesture callbacks through props. Preserve ownership through the parent callback wiring, including wheel and keyboard gestures.

### Timeline, menu, source and task callers

| Source | Use and migration concern |
| --- | --- |
| `timeline/timeline-drag-session.ts:347–515` | Local-only batch for web drag. Native drag already uses a projection transaction and fenced commit. The exported legacy mirror fallback at 120 is referenced by tests. |
| `timeline/timeline-trim-handler.ts:40–141` | Local-only trim batch and native fenced draft, including Escape |
| `timeline/timeline.tsx:264–270,734–746` | Local paste grouping and both transition resize handles with native legacy begin/end |
| `timeline/track-headers/part_02.tsx:120–522` | Delete tracks, toggle all output and grouped header operations |
| `timeline/auto-cut-silence-panel.tsx:271–288` | Local batch spans awaited work |
| `menu-bar.tsx:799–830` | Menu paste uses direct native begin, dispatch and cancel |
| `panels/source-monitor/source-edit.ts:219–247` | Source insert/overwrite local group and native replay |
| `engine/audio-range-replay.ts:137–167` | Replay helper with native batch dependencies and ID translation |
| `ai/runtime/agent-tasks.ts:154–162,863–911` | Task-level batch spans asynchronous tool calls and abort |
| `bridge/dispatch-facade.ts:191–207,476–550` | Global native task flag and legacy fallback for batch dispatch |

The direct AI tool callers are listed below. Some already submit a fenced command list through `dispatchEditorCommands` while also opening a local legacy batch. Preserve the intended single undo boundary without nesting unrelated work.

| Source | Operation |
| --- | --- |
| `ai/tools/ai-tools.ts:242–250` | Silence removal |
| `ai/tools/agent-tools.ts:197–217` | Speed ramp |
| `ai/tools/track-tools.ts:133–160` | Track creation |
| `ai/tools/timeline-tools.ts:85–96` | Linked clip trim |
| `ai/tools/clip-ops-tools.ts:167–177` | Linked clip enable/disable |
| `ai/tools/render-tools.ts:67–90` | Attribute paste |
| `ai/tools/audio-tools/part_02.ts:343–394,534–547` | Ducking and reset |
| `ai/tools/media-tools.ts:100–108` | Clip movement |

### Native internal callers

| Source | Assessment |
| --- | --- |
| `rust/engine/crates/octavius-app/src/dispatch.rs:361–389` | Synchronous clipboard paste helper |
| `rust/engine/crates/octavius-app/src/timeline_ops/drop.rs:459–542` | Synchronous external drop helper |
| `rust/engine/crates/octavius-app/src/text_ops.rs:90–117` | Synchronous text and caption helpers. Preserve text behavior. |
| `apps/desktop/src-tauri/src/commands/clipping_import.rs:100–148` | Import groups work under the Store lock, including rollback on failure |
| `apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs:823–851` | Browser import under Store lock. A fallible hash after begin can return without closing the batch. The import error branch ends the batch. |

`dispatch_batch_fenced` itself uses the legacy primitives internally while the lock is held. Preserve that distinction. Test and example callers are not production owners. The source inventory covers direct references and the identified wrappers. Dynamic callback wiring still needs integration verification.

## Minimal implementation specification

### 1. Establish native admission rules

Reject external content dispatch into an open unowned legacy batch, including the single-command fenced path and any remaining public unfenced dispatch path. Return an explicit busy or conflict result. Keep synchronous nested helpers available within the same exclusive Store operation. Audit direct native mutation endpoints for equivalent admission behavior.

Preserve the existing atomic fenced batch checks, rollback and idempotency. Test that a failed member cannot leave partial project, history, revision or audio state. Check store-local clipboard effects and generated IDs before admitting commands that depend on them. Keep unsupported operations explicit.

### 2. Migrate independent gestures

Use the existing projection transaction and `commitProjectionBatch` for completed gestures. Give each interaction its own identity, originating project generation and draft. Pointer release, Escape, unmount and keyboard completion must resolve that interaction only. Cancel discards its own draft and must never restore a whole-project snapshot over a separate accepted edit.

Preserve live preview while editing. Prefer local draft updates followed by one atomic native commit. Where native live preview is essential, establish the minimum owner-aware contract in the existing Store and prove its cancellation behavior before enabling it. The existing receipt API alone does not supply incremental ownership.

Keep one undo entry per intended gesture. For competing drafts, validate the originating project and relevant targets before commit. Reject stale changes or explicitly re-plan them. Do not silently apply an old whole-object patch to newer state.

### 3. Migrate remaining callers

Move menu paste, source insert/overwrite, transition resize, track controls, masks, curve fallback and AI task grouping to the fenced route where feasible. Collect commands in order and submit them as one intent when their dependencies permit it. For split-generated IDs, use authoritative mappings or a supported deterministic command contract before submitting dependent operations.

For long-running AI tasks, decide whether the task can collect commands before native commit. If immediate native confirmation is required, specify the smallest owner-aware extension and its conflict policy. Preserve failure reporting and the intended undo granularity. Do not leave the global task flag as an ownership substitute.

Retain synchronous native grouping under exclusive access. Ensure import error paths close or roll back correctly, including errors before the first mutation. Remove the legacy public IPC endpoints and frontend wrappers only after all production callers have migrated or have a documented safe boundary.

### 4. Fence lifecycle and reconciliation

Bind queued work to its originating native epoch and frontend generation. Check again at execution, not only at enqueue. On a lost reply, query the same transaction ID. On an unknown result, reconcile against the authoritative envelope without blindly replaying the edit. Settle projection transactions on success, rejection, exception and cancellation.

Use the existing project-switch barrier and guarded lifecycle contract where appropriate. Late closes and stale commits must be harmless after replacement, even if the new project has already started editing. Ensure reconciliation cannot overwrite a newer draft or project.

## Save / Project Switch dependency

The [Save ownership correction](SAVE_SWITCH_OWNERSHIP.md) owns the asynchronous save completion and project path/recovery state. It should establish project generation, captured revision and operation ownership. During an open legacy batch, `store.project` can contain working edits while the content revision remains unchanged.

Coordinate the persistence contract before implementation. Prefer saving committed state, or explicitly defer/reject save until the active operation settles if the current Store cannot expose a committed snapshot safely. Do not mark a newer revision clean when an older snapshot finishes. A save for A must never alter B's path, dirty state or recovery ownership.

Verify the Save owner's completed diff and tests before changing shared lifecycle code. This plan does not establish that the Save task has completed.

## Regression test matrix

| Scenario | Required result |
| --- | --- |
| A begins, B begins, A cancels, B commits | Only B survives |
| A begins, B begins, B cancels, A commits | Only A survives |
| Both commit in either order | Both survive or a clear conflict is returned |
| Both cancel in either order | Original state remains |
| Nested synchronous helper succeeds or fails | Correct outer state and one intended undo entry |
| Cancel without restore | Defined history and revision behavior, with no silent untracked mutation |
| Effect and keyframe gestures overlap | Neither closes or restores the other |
| Two effect controls overlap | Each retains its own identity |
| Timeline move, trim and transition resize | Correct commit, Escape and unmount behavior |
| Menu and keyboard paste | Equivalent project and undo results |
| AI task abort while another edit commits | Only the task's own draft is discarded |
| Fenced member fails after an earlier member succeeds | No partial project or history change, and original fence restored |
| Same transaction replay | Same receipt, no second edit |
| Same ID with different payload or base | Explicit rejection |
| Stale fence or competing draft | Explicit rejection or validated re-plan |
| Lost reply, expired receipt or status failure | Recover by ID when possible, otherwise reconcile without blind retry |
| Split followed by dependent command | Correct authoritative IDs and one intended history boundary |
| Undo/redo during pending gesture | Explicit outcome, correct history and revision |
| Replace A with B before commit or cancel | No mutation of B, including after B starts its own edit |
| Save during a gesture or edits during save | Defined snapshot policy and correct dirty/recovery ownership |
| Native import failure, including hash failure | No stranded batch or partial unintended publication |
| Reload after commit, undo and redo | Persisted project matches the expected state |

## Stage-by-stage verification

This is mandatory for qualification. Capture the same input and compare equivalent states at each boundary.

| Stage | Evidence to record |
| --- | --- |
| Input | Project identity, epoch, base revision, gesture ID, ordered commands and expected result |
| Local draft | Target identity, draft changes, generation and cancellation state |
| Transport | Exact submitted commands, transaction ID, expected fence, filtering and ordering |
| Native execution | Admission result, receipt outcome, resulting fence, project state and history depth |
| Reconciliation | Local projection after receipt or failure, active generation, settled transactions |
| Final output | Undo/redo result, saved file and reopened project when persistence is involved |

Compare the same project generation, revision and command sequence. Record the first incorrect boundary. A correct UI preview alone does not establish native correctness, and a correct receipt alone does not establish persisted correctness.

Reuse the existing native reproduction and focused fenced tests. After authorization, run targeted native, frontend and IPC tests for the changed paths. Use controlled scheduling for overlap and lost-reply tests. Desktop interaction, packaged behavior and device-level preview remain unverified until exercised. Record any unverified controls explicitly.

## Protected files and coordination

- Reserve `apps/desktop/src-tauri/src/commands/project.rs` and related save/recovery ownership changes for the Save task owner until completion.
- Coordinate shared changes in `dispatch.rs`, `dispatch_fenced.rs`, `commands/dispatch.rs` and the frontend bridge modules before editing.
- Preserve existing working-tree changes. The inspected tree includes text, preview, audio and timeline modifications. `editor.tsx`, text panels and native `text_ops.rs` are outside the proposed behavioral scope.
- Check current diffs and active ownership again before work. Do not overwrite, revert or stage another owner's changes.

## Acceptance criteria

1. Independent operations cannot consume another operation's checkpoint or close its gesture.
2. Genuine synchronous nesting remains correct and produces the intended history boundary.
3. Committed edits survive unrelated cancellation, and undo/redo restore the intended states.
4. All public legacy callers are migrated or contained behind an explicitly safe boundary.
5. Stale work cannot modify a replacement project or its save metadata.
6. Rejected, failed and uncertain operations leave no partial publication or stranded batch. Local and native state converge.
7. The regression matrix passes at the applicable boundaries, with remaining unverified controls documented.
8. Stage-by-stage evidence verifies native state, local projection, history and persisted output where applicable.

**Authorization gate** — Wait for the Save ownership task to complete and for explicit authorization before taking implementation ownership.
