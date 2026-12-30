# Edit-batch ownership correction specification

## Decision and authorization

**Planning only. No implementation is authorized.** This specification supplements the [implementation plan](EDIT_BATCH_OWNERSHIP_IMPLEMENTATION_PLAN.md) and the accepted caller matrix. Preserve both. The December 26 [native reproduction](NATIVE_BATCH_REPRO.md) proves the legacy ownership defect. The [Save finding](SAVE_SWITCH_OWNERSHIP.md) remains a separate owner's work.

The source excerpts and candidate diffs below describe the inspected checkout. The diffs are proposals for the indicated cutover stages. They have not been compiled or tested. No production code, tests, configuration, caption/text files, or Save-owned files were changed for this specification. Wait for explicit authorization and independent verification of the Save correction before implementation.

The governing rule is stage-by-stage verification. Follow the same project epoch, revision, commands and target through input, local draft, IPC, native execution, preview, history, and persistence. Identify the first incorrect boundary.

## 1. Native admission and ownership

### Original files and functions

The source appendix contains the current implementations of `Store::dispatch`, `begin_batch`, `end_batch`, `cancel_batch`, `replace_project`, `dispatch_batch_fenced`, `dispatch_fenced`, `rollback_batch`, `replace_project_lifecycle`, and the Tauri dispatch and legacy batch endpoints. It also records the source hashes. The `Store` methods are in `rust/engine/crates/octavius-app/src/dispatch.rs` and `dispatch_fenced.rs`. The IPC endpoints are in `apps/desktop/src-tauri/src/commands/dispatch.rs`.

### Defect-producing control flow and root cause

`begin_batch` pushes a project checkpoint when depth is nonzero. `cancel_batch` pops that checkpoint without an owner argument. The legacy Tauri begin, end and cancel endpoints take the Store lock only for their individual calls. The ordinary IPC dispatch and `dispatch_content` call `store.dispatch(cmd)` under a new lock. Consequently an unrelated command can join an open batch. A late end or cancel can consume another caller's checkpoint, including after project replacement and a new begin.

`dispatch_batch_fenced` already rejects `in_batch()` and holds the Store lock through its entire command list. Its inner calls use `self.dispatch`, which is the legitimate synchronous nesting path. `dispatch_fenced` only checks the poisoned condition before its content branch calls `self.dispatch(cmd)` inside an existing batch. A committed receipt can therefore precede a later rollback. The existing error type is `StoreError::BatchInProgress` in `dispatch_fenced.rs:96–108`.

### Evidence and corrected execution

The existing `verify-native-batch-ownership.rs` asserts `name=gesture A, solo=false` after A cancels and B ends. The expected independent result is `name=original, solo=true`. `CURRENT_SOURCE_BUILD.md` records a current-source build reproduction. The source and the previous build evidence establish the defect. Desktop overlap frequency remains unmeasured.

The candidate **final cutover** diff in Appendix B removes identity-free IPC registration and handlers, guards external dispatch under the same lock as execution, and guards single-command fenced dispatch. It leaves `Store::dispatch` and the batch primitives available to synchronous helpers. A batch's internal dispatch calls never re-enter the external admission checks. Matching stored receipts can still be returned before the single-command guard without mutating state.

The guard rejects all fenced or legacy external dispatch while a residual batch is open, including transport/UI commands. This is conservative. It is suitable only after all cross-IPC batch callers are migrated and the residual batch is an abnormal condition. Verify playback and any direct Store writers before shipping. Do not deploy this guard while legacy gestures still rely on external dispatch during an open batch.

Removing the identity-free endpoints prevents stale IPC closes from consuming a new batch. Native `replace_project` still advances epoch and clears the stack, history and receipts. The existing guarded replacement refuses an open batch. Save-owned lifecycle entry points require separate coordination. No change to `project.rs` is proposed here.

### Failure and metadata contract

On failed fenced members, the existing implementation calls `cancel_batch(true)` under the same lock and restores `revision`, `lineage_revision`, `audio_revision` and `last_changed`. The receipt is `NoOp` and is recorded for the submitted ID. History is not pushed until `end_batch`. The batch rejects clipboard operations and lifecycle commands before mutation. Do not expand the accepted command classes without proving rollback of their additional state.

The candidate leaves synchronous `begin_batch` and `end_batch` unchanged. Synchronous helper failures still need their own audit. In particular, the browser import hash can fail after opening a batch. Move fallible preparation before begin and cancel project changes on import failure. Filesystem effects require separate cleanup policy.

### Regression specification

Proposed tests in `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` and `apps/desktop/src-tauri/src/tests/` after authorization

| Proposed test | Sequence and expected result |
| --- | --- |
| `external_fenced_command_rejects_open_batch` | Open legacy batch, change name, submit different fenced command at the same fence. Expect `BatchInProgress`, unchanged working project, no new receipt or history. Close original batch and verify one undo. |
| `external_legacy_dispatch_rejects_open_batch` | Open a batch through the Store test fixture, call each external IPC dispatch path. Expect rejection without mutation, revision or audio change. Verify synchronous helper calls still work under exclusive access. |
| `fenced_batch_failure_restores_all_metadata` | Submit a valid rename followed by a rejected command. Check original project, history, revision, audio revision and changed slices. Receipt is `NoOp`; replay does not mutate. |
| `fenced_batch_internal_dispatch_remains_allowed` | Submit two supported edits in one fenced batch. Expect one history entry, one revision bump if state changes, committed receipt, correct undo/redo. |
| `replacement_rejects_old_fence` | Capture A fence, replace with B, submit A command. Expect `StateDiverged`, B unchanged. Verify old IPC close commands are unregistered after cutover. |

Existing evidence includes `fenced_gesture_is_atomic_idempotent_and_undoable`, `fenced_gesture_never_joins_an_unowned_batch_or_stale_fence`, and `rollback_batch_preserves_epoch_while_lifecycle_replace_advances_it`. Run after authorization with `cargo test --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-app --lib dispatch_fenced -- --test-threads=1`. No new test was executed for this specification.

## 2. Individual gesture ownership

### Original files and functions

`player/effect-drag.ts` contains `beginEffectDrag`, `tickEffectDrag`, `endEffectDrag`. `bridge/native-gesture-batch.ts` contains `createGestureBatch` and the shared `editGestureBatch`. `store/use-keyframe-store.ts` contains `mirrorKeyframeOp`, `syncToEngine` and the keyframe gesture singleton. `curves/use-curve-staging.ts` contains `useCurveStaging`. `player/mask-overlay-host.tsx` contains `handleDragStart`, `handleDragEnd` and `handleMaskChange`.

### Defect, reproduction and root cause

Effect and keyframe wrappers retain separate booleans but send identity-free native begin/end/cancel calls. Effect controls also share one instance. Start effect A, start keyframe B, then cancel A. The Store pops B's checkpoint. A stale unmount can also end a newer effect gesture. The existing native reproduction proves the stack failure, while the source trace establishes these paths. Physical desktop overlap is unverified.

The curve hook already uses a `ProjectionTransaction` on its native path and commits a whole track. Its fallback still uses the legacy stack. The mask overlay begins a local batch while mask changes flow through callbacks. Its native preview needs qualification. The keyframe store additionally sends per-key native commands directly, which cannot be cancelled by discarding a local draft.

### Exact patch design and unresolved API decision

The existing `ProjectionTransaction` identifies a local draft and the latest target. `commitProjectionBatch` accepts a transaction and ordered commands. It does not carry incremental native ownership or an originating native epoch to execution. Replacing a shared boolean alone would leave the defect.

Choose and qualify one of these approaches before writing the gesture patch

1. **Deferred native commit** — retain a transaction per mounted control and pointer/keyboard interaction, stage updates locally, submit the final command list once, and settle in all paths. Use this only if the native renderer and audio preview can display equivalent draft values. The current curve and timeline draft paths provide patterns. A plain local update does not prove native preview equivalence.
2. **Owner-aware native preview** — extend the existing native preview boundary with an operation identity, project epoch, target, and base revision. Preview updates must remain scoped to that owner. Commit validates the base and publishes once. Cancel removes only that owner's preview. Define collision behavior for two owners editing the same target. This requires an explicit API design and tests before a concrete Rust/TypeScript signature can be safely specified.

For `effect-drag.ts`, replace the global begin/end dependency with per-control ownership and scope the preview-active lifetime to all active owners. Each control must retain its own handle through pointer, wheel and keyboard completion. Update all clients in the accepted matrix together. Test a stale unmount while another effect row is active.

For `native-gesture-batch.ts`, retire the native begin/end/cancel defaults after all clients migrate. Keep local-only synchronous grouping where appropriate. No final replacement signature is asserted until the preview decision is resolved.

For `use-keyframe-store.ts`, route a completed track or ordered key edits through the chosen owner. Do not send both per-key native writes and a final full-track write. Preserve key IDs and the local keyframe store's synchronization. A failed older operation must not restore over a newer track. Test move/cancel alongside an accepted effect edit, plus audio preview at the same clip-local time.

For `use-curve-staging.ts`, preserve the current native draft/commit path, settle on every exit and reject a stale property or generation. Remove only the obsolete legacy fallback after confirming the web path still has one undo entry. Test property change, reset, unmount and stale completion.

For `mask-overlay-host.tsx`, capture clip/mask identity at drag start, collect final mask and associated track changes, and finish only that owner on release. On cancellation discard only that draft. Confirm the native mask preview and tracking coordinates before replacing intermediate native updates. Test selection change and unmount during drag.

### Expected execution and regression

Propose frontend tests in the existing `apps/editor-ui/tests/` suite. Start A, start B, cancel A, commit B, then undo B. A's cancellation must leave B's accepted value and one undo entry. Repeat with the reverse close order, same-target conflicts, project replacement and lost replies. Compare actual native preview frames or audio state at the same target and time, then compare the final native project and history. These tests and preview measurements remain unexecuted.

## 3. Asynchronous tasks and synchronous groups

### Original files and functions

`bridge/dispatch-facade.ts` has `beginNativeTaskBatch`, `endNativeTaskBatch` and `mirrorOrderedBatch`. `ai/runtime/agent-tasks.ts` has `withAgentTaskEnvelope` and `endAgentTask`. `timeline/auto-cut-silence-panel.tsx` has `handleApply`. `ai/tools/timeline-tools.ts` has `trim_clip.execute`. `engine/audio-range-replay.ts` has `replayRecordedBatch`, `matchMinted` and `rewriteCommandIds`.

### Defect and evidence

`nativeTaskBatchOpen` is global and carries no task identity. `endAgentTask` closes whichever native batch the flag describes. The local task snapshot can also contain another user's edit. Tool execution awaits native confirmation, so simply buffering all commands would change the tool contract. Auto Cut Silence opens a local batch across `await applyAutoCutSilence`. The linked trim dispatches its primary edit before opening the companion batch. Replay reads native clips between split commands to match generated IDs, then rewrites later commands. Its native begin/end/cancel span awaits.

These are source-confirmed control flows. The exact desktop interleavings remain unmeasured. The candidate diffs in Appendix B address local synchronous grouping only. They do not solve task-level ownership or generated IDs.

### Proposed correction and trade-offs

For `handleApply`, close the local group before awaiting native completion. This relies on `applyAutoCutSilence` calling `dispatchEditorCommands` before returning its promise and on that dispatcher's synchronous local loop. Preserve the ordered clip creation/link/ripple commands. Revalidate the clip and project generation after audition waits before planning. The candidate diff isolates the open-batch lifetime and still requires failure and generation qualification.

For `trim_clip.execute`, build the primary and linked commands from the pre-edit state, dispatch one ordered list and await its result. Keep web history grouping synchronous. Appendix B gives a candidate diff. The tool must report failure if native rejects the list. Verify linked timing and one undo restores the whole group.

For task-level ownership, choose between deferring edits until task completion and publishing each confirmed tool action. Deferral requires a defined staged read model for subsequent tools and accurate success reporting. Per-tool publication preserves current read-after-write behavior but changes undo granularity and cannot implement task abort by restoring a whole project. If one task-wide undo and abort are mandatory, specify owner-scoped incremental changes and conflict handling within the existing Store before migrating. Never reuse a global flag as identity. Do not remove task begin/end until this product contract is resolved.

For `replayRecordedBatch`, a single fenced list is safe only when every dependent ID can be determined before execution. `dispatch_batch_fenced` currently returns an empty mapping list. Prefer caller-supplied deterministic IDs if the specific reducer supports them. Otherwise the native batch must resolve references from earlier commands within the same locked operation and return mappings. A sequence of separately committed single-command receipts would lose atomic undo. The current descriptor matching also needs ambiguity tests. Do not invent a mapping signature until the wire contract and dependent command representations are specified.

### Regression specification

Propose `auto_cut_does_not_hold_local_batch_across_await`, `linked_trim_is_one_history_entry`, `task_abort_preserves_user_edit`, and `replay_split_resolves_dependent_ids` in the relevant `apps/editor-ui/tests/` suites. Use controllable promises to pause native completion, commit an unrelated edit, then resume or abort. Assert state, local/native history, revision and receipt, including off-shell behavior. For replay, fail on missing or ambiguous IDs before publishing. Run the focused files with `node --import tsx --test tests/<file>.test.ts` from `apps/editor-ui` after the actual tests are added. No new test files or runs exist yet.

## 4. Receipt and generated-ID contract

### Original implementation and consumers

`TransactionReceipt`, `IdMapping`, `ReceiptOutcome`, `ReceiptLookup`, and `RevisionFence` are in `dispatch_fenced.rs`. `dispatch_fenced` maps split temporary IDs after executing a single command. `dispatch_batch_fenced` returns `id_mappings: Vec::new()`. `native-content-driver.ts` submits `batchCommands` and queries transaction status after an uncertain reply. `native-projection-commit.ts` consumes the receipt outcome and result revision. `native-projection-transactions.ts` checks frontend generation and latest target, but its stored `baseRevision` is not passed to `batchCommands` as the originating fence.

### Defect and required correction

The batch router uses its current `confirmedFence` when queued work runs. That can be newer than the draft's base. An epoch/revision fence on the submitted request does not by itself validate the draft's original assumptions. The router also filters UI-only and preview-blocked commands, so receipt success applies only to the transmitted subset.

Carry the originating native fence and frontend generation through queued submission. Validate both at execution and reject or re-plan a stale draft. Keep the transaction ID stable for the exact payload and base. Query the same ID after a lost response. Receipt retention is bounded and `Unknown` cannot establish non-execution. Reconcile before asking the user to retry.

For generated IDs, evaluate deterministic input IDs first. If unavailable, extend the existing batch wire contract with explicit per-command result references and mappings, resolve them under the Store lock, and reject unresolved or ambiguous references before publication. Preserve existing single-command receipt behavior and add serialization and replay compatibility tests. This extension has no approved final signature yet.

Propose `batch_split_resolves_following_clip_reference`, `queued_draft_rejects_replaced_epoch`, `lost_reply_reuses_original_receipt`, and `unknown_receipt_does_not_replay`. Verify one undo entry, correct IDs, unchanged state on failure and no cross-project mutation. Use the native command above and the focused frontend test command after implementation.

## 5. Cutover and protected files

1. Confirm the Save owner's completed diff and independent verification. Agree on committed snapshot and dirty-state semantics. Do not modify Save-owned lifecycle files.
2. Qualify the local grouping candidates and migrate synchronous command lists. Keep local web history grouped.
3. Resolve preview equivalence and task-level semantics. Implement any agreed narrow extension in the existing Store and bridge.
4. Migrate every production caller listed in the accepted matrix. Audit direct native endpoints and test all interaction cleanup paths.
5. Apply the native admission and endpoint-retirement candidate only at the coordinated cutover. Remove frontend legacy fallbacks and update their tests in the same release. Retain synchronous native nesting.
6. Run focused native, frontend and IPC regressions, then desktop preview and save/reopen qualification. Record unverified controls explicitly.

Protected areas include caption/text work, `text_ops.rs`, Save-owned project/recovery files, and other active working-tree changes. Coordinate shared `dispatch.rs`, `dispatch_fenced.rs`, Tauri dispatch and frontend bridge ownership before edits.

## Appendix A — Exact source excerpts

The following excerpts are copied from the inspected checkout. Line numbers refer to the source files, not this document. Large functions are included where their surrounding control flow matters. Source excerpts are evidence and remain unchanged by this document.
### Source A1 — dispatch

Source `rust/engine/crates/octavius-app/src/dispatch.rs:137–279`. SHA-256 `40bc1398a409342295e18dff5378d5c9b6ba075ea96686c4e5889f5b9dcfc427`.

