# IPC and reconciliation evidence

## Static inventory

Run node docs/native-professional-qualification-2026-12-26/audit-ipc.cjs from the repository root. The script parses editor-ui source with the installed TypeScript compiler and records each literal reference, enclosing owner, line and syntactic call context. The output is ipc-source-references.json. It uses the 296 registered names from the existing master reconstruction, so changes to Rust registration require regenerating that input first.

The scan found 224 names with literal references, 72 without, and 9 syntactically dynamic invoke calls. These are syntax counts, including declarations and data, and do not establish runtime reachability. The prior 228-name text scan used a different matching method. Missing literals can represent intentionally gated APIs, wrapper arguments, generated names or unused surfaces. Dynamic calls are listed with their source locations for manual tracing.

## Traced boundary

1. dispatch-facade.ts creates a local optimistic projection and routes native content commands. native-authority.ts determines authority mode. UI-only and historical-preview restrictions can stop routing.
2. native-content-driver.ts:469 routes the legacy dispatch. At 534 the fenced path uses an expected revision fence and transaction identity. Its error handling queries transaction status after uncertain transport outcomes and requests a canonical envelope when necessary.
3. At 612 the batch path submits a filtered command list through the mailbox. The native fenced batch invokes Store operations under the native boundary. The result updates the confirmed fence and invokes the receipt callback.
4. native-projection-commit.ts connects a gesture to its receipt. native-projection-transactions.ts tracks active targets, project generation and draft revision. Its reconciliation read is ordered behind queued native edits, and apply is guarded against newer drafts and project switches.
5. Native project-changed events update revision mirrors. A decline need not emit that event, so the facade explicitly requests reconciliation. Persistence captures native project state.

## Remaining risks

**Partial** The batch path filters UI-only and preview-blocked commands before submission. Confirm each caller treats the returned result as applying to the routable subset, especially when the preview or project changes while queued. The pre-enqueue switch guard alone does not prove execution-time generation safety. Inject a switch between enqueue and execution and inspect both native projects.

**Partial** The batch catch path queries the receipt and clears its confirmed fence. An unknown receipt is rethrown. Verify the gesture owner always settles and requests reconciliation after unknown outcomes, including failed status reads. The projection pump waits for active transactions to settle, so missing settlement can delay reconciliation indefinitely.

**Confirmed** The single-command path has distinct applied, no-op, rejected and unknown outcomes. Test each through the actual caller, including harmless view-only no-ops and render-affecting declines. Check native state, local projection, history and reopened project together.

**Confirmed** The legacy begin/end/cancel IPC endpoints take no transaction identity. A mailbox can order individual calls without establishing ownership across multiple calls. The fenced batch path is available for atomic gestures. Audit remaining direct batch callers before removing the legacy route.

The live caller chain is concrete. player/effect-drag.ts:30 and 52 uses editGestureBatch. store/use-keyframe-store.ts:369 creates a separate keyframeGestureBatch. Both bind through bridge/native-gesture-batch.ts to the same native batchBegin, batchEnd and batchCancel endpoints. Each instance has its own open flag, while Store has one depth and a LIFO checkpoint stack. If the effect gesture begins, a keyframe gesture begins, then the effect gesture cancels with restore, the native cancellation pops the keyframe checkpoint. The opposite closing order is required by the stack. Physical reproduction and caller scheduling frequency remain unmeasured.

The transition panel provides a separate trace. transition-panel.tsx:165-180 sends updateTransition through engineDispatch. engine/commands/part_03.ts:112 constructs UPDATE_TRANSITION. The native wire variant is in commands.rs:287 and reducer/reduce.rs:410 handles the patch, including duration clamping. The registry identifies the command at command_registry.rs:296. Preview and persistence consume the resulting native project. A live duration edit still needs an end-to-end receipt, rendered-frame and reopen comparison.

Run audit-command-contracts.cjs after the control trace scripts to regenerate command-contract-index.json. It cross-references source factories, registry entries, Rust variants and candidate controls. The syntax match covers 94 commands with direct factory returns and 15 commands with local control candidates. Aliases, imported callbacks, nonliteral returns and complex registry entries require manual resolution. The 122 parsed records are not an authoritative command count.

## Verification boundary

The parser run is an executed source inventory. It does not resolve dynamic call graphs or prove behavior. The above scenarios require targeted integration evidence. No application or protected caption files were changed.
