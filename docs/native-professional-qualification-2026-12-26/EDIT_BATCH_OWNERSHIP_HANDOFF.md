# Edit-batch ownership — implementation handoff

## Authorization and order

This handoff authorizes no implementation. Preserve all existing working-tree changes. Recheck HEAD, source hashes and patch applicability before any authorized work. The [patch review](EDIT_BATCH_OWNERSHIP_PATCH_REVIEW.md) contains the exact candidate diffs and initial status. The [verification matrix](EDIT_BATCH_OWNERSHIP_VERIFICATION_MATRIX.md) defines the controlled tests.

1. Obtain independent Save/VCS ownership evidence. The owner must close the interleavings in the final spec, including same-ID replacement and out-of-order writes. Bind the hydrated frontend generation to the native epoch under the replacement protocol. Do not edit Save-owned files.
2. Close the native entry-point inventory against supported compiled registrations. Guard every external content writer and asynchronous commit under the lock. Preserve synchronous internal nesting. Settle transport behavior with actual playback and residual batches. Do not remove legacy endpoints yet.
3. After explicit authorization, review F1 as a single Rust/TS change. Compile the native crate and desktop command surface, run request-bound receipt tests and targeted frontend tests. Verify structured precondition errors, callback exceptions, lost responses and exact replay. The TS read-only batch-open accessor can be included with F1.
4. Resolve task ownership with the agent owner. Prove read-after-write, cancellation and undo behavior while another user edit occurs. The current task envelope conflicts with independent B2/B3 submissions. Keep their AI paths disabled until this gate passes.
5. Review B2 and B3 with F1 and the lifecycle binding in place. Migrate both Auto Cut callers. Exercise success, rejection, unknown and committed-unverified results, full history stacks and concurrent local edits. Unsupported dependency remaps remain refused. Verify the real output at equivalent media positions.
6. Review B6 and the clipping path. Inject failures at every boundary and verify depth, project, history, revision, cache and file ownership. The B6 change does not replace clipping qualification or async staging ownership.
7. Qualify preview, ID-dependent callers and remaining gesture owners individually. Choose their contracts with the relevant owners. Migrate every legacy caller, then re-scan production and tests. Only then consider B1 endpoint removal and admission cutover.
8. Run the complete authorized regression matrix, full TypeScript and native builds, and desktop playback, preview, export and Save checks. Record source, runtime and physical output evidence separately.

## Ownership boundaries

| Area | Proposed files | Boundary |
| --- | --- | --- |
| F1 | `native-content-driver.ts`, `dispatch-facade.ts`, `engine-core/store.ts`, Rust `octavius-app/src/dispatch_fenced.rs` and desktop `commands/dispatch.rs` | Bridge and receipt contract. Rust status lookup is bound to the same base and payload. Coordinate with bridge and native Store owners. |
| B2 | `silence-apply.ts`, `auto-cut-silence-panel.tsx`, `ai/tools/ai-tools.ts` | Only Auto Cut and its tool call site. The shared AI file contains caption tools. Coordinate ownership and leave caption/text sections untouched. |
| B3 | `ai/tools/timeline-tools.ts` | Only linked trim and its result contract. Agent runtime owns the enclosing task behavior. |
| B6 | `commands/browser_cmd/research_acquisition.rs`, Rust `octavius-app/src/dispatch.rs` | Browser import and read-only depth accessor. Coordinate browser and Store owners. Existing nested helpers stay synchronous. |
| Protected | `commands/project.rs`, `commands/vcs.rs`, recovery and persistence code, caption/text subsystem | No modifications proposed. Save/VCS owners supply their own fixes and evidence. Preserve unrelated working-tree changes. |

Paths in the table are relative to the repository or the matching editor/desktop source directory as listed in the patch review. Shared files require owner coordination before implementation. Tests and configuration are outside this assignment.

## Operational decisions

- A new native intent gets one UUID, one immutable command list and its original fence. A lost response uses request-bound status lookup. Unknown is not permission to replay. A confirmed committed operation with an advanced readback is committedUnverified.
- Native B2/B3 never push TS history. Web execution stages the supported commands through the existing reducer, verifies the candidate and closes history before notifying subscribers. A declined command leaves both stacks untouched. Do not restore an old snapshot after awaiting native work.
- Guarded projection refresh may decline when another local edit has occurred. The projection owner must establish ordered reconciliation for tracked and untracked changes. If it cannot, keep the affected operation blocked. Never clear web history as a generic repair.
- Complex Auto Cut clips require a separately proven remap of effects, keyframes, transitions and matte ownership. The candidate rejects them. Full-source 1:1 analysis is the current limited scope. Broader support requires a source-window analysis contract.
- An unexpected nested helper closing the outer batch can already have altered history. Report the invariant breach, invalidate caches and stop cutover. The current helper has no such return path. No panic recovery is claimed.
- Keep the existing Store and receipt machinery. A new transaction manager is outside scope.

## Final classification

| Change | Classification | Gate |
| --- | --- | --- |
| Read-only TS batch-open accessor | READY AFTER EXPLICIT AUTHORIZATION | Targeted TypeScript check passed. Include with F1, subject to owner coordination. |
| F1 native receipt and owned facade | SOURCE AUDIT REQUIRED | Targeted TS check and Rust parse passed. Native compilation, IPC and receipt tests remain required. |
| Local-only staged batch | RUNTIME QUALIFICATION REQUIRED | Verify reducer staging, subscriber reentrancy and undo/redo before cutover. |
| B2 Auto Cut | RUNTIME QUALIFICATION REQUIRED | F1, lifecycle correlation, task ownership, history and source-window gates. Complex remaps remain a PRODUCT/API DECISION REQUIRED. |
| B3 linked trim | RUNTIME QUALIFICATION REQUIRED | F1, lifecycle correlation and task ownership. Verify full group and no-replay result handling. |
| B6 browser rollback and clipping parity | RUNTIME QUALIFICATION REQUIRED | Fault injection, revision/events, cache and file ownership. Invariant breach policy remains open. |
| B1 admission and endpoint removal | SOURCE AUDIT REQUIRED | Close direct/async writers and all callers. RUNTIME QUALIFICATION REQUIRED for transport. BLOCKED BY ANOTHER OWNER for Save/VCS. |
| B4 generated IDs | PRODUCT/API DECISION REQUIRED | Prove shared deterministic IDs or add command-indexed results to existing receipts. Descriptor ambiguity defense alone is insufficient. |
| Live effect, keyframe and mask preview | PRODUCT/API DECISION REQUIRED | Compare actual native render and audio before selecting deferred or owner-aware preview. RUNTIME QUALIFICATION REQUIRED. |
| Agent task ownership | PRODUCT/API DECISION REQUIRED | Specify read-after-write, abort, user interleaving and undo semantics. |
| Save, recovery and replacement | BLOCKED BY ANOTHER OWNER | Independent Save/VCS evidence and epoch binding are mandatory. |

No candidate is approved for production by its applicability result. All production work waits for explicit authorization and the applicable owner gates.