```rust
    pub fn dispatch(&mut self, cmd: EditorCommand) -> bool {
        if let Some(handled) = self.dispatch_store_local(&cmd) {
            return handled;
        }
        if !command_semantics(&cmd).history.is_undoable() {
            let slices = changed_slices(&cmd);
            // A selection mirror inside a batch bypasses the clip capture; keep
            // the pending merged delta complete by recording the selection the
            // gesture ended with (otherwise redo restores clips but not the
            // selection PASTE set).
            let selection_mirror = matches!(&cmd, EditorCommand::SetSelection { .. });
            let applied = reduce(&mut self.project, cmd);
            if applied {
                if selection_mirror {
                    if let Some(edits) = self.batch_edits.as_mut() {
                        if let Some(last) = edits.last_mut() {
                            last.set_selection_after(self.project.ui.selection.clone());
                        }
                    }
                }
                self.record_slices(slices);
            }
            return applied;
        }
        if let EditorCommand::UpdateEffect {
            clipId,
            effectId,
            ..
        } = &cmd
        {
            let cid = clipId.clone();
            let eid = effectId.clone();
            let before_params = self.project.clips.get(&cid).and_then(|c| {
                c.applied_effects
                    .iter()
                    .find(|e| e.id == eid)
                    .map(|e| e.params.clone())
            });
            let slices = changed_slices(&cmd);
            if !reduce(&mut self.project, cmd) {
                return false;
            }
            if self.batch_depth == 0 {
                if let Some(before) = before_params {
                    let after = self
                        .project
                        .clips
                        .get(&cid)
                        .and_then(|c| {
                            c.applied_effects
                                .iter()
                                .find(|e| e.id == eid)
                                .map(|e| e.params.clone())
                        })
                        .unwrap_or_default();
                    self.history.push_param_diff(
                        cid,
                        eid,
                        before,
                        after,
                    );
                } else {
                    self.history.push(&self.project);
                }
                self.bump_revision(false);
                self.last_changed = slices;
            } else {
                // An applied effect update inside a batch has no
                // batch-compatible inverse yet. If the accumulator survived, a
                // gesture of `MoveClip → UpdateEffect` would merge the clip
                // patch and push it, silently dropping the effect change from
                // undo. Invalidate the accumulator so `end_batch` falls back to
                // the snapshot it already holds.
                self.batch_edits = None;
                self.last_changed = vec![SLICE_PROJECT.to_string()];
            }
            return true;
        }
        let slices = changed_slices(&cmd);
        let audio_structural = audio_plan_changed(&cmd);
        if self.batch_depth > 0 && audio_structural {
            self.batch_audio_structural = true;
        }
        if self.batch_depth == 0 {
            // Cheapest exact representation first. A clip insert/delete keeps
            // only the touched clips, so an ordinary structural edit costs
            // O(touched) instead of O(project) — this is what removes the
            // quadratic timeline build and the 120x snapshot amplification.
            if let Some(capture) = capture_clip_edit(&self.project, &cmd) {
                if !reduce(&mut self.project, cmd) {
                    return false;
                }
                if let Some(edit) = finish_clip_edit(&self.project, capture) {
                    self.history.push_clip_edit(edit);
                    self.bump_revision(audio_structural);
                    self.last_changed = slices;
                }
                // If the command reduced but changed nothing (e.g. deleting an
                // id that is not present), no undo entry is manufactured: the
                // user cannot meaningfully replay a no-op.
                return true;
            }
            let before = self.project.clone();
            if !reduce(&mut self.project, cmd) {
                return false;
            }
            self.history.push(&before);
            self.bump_revision(audio_structural);
            self.last_changed = slices;
        } else {
            if let Some(capture) = capture_clip_edit(&self.project, &cmd) {
                if !reduce(&mut self.project, cmd) {
                    return false;
                }
                if let Some(edit) = finish_clip_edit(&self.project, capture) {
                    // Once a member has invalidated the accumulator (e.g. an
                    // applied UPDATE_EFFECT), later members must NOT recreate
                    // it — that would silently turn a mixed gesture back into
                    // a clip-only delta and lose the earlier change on undo.
                    if let Some(edits) = self.batch_edits.as_mut() {
                        edits.push(edit);
                    }
                }
                // Inside a batch the member commands are not retained, so the
                // batch as a whole reports the whole-project slice at close.
                self.last_changed = vec![SLICE_PROJECT.to_string()];
                return true;
            }
            // A member without an exact inverse: the gesture can no longer be
            // represented as bounded edits, so `end_batch` must fall back to
            // the snapshot it already holds. Invalidate only after the reducer
            // confirms the command actually applied, so a failed member does
            // not force an unnecessary snapshot.
            if !reduce(&mut self.project, cmd) {
                return false;
            }
            self.batch_edits = None;
            // Inside a batch the member commands are not retained, so the
            // batch as a whole reports the whole-project slice at close.
            self.last_changed = vec![SLICE_PROJECT.to_string()];
        }
        true
    }
```


### Source A2 — begin_batch

Source `rust/engine/crates/octavius-app/src/dispatch.rs:472–485`. SHA-256 `40bc1398a409342295e18dff5378d5c9b6ba075ea96686c4e5889f5b9dcfc427`.

```rust
    pub fn begin_batch(&mut self) {
        if self.batch_depth == 0 {
            self.batch_before = Some(self.project.clone());
            self.batch_edits = Some(Vec::new());
            self.batch_audio_structural = false;
        } else {
            self.batch_checkpoints.push(BatchCheckpoint {
                project: self.project.clone(),
                edits: self.batch_edits.clone(),
                audio_structural: self.batch_audio_structural,
            });
        }
        self.batch_depth += 1;
    }
```


### Source A3 — end_batch

Source `rust/engine/crates/octavius-app/src/dispatch.rs:490–616`. SHA-256 `40bc1398a409342295e18dff5378d5c9b6ba075ea96686c4e5889f5b9dcfc427`.

```rust
    pub fn end_batch(&mut self) {
        if self.batch_depth == 0 {
            return;
        }
        if self.batch_poisoned {
            self.rollback_batch();
            return;
        }
        self.batch_depth -= 1;
        if self.batch_depth > 0 {
            self.batch_checkpoints.pop();
        }
        if self.batch_depth == 0 {
            if let Some(before) = self.batch_before.take() {
                if before != self.project {
                    let mut diff_pushed = false;

                    // Preferred: the gesture was made entirely of reversible
                    // clip edits, so one merged entry reproduces it with
                    // memory proportional to the touched clips.
                    if let Some(edits) = self.batch_edits.take() {
                        if let Some(merged) = merge_clip_edits(edits) {
                            // A merged delta is only a complete inverse if
                            // replaying it forward reproduces the gesture
                            // exactly. A member that changed state outside the
                            // captured clip fields (e.g. the selection update
                            // after PASTE) leaves it incomplete, so fall back to
                            // the snapshot instead of pushing a lossy entry.
                            let mut replay = before.clone();
                            if merged.apply(&mut replay, true) && replay == self.project {
                                self.history.push_clip_edit(merged);
                                diff_pushed = true;
                            }
                        }
                    }

                    if !diff_pushed {
                        if before.clips.len() == self.project.clips.len() {
                            let mut diff_clip: Option<(&String, &Clip, &Clip)> = None;
                            for (id, b_clip) in &before.clips {
                                if let Some(a_clip) = self.project.clips.get(id) {
                                    if b_clip != a_clip {
                                        if diff_clip.is_some() {
                                            diff_clip = None;
                                            break;
                                        }
                                        diff_clip = Some((id, b_clip, a_clip));
                                    }
                                } else {
                                    diff_clip = None;
                                    break;
                                }
                            }
                            if let Some((cid, b_clip, a_clip)) = diff_clip {
                                if b_clip.applied_effects.len() == a_clip.applied_effects.len() {
                                    let mut diff_eff: Option<(&AppliedEffect, &AppliedEffect)> =
                                        None;
                                    for (be, ae) in b_clip
                                        .applied_effects
                                        .iter()
                                        .zip(&a_clip.applied_effects)
                                    {
                                        if be != ae {
                                            if diff_eff.is_some() {
                                                diff_eff = None;
                                                break;
                                            }
                                            diff_eff = Some((be, ae));
                                        }
                                    }
                                    if let Some((be, ae)) = diff_eff {
                                        if be.id == ae.id
                                            && be.kind == ae.kind
                                            && be.enabled == ae.enabled
                                        {
                                            // A single changed effect is only a
                                            // complete inverse when NOTHING
                                            // else changed. A move plus an
                                            // effect update also has exactly
                                            // one changed clip and one changed
                                            // effect, but a ParamDiff would
                                            // silently leave the move applied.
                                            // Verify by replaying the candidate
                                            // diff against the pre-gesture
                                            // snapshot before trusting it.
                                            let mut candidate = before.clone();
                                            let replayed = candidate
                                                .clips
                                                .get_mut(cid)
                                                .and_then(|c| {
                                                    c.applied_effects
                                                        .iter_mut()
                                                        .find(|e| e.id == ae.id)
                                                })
                                                .map(|e| e.params = ae.params.clone());
                                            if replayed.is_some() && candidate == self.project {
                                                self.history.push_param_diff(
                                                    cid.clone(),
                                                    ae.id.clone(),
                                                    be.params.clone(),
                                                    ae.params.clone(),
                                                );
                                                diff_pushed = true;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if !diff_pushed {
                            // Bounded fallback: correct for any gesture, but
                            // O(project). `History` caps it in bytes so it
                            // cannot quietly become the dominant cost.
                            self.history.push(&before);
                        }
                    }
                    // A gesture spans arbitrary commands; report the whole
                    // project rather than guess the union of member slices.
                    // Audio structure is remembered per member so a volume
                    // drag does not rebuild the mix.
                    let audio_structural = self.batch_audio_structural;
                    self.bump_revision(audio_structural);
                    self.last_changed = vec![SLICE_PROJECT.to_string()];
                }
            }
        }
    }
```


### Source A4 — cancel_batch

Source `rust/engine/crates/octavius-app/src/dispatch.rs:621–655`. SHA-256 `40bc1398a409342295e18dff5378d5c9b6ba075ea96686c4e5889f5b9dcfc427`.

```rust
    pub fn cancel_batch(&mut self, restore: bool) {
        if self.batch_depth == 0 {
            return;
        }
        // A nested cancellation must never consume the outer batch's snapshot.
        self.batch_depth -= 1;
        if self.batch_depth > 0 {
            if let Some(checkpoint) = self.batch_checkpoints.pop() {
                if restore && self.project != checkpoint.project {
                    self.project = checkpoint.project;
                    self.bump_revision(true);
                    self.last_changed = vec![SLICE_PROJECT.to_string()];
                    self.batch_edits = checkpoint.edits;
                    self.batch_audio_structural = checkpoint.audio_structural;
                } else if restore {
                    self.batch_edits = checkpoint.edits;
                    self.batch_audio_structural = checkpoint.audio_structural;
                }
            }
            return;
        }
        if restore {
            if let Some(before) = self.batch_before.take() {
                self.project = before;
                self.bump_revision(true);
                self.last_changed = vec![SLICE_PROJECT.to_string()];
            }
        } else if self.batch_depth == 0 {
            self.batch_before = None;
        }
        if self.batch_depth == 0 {
            self.batch_edits = None;
            self.batch_audio_structural = false;
        }
    }
```


### Source A5 — replace_project

Source `rust/engine/crates/octavius-app/src/dispatch.rs:730–745`. SHA-256 `40bc1398a409342295e18dff5378d5c9b6ba075ea96686c4e5889f5b9dcfc427`.

```rust
    pub fn replace_project(&mut self, project: Project) {
        self.project = project;
        self.history = History::new();
        self.clipboard.clear();
        self.effect_clipboard.clear();
        self.batch_depth = 0;
        self.batch_before = None;
        self.batch_checkpoints.clear();
        self.batch_edits = None;
        self.batch_poisoned = false;
        self.epoch = uuid::Uuid::new_v4();
        self.receipts.clear();
        self.pending_approvals.clear();
        self.bump_revision(true);
        self.last_changed = vec![SLICE_PROJECT.to_string()];
    }
```


### Source A6 — Receipt, fence and error types

Source `rust/engine/crates/octavius-app/src/dispatch_fenced.rs:1–108`. SHA-256 `e850bd1d3adea874cb73ea9f4ed7dc2c9f36e6de5df9870aeb14eada0607099e`.

```rust
//! Revision fencing, ProjectEpoch, TransactionReceipt idempotency,
//! server-issued transition approvals, and RAII batch-poisoning (Volume A §4.15–§4.18).

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use octavius_core::command_registry::{command_capability, OperationClass};
use octavius_core::commands::EditorCommand;
use octavius_core::history::capture_clip_edit;
use octavius_core::history::finish_clip_edit;
use octavius_core::model::Project;
use octavius_core::reducer::reduce;

use crate::changed_slices::{audio_plan_changed, changed_slices, SLICE_PROJECT};
use crate::dispatch::Store;

pub const MAX_RECEIPTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RevisionFence {
    pub epoch: Uuid,
    pub revision: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectEnvelope {
    pub fence: RevisionFence,
    pub project: Project,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReceiptOutcome {
    Committed,
    NoOp,
    Rejected { reason: String },
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntityKind {
    Clip,
    Track,
    Effect,
    Keyframe,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdMapping {
    pub temporary_id: String,
    pub authoritative_id: String,
    pub entity_kind: EntityKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionReceipt {
    pub transaction: Uuid,
    pub command_tag: String,
    pub payload_digest: u64,
    pub base: RevisionFence,
    pub result: Option<RevisionFence>,
    pub outcome: ReceiptOutcome,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub id_mappings: Vec<IdMapping>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ReceiptLookup {
    Found(TransactionReceipt),
    Unknown,
    IdReused { existing_digest: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingTransitionApproval {
    pub id: Uuid,
    pub base: RevisionFence,
    pub operation: String,
    pub transition_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("state diverged: expected {expected:?}, actual {actual:?}")]
    StateDiverged {
        expected: RevisionFence,
        actual: RevisionFence,
    },
    #[error("batch already in progress")]
    BatchInProgress,
    #[error("batch is poisoned and cannot publish")]
    BatchPoisoned,
    #[error("transition approval {0} not found")]
    ApprovalNotFound(Uuid),
    #[error("transition approval mismatch")]
    ApprovalMismatch,
    #[error("transaction id reused with different payload")]
    IdReused,
```


### Source A7 — dispatch_batch_fenced

Source `rust/engine/crates/octavius-app/src/dispatch_fenced.rs:158–226`. SHA-256 `e850bd1d3adea874cb73ea9f4ed7dc2c9f36e6de5df9870aeb14eada0607099e`.

```rust
    pub fn dispatch_batch_fenced(
        &mut self,
        tx_id: Uuid,
        expected: RevisionFence,
        commands: Vec<EditorCommand>,
    ) -> Result<TransactionReceipt, StoreError> {
        let mut hasher = DefaultHasher::new();
        commands.len().hash(&mut hasher);
        for command in &commands {
            canonical_payload_digest(command).hash(&mut hasher);
        }
        let digest = hasher.finish();
        const TAG: &str = "EDIT_GESTURE_BATCH";
        if let Some(receipt) = self.receipts.iter().find(|r| r.transaction == tx_id) {
            return if receipt.command_tag == TAG && receipt.payload_digest == digest && receipt.base == expected {
                Ok(receipt.clone())
            } else {
                Err(StoreError::IdReused)
            };
        }
        let actual = self.fence();
        if expected != actual {
            return Err(StoreError::StateDiverged { expected, actual });
        }
        self.assert_lineage_valid()?;
        if self.in_batch() {
            return Err(StoreError::BatchInProgress);
        }
        // History navigation and project lifecycle commands cannot be rolled
        // back with a content gesture. Reject them before touching the store.
        if commands.iter().any(|command| {
            let cap = command_capability(command);
            !matches!(cap.operation_class, OperationClass::Content | OperationClass::PersistentUi)
                || matches!(command, EditorCommand::Undo | EditorCommand::Redo
                    | EditorCommand::CopySelection { .. } | EditorCommand::PasteAtPlayhead { .. }
                    | EditorCommand::CutSelection { .. } | EditorCommand::EffectCopy { .. }
                    | EditorCommand::EffectCopyAll { .. } | EditorCommand::EffectPaste { .. })
        }) {
            let receipt = TransactionReceipt {
                transaction: tx_id, command_tag: TAG.to_string(), payload_digest: digest,
                base: expected, result: Some(actual), id_mappings: Vec::new(),
                outcome: ReceiptOutcome::Rejected { reason: "unsupported command in edit gesture".into() },
            };
            self.record_receipt(receipt.clone());
            return Ok(receipt);
        }
        let previous_changed = self.last_changed.clone();
        let previous_audio_revision = self.audio_revision;
        self.begin_batch();
        let applied = !commands.is_empty() && commands.into_iter().all(|command| self.dispatch(command));
        if applied {
            self.end_batch();
        } else {
            // The lock is held throughout. No other edit can be present in
            // this snapshot, and a rejected gesture does not advance fences.
            self.cancel_batch(true);
            self.revision = actual.revision;
            self.lineage_revision = actual.revision;
            self.audio_revision = previous_audio_revision;
            self.last_changed = previous_changed;
        }
        let receipt = TransactionReceipt {
            transaction: tx_id, command_tag: TAG.to_string(), payload_digest: digest,
            base: expected, result: Some(self.fence()), id_mappings: Vec::new(),
            outcome: if applied { ReceiptOutcome::Committed } else { ReceiptOutcome::NoOp },
        };
        self.record_receipt(receipt.clone());
        Ok(receipt)
    }
```


### Source A8 — dispatch_fenced

Source `rust/engine/crates/octavius-app/src/dispatch_fenced.rs:284–445`. SHA-256 `e850bd1d3adea874cb73ea9f4ed7dc2c9f36e6de5df9870aeb14eada0607099e`.

```rust
    pub fn dispatch_fenced(
        &mut self,
        tx_id: Uuid,
        expected: RevisionFence,
        cmd: EditorCommand,
    ) -> Result<TransactionReceipt, StoreError> {
        let cap = command_capability(&cmd);
        let digest = canonical_payload_digest(&cmd);

        if let Some(existing) = self.receipts.iter().find(|r| r.transaction == tx_id) {
            if existing.command_tag == cap.wire
                && existing.payload_digest == digest
                && existing.base == expected
            {
                return Ok(existing.clone());
            }
            return Err(StoreError::IdReused);
        }

        let actual = self.fence();
        if expected != actual {
            return Err(StoreError::StateDiverged { expected, actual });
        }
        self.assert_lineage_valid()?;

        if self.batch_depth > 0 && self.batch_poisoned {
            return Err(StoreError::BatchPoisoned);
        }

        let pending_split_temp = match &cmd {
            EditorCommand::SplitClip {
                clipId,
                splitTimeMs,
                temporaryIds: Some(temp),
            } => self
                .project
                .clips
                .get(clipId)
                .map(|c| (c.track_id.clone(), *splitTimeMs, temp.clone(), self.project.clips.keys().cloned().collect::<std::collections::HashSet<String>>())),
            _ => None,
        };

        let applied = match cap.operation_class {
            OperationClass::TransportMirror | OperationClass::PersistentUi => {
                // Never push history and never bump content revision.
                reduce(&mut self.project, cmd)
            }
            OperationClass::NonUndoableContent => {
                let slices = changed_slices(&cmd);
                let audio_structural = audio_plan_changed(&cmd);
                let ok = reduce(&mut self.project, cmd);
                if ok && self.batch_depth == 0 {
                    self.bump_revision(audio_structural);
                    if !slices.is_empty() {
                        self.last_changed = slices;
                    }
                }
                ok
            }
            OperationClass::ProjectLifecycle => {
                let ok = reduce(&mut self.project, cmd);
                if ok {
                    self.epoch = Uuid::new_v4();
                    self.history = octavius_core::history::History::new();
                    self.clipboard.clear();
                    self.clipboard_keyframes.clear();
                    self.effect_clipboard.clear();
                    self.batch_depth = 0;
                    self.batch_before = None;
                    self.batch_checkpoints.clear();
                    self.batch_edits = None;
                    self.batch_poisoned = false;
                    self.receipts.clear();
                    self.pending_approvals.clear();
                    self.bump_revision(true);
                    self.last_changed = vec![SLICE_PROJECT.to_string()];
                }
                ok
            }
            OperationClass::Content => {
                if let Some(handled) = self.dispatch_store_local(&cmd) {
                    handled
                } else {
                    let slices = changed_slices(&cmd);
                    let audio_structural = audio_plan_changed(&cmd);
                    if self.batch_depth == 0 {
                        if let Some(capture) = capture_clip_edit(&self.project, &cmd) {
                            let ok = reduce(&mut self.project, cmd);
                            if ok {
                                if let Some(edit) = finish_clip_edit(&self.project, capture) {
                                    self.history.push_clip_edit(edit);
                                    self.bump_revision(audio_structural);
                                    if !slices.is_empty() {
                                        self.last_changed = slices;
                                    }
                                }
                            }
                            ok
                        } else {
                            let before = self.project.clone();
                            let ok = reduce(&mut self.project, cmd);
                            if ok {
                                self.history.push(&before);
                                self.bump_revision(audio_structural);
                                if !slices.is_empty() {
                                    self.last_changed = slices;
                                }
                            }
                            ok
                        }
                    } else {
                        self.dispatch(cmd)
                    }
                }
            }
        };

        let mut id_mappings = Vec::new();
        if applied {
            if let Some((track_id, split_ms, temp, before_keys)) = pending_split_temp {
                let mut left_id: Option<String> = None;
                let mut right_id: Option<String> = None;
                for (id, clip) in &self.project.clips {
                    if !before_keys.contains(id) && clip.track_id == track_id {
                        if (clip.display.to - split_ms).abs() < 1e-6 && left_id.is_none() {
                            left_id = Some(id.clone());
                        } else if (clip.display.from - split_ms).abs() < 1e-6 && right_id.is_none() {
                            right_id = Some(id.clone());
                        }
                    }
                }
                if let (Some(left_auth), Some(right_auth)) = (left_id, right_id) {
                    id_mappings.push(IdMapping {
                        temporary_id: temp.left,
                        authoritative_id: left_auth,
                        entity_kind: EntityKind::Clip,
                    });
                    id_mappings.push(IdMapping {
                        temporary_id: temp.right,
                        authoritative_id: right_auth,
                        entity_kind: EntityKind::Clip,
                    });
                }
            }
        }

        let receipt = TransactionReceipt {
            transaction: tx_id,
            command_tag: cap.wire.to_string(),
            payload_digest: digest,
            base: expected,
            result: Some(self.fence()),
            outcome: if applied {
                ReceiptOutcome::Committed
            } else {
                ReceiptOutcome::NoOp
            },
            id_mappings,
        };
        self.record_receipt(receipt.clone());
        Ok(receipt)
    }
```


### Source A9 — rollback_batch

Source `rust/engine/crates/octavius-app/src/dispatch_fenced.rs:474–486`. SHA-256 `e850bd1d3adea874cb73ea9f4ed7dc2c9f36e6de5df9870aeb14eada0607099e`.

```rust
    pub fn rollback_batch(&mut self) -> RevisionFence {
        if self.batch_depth > 0 {
            self.batch_depth = 0;
            self.batch_checkpoints.clear();
            self.batch_edits = None;
            self.batch_poisoned = false;
            self.batch_audio_structural = false;
            if let Some(before) = self.batch_before.take() {
                self.project = before;
            }
        }
        self.fence()
    }
```


### Source A10 — replace_project_lifecycle

Source `rust/engine/crates/octavius-app/src/dispatch_fenced.rs:491–497`. SHA-256 `e850bd1d3adea874cb73ea9f4ed7dc2c9f36e6de5df9870aeb14eada0607099e`.

```rust
    pub fn replace_project_lifecycle(&mut self, project: Project) -> Result<RevisionFence, StoreError> {
        if self.batch_depth > 0 {
            return Err(StoreError::BatchInProgress);
        }
        self.replace_project(project);
        Ok(self.fence())
    }
```


### Source A11 — octavius_dispatch

Source `apps/desktop/src-tauri/src/commands/dispatch.rs:164–320`. SHA-256 `ccc7f1f31f555b818c74a3fdf51b79869dec2c2bdf2621625f164d34c25ab826`.

```rust
pub(crate) fn octavius_dispatch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    command: serde_json::Value,
    // Optional MDS trace correlation supplied by the frontend MDS client.
    // Missing values (legacy callers / UI) are valid: a new trace is allocated.
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<bool, String> {
    use octavius_mds::schema::{ErrorClass, EventKind, Outcome, Subsystem};
    let wire_type = wire_command_type(&command);
    // An active historical preview is strictly read-only. Fail closed at the
    // authoritative boundary even if a UI path bypasses the TypeScript gate.
    // View/transport mirrors remain available for inspecting the preview.
    const PREVIEW_ALLOWED: [&str; 5] = [
        "SET_SELECTION", "SET_ZOOM", "SET_SCROLL", "SET_PANEL", "SET_MARKERS",
    ];
    if state.historical_preview.lock().is_some()
        && !PREVIEW_ALLOWED.contains(&wire_type.as_str())
    {
        tracing::info!(target: "native_preview", "[HISTORICAL-PREVIEW] declined {wire_type}: read-only preview active");
        crate::mds::record_point(
            EventKind::Command,
            Subsystem::Ipc,
            format!("dispatch_declined:{wire_type}"),
            Some("historical preview active".to_string()),
        );
        return Ok(false);
    }
    if let Err(err) = validate_settings_wire(&command, &wire_type) {
        crate::mds::record_point(
            EventKind::Error,
            Subsystem::Ipc,
            format!("dispatch_invalid:{wire_type}"),
            Some(err.clone()),
        );
        return Err(err);
    }
    let cmd: EditorCommand = match serde_json::from_value(command) {
        Ok(cmd) => cmd,
        Err(e) => {
            let err = format!("invalid command: {e:#}");
            crate::mds::record_point(
                EventKind::Error,
                Subsystem::Ipc,
                format!("dispatch_decode_error:{wire_type}"),
                Some(err.clone()),
            );
            return Err(err);
        }
    };
    // Phase 11: transport mirrors don't change content, so they must NOT
    // invalidate the frame cache ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the playback clock dispatches SetPlayhead
    // every ~16 ms and would otherwise flush the cache continuously. They
    // also never publish `octavius://project-changed` for the same reason.
    // Lock 3: the same fact is owned by `changed_slices::is_transport_mirror`
    // so the classifier and this filter can never disagree.
    let is_transport_mirror = changed_slices::is_transport_mirror(&cmd);
    // MDS: transport mirrors run at clock cadence and are deliberately NOT
    // traced as user commands (they would flood the trace without adding
    // information); playback is observed through frame/audio stages instead.
    let mut mds_span = if is_transport_mirror {
        None
    } else {
        crate::mds::begin_span(
            EventKind::Command,
            Subsystem::ShRuntime,
            format!("dispatch:{wire_type}"),
            mds_trace_id,
            mds_parent_span_id,
        )
        .map(|s| s.with_ids(format!("cmd:{wire_type}"), String::new()))
    };
    let mirror_transport = matches!(
        cmd,
        EditorCommand::SetPlayhead { .. }
            | EditorCommand::SetPlaying { .. }
            | EditorCommand::SetPlaybackRate { .. }
    );
    let (applied, before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        let applied = store.dispatch(cmd);
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (applied, before, after, changed, audio_revision)
    };
    if applied && mirror_transport {
        // The content store just moved transport truth outside the transport
        // commands (scrub, media-insert reveal, undo/redo). Mirror it into
        // the playback engine so the clock can never keep stale truth ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the
        // engine is a clock, the store stays the single project writer, and
        // exactly one of them advances the playhead.
        let (playhead_ms, playing, rate) = {
            let s = state.store.lock();
            (
                s.project.ui.playhead_time,
                s.project.ui.is_playing,
                s.project.ui.playback_rate,
            )
        };
        state.transport_mirror_engine(playhead_ms, playing, rate);
    }
    if applied && !is_transport_mirror {
        // A content edit may change rendered pixels, but the still path
        // (`render_frame_png`) does not consult this raster cache, so a
        // blanket clear only churns allocations. Invalidate the snapshot
        // revision (below) instead; the raster cache then invalidates
        // naturally from the new revision epoch without a hard wipe.
    }
    // Preview snapshot (Phase 2 of the preview pipeline refactor): rebuild
    // only when the render outcome can differ. View-only / transport-mirror
    // commands (playhead, selection, tool, zoom) leave the cached
    // `Arc<Project>` / provider map / font store alone so the render worker
    // keeps its `Arc::clone`-cheap snapshot across the whole playback session.
    //
    // A render-relevant edit is a soft preview boundary (NOT a generation
    // boundary): the snapshot is invalidated so the next render rebuilds, and
    // parked workers wake — but the in-flight still is left to complete
    // against its immutable snapshot instead of being cancelled at its next
    // stage boundary. Cancelling per-tick (effect sliders dispatch at up to
    // ~60/s while a frame needs ~220 ms) starved delivery; the UI epoch check
    // already discards results a newer request replaced. Hard cancellation
    // stays reserved for explicit transitions (transport bumps, seek cancels,
    // project replacement via `invalidate_render_caches`).
    if applied && is_render_relevant(&changed) {
        // Stage B: stamp the edit edge of the chain before invalidation moves
        // the revision/generation. Observation only — no scheduling change.
        let cold = state.preview_snapshot.current().is_none();
        let generation = state.preview_generation.load(std::sync::atomic::Ordering::Acquire);
        crate::preview_edit_trace::trace_edit_dispatch(
            crate::preview_diag::diag(),
            before,
            after,
            generation,
            cold,
        );
        state.note_preview_content_edit();
    }
    log_dispatch_outcome("dispatch", &wire_type, applied, before, after, &changed);
    if let Some(mut span) = mds_span.take() {
        span.set_output_id(format!("rev:{after}"));
        span.set_revision(after);
        let span = span.with_detail(format!(
            "applied={applied} before_rev={before} after_rev={after} changed={}",
            changed.len()
        ));
        if applied {
            span.finish(Outcome::Ok, ErrorClass::None);
        } else {
            span.finish(Outcome::Rejected, ErrorClass::UserInput);
        }
    }
    if after != before {
        emit_project_changed(&app, after, changed, audio_revision);
    }
    Ok(applied)
}
```


### Source A12 — octavius_batch_begin

Source `apps/desktop/src-tauri/src/commands/dispatch.rs:492–494`. SHA-256 `ccc7f1f31f555b818c74a3fdf51b79869dec2c2bdf2621625f164d34c25ab826`.

```rust
pub(crate) fn octavius_batch_begin(state: State<'_, AppState>) {
    state.store.lock().begin_batch();
}
```


### Source A13 — octavius_batch_end

Source `apps/desktop/src-tauri/src/commands/dispatch.rs:502–518`. SHA-256 `ccc7f1f31f555b818c74a3fdf51b79869dec2c2bdf2621625f164d34c25ab826`.

```rust
pub(crate) fn octavius_batch_end(app: tauri::AppHandle, state: State<'_, AppState>) {
    let (before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        store.end_batch();
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (before, after, changed, audio_revision)
    };
    if after != before {
        if is_render_relevant(&changed) {
            // Batch close is a CONTENT boundary: keep and retarget an armed
            // preroll rather than superseding the play intent.
            state.supersede_preview_for_history_restore();
        }
        emit_project_changed(&app, after, changed, audio_revision);
    }
}
```


### Source A14 — octavius_batch_cancel

Source `apps/desktop/src-tauri/src/commands/dispatch.rs:524–540`. SHA-256 `ccc7f1f31f555b818c74a3fdf51b79869dec2c2bdf2621625f164d34c25ab826`.

```rust
pub(crate) fn octavius_batch_cancel(app: tauri::AppHandle, state: State<'_, AppState>, restore: bool) {
    let (before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        store.cancel_batch(restore);
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (before, after, changed, audio_revision)
    };
    if after != before {
        if is_render_relevant(&changed) {
            // Batch rollback is a CONTENT boundary: keep and retarget an armed
            // preroll rather than superseding the play intent.
            state.supersede_preview_for_history_restore();
        }
        emit_project_changed(&app, after, changed, audio_revision);
    }
}
```


### Source A15 — dispatch_content

Source `apps/desktop/src-tauri/src/commands/dispatch.rs:555–577`. SHA-256 `ccc7f1f31f555b818c74a3fdf51b79869dec2c2bdf2621625f164d34c25ab826`.

```rust
pub(crate) fn dispatch_content(app: &tauri::AppHandle, state: &State<'_, AppState>, cmd: EditorCommand) -> bool {
    let type_name = command_type_name(&cmd);
    let (applied, before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        let applied = store.dispatch(cmd);
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (applied, before, after, changed, audio_revision)
    };
    if applied {
        // A content edit can change any frame, so drop all coverage.
        state.frame_cache.lock().clear();
    }
    // Same generation boundary as `octavius_dispatch` (see above).
    if applied && is_render_relevant(&changed) {
        state.supersede_preview_for_edit();
    }
    log_dispatch_outcome("content", &type_name, applied, before, after, &changed);
    if after != before {
        emit_project_changed(app, after, changed, audio_revision);
    }
    applied
}
```


### Source A16 — beginEffectDrag

Source `apps/editor-ui/src/features/editor/player/effect-drag.ts:29–32`. SHA-256 `571172aa706797d33f0e82315676e738b69636d3f8e6ebb23832c61983c05135`.

```typescript
export function beginEffectDrag(): void {
	editGestureBatch.begin();
	setEffectDragGestureActive(true);
}
```


### Source A17 — tickEffectDrag

Source `apps/editor-ui/src/features/editor/player/effect-drag.ts:39–41`. SHA-256 `571172aa706797d33f0e82315676e738b69636d3f8e6ebb23832c61983c05135`.

```typescript
export function tickEffectDrag(): void {
	noteEffectDragTick();
}
```


### Source A18 — endEffectDrag

Source `apps/editor-ui/src/features/editor/player/effect-drag.ts:50–53`. SHA-256 `571172aa706797d33f0e82315676e738b69636d3f8e6ebb23832c61983c05135`.

```typescript
export function endEffectDrag(label?: string): void {
	setEffectDragGestureActive(false);
	editGestureBatch.end(label);
}
```


### Source A19 — createGestureBatch

Source `apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts:70–125`. SHA-256 `fa3274d74c906ec30f3b7da7c338e3e3c232a60c279df52180ac44a8a3b49772`.

```typescript
export function createGestureBatch(
	deps: GestureBatchDeps = defaultDeps,
): GestureBatch {
	let open = false;
	let pending = 0;
	let failure: { error: unknown } | undefined;
	const reconcileIfClosed = (): void => {
		if (open || pending !== 0 || !failure) return;
		const { error } = failure;
		failure = undefined;
		try {
			void Promise.resolve(deps.reconcileNative?.(error)).catch(console.error);
		} catch (reconcileError) {
			console.error("[gesture] native reconciliation failed", reconcileError);
		}
	};
	const fireNative = (call: () => Promise<unknown>): void => {
		if (!deps.isShell()) return;
		pending += 1;
		let operation: Promise<unknown>;
		try {
			operation = call();
		} catch (error) {
			operation = Promise.reject(error);
		}
		void operation.catch((error: unknown) => {
			failure ??= { error };
		}).finally(() => {
			pending -= 1;
			reconcileIfClosed();
		});
	};
	return {
		begin: () => {
			if (open) return;
			open = true;
			deps.beginLocal();
			fireNative(deps.beginNative);
		},
		end: (description?: string) => {
			if (!open) return;
			open = false;
			deps.endLocal(description);
			fireNative(deps.endNative);
			reconcileIfClosed();
		},
		cancel: (before?: unknown) => {
			if (!open) return;
			open = false;
			deps.cancelLocal(before);
			fireNative(() => deps.cancelNative(before !== undefined));
			reconcileIfClosed();
		},
		isOpen: () => open,
	};
}
```


### Source A20 — editGestureBatch

Source `apps/editor-ui/src/features/editor/bridge/native-gesture-batch.ts:133–133`. SHA-256 `fa3274d74c906ec30f3b7da7c338e3e3c232a60c279df52180ac44a8a3b49772`.

```typescript
export const editGestureBatch: GestureBatch = createGestureBatch();
```


### Source A21 — mirrorKeyframeOp

Source `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:274–326`. SHA-256 `b0d0009a6f4c7d61f889ceac33e979f8b72fc3264d9ec7e58ba81799aa8bc7d2`.

```typescript
function mirrorKeyframeOp(
  leg: "add" | "remove" | "move" | "update",
  clipId: string,
  property: PropertyId,
  key?: { id: string; time: number; value: KeyValue; interpolation: InterpolationType },
  restore?: { previous: KeyframeTrack; applied: KeyframeTrack },
) {
  const base = { clipId, property: property as string };
  const pending = (() => {
    switch (leg) {
      case "add":
        if (!key) return null;
        return nativeContentRouter.keyframeAdd({
          ...base,
          timeMs: key.time,
          value: key.value,
          interpolation: key.interpolation,
          keyframeId: key.id,
        });
      case "remove":
        if (!key) return null;
        return nativeContentRouter.keyframeRemove({ ...base, keyframeId: key.id });
      case "move":
        if (!key) return null;
        return nativeContentRouter.keyframeMove({ ...base, keyframeId: key.id, timeMs: key.time });
      case "update":
        if (!key) return null;
        return nativeContentRouter.keyframeUpdate({
          ...base,
          keyframeId: key.id,
          value: key.value,
          interpolation: key.interpolation,
        });
    }
  })();
  if (!pending) return;
  void pending.then(
    (result) => {
      if (result === true) return;
      if (result === null && !isNativeShell()) return; // web local-only
      reportMirrorError(`keyframe-${leg}`)(
        new Error(
          `native keyframe-${leg} ${result === false ? "declined" : "did not apply"} (${clipId}.${property})`,
        ),
      );
      rollbackKeyframeTrack(clipId, property, restore);
    },
    (error: unknown) => {
      reportMirrorError(`keyframe-${leg}`)(error);
      rollbackKeyframeTrack(clipId, property, restore);
    },
  );
}
```


### Source A22 — syncToEngine

Source `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:329–356`. SHA-256 `b0d0009a6f4c7d61f889ceac33e979f8b72fc3264d9ec7e58ba81799aa8bc7d2`.

```typescript
function syncToEngine(clipId: string, property: PropertyId, localOnly = false) {
  const track = _keyframesByClip[clipId]?.[property];
  if (track) {
    const command = setKeyframeTrack(clipId, property, track);
    if (localOnly) {
      // Per-key edits already mirror natively through the per-key endpoints.
      // Crossing the whole track too would write the native store twice and
      // cost two undo entries for one edit (K1). Local leg only; under native
      // authority it is the same non-undoable optimistic preview the facade
      // would apply.
      engineStore.dispatch(command, { skipHistory: isNativeAuthority() });
    } else {
      // Facade-routed: the local leg applies synchronously and the SAME
      // command crosses into the native store, so the native keyframe
      // track can never lag behind the editor's.
      void dispatchEditorCommand(command);
    }
    // Capture AFTER dispatch: the reducer produces a new keyframesByClip
    // object; marking THAT as our last-pushed reference is what tells the
    // hydration subscriber "this external-looking change was ours".
    const s = engineStore.getState() as { keyframesByClip?: Record<string, ClipKeyframes> };
    markOurs(s.keyframesByClip);

    if (property === "volume" || property.startsWith("effect.")) {
      syncAudioClipKeyframes(clipId, (s.keyframesByClip?.[clipId] ?? {}) as Record<string, unknown>);
    }
  }
}
```


### Source A23 — keyframeGestureBatch

Source `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:369–369`. SHA-256 `b0d0009a6f4c7d61f889ceac33e979f8b72fc3264d9ec7e58ba81799aa8bc7d2`.

```typescript
const keyframeGestureBatch = createGestureBatch();
```


### Source A24 — beginKeyframeEdit

Source `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:371–373`. SHA-256 `b0d0009a6f4c7d61f889ceac33e979f8b72fc3264d9ec7e58ba81799aa8bc7d2`.

```typescript
export function beginKeyframeEdit(): void {
  keyframeGestureBatch.begin();
}
```


### Source A25 — endKeyframeEdit

Source `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:375–377`. SHA-256 `b0d0009a6f4c7d61f889ceac33e979f8b72fc3264d9ec7e58ba81799aa8bc7d2`.

```typescript
export function endKeyframeEdit(description?: string): void {
  keyframeGestureBatch.end(description);
}
```


### Source A26 — cancelKeyframeEdit

Source `apps/editor-ui/src/features/editor/store/use-keyframe-store.ts:380–382`. SHA-256 `b0d0009a6f4c7d61f889ceac33e979f8b72fc3264d9ec7e58ba81799aa8bc7d2`.

```typescript
export function cancelKeyframeEdit(before: ReturnType<typeof engineStore.captureForBatch>): void {
  keyframeGestureBatch.cancel(before);
}
```


### Source A27 — useCurveStaging

Source `apps/editor-ui/src/features/editor/curves/use-curve-staging.ts:64–361`. SHA-256 `78ad436d5c8e76404e5351e3349421c0db30fe28b921867b096e6305810b8fe1`.

```typescript
export function useCurveStaging(
  clipId: string | null,
  property: string | null,
): CurveStagingAPI {
  const store = useKeyframeStore();
  const committed = clipId && property ? store.getTrack(clipId, property) : undefined;

  // Local staged copy — null means "display committed"
  const [staged, setStaged] = useState<KeyframeTrack | null>(null);
  const stagedRef = useRef<KeyframeTrack | null>(null);
  const [activePairIndex, setActivePairIndex] = useState(0);

  // Keep ref in sync (fixes stale closure for handle drag + Each Pair multi-write)
  useEffect(() => { stagedRef.current = staged; }, [staged]);

  // Keep staged in sync when committed changes externally (undo/load) and we're not mid-batch
  const batchOpenRef = useRef(false);
  const batchBeforeRef = useRef<ReturnType<typeof engineStore.captureForBatch> | null>(null);
  const transactionRef = useRef<ProjectionTransaction | null>(null);

  const discardNativeDraft = useCallback(() => {
    const transaction = transactionRef.current;
    if (!transaction) return;
    transactionRef.current = null;
    nativeProjectionTransactions.cancel(transaction);
    nativeProjectionTransactions.request(transaction.projectGeneration);
    nativeProjectionTransactions.settle(transaction);
  }, []);

  const writeTrack = useCallback((track: KeyframeTrack) => {
    if (!clipId || !property) return;
    const transaction = transactionRef.current;
    if (transaction) {
      if (nativeProjectionTransactions.touch(transaction)) {
        engineStore.dispatch(setKeyframeTrack(clipId, property, track), { skipHistory: true });
      }
    } else {
      void dispatchEditorCommand(setKeyframeTrack(clipId, property, track)).catch(console.error);
    }
  }, [clipId, property]);

  const mirrorNativeBatch = useCallback((operation: Promise<unknown>, action: string) => {
    void operation
      .then((result) => {
        if (result === false) {
          throw new Error(`native reducer declined ${action}`);
        }
      })
      .catch((error: unknown) => {
        console.error(`[curve-staging] native ${action} failed`, error);
      });
  }, []);

  // When clip/property changes, reset staging
  useEffect(() => {
    setStaged(null);
    setActivePairIndex(0);
    // Abort any open batch from previous property
    if (batchOpenRef.current) {
      if (transactionRef.current) discardNativeDraft();
      else {
        engineStore.cancelBatch(batchBeforeRef.current ?? undefined);
        mirrorNativeBatch(nativeContentRouter.batchCancel(true), "batch cancel");
      }
      batchOpenRef.current = false;
      batchBeforeRef.current = null;
    }
  }, [clipId, property, mirrorNativeBatch, discardNativeDraft]);

  // Open a batch on first staged mutation; keep it open until commit/revert
  const ensureBatch = useCallback(() => {
    if (!batchOpenRef.current) {
      if (isNativeShell() && clipId && property) {
        transactionRef.current = nativeProjectionTransactions.begin(
          `keyframe:${clipId}:${property}`, getLastSeenNativeRevision(),
        );
      } else {
        batchBeforeRef.current = engineStore.captureForBatch();
        engineStore.beginBatch();
        mirrorNativeBatch(nativeContentRouter.batchBegin(), "batch begin");
      }
      batchOpenRef.current = true;
    }
  }, [mirrorNativeBatch, clipId, property]);

  const displayTrack = staged ?? committed;
  const hasStaged = staged !== null;

  // rAF-coalesced native track write. A handle drag emits dozens of staged
  // mutations per second; the native mirror gets at most one full-track write
  // per animation frame (the local staged state updates immediately either way).
  const pendingTrackRef = useRef<KeyframeTrack | null>(null);
  const rafRef = useRef<number | null>(null);
  const flushTrack = useCallback(() => {
    rafRef.current = null;
    const track = pendingTrackRef.current;
    pendingTrackRef.current = null;
    if (!track || !clipId || !property) return;
    writeTrack(track);
  }, [clipId, property, writeTrack]);

  const syncToEngine = useCallback(
    (track: KeyframeTrack) => {
      if (!clipId || !property) return;
      pendingTrackRef.current = track;
      if (rafRef.current == null) {
        rafRef.current = defaultUnifiedParamScheduler.schedule(flushTrack);
      }
    },
    [clipId, property, flushTrack],
  );

  // Flush the pending native write synchronously at commit / revert / unmount
  // so the batch these actions close always sees the final staged state.
  const flushSync = useCallback(() => {
    if (rafRef.current != null) {
      defaultUnifiedParamScheduler.cancel(rafRef.current);
      rafRef.current = null;
    }
    const track = pendingTrackRef.current;
    pendingTrackRef.current = null;
    if (track && clipId && property) {
      writeTrack(track);
    }
  }, [clipId, property, writeTrack]);

  const stageHandle = useCallback(
    (keyframeId: string, side: "in" | "out", dx: number, dy: number) => {
      const base = stagedRef.current ?? committed;
      if (!base) return;
      ensureBatch();
      const next = applyHandle(base, keyframeId, side, dx, dy);
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, ensureBatch, syncToEngine],
  );

  const stagePreset = useCallback(
    (presetId: string, params?: Record<string, number>, applyToAllPairs = false) => {
      const base = stagedRef.current ?? committed;
      if (!base || !clipId || !property) return;
      ensureBatch();
      const sorted = [...base.keyframes].sort((a, b) => a.time - b.time);
      const presetRef: EasingPresetRef = params ? { id: presetId, params } : { id: presetId };

      let next: typeof base = base;
      if (applyToAllPairs) {
        for (let i = 0; i < sorted.length - 1; i++) {
          next = applyPreset(next, sorted[i].id, presetRef);
        }
      } else {
        const idx = Math.max(0, Math.min(activePairIndex, sorted.length - 2));
        const leftId = sorted[idx]?.id;
        if (!leftId) return;
        next = applyPreset(base, leftId, presetRef);
      }
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, activePairIndex, clipId, property, ensureBatch, syncToEngine],
  );

  const stagePresetParams = useCallback(
    (params: Record<string, number>) => {
      const base = stagedRef.current ?? committed;
      if (!base) return;
      const sorted = [...base.keyframes].sort((a, b) => a.time - b.time);
      const idx = Math.max(0, Math.min(activePairIndex, sorted.length - 2));
      const left = sorted[idx];
      if (!left?.presetRef) return;
      ensureBatch();
      const next = applyPreset(base, left.id, { id: left.presetRef.id, params });
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, activePairIndex, ensureBatch, syncToEngine],
  );

  /** Apply preset params to a specific pair (used by Each Pair param updates). */
  const stagePresetParamsAt = useCallback(
    (params: Record<string, number>, pairIndex: number) => {
      const base = stagedRef.current ?? committed;
      if (!base) return;
      const sorted = [...base.keyframes].sort((a, b) => a.time - b.time);
      const left = sorted[pairIndex];
      if (!left?.presetRef) return;
      ensureBatch();
      const next = applyPreset(base, left.id, { id: left.presetRef.id, params });
      stagedRef.current = next;
      setStaged(next);
      syncToEngine(next);
    },
    [committed, ensureBatch, syncToEngine],
  );

  const commit = useCallback(
    (label = "curve edit") => {
      if (!batchOpenRef.current) return;
      flushSync();
      const transaction = transactionRef.current;
      const track = stagedRef.current;
      if (transaction && clipId && property) {
        transactionRef.current = null;
        const commitNative = async () => {
          try {
            if (track && nativeProjectionTransactions.isLatest(transaction)) {
              const applied = await commitProjectionBatch(transaction, [setKeyframeTrack(clipId, property, track)]);
              if (applied !== true) throw new Error("native curve edit was declined");
            }
          } catch (error) {
            console.error("[curve-staging] native commit failed", error);
          } finally {
            nativeProjectionTransactions.request(transaction.projectGeneration);
            nativeProjectionTransactions.settle(transaction);
          }
        };
        void commitNative();
      } else {
        engineStore.endBatch(label);
        mirrorNativeBatch(nativeContentRouter.batchEnd(), "batch end");
      }
      batchOpenRef.current = false;
      batchBeforeRef.current = null;
      stagedRef.current = null;
      setStaged(null);
    },
    [mirrorNativeBatch, flushSync, clipId, property],
  );

  const revert = useCallback(() => {
    if (rafRef.current != null) {
      defaultUnifiedParamScheduler.cancel(rafRef.current);
      rafRef.current = null;
    }
    pendingTrackRef.current = null;
    if (!batchOpenRef.current) {
      stagedRef.current = null;
      setStaged(null);
      return;
    }
    if (transactionRef.current) discardNativeDraft();
    else {
      const before = batchBeforeRef.current;
      engineStore.cancelBatch(before ?? undefined);
      mirrorNativeBatch(nativeContentRouter.batchCancel(true), "batch cancel");
    }
    batchOpenRef.current = false;
    batchBeforeRef.current = null;
    stagedRef.current = null;
    setStaged(null);
  }, [mirrorNativeBatch, discardNativeDraft]);

  const resetToCommitted = useCallback(() => {
    if (!committed) return;
    ensureBatch();
    const clone: KeyframeTrack = JSON.parse(JSON.stringify(committed));
    stagedRef.current = clone;
    setStaged(clone);
    syncToEngine(committed);
  }, [committed, ensureBatch, syncToEngine]);

  // Abort batch on unmount
  useEffect(() => {
    return () => {
      if (rafRef.current != null) {
        defaultUnifiedParamScheduler.cancel(rafRef.current);
        rafRef.current = null;
      }
      pendingTrackRef.current = null;
      if (batchOpenRef.current) {
        if (transactionRef.current) discardNativeDraft();
        else {
          engineStore.cancelBatch(batchBeforeRef.current ?? undefined);
          mirrorNativeBatch(nativeContentRouter.batchCancel(true), "batch cancel");
        }
        batchOpenRef.current = false;
      }
    };
  }, [mirrorNativeBatch, discardNativeDraft]);

  return {
    displayTrack,
    hasStaged,
    activePairIndex,
    setActivePairIndex,
    stageHandle,
    stagePreset,
    stagePresetParams,
    stagePresetParamsAt: stagePresetParamsAt,
    commit,
    revert,
    resetToCommitted,
  };
}
```


### Source A28 — handleMaskChange

Source `apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx:109–131`. SHA-256 `c5e9ae6ed7403ed610291546bdab27a71f8e1dce4b2a903edc5b60dd44f5fb0f`.

```tsx
	const handleMaskChange = useCallback(
		(maskId: string, updates: Partial<Mask>) => {
			if (!selectedClipId || !masks) return;
			const index = masks.masks.findIndex((mask) => mask.id === maskId);
			if (index < 0) return;
			const shown = displayMasks?.masks[index] ?? masks.masks[index];
			let next: Mask = { ...shown, ...updates };
			const affine = sampleMaskTrackAffine(selectedClipId, maskId, localMs);
			if (affine) {
				next = applyTrackedAffineToMask(
					next,
					invertMaskAffine(affine),
					canvas.width,
					canvas.height,
				);
			}
			commitMasks({
				masks: masks.masks.map((mask, i) => (i === index ? next : mask)),
				activeMaskId: masks.activeMaskId ?? maskId,
			});
		},
		[selectedClipId, masks, displayMasks, localMs, canvas.width, canvas.height, commitMasks],
	);
```


### Source A29 — handleMaskDelete

Source `apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx:141–160`. SHA-256 `c5e9ae6ed7403ed610291546bdab27a71f8e1dce4b2a903edc5b60dd44f5fb0f`.

```tsx
	const handleMaskDelete = useCallback(
		(maskId: string) => {
			if (!selectedClipId || !masks) return;
			const remaining = masks.masks.filter((mask) => mask.id !== maskId);
			engineStore.beginBatch();
			try {
				removeMaskTracks(selectedClipId, maskId);
				commitMasks({
					masks: remaining,
					activeMaskId:
						masks.activeMaskId === maskId
							? (remaining[0]?.id ?? null)
							: masks.activeMaskId,
				});
			} finally {
				engineStore.endBatch("Delete mask");
			}
		},
		[selectedClipId, masks, commitMasks],
	);
```


### Source A30 — handleDragStart

Source `apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx:162–165`. SHA-256 `c5e9ae6ed7403ed610291546bdab27a71f8e1dce4b2a903edc5b60dd44f5fb0f`.

```tsx
	const handleDragStart = useCallback(() => {
		engineStore.beginBatch();
		setMaskDragging(true);
	}, [setMaskDragging]);
```


### Source A31 — handleDragEnd

Source `apps/editor-ui/src/features/editor/player/mask-overlay-host.tsx:167–170`. SHA-256 `c5e9ae6ed7403ed610291546bdab27a71f8e1dce4b2a903edc5b60dd44f5fb0f`.

```tsx
	const handleDragEnd = useCallback(() => {
		engineStore.endBatch("Edit mask");
		setMaskDragging(false);
	}, [setMaskDragging]);
```


### Source A32 — nativeTaskBatchOpen

Source `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts:189–189`. SHA-256 `bdc9effe8b0fcb725a021793bb56b24a5046530e5b7dd1919ceb6dbd008da961`.

```typescript
let nativeTaskBatchOpen = false;
```


### Source A33 — beginNativeTaskBatch

Source `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts:191–200`. SHA-256 `bdc9effe8b0fcb725a021793bb56b24a5046530e5b7dd1919ceb6dbd008da961`.

```typescript
export async function beginNativeTaskBatch(): Promise<void> {
	if (nativeTaskBatchOpen || !defaultDeps.isShell()) return;
	nativeTaskBatchOpen = true;
	try {
		await defaultDeps.router.batchBegin?.();
	} catch (error) {
		nativeTaskBatchOpen = false;
		defaultDeps.reportError(error);
	}
}
```


### Source A34 — endNativeTaskBatch

Source `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts:202–211`. SHA-256 `bdc9effe8b0fcb725a021793bb56b24a5046530e5b7dd1919ceb6dbd008da961`.

```typescript
export async function endNativeTaskBatch(commit: boolean): Promise<void> {
	if (!nativeTaskBatchOpen) return;
	nativeTaskBatchOpen = false;
	try {
		if (commit) await defaultDeps.router.batchEnd?.();
		else await defaultDeps.router.batchCancel?.(true);
	} catch (error) {
		defaultDeps.reportError(error);
	}
}
```


### Source A35 — createEditorBatchDispatcher

Source `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts:433–464`. SHA-256 `bdc9effe8b0fcb725a021793bb56b24a5046530e5b7dd1919ceb6dbd008da961`.

```typescript
export function createEditorBatchDispatcher(
	dispatchLocal: LocalDispatch,
	deps: FacadeDeps = defaultDeps,
): (
	commands: readonly EditorCommand[],
	opts?: FacadeDispatchOpts,
) => Promise<boolean | null> {
	return (commands, opts) => {
		if (commands.length === 0) return Promise.resolve(null);
		// Same switch barrier as the single-command path: none of the batch may
		// land in a store that is being replaced.
		if (isProjectSwitchInProgress()) return Promise.resolve(false);

		const localSkipHistory = deps.isAuthority() ? true : (opts?.skipHistory ?? false);
		const frozenCommands = commands.map(snapshotCommand);
		for (const command of frozenCommands) {
			dispatchLocal(command, { skipHistory: localSkipHistory });
		}

		// Same scope rule as the single-command path: a UI-only command has no
		// Rust representation and stops here (see `native-command-scope.ts`).
		const routable = frozenCommands.filter(isNativelyRoutable);
		if (routable.length === 0) return Promise.resolve(null);
		if (!deps.isShell()) return Promise.resolve(null);

		const transaction = nativeProjectionTransactions.begin(
			`batch:${routable.map(commandProjectionTarget).join("|")}`, getLastSeenNativeRevision(),
		);
		nativeProjectionTransactions.prepareCommit(transaction);
		return trackNativeDispatch(mirrorOrderedBatch(deps, routable, opts, getProjectSwitchGeneration()), transaction);
	};
}
```


### Source A36 — mirrorOrderedBatch

Source `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts:467–556`. SHA-256 `bdc9effe8b0fcb725a021793bb56b24a5046530e5b7dd1919ceb6dbd008da961`.

```typescript
async function mirrorOrderedBatch(
	deps: FacadeDeps,
	commands: readonly EditorCommand[],
	opts?: FacadeDispatchOpts,
	generation?: number,
): Promise<boolean | null> {
	const { router } = deps;
	// `batch*` are absent only on injected test seams, where sequential
	// dispatch is the honest degradation (order is still preserved).
	const begin = router.batchBegin?.bind(router);
	const end = router.batchEnd?.bind(router);
	const cancel = router.batchCancel?.bind(router);

	if (router.batchCommands) {
		try {
			const applied = await router.batchCommands(commands);
			if (applied !== true) {
				deps.reconcileDecline?.(commands[0]?.type ?? "command", generation);
			}
			return applied;
		} catch (error) {
			if (opts?.onNativeError) opts.onNativeError(error);
			else deps.reportError(error);
			// EA-03: the driver already rolled the native batch back; the
			// local legs applied optimistically, so reconcile the mirror —
			// once, here in the catch (the success path never reconciles).
			deps.reconcileDecline?.(
				(commands[0] as { type?: unknown })?.type as string ?? "command",
				generation,
			);
			return null;
		}
	}

	let currentType: string =
		(commands[0] as { type?: unknown })?.type as string ?? "command";

	try {
		await begin?.();
		let last: boolean | null = null;
		for (const command of commands) {
			currentType =
				(command as { type?: unknown }).type as string ?? currentType;
			const applied = await withMdsDispatchTrace(currentType, () => router.dispatch(command));
			// A decline is NOT a transport failure (no throw), but it is still
			// a divergence: the local leg applied while Rust refused (e.g. an
			// ADD_CLIP whose lane never landed). Resolving `false` silently
			// into `void` callers is exactly how "clip shows, native preview
			// is black" stays invisible — so a decline is reported loudly
			// (Lock 7), through the same channel as a dispatch failure.
			if (applied === false) {
				const decline = new Error(
					`native declined ${(command as { type?: unknown }).type ?? "command"} (reducer returned false)`,
				);
				try {
					await cancel?.(true);
				} catch (rollbackError) {
					void rollbackError;
				}
				if (opts?.onNativeError) opts.onNativeError(decline);
				else deps.reportError(decline);
				// The native rollback restores Rust truth, but the local legs
				// above already applied: reconcile the mirror the same way
				// the single-command path does.
				deps.reconcileDecline?.(
					(command as { type?: unknown }).type as string ?? "command",
					generation,
				);
				return null;
			}
			last = applied;
		}
		await end?.();
		return last;
	} catch (error) {
		try {
			await cancel?.(true);
		} catch {
			// The report below is the contract; a failed rollback must not
			// swallow the original failure.
		}
		if (opts?.onNativeError) opts.onNativeError(error);
		else deps.reportError(error);
		// EA-03: native state rolled back (or never landed) while every
		// local leg above already applied — reconcile the mirror once.
		// The decline path returns earlier and never reaches this catch.
		deps.reconcileDecline?.(currentType, generation);
		return null;
	}
}
```


### Source A37 — endAgentTask

Source `apps/editor-ui/src/features/editor/ai/runtime/agent-tasks.ts:145–189`. SHA-256 `6dc5ab3763fe876fe43329badf95f7582c682a662869f58dae4c622abbd3f587`.

```typescript
export function endAgentTask(
	status: "completed" | "aborted" | "error",
	usage?: { inputTokens?: number; outputTokens?: number },
): AgentTaskRecord | null {
	const task = runtime.activeTask;
	if (!task) return null;
	if (runtime.batchOpen) {
		try {
			if (status === "completed") {
				engineStore.endBatch(`Agent: ${task.description}`);
				void endNativeTaskBatch(true);
			} else {
				// AX-7: abort/error rolls the whole task back — locally to
				// the pre-task snapshot and natively via batchCancel(true) —
				// instead of committing a half-applied edit set that the
				// agent-task undo can then never revert.
				engineStore.cancelBatch(task.before ?? undefined);
				void endNativeTaskBatch(false);
			}
		} finally {
			runtime.batchOpen = false;
		}
	}
	task.status = status;
	task.endedAt = Date.now();
	if (usage) {
		task.inputTokens = usage.inputTokens ?? task.inputTokens;
		task.outputTokens = usage.outputTokens ?? task.outputTokens;
	}
	const after = engineStore.getState();
	task.after = after;
	if (
		runtime.editorMutated &&
		task.before &&
		after !== task.before &&
		status !== "aborted"
	) {
		runtime.taskHistory.push(task);
		if (runtime.taskHistory.length > MAX_TASK_HISTORY)
			runtime.taskHistory.shift();
	}
	runtime.activeTask = null;
	syncRunFromTask(task);
	return task;
}
```


### Source A38 — withAgentTaskEnvelope

Source `apps/editor-ui/src/features/editor/ai/runtime/agent-tasks.ts:825–976`. SHA-256 `6dc5ab3763fe876fe43329badf95f7582c682a662869f58dae4c622abbd3f587`.

```typescript
 */ export function withAgentTaskEnvelope<T extends ToolSet>(
	tools: T,
	meta?: { model?: string | null; provider?: string | null },
): T {
	const wrapped: Record<string, unknown> = {};
	for (const [name, t] of Object.entries(tools)) {
		const tool = t as { execute?: (...args: unknown[]) => unknown };
		if (typeof tool?.execute !== "function") {
			wrapped[name] = t;
			continue;
		}
		wrapped[name] = {
			...tool,
			execute: async (...args: unknown[]) => {
				const metadata = toolMetadata(name);
				const isBoundary = TASK_BOUNDARY_TOOLS.has(name);
				if (isBoundary && runtime.activeTask) {
					endAgentTask("completed");
				}
				if (!runtime.activeTask) {
					// The run id is read LIVE, not from the memo-time `meta`: the
					// envelope is built once per connection, long before any run
					// exists, so a captured runId would always be null and a
					// PendingTask could never be attached to its run.
					beginAgentTask("Agent edit", {
						...meta,
						runId: runtime.activeRun?.id ?? null,
					});
				}
				const task = runtime.activeTask;
				if (!task) throw new Error("agent-tasks: failed to open a task");
				// INVARIANT J: a mutating tool may open the batch BEFORE it knows
				// whether it will actually mutate (the precondition check lives
				// inside execute). If the tool comes back with needsInput, the
				// batch is CANCELLED so the question the agent asks leaves zero
				// undo entries — asking must never be undoable.
				const openedBatch = metadata.mutatesEditor && !runtime.batchOpen;
				if (openedBatch) {
					engineStore.beginBatch();
					runtime.batchOpen = true;
					runtime.editorMutated = true;
					if (!task.before) task.before = engineStore.getState();
					// AX-6: group the task's native dispatches into ONE Rust
					// history entry, so one editor Undo reverts the task.
					await beginNativeTaskBatch();
				}
				try {
					// C34: the browser activity feed is driven from HERE, not from
					// the panel's own click handlers.
					//
					// The old feed logged what the *user* clicked in the panel and
					// was silent about everything the agent did on its own — which
					// is most of what it does. This is the one place that sees
					// every tool call the agent makes.
					const phrase = phraseFor(name);
					if (phrase) {
						pushActivity(
							"agent",
							phrase === "Reading the page" ? phrase : phrase,
						);
					}
					// C32: `requiresFreshObservation` is READ here. It was
					// declared on this table and read by nothing, so every value on
					// it - including the eleven `true`s added in C31 - was a claim
					// nobody acted on.
					//
					// A ref is only meaningful relative to the model that issued
					// it. If this run has not perceived the current page state, a
					// ref-taking tool has nothing valid to act on, so a fresh L2
					// perceive is injected first.
					if (metadata.requiresFreshObservation) {
						await ensureFreshPerception();
					}
					const raw = await (
						tool.execute as (a: unknown, b: unknown) => unknown
					)(args[0], args[1]);
					const result = raw as NeedsInputResult | undefined;
					// AX-1: tools fire-and-forget dispatchEditorCommand and then
					// hardcode ok/verified. Drain the façade-tracked native
					// legs now and override the claim when any declined or
					// failed — the model must never report "Done ✓" for an
					// edit Rust refused. (Off-shell drain is trivially true.)
					const nativeConfirmed = await drainPendingNativeDispatches();
					if (openedBatch && result?.needsInput === true) {
						// Nothing was mutated: discard the batch entirely.
						engineStore.cancelBatch(task.before ?? undefined);
						await endNativeTaskBatch(false);
						runtime.batchOpen = false;
						runtime.editorMutated = false;
						task.ops.push({ tool: name, ok: true, at: Date.now() });
						registerPending(task.runId, name, result);
						return result as never;
					}
					const confirmedResult =
						nativeConfirmed || result == null || typeof result !== "object"
							? result
							: {
									...result,
									ok: false,
									verified: false,
									error: `Native store did not confirm this edit (${name}); it was declined or failed to apply. Do not report it as done — re-read the project state before retrying.`,
								};
					const ok = confirmedResult?.ok !== false;
					task.ops.push({ tool: name, ok, at: Date.now() });
					// The recycling milestone: a reused tab changing sites with no
					// explanation reads as the agent wandering off. The expand
					// report names the retired domain, so the feed can say what
					// happened while the intent is still known.
					if (
						name === "browser_research_expand" &&
						typeof confirmedResult === "object" &&
						confirmedResult !== null
					) {
						const report = (confirmedResult as unknown as { report?: unknown }).report as
							| {
									tab_id?: unknown;
									opened_domain?: unknown;
									recycled_from_domain?: unknown;
							  }
							| undefined;
						if (
							typeof report?.recycled_from_domain === "string" &&
							report.recycled_from_domain.length > 0
						) {
							const tab =
								typeof report.tab_id === "string" && report.tab_id.length > 0
									? report.tab_id
									: "tab-?";
							const next =
								typeof report.opened_domain === "string" &&
								report.opened_domain.length > 0
									? report.opened_domain
									: "the next source";
							pushActivity(
								"agent",
								recycledTabMessage(tab, report.recycled_from_domain, next),
							);
						}
					}
					// C32: projection. A `browser_perceive` returns 200 elements
					// and an action returns a whole observation; neither belongs in
					// the model's context verbatim on every turn.
					return projectToolResult(name, confirmedResult) as never;
				} catch (err) {
					task.ops.push({ tool: name, ok: false, at: Date.now() });
					throw err;
				}
			},
		};
	}
	return wrapped as T;
}
```


### Source A39 — handleApply

Source `apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx:252–292`. SHA-256 `8b3deeff608ee38fa493ba6bf582f9c64657e985a58d62f94e551a8c97856c9a`.

```tsx
	const handleApply = useCallback(async () => {
		if (!clip || !result) return;

		const removeRegions = cutPlan.regions
			.filter((r) => r.action === "remove" && !r.excluded)
			.sort((a, b) => a.startMs - b.startMs);

		for (const region of removeRegions) {
			// PLAY-001A: each audition step is a real seek — route through
			// the pathway so transport/audio/monitor follow the playhead.
			seekToTimeMs((cmd) => { engineStore.dispatch(cmd); }, region.startMs);
			await new Promise((r) => setTimeout(r, 120));
		}

		// The cut is ONE user gesture: it must cost one undo entry on both
		// stacks and reach the native store as ONE ordered batch. The local
		// begin/end pair gives the browser build a single history entry; the
		// facade's batch dispatcher replays the same commands, in order,
		// inside a single native transaction.
		engineStore.beginBatch();
		try {
			await applyAutoCutSilence(
				{
					id: clip.id,
					display: clip.display,
					trim: clip.trim,
					trackId: clip.trackId,
					name: clip.name || "",
					type: clip.type,
					details: clip.details as Record<string, unknown>,
					linkGroupId: clip.linkGroupId,
				},
				cutPlan,
				engineStore,
			);
		} finally {
			engineStore.endBatch("Auto Cut Silence");
		}

		onClose();
	}, [clip, result, cutPlan, onClose]);
```


### Source A40 — trim_clip

Source `apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts:49–110`. SHA-256 `a2778e6470828c7dadd4a37e7dc456bca4283acbb07921aa2f62faf4c48ee453`.

```typescript
    trim_clip: tool({
      description:
        "Trim a clip on the timeline. Set its visible span with startMs/endMs (timeline milliseconds). Optionally set source in/out with trimStartMs/trimEndMs. Identify the clip by clipId or use the selected clip. Linked companion clips (e.g. extracted audio) are trimmed in sync automatically.",
      inputSchema: zodSchema(
        z.object({
          clipId: z.string().optional(),
          startMs: z.number(),
          endMs: z.number(),
          trimStartMs: z.number().optional(),
          trimEndMs: z.number().optional(),
          syncLinked: z.boolean().default(true),
        }),
      ),
      needsApproval: requiresApproval("trim_clip"),
      execute: async ({ clipId, startMs, endMs, trimStartMs, trimEndMs, syncLinked }) => {
        const r = resolveClipStrict(clipId);
        if (r.status === "ambiguous") return resolutionError(r, "clips");
        if (!r.match) return { ok: false, error: "Clip not found." };
        const clip = r.match;
        const display = { from: startMs, to: endMs };
        const trim =
          trimStartMs != null && trimEndMs != null
            ? { from: trimStartMs, to: trimEndMs }
            : undefined;
        void dispatchEditorCommand(trimClip(clip.id, display, trim));

        // Linked A/V sync — mirrors the manual trim engine (trimClipEdge
        // syncs linked companions; the absolute TRIM_CLIP path does not).
        // Apply the same timeline delta to each linked companion so the
        // audio stays aligned with the video.
        const synced: string[] = [];
        if (syncLinked) {
          const deltaFrom = startMs - clip.display.from;
          const deltaDur = endMs - startMs - (clip.display.to - clip.display.from);
          if (deltaFrom !== 0 || deltaDur !== 0) {
            const linked = getLinkedClipIds(engineStore.getState(), clip.id).filter((cid: string) => cid !== clip.id);
            engineStore.beginBatch();
            try {
              for (const cid of linked) {
                const c = engineStore.getState().clips[cid];
                if (!c) continue;
                const newFrom = Math.max(0, c.display.from + deltaFrom);
                const newTo = Math.max(newFrom + 1, c.display.to + deltaFrom + deltaDur);
                void dispatchEditorCommand(trimClip(cid, { from: newFrom, to: newTo }));
                synced.push(cid);
              }
            } finally {
              engineStore.endBatch("Trim clip");
            }
          }
        }

        const after = engineStore.getState().clips[clip.id];
        return {
          ok: true,
          verified: after != null && after.display.from === startMs && after.display.to === endMs,
          clipId: clip.id,
          display: after?.display,
          syncedLinkedClips: synced,
        };
      },
    }),
```


### Source A41 — matchMinted

Source `apps/editor-ui/src/features/editor/engine/audio-range-replay.ts:74–96`. SHA-256 `7c3a8e497d856418baff31240a594d2876cc8d8b38bb3ada29dc0e10ffe4b60d`.

```typescript
export function matchMinted(
	localMinted: readonly MintedClip[],
	nativeMinted: readonly MintedClip[],
): Map<string, string> {
	const byKey = new Map<string, string[]>();
	for (const m of nativeMinted) {
		const k = descKey(m.desc);
		const arr = byKey.get(k);
		if (arr) arr.push(m.id);
		else byKey.set(k, [m.id]);
	}
	const out = new Map<string, string>();
	for (const local of localMinted) {
		const candidates = byKey.get(descKey(local.desc));
		if (!candidates || candidates.length === 0) {
			throw new Error(
				`native replay minted no clip matching local ${local.id} (${descKey(local.desc)})`,
			);
		}
		out.set(local.id, candidates.shift() as string);
	}
	return out;
}
```


### Source A42 — rewriteCommandIds

Source `apps/editor-ui/src/features/editor/engine/audio-range-replay.ts:103–120`. SHA-256 `7c3a8e497d856418baff31240a594d2876cc8d8b38bb3ada29dc0e10ffe4b60d`.

```typescript
export function rewriteCommandIds(
	command: EditorCommand,
	translation: ReadonlyMap<string, string>,
): EditorCommand {
	if (translation.size === 0) return command;
	const walk = (value: unknown): unknown => {
		if (typeof value === "string") return translation.get(value) ?? value;
		if (Array.isArray(value)) return value.map(walk);
		if (value && typeof value === "object") {
			return Object.fromEntries(
				Object.entries(value as Record<string, unknown>).map(([k, v]) => [k, walk(v)]),
			);
		}
		return value;
	};
	const cloned = walk(command) as EditorCommand;
	return cloned;
}
```


### Source A43 — replayRecordedBatch

Source `apps/editor-ui/src/features/editor/engine/audio-range-replay.ts:137–173`. SHA-256 `7c3a8e497d856418baff31240a594d2876cc8d8b38bb3ada29dc0e10ffe4b60d`.

```typescript
export async function replayRecordedBatch(
	commands: readonly EditorCommand[],
	mintedByIndex: ReadonlyMap<number, readonly MintedClip[]>,
	deps: ReplayDeps,
): Promise<void> {
	const translation = new Map<string, string>();
	let prevNative = clipDescriptors(await deps.fetchNativeClips());
	await deps.beginBatch();
	try {
		for (let i = 0; i < commands.length; i++) {
			const command = commands[i];
			const applied = await deps.dispatchNative(rewriteCommandIds(command, translation));
			if (applied === false) {
				throw new Error(
					`native declined ${(command as { type?: unknown }).type ?? "command"}`,
				);
			}
			const localMinted = mintedByIndex.get(i);
			if (localMinted && localMinted.length > 0) {
				const nowNative = clipDescriptors(await deps.fetchNativeClips());
				const nativeMinted = mintedSince(prevNative, nowNative);
				for (const [l, n] of matchMinted(localMinted, nativeMinted)) {
					translation.set(l, n);
				}
				prevNative = nowNative;
			}
		}
		await deps.endBatch();
	} catch (err) {
		try {
			await deps.cancelBatch(true);
		} catch {
			/* the original error is the reportable one */
		}
		throw err;
	}
}
```


### Source A44 — commitProjectionBatch

Source `apps/editor-ui/src/features/editor/bridge/native-projection-commit.ts:6–18`. SHA-256 `3025a224d31a76773bf0554123a57dc73fd7a464089632d4efd5925eb95875c3`.

```typescript
export async function commitProjectionBatch(
  transaction: ProjectionTransaction, commands: readonly EditorCommand[],
): Promise<boolean> {
  const id = nativeProjectionTransactions.prepareCommit(transaction);
  if (!id || commands.length === 0) return false;
  const applied = await nativeContentRouter.batchCommands?.(commands, {
    transactionId: id,
    onReceipt: (receipt) => nativeProjectionTransactions.recordReceipt(
      transaction, receipt.transaction, receipt.result?.revision ?? 0, receipt.outcome === "committed",
    ),
  });
  return applied === true;
}
```


### Source A45 — ProjectionTransaction

Source `apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts:4–15`. SHA-256 `b525fcac7101d8ee89dc359a19760273fda735b4ac180d06af5c2148996c360a`.

```typescript
export interface ProjectionTransaction {
	readonly id: number;
	readonly target: string;
	readonly projectGeneration: number;
	readonly baseRevision: number | null;
	draftRevision: number;
	readonly scope?: string;
	readonly exclusive?: boolean;
	commitId: string | null;
	acceptedRevision: number | null;
	state: "draft" | "committing" | "accepted" | "declined" | "cancelled" | "superseded";
}
```


### Source A46 — ProjectionTransactions

Source `apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts:30–137`. SHA-256 `b525fcac7101d8ee89dc359a19760273fda735b4ac180d06af5c2148996c360a`.

```typescript
export class ProjectionTransactions<T> {
	private sequence = 0;
	private draftRevision = 0;
	private active = new Map<number, ProjectionTransaction>();
	private latestByTarget = new Map<string, number>();
	private latestByScope = new Map<string, number>();
	private latestExclusive = new Map<string, number>();
	private requestedGeneration: number | null = null;
	private running = false;

	constructor(private readonly deps: ProjectionDependencies<T>) {}

	begin(target: string, baseRevision: number | null = null, scope?: string, exclusive = false): ProjectionTransaction {
		const transaction: ProjectionTransaction = {
			id: ++this.sequence, target, baseRevision,
			projectGeneration: this.deps.generation(),
			draftRevision: ++this.draftRevision, scope, exclusive,
			commitId: null, acceptedRevision: null, state: "draft",
		};
		this.active.set(transaction.id, transaction);
		this.latestByTarget.set(target, transaction.id);
		if (scope) {
			this.latestByScope.set(scope, transaction.id);
			if (exclusive) this.latestExclusive.set(scope, transaction.id);
		}
		return transaction;
	}

	prepareCommit(transaction: ProjectionTransaction): string | null {
		if (!this.isLatest(transaction)) {
			transaction.state = "superseded";
			return null;
		}
		transaction.commitId ??= crypto.randomUUID();
		transaction.state = "committing";
		return transaction.commitId;
	}

	touch(transaction: ProjectionTransaction): boolean {
		if (!this.isLatest(transaction) || transaction.state !== "draft") return false;
		transaction.draftRevision = ++this.draftRevision;
		return true;
	}

	recordReceipt(transaction: ProjectionTransaction, id: string, revision: number, accepted: boolean): void {
		if (transaction.commitId !== id) return;
		transaction.acceptedRevision = accepted ? revision : null;
		transaction.state = accepted ? "accepted" : "declined";
	}

	cancel(transaction: ProjectionTransaction): void {
		if (transaction.state === "draft") transaction.state = "cancelled";
	}

	/** A later interaction on the same entity supersedes an older draft. */
	isLatest(transaction: ProjectionTransaction): boolean {
		const scopeCurrent = !transaction.scope || (transaction.exclusive
			? this.latestByScope.get(transaction.scope) === transaction.id
			: (this.latestExclusive.get(transaction.scope) ?? 0) <= transaction.id);
		return scopeCurrent && transaction.projectGeneration === this.deps.generation() &&
			this.latestByTarget.get(transaction.target) === transaction.id &&
			this.active.get(transaction.id) === transaction;
	}

	settle(transaction: ProjectionTransaction): void {
		if (this.active.get(transaction.id) !== transaction) return;
		this.active.delete(transaction.id);
		if (![...this.active.values()].some((item) => item.target === transaction.target)) {
			this.latestByTarget.delete(transaction.target);
		}
		if (transaction.scope && ![...this.active.values()].some((item) => item.scope === transaction.scope)) {
			this.latestByScope.delete(transaction.scope);
			this.latestExclusive.delete(transaction.scope);
		}
		this.pump();
	}

	request(generation = this.deps.generation()): void {
		if (generation !== this.deps.generation() || this.deps.switching()) return;
		this.requestedGeneration = generation;
		this.pump();
	}

	private pump(): void {
		if (this.running || this.active.size || this.requestedGeneration === null) return;
		const generation = this.requestedGeneration;
		this.requestedGeneration = null;
		if (generation !== this.deps.generation() || this.deps.switching()) return;
		const draft = this.draftRevision;
		const current = () => generation === this.deps.generation() &&
			!this.deps.switching() && draft === this.draftRevision && this.active.size === 0;
		this.running = true;
		void (async () => {
			try {
				const value = await this.deps.read();
				if (value !== null && current()) await this.deps.apply(value, current);
				if (!current() && generation === this.deps.generation() && !this.deps.switching()) {
					this.requestedGeneration = generation;
				}
			} catch (error) {
				this.deps.report(error);
			} finally {
				this.running = false;
				this.pump();
			}
		})();
	}
}
```


### Source A47 — applyAutoCutSilence

Source `apps/editor-ui/src/features/editor/engine/silence-apply.ts:217–225`. SHA-256 `565534eaa7548c94685078fcc09c7ece5f7dcfbba897a5ecb0da641363bce0ca`.

```typescript
export async function applyAutoCutSilence(
  clip: ClipSlice,
  cutPlan: CutPlan,
  store: { getState: () => any },
): Promise<boolean | null> {
  const commands = planAutoCutSilence(clip, cutPlan, store.getState());
  if (commands.length === 0) return null;
  return dispatchEditorCommands(commands);
}
```


## Appendix B — Proposed unified diffs

These are separate proposals. B1 is a coordinated final cutover after all native legacy callers are migrated and a desktop restart removes old IPC sessions. B2 and B3 address local grouping only. B4 is a defensive check while replay is migrated. Each diff passed a read-only git apply --check against this checkout. No diff was applied or compiled.

### B1 — Native admission and endpoint retirement

```diff
--- a/rust/engine/crates/octavius-app/src/dispatch_fenced.rs
+++ b/rust/engine/crates/octavius-app/src/dispatch_fenced.rs
@@ -308,6 +308,10 @@
 
         if self.batch_depth > 0 && self.batch_poisoned {
             return Err(StoreError::BatchPoisoned);
+        }
+
+        if self.in_batch() {
+            return Err(StoreError::BatchInProgress);
         }
 
         let pending_split_temp = match &cmd {
--- a/apps/desktop/src-tauri/src/commands/dispatch.rs
+++ b/apps/desktop/src-tauri/src/commands/dispatch.rs
@@ -242,6 +242,9 @@
     );
     let (applied, before, after, changed, audio_revision) = {
         let mut store = state.store.lock();
+        if store.in_batch() {
+            return Err("legacy edit batch in progress".into());
+        }
         let before = store.revision();
         let applied = store.dispatch(cmd);
         let (after, changed, audio_revision) = revision_and_changed(&store);
@@ -484,61 +487,6 @@
     ok
 }
 
-/// Open a native undo batch: every `octavius_dispatch` until the matching
-/// `octavius_batch_end` collapses into ONE history entry (mirrors TS
-/// `beginBatch`; Store::begin_batch nests, so re-entrant callers are safe).
-/// Infallible by construction ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â batching only arms depth bookkeeping.
-#[tauri::command]
-pub(crate) fn octavius_batch_begin(state: State<'_, AppState>) {
-    state.store.lock().begin_batch();
-}
-
-/// Close a native undo batch opened by `octavius_batch_begin`. A no-op without
-/// a matching begin (Store::end_batch guards depth 0), so a caller that is
-/// unsure whether its begin landed can always end safely. Publishes
-/// `octavius://project-changed` only when the close actually recorded a
-/// gesture (an empty batch changes nothing).
-#[tauri::command]
-pub(crate) fn octavius_batch_end(app: tauri::AppHandle, state: State<'_, AppState>) {
-    let (before, after, changed, audio_revision) = {
-        let mut store = state.store.lock();
-        let before = store.revision();
-        store.end_batch();
-        let (after, changed, audio_revision) = revision_and_changed(&store);
-        (before, after, changed, audio_revision)
-    };
-    if after != before {
-        if is_render_relevant(&changed) {
-            // Batch close is a CONTENT boundary: keep and retarget an armed
-            // preroll rather than superseding the play intent.
-            state.supersede_preview_for_history_restore();
-        }
-        emit_project_changed(&app, after, changed, audio_revision);
-    }
-}
-
-/// Abort a native undo batch. `restore` rolls the project back to the
-/// pre-batch snapshot (TS `cancelBatch(restore)`); `false` drops the
-/// bookkeeping and keeps whatever the batch already applied.
-#[tauri::command]
-pub(crate) fn octavius_batch_cancel(app: tauri::AppHandle, state: State<'_, AppState>, restore: bool) {
-    let (before, after, changed, audio_revision) = {
-        let mut store = state.store.lock();
-        let before = store.revision();
-        store.cancel_batch(restore);
-        let (after, changed, audio_revision) = revision_and_changed(&store);
-        (before, after, changed, audio_revision)
-    };
-    if after != before {
-        if is_render_relevant(&changed) {
-            // Batch rollback is a CONTENT boundary: keep and retarget an armed
-            // preroll rather than superseding the play intent.
-            state.supersede_preview_for_history_restore();
-        }
-        emit_project_changed(&app, after, changed, audio_revision);
-    }
-}
-
 // ---------------------------------------------------------------------------
 // ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§10.1 native command endpoints (2026-09-18)
 //
@@ -556,6 +504,10 @@
     let type_name = command_type_name(&cmd);
     let (applied, before, after, changed, audio_revision) = {
         let mut store = state.store.lock();
+        if store.in_batch() {
+            tracing::warn!("legacy edit batch in progress");
+            return false;
+        }
         let before = store.revision();
         let applied = store.dispatch(cmd);
         let (after, changed, audio_revision) = revision_and_changed(&store);
--- a/apps/desktop/src-tauri/src/app.rs
+++ b/apps/desktop/src-tauri/src/app.rs
@@ -112,11 +112,6 @@
         octavius_undo,
         #[cfg(not(test))]
         octavius_redo,
-        octavius_batch_begin,
-        #[cfg(not(test))]
-        octavius_batch_end,
-        #[cfg(not(test))]
-        octavius_batch_cancel,
         octavius_snap_begin,
         octavius_snap_evaluate,
         octavius_snap_end,
```

### B2 — Close Auto Cut local grouping before awaiting

```diff
--- a/apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx
+++ b/apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx
@@ -268,9 +268,10 @@
 		// begin/end pair gives the browser build a single history entry; the
 		// facade's batch dispatcher replays the same commands, in order,
 		// inside a single native transaction.
+		let pending: ReturnType<typeof applyAutoCutSilence>;
 		engineStore.beginBatch();
 		try {
-			await applyAutoCutSilence(
+			pending = applyAutoCutSilence(
 				{
 					id: clip.id,
 					display: clip.display,
@@ -287,6 +288,7 @@
 		} finally {
 			engineStore.endBatch("Auto Cut Silence");
 		}
+		await pending;
 
 		onClose();
 	}, [clip, result, cutPlan, onClose]);
```

### B3 — Group linked trim and await confirmation

```diff
--- a/apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts
+++ b/apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts
@@ -7,7 +7,9 @@
 import { resolveClipStrict, resolveMediaStrict, resolutionError } from "./resolve";
 import { resolveClipSet } from "./semantic-resolve";
 import { requiresApproval } from "./approval-policy";
-import { dispatchEditorCommand } from "@/features/editor/bridge/dispatch-facade";
+import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/bridge/dispatch-facade";
+import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";
+import { getProjectSwitchGeneration } from "@/features/editor/bridge/project-switch";
 
 export function buildTimelineTools() {
   return {
@@ -70,32 +72,35 @@
           trimStartMs != null && trimEndMs != null
             ? { from: trimStartMs, to: trimEndMs }
             : undefined;
-        void dispatchEditorCommand(trimClip(clip.id, display, trim));
-
-        // Linked A/V sync — mirrors the manual trim engine (trimClipEdge
-        // syncs linked companions; the absolute TRIM_CLIP path does not).
-        // Apply the same timeline delta to each linked companion so the
-        // audio stays aligned with the video.
+        const commands = [trimClip(clip.id, display, trim)];
         const synced: string[] = [];
         if (syncLinked) {
           const deltaFrom = startMs - clip.display.from;
           const deltaDur = endMs - startMs - (clip.display.to - clip.display.from);
           if (deltaFrom !== 0 || deltaDur !== 0) {
             const linked = getLinkedClipIds(engineStore.getState(), clip.id).filter((cid: string) => cid !== clip.id);
-            engineStore.beginBatch();
-            try {
-              for (const cid of linked) {
-                const c = engineStore.getState().clips[cid];
-                if (!c) continue;
-                const newFrom = Math.max(0, c.display.from + deltaFrom);
-                const newTo = Math.max(newFrom + 1, c.display.to + deltaFrom + deltaDur);
-                void dispatchEditorCommand(trimClip(cid, { from: newFrom, to: newTo }));
-                synced.push(cid);
-              }
-            } finally {
-              engineStore.endBatch("Trim clip");
+            for (const cid of linked) {
+              const c = engineStore.getState().clips[cid];
+              if (!c) continue;
+              const newFrom = Math.max(0, c.display.from + deltaFrom);
+              const newTo = Math.max(newFrom + 1, c.display.to + deltaFrom + deltaDur);
+              commands.push(trimClip(cid, { from: newFrom, to: newTo }));
+              synced.push(cid);
             }
           }
+        }
+        const generation = getProjectSwitchGeneration();
+        let pending: Promise<boolean | null>;
+        engineStore.beginBatch();
+        try {
+          pending = dispatchEditorCommands(commands);
+        } finally {
+          engineStore.endBatch("Trim clip");
+        }
+        const applied = await pending;
+        if (getProjectSwitchGeneration() !== generation ||
+            applied === false || (isNativeShell() && applied !== true)) {
+          return { ok: false, verified: false, error: "Trim was not confirmed for this project." };
         }
 
         const after = engineStore.getState().clips[clip.id];
```

### B4 — Reject ambiguous native split matches

```diff
--- a/apps/editor-ui/src/features/editor/engine/audio-range-replay.ts
+++ b/apps/editor-ui/src/features/editor/engine/audio-range-replay.ts
@@ -90,6 +90,11 @@
 				`native replay minted no clip matching local ${local.id} (${descKey(local.desc)})`,
 			);
 		}
+		if (candidates.length !== 1) {
+			throw new Error(
+				`native replay minted ambiguous clips for local ${local.id} (${descKey(local.desc)})`,
+			);
+		}
 		out.set(local.id, candidates.shift() as string);
 	}
 	return out;
```


### B5 — Guard synchronous import entry points

Apply with B1 at cutover. This also moves the fallible browser hash before opening its batch. The import error branch still uses end rather than rollback and needs separate failure qualification. The diff passed git apply --check only.

```diff
--- a/apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs
+++ b/apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs
@@ -814,15 +814,18 @@
     };
     let (outcome, before, after, changed, audio_revision) = {
         let mut store = state.store.lock();
+        if store.in_batch() {
+            return Err("legacy edit batch in progress".into());
+        }
         if let Some(expected) = expected_revision {
             if store.revision() != expected {
                 return Err("PROJECT_REVISION_STALE".into());
             }
         }
         let before = store.revision();
-        store.begin_batch();
         let hash = octavius_media::media_hash::sha256_of_file(&path)
             .map_err(|error| format!("{error:#}"))?;
+        store.begin_batch();
         let provenance = browser_asset_provenance(source_url, page_url, session_id, filename, hash);
         let imported = match import_media_file_with_provenance(&mut store, &path, Some(provenance))
         {
--- a/apps/desktop/src-tauri/src/commands/clipping_import.rs
+++ b/apps/desktop/src-tauri/src/commands/clipping_import.rs
@@ -52,6 +52,9 @@
 
     let (before, after, changed, audio_revision, clip_ids, error, rejections) = {
         let mut store = state.store.lock();
+        if store.in_batch() {
+            return Err("legacy edit batch in progress".into());
+        }
         if let Some(expected) = expected_revision {
             if store.revision() != expected {
                 return Err("PROJECT_REVISION_STALE".to_string());
```

## Appendix C — Additional source evidence

### octavius_browser_add_to_timeline

Source `apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs:793–873`. SHA-256 `a9c0494ee65c42dd35cb768834036e9574ca268f8455dafd883dc5d912b191de`.

```rust
pub(crate) async fn octavius_browser_add_to_timeline(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    download_id: String,
    target_track_id: Option<String>,
    drop_time_ms: Option<f64>,
    expected_revision: Option<u64>,
) -> Result<DropMediaResult, String> {
    let (path, source_url, page_url, session_id, filename) = {
        let manager = state.browser.lock();
        let filename = manager.download_filename(&download_id);
        let path = browser::downloads::newest_download(manager.download_root(), &filename)?;
        let source_url = manager.download_source_url(&download_id);
        let observation = manager.status().observation;
        (
            path,
            source_url,
            observation.as_ref().map(|o| o.url.clone()),
            manager.status().session_id,
            filename,
        )
    };
    let (outcome, before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        if let Some(expected) = expected_revision {
            if store.revision() != expected {
                return Err("PROJECT_REVISION_STALE".into());
            }
        }
        let before = store.revision();
        store.begin_batch();
        let hash = octavius_media::media_hash::sha256_of_file(&path)
            .map_err(|error| format!("{error:#}"))?;
        let provenance = browser_asset_provenance(source_url, page_url, session_id, filename, hash);
        let imported = match import_media_file_with_provenance(&mut store, &path, Some(provenance))
        {
            Ok(value) => value,
            Err(error) => {
                store.end_batch();
                return Err(format!("{error:#}"));
            }
        };
        let intent = DropIntent {
            asset_id: imported.id,
            name: imported.name,
            file_type: imported.kind,
            src: imported.path,
            duration_ms: imported.duration_ms.unwrap_or(0.0),
            source_in_ms: None,
            source_out_ms: None,
            width: imported.width.unwrap_or_default() as f64,
            height: imported.height.unwrap_or_default() as f64,
            fps: 0.0,
            drop_time_ms,
            target_track_id,
            color: None,
        };
        let outcome = octavius_app::timeline_ops::commit_external_drop(&mut store, &intent);
        store.end_batch();
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (outcome, before, after, changed, audio_revision)
    };
    if outcome.success {
        state.invalidate_render_caches();
    }
    if after != before {
        emit_project_changed(&app, after, changed, audio_revision);
    }
    let project = {
        let store = state.store.lock();
        serde_json::to_value(&store.project).map_err(|error| error.to_string())?
    };
    Ok(DropMediaResult {
        success: outcome.success,
        error: outcome.error,
        clip_id: outcome.clip_id,
        track_id: outcome.track_id,
        created_track: outcome.created_track,
        project,
    })
}
```

### octavius_clipping_import

Source `apps/desktop/src-tauri/src/commands/clipping_import.rs:20–183`. SHA-256 `c361613c24467eae29b00aa255757a9b5a8a8eddf0ad121cb80ccfe0b0ca5649`.

```rust
pub(crate) fn octavius_clipping_import(
    app: AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    candidate_ids: Vec<String>,
    expected_revision: Option<u64>,
) -> Result<ClippingImportResult, String> {
    if state.historical_preview.lock().is_some() {
        return Err("historical preview is active; timeline is read-only".to_string());
    }
    let set = set_store(&app).load(&clip_id).map_err(|e| error_text(&e))?;
    let selected: Vec<(usize, &octavius_clipping::ClipCandidate)> = set
        .candidates
        .iter()
        .enumerate()
        .filter(|(_, candidate)| candidate_ids.contains(&candidate.id))
        .collect();
    if selected.is_empty() {
        return Err("no candidates selected".to_string());
    }
    if selected.len() != candidate_ids.len() {
        return Err("some selected candidates were not found in the persisted set".to_string());
    }
    let outputs: Vec<PathBuf> = selected
        .iter()
        .map(|(index, _)| data_root(&app).join("sets").join(&clip_id).join(&set.render_outputs[*index]))
        .collect();
    for path in &outputs {
        if !path.is_file() {
            return Err(format!("generated clip is missing: {}", path.display()));
        }
    }

    let (before, after, changed, audio_revision, clip_ids, error, rejections) = {
        let mut store = state.store.lock();
        if let Some(expected) = expected_revision {
            if store.revision() != expected {
                return Err("PROJECT_REVISION_STALE".to_string());
            }
        }
        let source_clip = store
            .project
            .clips
            .get(&clip_id)
            .ok_or_else(|| format!("source clip not found: {clip_id}"))?;
        let insert_at = source_clip.display.to;
        // Verify every accepted candidate against the original source window
        // before any project mutation. Never import a clip whose source ranges
        // fall outside the visible part of the media.
        let trim_from = source_clip.trim.from.round() as i64;
        let trim_to = source_clip.trim.to.round() as i64;
        let gate = SourceRangeGate::for_window(trim_from, trim_to)
            .map_err(|e| format!("CLIPPING_RANGE_OUTSIDE_SOURCE: {e}"))?;
        let mut rejections = Vec::new();
        // Revalidate against the CURRENT project trim, never an earlier run's
        // verdict. Every rejected candidate gets a typed evidence record.
        for (_, candidate) in &selected {
            for (start, end) in candidate.ranges() {
                let start_ms = (start * 1000.0).round() as i64;
                let end_ms = (end * 1000.0).round() as i64;
                if let Some(fault) = gate.interval_fault(start, end) {
                    rejections.push(EliminationEvidence::new(
                        candidate.id.clone(),
                        EliminationStage::SourceRangeValidation,
                        gate.reason_for(fault, start, end),
                    ));
                    return Ok(ClippingImportResult {
                        success: false,
                        error: Some(format!(
                            "CLIPPING_RANGE_OUTSIDE_SOURCE: candidate {} uses {start_ms}..{end_ms} ms, source window is {trim_from}..{trim_to} ms",
                            candidate.id
                        )),
                        clip_ids: Vec::new(),
                        project: serde_json::Value::Null,
                        rejections,
                    });
                }
            }
        }
        let before = store.revision();
        store.begin_batch();
        let mut clip_ids = Vec::new();
        let mut failure: Option<String> = None;
        let mut cursor = insert_at;
        for ((index, candidate), path) in selected.iter().zip(outputs.iter()) {
            let imported = match import_media_file_with_provenance(&mut store, path, None) {
                Ok(value) => value,
                Err(err) => {
                    failure = Some(format!("{err:#}"));
                    break;
                }
            };
            let intent = DropIntent {
                asset_id: imported.id,
                name: candidate.title.clone(),
                file_type: "video".to_string(),
                src: imported.path,
                duration_ms: imported.duration_ms.unwrap_or_else(|| candidate.rendered_duration_s() * 1000.0),
                source_in_ms: None,
                source_out_ms: None,
                width: imported.width.unwrap_or_default() as f64,
                height: imported.height.unwrap_or_default() as f64,
                fps: 0.0,
                drop_time_ms: Some(cursor),
                target_track_id: None,
                color: None,
            };
            let outcome = commit_external_drop(&mut store, &intent);
            if !outcome.success {
                failure = Some(outcome.error.unwrap_or_else(|| "drop failed".to_string()));
                break;
            }
            cursor += candidate.rendered_duration_s() * 1000.0;
            if let Some(id) = outcome.clip_id {
                clip_ids.push(id);
            }
            let _ = index;
        }
        // Candidate-project rule: validate the whole candidate before
        // publishing it. Any relationship error rolls the batch back.
        if failure.is_none() {
            if let Err(err) = octavius_vcs::validate_project_relationships(&store.project) {
                failure = Some(format!("import failed validation: {err:?}"));
            }
        }
        if failure.is_some() {
            store.cancel_batch(true);
        } else {
            store.end_batch();
        }
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (before, after, changed, audio_revision, clip_ids, failure, rejections)
    };

    if let Some(message) = error {
        // A rolled-back batch still bumps the store revision. Publish that
        // revision so the UI never drifts ahead of native authority.
        if after != before {
            emit_project_changed(&app, after, changed, audio_revision);
        }
        return Ok(ClippingImportResult {
            success: false,
            error: Some(message),
            clip_ids,
            project: serde_json::Value::Null,
            rejections,
        });
    }
    state.invalidate_render_caches();
    if after != before {
        emit_project_changed(&app, after, changed, audio_revision);
    }
    let project = {
        let store = state.store.lock();
        serde_json::to_value(&store.project).map_err(|e| e.to_string())?
    };
    Ok(ClippingImportResult {
        success: true,
        error: None,
        clip_ids,
        project,
        rejections,
    })
}
```

### split_clip_with_temp_ids

Source `rust/engine/crates/octavius-core/src/reducer/clips.rs:396–535`. SHA-256 `166a909308662d274bb468bdeb69a21e97b1e9c1f7c4b3c8d8ab8964a6e7e56a`.

```rust
pub(crate) fn split_clip_with_temp_ids(
    project: &mut Project,
    clip_id: &str,
    split_time_ms: f64,
    temporary_ids: Option<&SplitTemporaryIds>,
) -> bool {
    if let Some(temp) = temporary_ids {
        if temp.left.is_empty()
            || temp.right.is_empty()
            || temp.left == temp.right
            || project.clips.contains_key(&temp.left)
            || project.clips.contains_key(&temp.right)
        {
            return false;
        }
    }
    let src = match project.clips.get(clip_id) {
        Some(c) => c.clone(),
        None => return false,
    };
    if split_time_ms <= src.display.from || split_time_ms >= src.display.to {
        return false;
    }
    let group_ids = get_linked_clip_ids(project, clip_id);
    let mut group_clips = Vec::new();
    for id in group_ids {
        if let Some(c) = project.clips.get(&id) {
            if split_time_ms > c.display.from && split_time_ms < c.display.to {
                group_clips.push(c.clone());
            }
        }
    }
    if group_clips.is_empty() {
        return false;
    }
    let is_multi = group_clips.len() > 1;
    let left_group = is_multi.then(|| uuid::Uuid::new_v4().to_string());
    let right_group = is_multi.then(|| uuid::Uuid::new_v4().to_string());
    let mut selection = Vec::new();
    // Plan the transition boundary remap BEFORE mutating anything: an
    // ambiguous mapping must reject the whole split atomically. Pieces take
    // pre-generated ids so the plan can reference them.
    let piece_ids: Vec<(String, String)> = group_clips
        .iter()
        .map(|_| (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string()))
        .collect();
    let transition_plan = match plan_transition_actions(project, |id, role| {
        match group_clips.iter().position(|c| c.id == id) {
            Some(i) => match role {
                TransitionRole::Entrance => EndpointMap::Retarget(piece_ids[i].0.clone()),
                TransitionRole::Exit => EndpointMap::Retarget(piece_ids[i].1.clone()),
            },
            None => EndpointMap::Identity,
        }
    }) {
        Ok(p) => p,
        Err(TransitionRetargetError::Ambiguous { .. }) => return false,
    };
    for (index, c) in group_clips.into_iter().enumerate() {
        let Some(original) = project.clips.remove(&c.id) else {
            continue;
        };
        let (first_id, second_id) = piece_ids[index].clone();
        let delta = split_time_ms - original.display.from;
        // F-01: the split boundary is a SOURCE time. Timeline deltas map
        // through the clip's rate, mirrored inside the trim window when
        // reversed — the inverse of resolve_source_time (source_time.rs).
        // Keyframe partitioning below stays in display-local time (delta).
        let src_delta = delta * clip_source_rate(&original);
        let (first_trim, second_trim) = if clip_is_reversed(&original) {
            let boundary = original.trim.to - src_delta;
            (
                TimeRange {
                    from: boundary,
                    to: original.trim.to,
                },
                TimeRange {
                    from: original.trim.from,
                    to: boundary,
                },
            )
        } else {
            let boundary = original.trim.from + src_delta;
            (
                TimeRange {
                    from: original.trim.from,
                    to: boundary,
                },
                TimeRange {
                    from: boundary,
                    to: original.trim.to,
                },
            )
        };
        let first = Clip {
            id: first_id.clone(),
            display: TimeRange {
                from: original.display.from,
                to: split_time_ms,
            },
            trim: first_trim,
            name: format!("{} (1)", original.name),
            link_group_id: left_group.clone().or(original.link_group_id.clone()),
            ..original.clone()
        };
        let second = Clip {
            id: second_id.clone(),
            display: TimeRange {
                from: split_time_ms,
                to: original.display.to,
            },
            trim: second_trim,
            name: format!("{} (2)", original.name),
            link_group_id: right_group.clone().or(original.link_group_id),
            ..original
        };
        project.clips.insert(first_id.clone(), first);
        project.clips.insert(second_id.clone(), second);
        let source_keyframes = project.keyframes_by_clip.remove(&c.id);
        if let Some(source) = source_keyframes {
            let (left, right) = partition_keyframe_value(&source, delta);
            if let Some(v) = left {
                project.keyframes_by_clip.insert(first_id.clone(), v);
            }
            if let Some(v) = right {
                project.keyframes_by_clip.insert(second_id.clone(), v);
            }
        }
        if let Some(track) = project.tracks.get_mut(&c.track_id) {
            track.clip_ids.retain(|id| id != &c.id);
            track.clip_ids.push(first_id.clone());
            track.clip_ids.push(second_id.clone());
        }
        selection.push(first_id);
        selection.push(second_id);
    }
    apply_transition_actions(project, transition_plan);
    project.ui.selection = selection;
    true
}
```



## Appendix D — Correction review records

The numbered records below use the source spans and diffs in Appendices A–C. All new test names are proposals. The only executed checks for these proposed diffs were read-only patch applicability checks. Existing reproduction results are inherited from the linked audit evidence.

### Native admission and retirement — B1 and B5

1. **Original file and function.** See the complete Store and IPC functions in A, and the two import entry points in C. The relevant native paths are dispatch.rs, dispatch_fenced.rs, Tauri commands/dispatch.rs, app.rs, browser_cmd/research_acquisition.rs and clipping_import.rs.
2. **Complete existing relevant source.** A contains the Store dispatch, batch, replacement, fenced dispatch and IPC functions. C contains both import functions. Each excerpt has an exact source range and file hash.
3. **Exact defect-producing control flow.** The IPC wrappers lock and call store.dispatch without checking the open batch. Single-command fenced content reaches self.dispatch when batch depth is nonzero. Import entry points can start another batch while the shared Store is already in a batch.
4. **Reproduction evidence.** NATIVE_BATCH_REPRO.md and verify-native-batch-ownership.rs record the out-of-order close. The existing assertion is assert_eq!(store.project.name, "gesture A") followed by assert!(!store.project.tracks[&track].solo). This deliberately confirms the faulty result. The existing fenced test asserts BatchInProgress for batch submission, which leaves single-command admission uncovered.
5. **Exact root cause.** Stack position represents synchronous nesting and contains no external owner identity. Individual IPC locks cannot establish ownership across calls. Replacement clears the stack, allowing a stale close to consume a later batch.
6. **Proposed unified diff.** B1 and B5. Apply together only after the caller migration and a restart. Save-owned lifecycle changes need independent review.
7. **Why each changed line is required.** The fenced guard follows replay, fence and poison checks and precedes mutation. The two IPC guards run while holding the same lock as dispatch. Import guards run before opening the synchronous batch. Hashing before begin prevents an early error from stranding a batch. Removing the three registered handlers and their implementations eliminates stale identity-free closes. Store::dispatch and the synchronous batch primitives remain available to locked internal helpers.
8. **Expected corrected execution.** A new external command cannot join a residual batch. An exact stored receipt may replay without mutation. A fenced list acquires the lock once, opens and closes its own batch, and may call Store::dispatch internally. Existing Store::undo and redo refuse an open batch. An old fence fails after replacement; direct replacement paths remain subject to Save ownership review.
9. **Regression test and expected result.** Propose external_fenced_command_rejects_open_batch, external_legacy_dispatch_rejects_open_batch, import_rejects_open_batch and browser_hash_failure_does_not_open_batch. Check project, history depth, revision, audio revision, changed slices and receipt lookup before and after rejection. Check synchronous nested paste and a successful fenced list, including undo and redo. Run the native fenced command in section 1 and the desktop IPC tests after authorization.
10. **Remaining unverified behavior.** No compilation or test run was performed for these diffs. Verify all direct Store writers, IPC registration checks, transport behavior, import failure side effects and Save replacement paths. Browser import failure still ends its batch; atomic import rollback and filesystem effects require a separate decision. B1 rejects transport during a residual batch, so qualify that exceptional state before release.

### Auto Cut local grouping — B2

1. **Original file and function.** timeline/auto-cut-silence-panel.tsx, handleApply, and engine/silence-apply.ts, applyAutoCutSilence.
2. **Complete existing relevant source.** See the corresponding A excerpts, plus createEditorBatchDispatcher in bridge/dispatch-facade.ts.
3. **Exact defect-producing control flow.** beginBatch precedes await applyAutoCutSilence and endBatch occurs in finally after the promise settles.
4. **Reproduction evidence.** Source inspection establishes the open interval. A controlled pending native reply can let an unrelated edit enter the local batch. No new execution was performed.
5. **Exact root cause.** A shared local checkpoint survives a yield even though the local command loop has already run.
6. **Proposed unified diff.** B2.
7. **Why each changed line is required.** Retain the promise, finish the synchronous local group, then await completion. This preserves one local group without leaving the batch open during the native wait.
8. **Expected corrected execution.** Local commands are applied and grouped before the event loop resumes. A separate edit while native completion is pending owns a separate local history entry.
9. **Regression test and expected result.** Propose auto_cut_does_not_hold_local_batch_across_await. Pause the native reply, perform an unrelated edit, resume, and undo each independently. Assert native receipt and local history separately. Repeat decline and project switch.
10. **Remaining unverified behavior.** The async wrapper can reject after local work, and B2 alone does not handle a false or null native result. Verify generation after audition delays and reconcile failed optimistic work before adopting this candidate. No test was run.

### Linked trim — B3

1. **Original file and function.** ai/tools/timeline-tools.ts, trim_clip.execute.
2. **Complete existing relevant source.** See the trim_clip property in A and the batch dispatcher excerpt.
3. **Exact defect-producing control flow.** The primary dispatch precedes beginBatch; each linked dispatch is fire-and-forget, and the tool returns success before confirmation.
4. **Reproduction evidence.** Source shows separate local history boundaries and no awaited result. Native ordering under load has not been measured.
5. **Exact root cause.** The primary and companions are assembled and sent as separate intents despite one user operation.
6. **Proposed unified diff.** B3.
7. **Why each changed line is required.** Build the ordered list from the pre-edit state, group local dispatch synchronously, await the native batch, and check the project generation before reporting success.
8. **Expected corrected execution.** The primary and linked edits share one history boundary. Native rejection or a changed generation returns an unconfirmed result.
9. **Regression test and expected result.** Propose linked_trim_is_one_history_entry. Trim linked video/audio, check both ranges, one undo and redo, committed receipt and revision. Reject a member and switch projects during the pending reply; report failure and reconcile without changing the new project.
10. **Remaining unverified behavior.** Type checking, native reducer equivalence, linked companion effects and web history have not been exercised. Verify the facade handles a local no-op or exception and that filtering cannot silently omit required commands.

### Split matching — B4

1. **Original file and function.** engine/audio-range-replay.ts, matchMinted and replayRecordedBatch.
2. **Complete existing relevant source.** A contains both functions and rewriteCommandIds. C contains the native split reducer.
3. **Exact defect-producing control flow.** matchMinted takes the first descriptor match with candidates.shift(), even when several native clips match.
4. **Reproduction evidence.** Two native clips with the same rounded descriptor produce multiple candidates. This is a source-derived case, with no new execution.
5. **Exact root cause.** A rounded descriptor is not a unique identity. A wrong match can redirect a later command to a different clip.
6. **Proposed unified diff.** B4.
7. **Why each changed line is required.** Reject multiple candidates before selecting one. The existing missing-candidate path already rejects an absent match.
8. **Expected corrected execution.** An ambiguous mapping fails replay and enters the existing cancellation path. This does not make the legacy cross-IPC batch owned.
9. **Regression test and expected result.** Propose replay_rejects_ambiguous_split_mapping. Supply two equal descriptors, assert rejection, cancellation and no later dependent dispatch. Check the unique and missing cases and recorded history.
10. **Remaining unverified behavior.** No test was run. Matching still depends on descriptor precision and the legacy cancellation path. B4 is a temporary defense while replay migrates to atomic submission.

### Individual effect gesture — unresolved replacement

1. **Original file and function.** player/effect-drag.ts beginEffectDrag, tickEffectDrag and endEffectDrag; bridge/native-gesture-batch.ts createGestureBatch.
2. **Complete existing relevant source.** A contains all four implementations and the shared instance.
3. **Exact defect-producing control flow.** begin and end call the shared editGestureBatch; the global preview-active boolean is also set and cleared by any effect control.
4. **Reproduction evidence.** Start effect control A, start B, unmount A, then change B. Source permits A to close the shared batch and clear the preview flag. Desktop scheduling is unverified.
5. **Exact root cause.** A singleton boolean cannot distinguish mounted controls or separate pointer, wheel and keyboard interactions.
6. **Proposed unified diff.** No safe final diff yet. Decide whether the existing native preview can render the local projection or an owner-scoped native preview extension is required.
7. **Why each changed line is required.** Each control must retain its own handle and release only that handle. Preview-active lifetime must cover all active controls. Inspect the effect panel callback wiring listed in the implementation plan before changing exports.
8. **Expected corrected execution.** A stale cleanup affects only A. B continues to preview and commits once. Escape cancels A without restoring B's work.
9. **Regression test and expected result.** Propose effect_control_unmount_preserves_other_gesture. Exercise both close orders, wheel, keyboard and pointer cancellation. Compare the same native frame and final history.
10. **Remaining unverified behavior.** Live native effect preview and audio preview equivalence, target conflict policy and callback ownership remain unqualified. No replacement signature has been approved.

### Gesture wrapper — unresolved replacement

1. **Original file and function.** bridge/native-gesture-batch.ts createGestureBatch and editGestureBatch.
2. **Complete existing relevant source.** A contains the complete factory and singleton.
3. **Exact defect-producing control flow.** fireNative sends begin, end and cancel without an owner and allows promises to settle later.
4. **Reproduction evidence.** The native harness demonstrates the stack failure; delayed IPC and overlapping controls are source-derived scenarios.
5. **Exact root cause.** The wrapper tracks local openness and pending replies, while native calls identify no transaction.
6. **Proposed unified diff.** Deferred until preview qualification. Replacing the wrapper with another boolean cannot resolve ownership.
7. **Why each changed line is required.** Remove native begin/end/cancel defaults only after each caller owns a projected draft or an explicitly scoped native preview. Retain synchronous local grouping for web commands.
8. **Expected corrected execution.** A handle settles once; late replies cannot close or reconcile a newer handle.
9. **Regression test and expected result.** Propose gesture_late_reply_does_not_settle_new_owner. Resolve promises out of order, verify owner state and one accepted history entry.
10. **Remaining unverified behavior.** Determine all callback clients and native preview transport before implementation.

### Keyframe gesture — unresolved replacement

1. **Original file and function.** store/use-keyframe-store.ts mirrorKeyframeOp, syncToEngine, beginKeyframeEdit, endKeyframeEdit and cancelKeyframeEdit.
2. **Complete existing relevant source.** See A for each function and keyframeGestureBatch.
3. **Exact defect-producing control flow.** Per-key native operations are sent immediately, while a separate shared keyframe batch surrounds the interaction.
4. **Reproduction evidence.** The source allows keyframe B to overlap effect A. Cancelling an older track operation may race a newer edit. The existing native harness establishes the underlying stack failure.
5. **Exact root cause.** Per-key mirroring and whole-track synchronization have different routes without a shared per-interaction ownership token.
6. **Proposed unified diff.** Deferred pending the preview decision. Choose one native route for the final write and preserve per-key identities.
7. **Why each changed line is required.** Avoid duplicate per-key and whole-track native writes. Guard rollback against the latest track and generation. Keep markOurs and audio keyframe synchronization aligned.
8. **Expected corrected execution.** Stage or preview the owned track, then commit once. A cancelled older edit cannot overwrite a newer accepted track.
9. **Regression test and expected result.** Propose keyframe_cancel_preserves_other_effect_edit. Check key IDs, audio sampling at the same clip-local time, undo/redo and revision.
10. **Remaining unverified behavior.** Verify native keyframe and audio preview, hydration races and selection changes. No test was run.

### Curve staging — unresolved replacement

1. **Original file and function.** curves/use-curve-staging.ts, useCurveStaging.
2. **Complete existing relevant source.** A contains the full hook.
3. **Exact defect-producing control flow.** The fallback opens and closes the legacy batch, while the native draft path already uses commitProjectionBatch.
4. **Reproduction evidence.** Property changes, reset and unmount reach different cleanup paths in the hook. Inspect the exact branches in A. No new runtime reproduction was performed.
5. **Exact root cause.** The fallback and draft paths have different ownership and lifecycle rules.
6. **Proposed unified diff.** Deferred until preview and web fallback behavior are qualified. Preserve the existing native draft path.
7. **Why each changed line is required.** Settle the original transaction on every exit, reject stale property or generation, and remove only obsolete native fallback calls.
8. **Expected corrected execution.** A completed curve creates one undo entry; reset or unmount cancels only its own draft.
9. **Regression test and expected result.** Propose curve_property_change_settles_old_draft. Change property during a pending commit, then unmount. Verify newer draft and accepted history remain intact.
10. **Remaining unverified behavior.** Native preview equivalence, web history and queued fence validation remain untested.

### Mask overlay — unresolved replacement

1. **Original file and function.** player/mask-overlay-host.tsx handleMaskChange, handleMaskDelete, handleDragStart and handleDragEnd.
2. **Complete existing relevant source.** See A for the four callbacks.
3. **Exact defect-producing control flow.** Drag callbacks open and close the local batch while mask updates flow through the supplied callbacks.
4. **Reproduction evidence.** Selection or unmount during drag can outlive the captured target. This is source-derived and requires UI qualification.
5. **Exact root cause.** Local grouping does not establish ownership of the native mask updates or the target at completion.
6. **Proposed unified diff.** Deferred until callback owners and native mask preview are verified. Group deletion as a synchronous command list where supported.
7. **Why each changed line is required.** Capture clip and mask identity, settle on release or cancellation, and never write into a newly selected target.
8. **Expected corrected execution.** Drag preview follows the intended mask; Escape restores only the owned draft and leaves other edits intact.
9. **Regression test and expected result.** Propose mask_drag_selection_change_cancels_owner. Compare mask coordinates and tracking keyframes at the same frame, then verify history and revision.
10. **Remaining unverified behavior.** Native preview, tracking coordinate conversion, callback wiring and unmount cleanup require qualification.

### Asynchronous agent task — unresolved replacement

1. **Original file and function.** bridge/dispatch-facade.ts beginNativeTaskBatch and endNativeTaskBatch; ai/runtime/agent-tasks.ts withAgentTaskEnvelope and endAgentTask.
2. **Complete existing relevant source.** A contains the flag, both functions, task envelope and task close.
3. **Exact defect-producing control flow.** A global flag spans awaited tool calls; abort restores the pre-task snapshot and closes the global native batch.
4. **Reproduction evidence.** Pause a mutating tool, perform a user edit, then abort the task. Source shows the shared checkpoint exposure; the complete desktop sequence remains unmeasured.
5. **Exact root cause.** Task ownership is implicit and the snapshot includes unrelated work. The global drain also observes other pending native legs.
6. **Proposed unified diff.** Deferred until task semantics are chosen. Per-tool fenced commits preserve read-after-write but change task undo and abort. A task draft needs an explicit staged read contract. Owner-scoped incremental native changes require conflict-aware rollback in the existing Store.
7. **Why each changed line is required.** Carry the task identity through tool execution and confirmation. Remove the global flag and snapshot rollback only when cancellation and history semantics are defined.
8. **Expected corrected execution.** An unrelated user edit survives task failure or abort. A stale task cannot mutate a replacement project.
9. **Regression test and expected result.** Propose task_abort_preserves_user_edit. Pause tool A, commit user B, abort A, check project, history, revision and receipts. Also test needsInput with no mutation and a lost reply.
10. **Remaining unverified behavior.** Product requirements for task-wide undo and abort, tool read-after-write, cancellation and generation changes remain open. No final API or test result is claimed.

### Dependent IDs and receipt extension — unresolved replacement

1. **Original file and function.** dispatch_fenced.rs dispatch_batch_fenced and dispatch_fenced, audio-range-replay.ts replayRecordedBatch, and reducer/clips.rs split_clip_with_temp_ids.
2. **Complete existing relevant source.** See A for the receipt and dispatch functions and C for the native split reducer.
3. **Exact defect-producing control flow.** Batch receipts return an empty mapping list. Replay fetches native clips after a split and rewrites subsequent commands using descriptor matches.
4. **Reproduction evidence.** The source permits ambiguous descriptors. The single-command path infers IDs from track and boundary; linked splits require specific verification.
5. **Exact root cause.** Later commands need the identities created by earlier native operations, while the existing batch contract supplies no intermediate result references. The native split reducer validates temporary IDs but generates its own piece IDs. The TypeScript reducer can use temporary IDs for the selected clip.
6. **Proposed unified diff.** B4 only rejects ambiguous matches. A complete batch extension requires a wire contract for command-indexed result references and per-command mappings, or proven caller-supplied IDs across both reducers.
7. **Why each changed line is required.** Resolve each reference against the actual preceding result while holding the existing Store lock. Reject missing, duplicate and wrong-kind references before publishing. Include the full request and base in idempotency validation.
8. **Expected corrected execution.** Split, resolve the selected piece and apply the dependent command as one atomic batch. Failure restores project and metadata and returns no committed history entry.
9. **Regression test and expected result.** Propose batch_split_resolves_following_clip_reference. Cover linked splits, collisions, missing IDs, failed later commands, identical replay and ID reuse. Assert mappings, one undo, unchanged fence on failure and correct redo.
10. **Remaining unverified behavior.** The wire extension is not specified or implemented. Audit paste and source-edit IDs separately. Receipt retention is bounded, and an unknown lookup cannot prove non-execution.
