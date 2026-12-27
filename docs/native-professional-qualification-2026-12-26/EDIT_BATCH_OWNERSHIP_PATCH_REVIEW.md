# Edit-batch ownership — patch review

## Reproducibility

Repository root `D:/Octavius_Studio_Native`, branch `production-readiness`, HEAD `a6db34f0fbff74739cf98d7d9320f0baf9b4978e`. The working tree was already extensively modified and contained untracked files. The exact porcelain snapshot captured before these documents was written is included below. No reset, clean, stash, branch switch, stage, commit or push was used.

Target inspected was Windows x86_64 MSVC, Tauri desktop and editor UI. Rust 1.97.1, Cargo 1.97.1, edition 2021, Node v24.12.0. Rust workspace `rust/engine/Cargo.toml` and desktop `apps/desktop/src-tauri/Cargo.toml`. Editor TypeScript configuration `apps/editor-ui/tsconfig.json` uses strict mode, ES2022 and bundler resolution. No desktop build or Cargo feature configuration was executed. The target is an inspection scope, not a compiled configuration attestation.

All four diffs were checked individually with `git apply --check -` against the actual working tree and exited 0. They were generated from isolated source copies and were never applied to the repository. Seven proposed TypeScript files were checked in memory using the repository TypeScript compiler and tsconfig with no emit and incremental disabled. The targeted syntactic and semantic diagnostics plus options/global diagnostics returned 0. This does not cover every dependent file or the full application. Rustfmt parsed four proposed Rust files from stdin with edition 2021 and skip_children enabled, exit 0 each. This is syntax evidence only. No Rust compilation, tests, native IPC, GPU, audio or desktop runtime qualification was run.

The proposed router test snippet was also checked through the virtual compiler host and returned 0 targeted diagnostics. No test was executed or added to the repository.

The virtual TypeScript check uses the changed files as roots, the repository next-env declaration, the parsed editor tsconfig and an in-memory compiler host overlay. It requests syntactic and semantic diagnostics for those roots and options/global diagnostics. No build output is emitted. After any candidate edit, repeat all checks. The exact source hashes below refer to working-tree bytes, including existing modifications.

## Correctness review

F1 carries the originating fence through the mailbox. Receipt delivery occurs outside the transport catch. Request-bound lookup checks the native digest using the same batch digest as dispatch. The legacy ID-only lookup remains available for diagnostics. Unknown results have no callback and cannot authorize replay. A precondition error is definitive only when received as the structured native envelope. An unrecognized error stays unknown.

B2 and B3 use the new authoritative-only facade path. They require native history ownership and an unopened local batch. No optimistic local command or history entry is created on native submission. The local-only batch stages supported commands with the existing reducer, verifies before publication and closes history before notifying subscribers. This avoids rolling back a reentrant subscriber edit. The conservative projection refresh refuses to overwrite a changed local state except playhead movement. It can leave a stale display when concurrent local changes exist. The existing projection owner must resolve that case, and untracked writers require qualification.

B2 intentionally rejects complex clips and ambiguous time mapping. It does not implement effect/keyframe remapping. Native analysis reads the source file, so full-source 1:1 restrictions are required. B3 is blocked in the current task envelope. Its committedUnverified and unknown results must survive the agent runtime and must never trigger replay.

B6 uses the existing synchronous Store. The helper currently has no failure return after its nested begin. Depth and checkpoint checks guard failure paths. If the outer level has already closed unexpectedly, history cannot be reconstructed by cancel; report the invariant breach and stop cutover. Panic recovery and filesystem staging ownership remain unqualified.

B1, B4 and preview/task API work have no new implementation diff in this revision. Their unresolved gates are specified in the final spec and handoff. Do not apply a candidate by itself. F1 is a prerequisite for B2 and B3. B6 includes the native batch-depth getter. Review the combined change after Save and task ownership integration.

## Source fingerprints

| Working-tree source | SHA-256 |
| --- | --- |
| `apps/editor-ui/src/features/editor/bridge/native-content-driver.ts` | `afbc9c983e5be9fdcba690e5ae911999f81a85a2c47d356dde2c6137aa15bd9a` |
| `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts` | `bdc9effe8b0fcb725a021793bb56b24a5046530e5b7dd1919ceb6dbd008da961` |
| `apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs` | `a9c0494ee65c42dd35cb768834036e9574ca268f8455dafd883dc5d912b191de` |
| `apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx` | `8b3deeff608ee38fa493ba6bf582f9c64657e985a58d62f94e551a8c97856c9a` |
| `apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts` | `a2778e6470828c7dadd4a37e7dc456bca4283acbb07921aa2f62faf4c48ee453` |
| `apps/editor-ui/src/features/editor/engine/silence-apply.ts` | `565534eaa7548c94685078fcc09c7ece5f7dcfbba897a5ecb0da641363bce0ca` |
| `apps/editor-ui/src/features/editor/ai/tools/ai-tools.ts` | `9d81230a55d50cd6708df1ef2b725bc93b283e455fb120f38281d15b2042301c` |
| `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` | `e850bd1d3adea874cb73ea9f4ed7dc2c9f36e6de5df9870aeb14eada0607099e` |
| `apps/desktop/src-tauri/src/commands/dispatch.rs` | `ccc7f1f31f555b818c74a3fdf51b79869dec2c2bdf2621625f164d34c25ab826` |
| `rust/engine/crates/octavius-app/src/dispatch.rs` | `40bc1398a409342295e18dff5378d5c9b6ba075ea96686c4e5889f5b9dcfc427` |
| `apps/editor-ui/src/features/editor/engine/engine-core/store.ts` | `267b1016a5957fc576fb61a3918c69c1bc3b00568be9430c841e82ed3c08d10d` |
| `apps/desktop/src-tauri/src/app.rs` | `3ed3ea6a6fd67fcda175bb7b76663b67358a21dddbd80bb925344f8bdcb7a864` |
| `apps/desktop/src-tauri/src/commands/project.rs` | `395fb172fe40f86899a1065bc7105880db8f040009b2486b5081f3fb5244cd93` |
| `apps/desktop/src-tauri/src/commands/vcs.rs` | `21847d93f3b8d77a6b8bc8e2b47580d795270b1689ac422cdd83d71b453932d8` |
| `apps/desktop/src-tauri/src/commands/clipping_import.rs` | `c361613c24467eae29b00aa255757a9b5a8a8eddf0ad121cb80ccfe0b0ca5649` |
| `rust/engine/crates/octavius-app/src/timeline_ops/drop.rs` | `552c9771706277832a704c279cd6e65f2a584a4473767a12c3d578093d64d543` |
| `rust/engine/crates/octavius-app/src/media_ops.rs` | `f4e765711c8116fb037d0fe7ac79f6a14747c58d80cf0a4ec78d07ce68414049` |
| `apps/editor-ui/src/features/editor/bridge/native-authority-hydrate.ts` | `d9dcdda226b0e344087c903afadce5d0361f57200ce2c4d1fd0d24bb0442f684` |
| `apps/editor-ui/src/features/editor/bridge/native-projection-transactions.ts` | `b525fcac7101d8ee89dc359a19760273fda735b4ac180d06af5c2148996c360a` |
| `apps/editor-ui/src/features/editor/bridge/project-switch.ts` | `d3123f5cedc6f6bf34b42e99097d7f65e0989155e66cf710ad48ee4c1919804b` |
| `apps/editor-ui/src/features/editor/ai/runtime/agent-tasks.ts` | `6dc5ab3763fe876fe43329badf95f7582c682a662869f58dae4c622abbd3f587` |
| `docs/native-professional-qualification-2026-12-26/EDIT_BATCH_OWNERSHIP_FINAL_QUALIFICATION.md` | `59662846594b0cea0844e47488f0b23a58bd991e9073fa499166635eb29b1313` |
| `apps/editor-ui/tsconfig.json` | `51f0674ee69da556f1fab21d98697b44a4b8f2c1d4b3c42702fb8f5b31203975` |
| `rust/engine/Cargo.toml` | `c2891fc979c74f6c31b170fead73a80344f4f1f4b57cb9ab70884efe03c7b832` |
| `apps/desktop/src-tauri/Cargo.toml` | `e33ab8a249eb4e1f562b82c3f55225efa9d65d70ba2dfce9a97f3cc9381109d5` |
| `apps/desktop/src-tauri/tauri.conf.json` | `5eda6468ba3b1a1795df300087bb25c1d304648ae0c2a92e9fe47a59dac9df10` |

## Proposed diffs

### F1

`apps/editor-ui/src/features/editor/bridge/native-content-driver.ts`, `apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts`, `rust/engine/crates/octavius-app/src/dispatch_fenced.rs`, `apps/desktop/src-tauri/src/commands/dispatch.rs`, `apps/editor-ui/src/features/editor/engine/engine-core/store.ts`

```diff
--- a/apps/editor-ui/src/features/editor/bridge/native-content-driver.ts
+++ b/apps/editor-ui/src/features/editor/bridge/native-content-driver.ts
@@ -180,6 +180,16 @@
 	| "unknown"
 	| { idReused: { existingDigest: number } };
 
+/** A structured native precondition rejection, before batch execution. */
+export class NativeBatchNotCommitted extends Error {}
+
+function isBatchPreconditionRejection(error: unknown): boolean {
+  if (!error || typeof error !== "object" || !("code" in error) || !("message" in error)) return false;
+  const e = error as { code: unknown; message: unknown };
+  return typeof e.message === "string" &&
+    (e.code === "stateDiverged" || e.code === "batchInProgress" || e.code === "invalidInput");
+}
+
 export type FencedDispatchOutcome =
 	| { status: "applied"; fence: RevisionFence; receipt: TransactionReceipt }
 	| { status: "noop"; fence: RevisionFence; receipt: TransactionReceipt }
@@ -221,6 +231,7 @@
 	 */
 	batchCommands?(commands: readonly EditorCommand[], options?: {
 		transactionId: string;
+		expectedFence?: RevisionFence;
 		onReceipt?: (receipt: TransactionReceipt) => void;
 	}): Promise<boolean | null>;
 	batchBegin(): Promise<null>;
@@ -594,45 +605,63 @@
 		// invoke("<command>"), and routing through a helper would blind it.
 		batchCommands: (commands, options) => {
 			if (isProjectSwitchInProgress()) return Promise.resolve(null);
-			const routable = commands
-				.filter((command) => !isNativeUiOnly(command) && !isBlockedDuringPreview(command.type))
-				.map(snapshotCommand);
+			const expected = options?.expectedFence ? { ...options.expectedFence } : undefined;
+			const eligible = commands.filter((command) =>
+				!isNativeUiOnly(command) && !isBlockedDuringPreview(command.type));
+			if (expected && eligible.length !== commands.length) return Promise.resolve(false);
+			let routable: EditorCommand[];
+			try {
+				routable = expected ? structuredClone(eligible) : eligible.map(snapshotCommand);
+			} catch {
+				return Promise.reject(new NativeBatchNotCommitted("Batch payload could not be frozen."));
+			}
 			if (routable.length === 0) return Promise.resolve(null);
-			return mailbox.enqueue(
-				async () => {
-					if (!confirmedFence) {
-						const envPending = invokeNative<ProjectEnvelope>("octavius_project_envelope");
-						if (!envPending) return null;
-						const env = await envPending;
-						if (!env) return null;
-						confirmedFence = env.fence;
-					}
-					const transactionId = options?.transactionId ?? crypto.randomUUID();
+			const transactionId = options?.transactionId ?? crypto.randomUUID();
+			return mailbox.enqueue(async () => {
+				if (isProjectSwitchInProgress()) return null;
+				if (!expected && !confirmedFence) {
+					const env = await invokeNative<ProjectEnvelope>("octavius_project_envelope");
+					if (!env) return null;
+					confirmedFence = env.fence;
+				}
+				const base = expected ?? confirmedFence;
+				if (!base) return null;
+				let receipt: TransactionReceipt | undefined;
+				let applied: boolean | null = null;
+				try {
+					const result = await invokeNative<FencedDispatchResponse>("octavius_dispatch_batch_fenced", {
+						transactionId, expectedFence: base, commands: routable,
+					});
+					if (!result) return null;
+					confirmedFence = result.fence;
+					receipt = result.receipt;
+					applied = result.applied;
+				} catch (error) {
+					confirmedFence = null;
+					if (isBatchPreconditionRejection(error))
+						throw new NativeBatchNotCommitted("Native batch rejected before execution.");
 					try {
-						const pending = invokeNative<FencedDispatchResponse>("octavius_dispatch_batch_fenced", {
-							transactionId, expectedFence: confirmedFence, commands: routable,
-						});
-						if (pending === null) return null;
-						const result = await pending;
-						confirmedFence = result.fence;
-						options?.onReceipt?.(result.receipt);
-						return result.applied;
-					} catch (error) {
-						confirmedFence = null;
-						// A lost reply may follow a successful atomic commit. Query the
-						// same identity before reporting a failure to the gesture owner.
-						try {
-							const lookup = await invokeNative<ReceiptLookup>("octavius_transaction_status", { transactionId });
-							if (lookup && typeof lookup === "object" && "found" in lookup) {
-								options?.onReceipt?.(lookup.found);
-								return lookup.found.outcome === "committed";
-							}
-						} catch { /* canonical reconciliation handles an unknown outcome */ }
-						throw error;
-					}
-				},
-				{ priority: "critical" },
-			);
+						const lookup = await invokeNative<ReceiptLookup>("octavius_transaction_status", {
+              transactionId, expectedFence: base, commands: routable,
+            });
+						if (lookup && typeof lookup === "object" && "found" in lookup) {
+							receipt = lookup.found;
+							applied = receipt.outcome === "committed";
+						}
+					} catch { /* outcome remains unknown */ }
+					if (!receipt) throw error;
+				}
+				if (!receipt || receipt.transaction !== transactionId ||
+					receipt.base.epoch !== base.epoch || receipt.base.revision !== base.revision ||
+					receipt.commandTag !== "EDIT_GESTURE_BATCH") {
+					confirmedFence = null;
+					throw new Error("Unmatched batch receipt");
+				}
+				// Deliver once, outside the transport catch. A consumer exception cannot trigger a lookup or redelivery.
+				try { options?.onReceipt?.(receipt); }
+				catch (error) { console.error("[batch receipt callback]", error); }
+				return applied;
+			}, { priority: "critical" });
 		},
 		batchBegin: () => {
 			const pending = invoke<null>("octavius_batch_begin", undefined, {
--- a/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts
+++ b/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts
@@ -51,9 +51,12 @@
 import { withMdsDispatchTrace } from "./mds-client";
 import {
 	nativeContentRouter,
+	NativeBatchNotCommitted,
 	type NativeContentRouter,
+	type RevisionFence,
+	type TransactionReceipt,
 } from "./native-content-driver";
-import type { EditorCommand } from "../engine/engine-core";
+import type { EditorCommand, Project } from "../engine/engine-core";
 import { engineStore } from "../engine/engine-core";
 import { isBlockedDuringPreview } from "../preview-mode";
 
@@ -559,3 +562,107 @@
 export const dispatchEditorCommands = createEditorBatchDispatcher((command, opts) =>
 	engineStore.dispatch(command, opts),
 );
+
+/** Native-authority content only. No optimistic local commands or local history. */
+export type OwnedBatchResult =
+  | { status: "committed"; receipt: TransactionReceipt }
+  | { status: "notCommitted"; receipt?: TransactionReceipt }
+  | { status: "notSubmitted"; reason: string }
+  | { status: "unknown"; transactionId: string };
+
+export async function submitOwnedNativeBatch(
+  commands: readonly EditorCommand[], fence: RevisionFence,
+): Promise<OwnedBatchResult> {
+  if (!isNativeAuthority() || isProjectSwitchInProgress() || !nativeContentRouter.batchCommands ||
+      !commands.length || commands.some(c => !isNativelyRoutable(c) || isBlockedDuringPreview(c.type))) {
+    return { status: "notSubmitted", reason: "Native batch unavailable or blocked." };
+  }
+  const transactionId = crypto.randomUUID();
+  const box: { receipt?: TransactionReceipt } = {};
+  try {
+    await nativeContentRouter.batchCommands(commands, {
+      transactionId, expectedFence: { ...fence }, onReceipt: r => { box.receipt = r; },
+    });
+  } catch (error) {
+    if (error instanceof NativeBatchNotCommitted) return { status: "notCommitted" };
+    return { status: "unknown", transactionId };
+  }
+  const r = box.receipt;
+  if (!r || r.transaction !== transactionId || r.base.epoch !== fence.epoch ||
+      r.base.revision !== fence.revision) return { status: "unknown", transactionId };
+  if (r.outcome === "committed" && r.result) return { status: "committed", receipt: r };
+  if (r.outcome === "noOp" || (typeof r.outcome === "object" && "rejected" in r.outcome))
+    return { status: "notCommitted", receipt: r };
+  return { status: "unknown", transactionId };
+}
+
+// The comparison deliberately includes all clip data and the collections used
+// to resolve media, links, transitions, keyframes and ripple targets.
+const editKeys = ["id", "rootSequenceId", "sequences", "clips", "tracks",
+  "transitions", "keyframesByClip", "keyframes", "assets", "effects",
+  "uploads", "mediaAssets"] as const;
+
+export function stableEditJson(value: unknown): string {
+  return JSON.stringify(value, (_key, v: unknown) =>
+    v && typeof v === "object" && !Array.isArray(v)
+      ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => a.localeCompare(b)))
+      : v) ?? "undefined";
+}
+function editSignature(project: Record<string, unknown> | Project): string {
+  const p = project as unknown as Record<string, unknown>;
+  return stableEditJson(editKeys.map(k => [k, p[k]]));
+}
+export interface OwnedEditSnapshot {
+  project: Project;
+  localState: Project;
+  signature: string;
+  generation: number;
+  fence: RevisionFence | null;
+}
+export function isOwnedEditCurrent(owner: OwnedEditSnapshot): boolean {
+  return !isProjectSwitchInProgress() && !engineStore.isBatchOpen() &&
+    owner.generation === getProjectSwitchGeneration() &&
+    owner.signature === editSignature(engineStore.getState());
+}
+export async function captureOwnedEditSnapshot(): Promise<OwnedEditSnapshot | null> {
+  if (isProjectSwitchInProgress() || engineStore.isBatchOpen() ||
+      (isNativeAuthority() && engineStore.canRecordHistory())) return null;
+  const local = engineStore.getState();
+  const owner: OwnedEditSnapshot = {
+    project: local, localState: local, signature: editSignature(local),
+    generation: getProjectSwitchGeneration(), fence: null,
+  };
+  if (!isNativeAuthority()) return owner;
+  const envelope = await nativeContentRouter.getProjectEnvelope?.();
+  if (!envelope || !isOwnedEditCurrent(owner) ||
+      editSignature(envelope.project) !== owner.signature) return null;
+  owner.project = envelope.project as unknown as Project;
+  owner.fence = { ...envelope.fence };
+  return owner;
+}
+
+/** Apply canonical state only if no local update occurred since capture.
+ * A later local edit must be resolved by the normal projection owner.
+ */
+export async function reconcileOwnedEdit(owner: OwnedEditSnapshot): Promise<void> {
+  // Audition seeks may change only the playhead. Every other local field
+  // must still match the captured state before a full projection is applied.
+  const withoutPlayhead = (p: Project) => stableEditJson({ ...p, ui: { ...p.ui, playheadTime: 0 } });
+  const original = withoutPlayhead(owner.localState);
+  const current = () => !isProjectSwitchInProgress() && !engineStore.isBatchOpen() &&
+    !engineStore.canRecordHistory() && getProjectSwitchGeneration() === owner.generation &&
+    withoutPlayhead(engineStore.getState()) === original;
+  if (!owner.fence || !current()) return;
+  try {
+    const envelope = await nativeContentRouter.getProjectEnvelope?.();
+    if (!envelope || envelope.fence.epoch !== owner.fence.epoch || !current()) return;
+    const { reconcileNativeProjection } = await import("./native-authority-hydrate");
+    if (current()) {
+      const project = envelope.project as unknown as Project;
+      const playheadTime = engineStore.getState().ui.playheadTime;
+      reconcileNativeProjection({ ...project, ui: { ...project.ui, playheadTime } }, current);
+    }
+  } catch (error) {
+    console.error("[owned edit] canonical refresh failed", error);
+  }
+}
--- a/rust/engine/crates/octavius-app/src/dispatch_fenced.rs
+++ b/rust/engine/crates/octavius-app/src/dispatch_fenced.rs
@@ -108,6 +108,15 @@
     IdReused,
 }
 
+fn batch_payload_digest(commands: &[EditorCommand]) -> u64 {
+    let mut hasher = DefaultHasher::new();
+    commands.len().hash(&mut hasher);
+    for command in commands {
+        canonical_payload_digest(command).hash(&mut hasher);
+    }
+    hasher.finish()
+}
+
 fn canonical_payload_digest(cmd: &EditorCommand) -> u64 {
     let value = serde_json::to_value(cmd).unwrap_or(serde_json::Value::Null);
     let mut hasher = DefaultHasher::new();
@@ -161,12 +170,7 @@
         expected: RevisionFence,
         commands: Vec<EditorCommand>,
     ) -> Result<TransactionReceipt, StoreError> {
-        let mut hasher = DefaultHasher::new();
-        commands.len().hash(&mut hasher);
-        for command in &commands {
-            canonical_payload_digest(command).hash(&mut hasher);
-        }
-        let digest = hasher.finish();
+        let digest = batch_payload_digest(&commands);
         const TAG: &str = "EDIT_GESTURE_BATCH";
         if let Some(receipt) = self.receipts.iter().find(|r| r.transaction == tx_id) {
             return if receipt.command_tag == TAG && receipt.payload_digest == digest && receipt.base == expected {
@@ -251,6 +255,20 @@
         if self.batch_depth > 0 {
             self.batch_poisoned = true;
         }
+    }
+
+    /// Resolve only the receipt for this exact batch request.
+    pub fn batch_transaction_status(
+        &self, tx_id: Uuid, base: RevisionFence, commands: &[EditorCommand],
+    ) -> Result<ReceiptLookup, StoreError> {
+        let Some(receipt) = self.receipts.iter().find(|r| r.transaction == tx_id) else {
+            return Ok(ReceiptLookup::Unknown);
+        };
+        if receipt.command_tag != "EDIT_GESTURE_BATCH" ||
+            receipt.base != base || receipt.payload_digest != batch_payload_digest(commands) {
+            return Err(StoreError::IdReused);
+        }
+        Ok(ReceiptLookup::Found(receipt.clone()))
     }
 
     pub fn transaction_status(&self, tx_id: Uuid) -> ReceiptLookup {
--- a/apps/desktop/src-tauri/src/commands/dispatch.rs
+++ b/apps/desktop/src-tauri/src/commands/dispatch.rs
@@ -885,6 +885,8 @@
 pub(crate) fn octavius_transaction_status(
     state: State<'_, AppState>,
     transaction_id: String,
+    expected_fence: Option<octavius_app::dispatch_fenced::RevisionFence>,
+    commands: Option<Vec<serde_json::Value>>,
 ) -> Result<octavius_app::dispatch_fenced::ReceiptLookup, crate::error_envelope::CommandErrorEnvelope> {
     let tx_id = uuid::Uuid::parse_str(transaction_id.trim()).map_err(|e| {
         crate::error_envelope::CommandErrorEnvelope::new(
@@ -893,8 +895,23 @@
             false,
         )
     })?;
-    let store = state.store.lock();
-    Ok(store.transaction_status(tx_id))
+    let invalid = |message: String| crate::error_envelope::CommandErrorEnvelope::new(
+        crate::error_envelope::CommandErrorCode::InvalidInput, message, false,
+    );
+    match (expected_fence, commands) {
+        (None, None) => Ok(state.store.lock().transaction_status(tx_id)),
+        (Some(base), Some(commands)) => {
+            let mut parsed = Vec::with_capacity(commands.len());
+            for command in commands {
+                validate_settings_wire(&command, &wire_command_type(&command)).map_err(&invalid)?;
+                parsed.push(serde_json::from_value::<EditorCommand>(command)
+                    .map_err(|e| invalid(format!("invalid batch command: {e:#}")))?);
+            }
+            state.store.lock().batch_transaction_status(tx_id, base, &parsed)
+                .map_err(crate::error_envelope::CommandErrorEnvelope::from)
+        }
+        _ => Err(invalid("expectedFence and commands must be supplied together".into())),
+    }
 }
 
 /// Fenced, idempotent command dispatch enforcing `ProjectEpoch`, `RevisionFence`,
--- a/apps/editor-ui/src/features/editor/engine/engine-core/store.ts
+++ b/apps/editor-ui/src/features/editor/engine/engine-core/store.ts
@@ -438,6 +438,35 @@
       wake++;
     }
     return wake;
+  }
+
+  isBatchOpen(): boolean { return this.batchDepth > 0; }
+
+  /** Completed local-only edits. Stage with the existing reducer before any
+   * notification, then close history before subscribers can re-enter.
+   */
+  applyOwnedLocalBatch(
+    commands: readonly EditorCommand[], description: string, verify: (project: Project) => boolean,
+  ): boolean {
+    if (!this.recordHistory || this.batchDepth !== 0 || !commands.length) return false;
+    const allowed = new Set(["TRIM_CLIP", "DELETE_CLIP", "ADD_CLIP", "LINK_CLIPS", "MOVE_CLIP"]);
+    let next = this.state;
+    try {
+      for (const command of commands) {
+        if (!allowed.has(command.type) || isBlockedDuringPreview(command.type)) return false;
+        const result = reducer(next, command);
+        if (result === next) return false;
+        next = result;
+      }
+      if (!verify(next)) return false;
+    } catch {
+      return false;
+    }
+    this.beginBatch();
+    this.state = next;
+    this.endBatch(description);
+    this.notify(null);
+    return true;
   }
 
   beginBatch(): void {
```

### B2

`apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx`, `apps/editor-ui/src/features/editor/engine/silence-apply.ts`, `apps/editor-ui/src/features/editor/ai/tools/ai-tools.ts`

```diff
--- a/apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx
+++ b/apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx
@@ -20,11 +20,12 @@
 } from "@/components/ui/dialog";
 import { Label } from "@/components/ui/label";
 import { AlertCircle, Scissors } from "lucide-react";
-import { useCallback, useEffect, useMemo, useState } from "react";
+import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
 import { measureClipSpeechWindows } from "../engine/silence-native";
 import { seekToTimeMs } from "../player/native-seek";
 import { engineStore } from "../engine/engine-core";
-import { applyAutoCutSilence, formatTime } from "../engine/silence-apply";
+import { applyOwnedAutoCut, formatTime } from "../engine/silence-apply";
+import { captureOwnedEditSnapshot, isOwnedEditCurrent, type OwnedEditSnapshot } from "../bridge/dispatch-facade";
 import {
 	MODE_CONFIGS,
 	analyzeClipSpeechIslands,
@@ -45,6 +46,9 @@
 	onClose: () => void;
 }
 
+const subscribeToClip = (notify: () => void) =>
+  engineStore.subscribe(notify, { skipPlayhead: true });
+
 // Slider range: -60 dB (very sensitive) to -10 dB (very aggressive)
 const THRESHOLD_MIN = -60;
 const THRESHOLD_MAX = -10;
@@ -74,11 +78,8 @@
 	const [peaks, setPeaks] = useState<Float32Array | null>(null);
 
 
-	// Get clip from engine store
-	const clip = useMemo(() => {
-		const state = engineStore.getState();
-		return state.clips[clipId];
-	}, [clipId]);
+  const getClip = useCallback(() => engineStore.getState().clips[clipId], [clipId]);
+  const clip = useSyncExternalStore(subscribeToClip, getClip, getClip);
 
 	// â”€â”€ Audio duration (from clip display range) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 	const clipDurationMs = useMemo(() => {
@@ -86,71 +87,63 @@
 		return clip.display.to - clip.display.from;
 	}, [clip]);
 
-	// --- Native measurement + analysis (no browser decode) ---
-	const runAnalysis = useCallback(async () => {
-		setIsAnalyzing(true);
-		setError(null);
-		setProgress(0);
-		setStatusText("Measuring audio natively...");
-		setResult(null);
-		setPreviewRegions([]);
-		setPeaks(null);
-		setThresholdDb(-38);
-		setTrimStartMs(0);
-		setTrimEndMs(0);
-		setFadeInMs(0);
-		setFadeOutMs(0);
-
-		try {
-			const measured = await measureClipSpeechWindows(
-				{
-					assetId: clip?.assetId,
-					details: clip?.details as Record<string, unknown> | undefined,
-				},
-				clipDurationMs || 0,
-			);
-			setPeaks(measured.peaks);
-			setProgress(60);
-			setStatusText("Detecting speech islands...");
-			const analysisResult = await analyzeClipSpeechIslands(
-				clipId,
-				"balanced",
-				measured.windows,
-				(p, s) => {
-					setProgress(p);
-					setStatusText(s);
-				},
-			);
-
-			setResult(analysisResult);
-			setPreviewRegions(
-				buildPreviewRegions(
-					analysisResult,
-					clip?.display?.from,
-					clip?.display?.to,
-				),
-			);
-		} catch (err) {
-			setError(err instanceof Error ? err.message : "Analysis failed.");
-		} finally {
-			setIsAnalyzing(false);
-		}
-	}, [
-		clipId,
-		clip?.assetId,
-		clip?.details,
-		clip?.display?.from,
-		clip?.display?.to,
-		clipDurationMs,
-	]);
-
-	useEffect(() => {
-		// A re-show of the panel for the SAME clip should not re-measure; a
-		// DIFFERENT clip must never inherit this panel's analysis (the cut
-		// plan would be applied to the wrong audio).
-		runAnalysis();
-		// eslint-disable-next-line react-hooks/exhaustive-deps
-	}, [clipId]);
+	const analysis = useRef<{ token: number; owner: OwnedEditSnapshot } | null>(null);
+  const applying = useRef(false);
+  const [analysisAttempt, setAnalysisAttempt] = useState(0);
+  const sequence = useRef(0);
+  const panelId = useRef(clipId);
+  panelId.current = clipId;
+  useEffect(() => {
+    const token = ++sequence.current;
+    const current = () => sequence.current === token && panelId.current === clipId;
+    analysis.current = null;
+    setIsAnalyzing(true);
+    setError(null);
+    setResult(null);
+    setPreviewRegions([]);
+    setPeaks(null);
+    setProgress(0);
+    setThresholdDb(-38);
+    setTrimStartMs(0);
+    setTrimEndMs(0);
+    setFadeInMs(0);
+    setFadeOutMs(0);
+    void (async () => {
+      try {
+        const owner = await captureOwnedEditSnapshot();
+        const target = owner?.project.clips[clipId];
+        if (!current()) return;
+        if (!owner || !target || !isOwnedEditCurrent(owner)) {
+          setError("The timeline changed. Reopen Auto Cut.");
+          return;
+        }
+        analysis.current = { token, owner };
+        const valid = () => {
+          if (!current()) return false;
+          if (isOwnedEditCurrent(owner)) return true;
+          setError("The timeline changed. Analyze again.");
+          return false;
+        };
+        setStatusText("Measuring audio natively...");
+        const measured = await measureClipSpeechWindows(target, target.display.to - target.display.from);
+        if (!valid()) return;
+        setPeaks(measured.peaks);
+        setProgress(60);
+        setStatusText("Detecting speech islands...");
+        const result = await analyzeClipSpeechIslands(clipId, "balanced", measured.windows, (p, text) => {
+          if (valid()) { setProgress(p); setStatusText(text); }
+        });
+        if (!valid()) return;
+        setResult(result);
+        setPreviewRegions(buildPreviewRegions(result, target.display.from, target.display.to));
+      } catch (error) {
+        if (current()) setError(error instanceof Error ? error.message : "Analysis failed.");
+      } finally {
+        if (current()) setIsAnalyzing(false);
+      }
+    })();
+    return () => { ++sequence.current; analysis.current = null; };
+  }, [clipId, analysisAttempt]);
 
 	// â”€â”€ Live re-threshold when slider changes â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 	useEffect(() => {
@@ -250,46 +243,39 @@
 
 	// â”€â”€ Apply cuts â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 	const handleApply = useCallback(async () => {
-		if (!clip || !result) return;
-
-		const removeRegions = cutPlan.regions
-			.filter((r) => r.action === "remove" && !r.excluded)
-			.sort((a, b) => a.startMs - b.startMs);
-
-		for (const region of removeRegions) {
-			// PLAY-001A: each audition step is a real seek — route through
-			// the pathway so transport/audio/monitor follow the playhead.
-			seekToTimeMs((cmd) => { engineStore.dispatch(cmd); }, region.startMs);
-			await new Promise((r) => setTimeout(r, 120));
-		}
-
-		// The cut is ONE user gesture: it must cost one undo entry on both
-		// stacks and reach the native store as ONE ordered batch. The local
-		// begin/end pair gives the browser build a single history entry; the
-		// facade's batch dispatcher replays the same commands, in order,
-		// inside a single native transaction.
-		engineStore.beginBatch();
-		try {
-			await applyAutoCutSilence(
-				{
-					id: clip.id,
-					display: clip.display,
-					trim: clip.trim,
-					trackId: clip.trackId,
-					name: clip.name || "",
-					type: clip.type,
-					details: clip.details as Record<string, unknown>,
-					linkGroupId: clip.linkGroupId,
-				},
-				cutPlan,
-				engineStore,
-			);
-		} finally {
-			engineStore.endBatch("Auto Cut Silence");
-		}
-
-		onClose();
-	}, [clip, result, cutPlan, onClose]);
+    const entry = analysis.current;
+    const valid = () => !!entry && analysis.current === entry &&
+      panelId.current === clipId && isOwnedEditCurrent(entry.owner);
+    if (applying.current) return;
+    if (!entry || !result || !valid()) {
+      setError("The timeline changed. Reopen Auto Cut.");
+      return;
+    }
+    applying.current = true;
+    try {
+      for (const region of cutPlan.regions.filter(r => r.action === "remove" && !r.excluded)
+        .sort((a, b) => a.startMs - b.startMs)) {
+        if (!valid()) throw new Error("The timeline changed. Reopen Auto Cut.");
+        seekToTimeMs((cmd) => { engineStore.dispatch(cmd); }, region.startMs);
+        await new Promise(r => setTimeout(r, 120));
+      }
+      if (!valid()) throw new Error("The timeline changed. Reopen Auto Cut.");
+      const outcome = await applyOwnedAutoCut(entry.owner, clipId, cutPlan);
+      if (analysis.current !== entry) return;
+      if (outcome.status === "committed") { onClose(); return; }
+      if (outcome.status === "notCommitted") { setError(outcome.reason); return; }
+      analysis.current = null;
+      setError("The cut may already be applied. Inspect the timeline before any further action. Transaction: " +
+        (outcome.transactionId ?? "local"));
+    } catch (error) {
+      if (analysis.current === entry) {
+        analysis.current = null;
+        setError("The outcome could not be confirmed. Inspect the timeline before retrying.");
+      }
+    } finally {
+      applying.current = false;
+    }
+  }, [clipId, result, cutPlan, onClose]);
 
 	// â”€â”€ Error states â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 	if (!clip) {
@@ -597,10 +583,10 @@
 						>
 							Cancel
 						</Button>
-						{!isAnalyzing && result && (
+						{!isAnalyzing && (result || error) && (
 							<Button
 								variant="ghost"
-								onClick={runAnalysis}
+								onClick={() => setAnalysisAttempt(n => n + 1)}
 								className="text-[#A1A6B0] hover:text-[#EAEAEA] hover:bg-white/[0.05]"
 							>
 								Reanalyze
--- a/apps/editor-ui/src/features/editor/engine/silence-apply.ts
+++ b/apps/editor-ui/src/features/editor/engine/silence-apply.ts
@@ -25,27 +25,10 @@
  */
 
 import type { CutPlan } from "./silence-types";
-import { nanoid, type EditorCommand, type Clip } from "./engine-core";
-import { dispatchEditorCommands } from "../bridge/dispatch-facade";
-
-interface ClipSlice {
-  id: string;
-  display: { from: number; to: number };
-  trim: { from: number; to: number };
-  trackId: string;
-  name: string;
-  type: string;
-  details: Record<string, unknown>;
-  transform?: Record<string, unknown>;
-  appliedEffects?: unknown[];
-  effectIds?: string[];
-  keyframeIds?: string[];
-  linkGroupId?: string;
-}
-
-interface LinkedClip extends ClipSlice {
-  linkGroupId: string;
-}
+import { engineStore, nanoid, type EditorCommand, type Clip, type Project } from "./engine-core";
+import { submitOwnedNativeBatch, isOwnedEditCurrent, stableEditJson, reconcileOwnedEdit, type OwnedEditSnapshot } from "../bridge/dispatch-facade";
+import { nativeContentRouter } from "../bridge/native-content-driver";
+import { getProjectSwitchGeneration } from "../bridge/project-switch";
 
 /**
  * Apply auto-cut silence to a clip by building new clips from keep regions.
@@ -59,16 +42,16 @@
  * beginBatch/endBatch for the local history to be a single entry.
  */
 export function planAutoCutSilence(
-  clip: ClipSlice,
+  clip: Clip,
   cutPlan: CutPlan,
-  state: { clips: Record<string, ClipSlice & { linkGroupId?: string }> },
+  state: Project,
 ): EditorCommand[] {
   const commands: EditorCommand[] = [];
 
   // ── Find linked companion clips ──────────────────────────────────────
   const stateBefore = state;
 
-  const linkedClips: LinkedClip[] = [];
+  const linkedClips: Clip[] = [];
   if (clip.linkGroupId) {
     for (const c of Object.values(stateBefore.clips)) {
       if (
@@ -76,13 +59,13 @@
         c.linkGroupId === clip.linkGroupId &&
         c.trackId !== clip.trackId
       ) {
-        linkedClips.push(c as LinkedClip);
+        linkedClips.push(c);
       }
     }
   }
 
   // All clips to cut: primary + linked companions
-  const allClipsToCut: ClipSlice[] = [clip, ...linkedClips];
+  const allClipsToCut: Clip[] = [clip, ...linkedClips];
 
   // ── Compute keep regions for primary clip ────────────────────────────
   const timeOffset = clip.display.from - clip.trim.from;
@@ -95,16 +78,6 @@
     .filter((r) => r.endMs > r.startMs)
     .sort((a, b) => a.startMs - b.startMs);
 
-  // If nothing to keep, delete all clips
-  if (keepRegions.length === 0) {
-    const idsToDelete = allClipsToCut.map((c) => c.id);
-    commands.push({
-      type: "DELETE_CLIP",
-      payload: { clipIds: idsToDelete },
-    } as unknown as EditorCommand);
-    return commands;
-  }
-
   // ── Get later clips on ALL affected tracks (for ripple shift) ────────
   const affectedTrackIds = new Set(allClipsToCut.map((c) => c.trackId));
   const clipIdsToCut = new Set(allClipsToCut.map((c) => c.id));
@@ -139,24 +112,18 @@
       const linkedEndMs = keep.endMs;
 
       const newClipId = nanoid();
+      // Preserve source identity, transform and metadata. The caller rejects
+      // dependent effects, keyframes, transitions and matte data until their
+      // remapping contract is qualified.
       const newClip: Clip = {
+        ...cutClip,
         id: newClipId,
-        type: cutClip.type as Clip["type"],
-        trackId: cutClip.trackId,
-        name: cutClip.name,
-        display: {
-          from: timelineCursor,
-          to: timelineCursor + keepDuration,
-        },
+        display: { from: timelineCursor, to: timelineCursor + keepDuration },
         trim: {
           from: cutClip.trim.from + (linkedStartMs - cutClip.display.from),
           to: cutClip.trim.from + (linkedEndMs - cutClip.display.from),
         },
-        transform: (cutClip.transform ?? { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 }) as unknown as Clip["transform"],
-        details: cutClip.details,
-        appliedEffects: (cutClip.appliedEffects ?? []) as Clip["appliedEffects"],
-        effectIds: (cutClip.effectIds ?? []) as Clip["effectIds"],
-        keyframeIds: (cutClip.keyframeIds ?? []) as Clip["keyframeIds"],
+        linkGroupId: undefined,
       };
 
       commands.push({
@@ -206,22 +173,100 @@
   return commands;
 }
 
-/**
- * Apply auto-cut silence through the shared dispatch facade.
- *
- * The commands are sent as ONE ordered batch: the native reducer applies
- * them in order inside a single native transaction, so the cut is one undo
- * entry on both stacks and Rust ends up with exactly the timeline the editor
- * shows.
- */
-export async function applyAutoCutSilence(
-  clip: ClipSlice,
-  cutPlan: CutPlan,
-  store: { getState: () => any },
-): Promise<boolean | null> {
-  const commands = planAutoCutSilence(clip, cutPlan, store.getState());
-  if (commands.length === 0) return null;
-  return dispatchEditorCommands(commands);
+export type AutoCutOutcome =
+  | { status: "committed" }
+  | { status: "notCommitted"; reason: string }
+  | { status: "committedUnverified"; transactionId?: string }
+  | { status: "unknown"; transactionId: string };
+
+function supportedCut(clip: Clip, state: Project): boolean {
+  const group = Object.values(state.clips).filter(c =>
+    c.id === clip.id || (!!clip.linkGroupId && c.linkGroupId === clip.linkGroupId));
+  if (!group.length || new Set(group.map(c => c.trackId)).size !== group.length) return false;
+  const ids = new Set(group.map(c => c.id));
+  const tracks = new Set(group.map(c => c.trackId));
+  const ripple = Object.values(state.clips).filter(c => tracks.has(c.trackId) &&
+    c.display.from >= clip.display.to && !ids.has(c.id));
+  if (ripple.some(c => !!c.linkGroupId)) return false;
+  const affected = new Set([...ids, ...ripple.map(c => c.id)]);
+  if (Object.values(state.transitions).some(t =>
+      affected.has(t.outgoingClipId) || (!!t.incomingClipId && affected.has(t.incomingClipId)))) return false;
+  return group.every(c => (c.type === "audio" || c.type === "video") &&
+    c.display.from === clip.display.from && c.display.to === clip.display.to &&
+    (c.details?.playbackRate == null || c.details.playbackRate === 1) &&
+    (c.details?.timeRemap == null || c.details.timeRemap === 100) && c.details?.reverse !== true &&
+    c.trim.from === 0 && c.sourceDuration != null &&
+    c.trim.to === c.sourceDuration * 1000 &&
+    c.trim.to - c.trim.from === c.display.to - c.display.from &&
+    !!state.tracks[c.trackId] && !state.tracks[c.trackId].locked &&
+    !c.appliedEffects?.length && !c.effectIds?.length && !c.keyframeIds?.length &&
+    Object.keys(state.keyframes ?? {}).length === 0 &&
+    !c.details?.masks && !c.details?.appliedEffects &&
+    !state.keyframesByClip?.[c.id] && !c.isRotoscopeSubject && !c.rotoscopeMatteSetId &&
+    !c.isMerged && !c.mergedClipData?.length);
+}
+
+/** No local batch spans an await. Native authority never writes optimistic history. */
+export async function applyOwnedAutoCut(
+  owner: OwnedEditSnapshot, clipId: string, plan: CutPlan,
+): Promise<AutoCutOutcome> {
+  if (!isOwnedEditCurrent(owner)) return { status: "notCommitted", reason: "Timeline changed." };
+  const clip = owner.project.clips[clipId];
+  if (!clip || !supportedCut(clip, owner.project))
+    return { status: "notCommitted", reason: "This clip requires a qualified dependency remap." };
+  if (!plan.regions.some(r => r.action === "remove" && !r.excluded))
+    return { status: "notCommitted", reason: "No changes." };
+  const commands = planAutoCutSilence(clip, plan, owner.project);
+  if (!commands.length) return { status: "notCommitted", reason: "No changes." };
+  if (owner.fence) {
+    const result = await submitOwnedNativeBatch(commands, owner.fence);
+    if (result.status === "unknown") {
+      void reconcileOwnedEdit(owner);
+      return result;
+    }
+    if (result.status === "notSubmitted" || result.status === "notCommitted") {
+      return { status: "notCommitted", reason: "Native cut was not committed." };
+    }
+    const envelope = await nativeContentRouter.getProjectEnvelope?.().catch(() => null);
+    void reconcileOwnedEdit(owner);
+    try {
+      if (envelope && owner.generation === getProjectSwitchGeneration() &&
+          envelope.fence.epoch === result.receipt.result?.epoch &&
+          envelope.fence.revision === result.receipt.result?.revision &&
+          verifyCutCommands(commands, envelope.project as unknown as Project))
+        return { status: "committed" };
+    } catch { /* The committed result could not be verified. */ }
+    return { status: "committedUnverified", transactionId: result.receipt.transaction };
+  }
+  const applied = engineStore.applyOwnedLocalBatch(commands, "Auto Cut Silence",
+    project => verifyCutCommands(commands, project));
+  if (!applied) return { status: "notCommitted", reason: "Local cut declined." };
+  try {
+    if (verifyCutCommands(commands, engineStore.getState())) return { status: "committed" };
+  } catch { /* A subscriber changed the committed result. */ }
+  return { status: "committedUnverified" };
+}
+
+function verifyCutCommands(commands: EditorCommand[], project: Project): boolean {
+  for (const command of commands) {
+    if (command.type === "DELETE_CLIP") {
+      if (command.payload.clipIds.some(id => !!project.clips[id])) return false;
+    } else if (command.type === "ADD_CLIP") {
+      const expected = command.payload.clip;
+      const actual = project.clips[expected.id];
+      if (!actual || stableEditJson({ ...actual, linkGroupId: undefined }) !==
+          stableEditJson({ ...expected, linkGroupId: undefined })) return false;
+    } else if (command.type === "LINK_CLIPS") {
+      const group = command.payload.clipIds.map(id => project.clips[id]?.linkGroupId);
+      if (!group[0] || group.some(id => id !== group[0])) return false;
+      const members = Object.values(project.clips).filter(c => c.linkGroupId === group[0]);
+      if (members.length !== group.length) return false;
+    } else if (command.type === "MOVE_CLIP") {
+      const c = project.clips[command.payload.clipId];
+      if (!c || c.display.from !== command.payload.newStart) return false;
+    } else return false;
+  }
+  return true;
 }
 
 export { formatTimeHundredths as formatTime } from "@/lib/format/time";
--- a/apps/editor-ui/src/features/editor/ai/tools/ai-tools.ts
+++ b/apps/editor-ui/src/features/editor/ai/tools/ai-tools.ts
@@ -5,7 +5,8 @@
   buildPreviewRegions,
   buildCutPlan,
 } from "@/features/editor/engine/silence-detection";
-import { applyAutoCutSilence } from "@/features/editor/engine/silence-apply";
+import { applyOwnedAutoCut } from "@/features/editor/engine/silence-apply";
+import { captureOwnedEditSnapshot, isOwnedEditCurrent, stableEditJson } from "@/features/editor/bridge/dispatch-facade";
 import { measureClipSpeechWindows } from "@/features/editor/engine/silence-native";
 import { engineStore } from "@/features/editor/engine";
 import { runTranscription } from "../utils/transcribe";
@@ -14,7 +15,6 @@
 import { requiresApproval } from "./approval-policy";
 import { needsInputResult } from "./preconditions";
 import { SILENCE_INTENSITIES } from "./silence-modes";
-import { near, verifyPostcondition } from "./verification";
 import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";
 
 const INTENSITIES = SILENCE_INTENSITIES;
@@ -173,7 +173,7 @@
 
     remove_silence: tool({
       description:
-        "Remove silent / dead-air regions from a clip by cutting and rippling the timeline. Identify the clip by clipId or use the selected clip. `mode` is a USER DECISION: if it is missing, this tool returns needsInput and asks how aggressively to cut instead of guessing. Destructive.",
+        "Remove silent / dead-air regions from a clip by cutting and rippling the timeline. Identify the clip by clipId or use the selected clip. `mode` is a USER DECISION: if it is missing, this tool returns needsInput and asks how aggressively to cut instead of guessing. Destructive. Never repeat an unknown or committedUnverified result. Inspect the timeline first.",
       inputSchema: zodSchema(
         z.object({
           clipId: z.string().optional(),
@@ -206,75 +206,30 @@
             choices: [...INTENSITIES],
           });
         }
-        let measured;
+        const owner = await captureOwnedEditSnapshot();
+        const target = owner?.project.clips[clip.id];
+        if (!owner || !target || stableEditJson(target) !== stableEditJson(clip))
+          return { ok: false, status: "notCommitted", retryable: false, error: "Clip changed." };
+        const current = () => isOwnedEditCurrent(owner) &&
+          (!!clipId || engineStore.getState().ui.selection[0] === target.id);
         try {
-          measured = await measureClipSpeechWindows(
-            clip,
-            clip.display.to - clip.display.from,
-          );
-        } catch (err) {
-          return {
-            ok: false,
-            error: err instanceof Error ? err.message : "Could not measure this clip natively.",
-          };
-        }
-        let analysis;
-        try {
-          analysis = await analyzeClipSpeechIslands(
-            clip.id,
-            mode as AnalysisMode,
-            measured.windows,
-          );
-        } catch (err) {
-          return {
-            ok: false,
-            error: err instanceof Error ? err.message : "Silence analysis failed.",
-          };
-        }
-        const previewRegions = buildPreviewRegions(
-          analysis,
-          clip.display.from,
-          clip.display.to,
-        );
-        const cutPlan = buildCutPlan(previewRegions, analysis.totalDurationMs);
-        // Wrap the multi-cut ripple so the entire silence removal is a single
-        // undoable operation.
-        engineStore.beginBatch();
-        let applied: boolean | null;
-        try {
-          // AX-2: await the cut and honor its outcome instead of discarding
-          // it while endBatch races the async native leg. `null` with zero
-          // planned cuts is a legitimate no-op; declined/failed is not.
-          applied = await applyAutoCutSilence(clip as never, cutPlan, engineStore);
-        } finally {
-          engineStore.endBatch();
-        }
-        if (
-          isNativeShell() &&
-          (applied === false || (applied === null && cutPlan.cutCount > 0))
-        ) {
-          return {
-            ok: false,
-            verified: false,
-            error: "Silence cut was not applied by the native store.",
-            clipId: clip.id,
-          };
-        }
-        // INVARIANT I: verify by RE-READING state, never by declaration.
-        const after = engineStore.getState().clips[clip.id];
-        const v = verifyPostcondition(after, (c) =>
-          near(c.display.to - c.display.from, cutPlan.finalDurationMs, 1),
-        );
-        return {
-          ok: true,
-          verified: v.verified,
-          changed: cutPlan.cutCount > 0,
-          clipId: clip.id,
-          mode,
-          finalDurationMs: cutPlan.finalDurationMs,
-          removedMs: cutPlan.originalDurationMs - cutPlan.finalDurationMs,
-          cutCount: cutPlan.cutCount,
-        };
+          const measured = await measureClipSpeechWindows(target, target.display.to - target.display.from);
+          if (!current()) return { ok: false, status: "notCommitted", retryable: false };
+          const analysis = await analyzeClipSpeechIslands(target.id, mode as AnalysisMode, measured.windows);
+          if (!current()) return { ok: false, status: "notCommitted", retryable: false };
+          const regions = buildPreviewRegions(analysis, target.display.from, target.display.to);
+          const plan = buildCutPlan(regions, analysis.totalDurationMs);
+          const outcome = await applyOwnedAutoCut(owner, target.id, plan);
+          if (outcome.status !== "committed")
+            return { ok: false, ...outcome, retryable: false,
+              instruction: "Inspect current state before any further action. Do not replay." };
+          return { ok: true, status: "committedVerified", verified: true, clipId: target.id,
+            mode, finalDurationMs: plan.finalDurationMs, cutCount: plan.cutCount };
+        } catch (error) {
+          // A thrown error after submission cannot establish non-commit.
+          return { ok: false, status: "unknown", retryable: false,
+            error: error instanceof Error ? error.message : "Inspect the timeline before retrying." };
+        }
       },
     }),
   };
```

### B3

`apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts`

```diff
--- a/apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts
+++ b/apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts
@@ -1,7 +1,10 @@
 import { tool, zodSchema } from "ai";
 import { z } from "zod";
 import { engineStore, trimClip, splitClip, moveClip, deleteClip, deleteClips } from "@/features/editor/engine";
-import { getLinkedClipIds } from "@/features/editor/engine/engine-core";
+import { getLinkedClipIds, type Clip, type Project } from "@/features/editor/engine/engine-core";
+import { captureOwnedEditSnapshot, isOwnedEditCurrent, stableEditJson, submitOwnedNativeBatch, reconcileOwnedEdit } from "@/features/editor/bridge/dispatch-facade";
+import { nativeContentRouter } from "@/features/editor/bridge/native-content-driver";
+import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "@/features/editor/bridge/project-switch";
 import { cloneClip } from "@/features/editor/engine/commands";
 import { addFileToTimeline, addVideoWithAudioExtraction } from "@/store/upload-store";
 import { resolveClipStrict, resolveMediaStrict, resolutionError } from "./resolve";
@@ -48,7 +51,7 @@
 
     trim_clip: tool({
       description:
-        "Trim a clip on the timeline. Set its visible span with startMs/endMs (timeline milliseconds). Optionally set source in/out with trimStartMs/trimEndMs. Identify the clip by clipId or use the selected clip. Linked companion clips (e.g. extracted audio) are trimmed in sync automatically.",
+        "Trim a clip on the timeline. Set its visible span with startMs/endMs (timeline milliseconds). Optionally set source in/out with trimStartMs/trimEndMs. Identify the clip by clipId or use the selected clip. Linked companion clips are trimmed in sync. Never repeat a committedUnverified or unknown result. Inspect the timeline first.",
       inputSchema: zodSchema(
         z.object({
           clipId: z.string().optional(),
@@ -64,48 +67,94 @@
         const r = resolveClipStrict(clipId);
         if (r.status === "ambiguous") return resolutionError(r, "clips");
         if (!r.match) return { ok: false, error: "Clip not found." };
-        const clip = r.match;
+        const resolved = r.match;
+        const fail = (status: string, error: string, transactionId?: string) => ({
+          ok: false, verified: false, status, error, transactionId, retryable: false,
+        });
+        if (!Number.isFinite(startMs) || !Number.isFinite(endMs) || endMs <= startMs ||
+            (trimStartMs == null) !== (trimEndMs == null) ||
+            (trimStartMs != null && trimEndMs != null &&
+              (!Number.isFinite(trimStartMs) || !Number.isFinite(trimEndMs) || trimEndMs <= trimStartMs)))
+          return fail("notCommitted", "Invalid trim range.");
+        const owner = await captureOwnedEditSnapshot();
+        if (!owner || !isOwnedEditCurrent(owner)) return fail("notCommitted", "Timeline changed.");
+        const primary = owner.project.clips[resolved.id];
+        if (!primary || stableEditJson(primary) !== stableEditJson(resolved) ||
+            (!clipId && engineStore.getState().ui.selection[0] !== primary.id))
+          return fail("notCommitted", "Resolved clip changed.");
+        const ids = syncLinked ? getLinkedClipIds(owner.project, primary.id) : [primary.id];
+        const expected = new Map<string, Clip>();
         const display = { from: startMs, to: endMs };
-        const trim =
-          trimStartMs != null && trimEndMs != null
-            ? { from: trimStartMs, to: trimEndMs }
-            : undefined;
-        void dispatchEditorCommand(trimClip(clip.id, display, trim));
-
-        // Linked A/V sync — mirrors the manual trim engine (trimClipEdge
-        // syncs linked companions; the absolute TRIM_CLIP path does not).
-        // Apply the same timeline delta to each linked companion so the
-        // audio stays aligned with the video.
+        const trim = trimStartMs != null && trimEndMs != null
+          ? { from: trimStartMs, to: trimEndMs } : undefined;
+        if (display.from === primary.display.from && display.to === primary.display.to &&
+            (!trim || (trim.from === primary.trim.from && trim.to === primary.trim.to)))
+          return fail("notCommitted", "No trim changes requested.");
+        const deltaFrom = startMs - primary.display.from;
+        const deltaDur = endMs - startMs - (primary.display.to - primary.display.from);
+        const commands = [trimClip(primary.id, display, trim)];
         const synced: string[] = [];
-        if (syncLinked) {
-          const deltaFrom = startMs - clip.display.from;
-          const deltaDur = endMs - startMs - (clip.display.to - clip.display.from);
-          if (deltaFrom !== 0 || deltaDur !== 0) {
-            const linked = getLinkedClipIds(engineStore.getState(), clip.id).filter((cid: string) => cid !== clip.id);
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
+        for (const id of ids) {
+          const c = owner.project.clips[id];
+          if (!c || !owner.project.tracks[c.trackId] || owner.project.tracks[c.trackId].locked)
+            return fail("notCommitted", "A linked clip or track is unavailable.");
+          if (id === primary.id) expected.set(id, { ...c, display, trim: trim ?? c.trim });
+          else {
+            const from = Math.max(0, c.display.from + deltaFrom);
+            const to = Math.max(from + 1, c.display.to + deltaFrom + deltaDur);
+            const next = { from, to };
+            expected.set(id, { ...c, display: deltaFrom !== 0 || deltaDur !== 0 ? next : c.display });
+            if (deltaFrom !== 0 || deltaDur !== 0) {
+              commands.push(trimClip(id, next));
+              synced.push(id);
             }
           }
         }
-
-        const after = engineStore.getState().clips[clip.id];
-        return {
-          ok: true,
-          verified: after != null && after.display.from === startMs && after.display.to === endMs,
-          clipId: clip.id,
-          display: after?.display,
-          syncedLinkedClips: synced,
+        const verify = (project: Project): boolean => {
+          for (const [id, e] of expected) {
+            const c = project.clips[id];
+            if (!c || c.id !== id || c.trackId !== e.trackId || c.assetId !== e.assetId ||
+                c.linkGroupId !== e.linkGroupId ||
+                c.display.from !== e.display.from || c.display.to !== e.display.to ||
+                c.trim.from !== e.trim.from || c.trim.to !== e.trim.to) return false;
+          }
+          if (syncLinked) {
+            const actual = getLinkedClipIds(project, primary.id);
+            if (actual.length !== ids.length || actual.some(id => !expected.has(id))) return false;
+          }
+          return true;
         };
+        if (owner.fence) {
+          const result = await submitOwnedNativeBatch(commands, owner.fence);
+          if (result.status === "notSubmitted" || result.status === "notCommitted")
+            return fail("notCommitted", "Trim was not committed.");
+          if (result.status === "unknown") {
+            void reconcileOwnedEdit(owner);
+            return fail("unknown", "Outcome unknown. Inspect state before any further action.", result.transactionId);
+          }
+          const envelope = await nativeContentRouter.getProjectEnvelope?.().catch(() => null);
+          void reconcileOwnedEdit(owner);
+          let verified = false;
+          try {
+            verified = !isProjectSwitchInProgress() && getProjectSwitchGeneration() === owner.generation &&
+              !!envelope && envelope.fence.epoch === result.receipt.result?.epoch &&
+              envelope.fence.revision === result.receipt.result?.revision &&
+              verify(envelope.project as unknown as Project);
+          } catch { /* A committed edit must never be reported as rejected. */ }
+          if (!verified)
+            return fail("committedUnverified", "Trim committed. Do not repeat it. Inspect the timeline.", result.receipt.transaction);
+        } else {
+          const applied = engineStore.applyOwnedLocalBatch(commands, "Trim clip", verify);
+          if (!applied) return fail("notCommitted", "Local trim was not committed.");
+          try {
+            if (!verify(engineStore.getState()))
+              return fail("committedUnverified", "Local trim committed. Do not repeat it.");
+          } catch {
+            return fail("committedUnverified", "Local trim committed. Do not repeat it.");
+          }
+        }
+        return { ok: true, verified: true, status: "committedVerified", retryable: false,
+          clipId: primary.id, display, syncedLinkedClips: synced };
       },
     }),
 
```

### B6

`apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs`, `rust/engine/crates/octavius-app/src/dispatch.rs`

```diff
--- a/apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs
+++ b/apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs
@@ -812,52 +812,74 @@
             filename,
         )
     };
-    let (outcome, before, after, changed, audio_revision) = {
+    // Capture before hashing. The final check is under the commit lock.
+    let origin = { state.store.lock().fence() };
+    let hash = octavius_media::media_hash::sha256_of_file(&path)
+        .map_err(|error| format!("{error:#}"))?;
+    let provenance = browser_asset_provenance(source_url, page_url, session_id, filename, hash);
+    let (outcome, before, after, changed, audio_revision, invalidate) = {
         let mut store = state.store.lock();
-        if let Some(expected) = expected_revision {
-            if store.revision() != expected {
-                return Err("PROJECT_REVISION_STALE".into());
+        if store.fence() != origin || expected_revision.is_some_and(|r| store.revision() != r) {
+            return Err("PROJECT_REVISION_STALE".into());
+        }
+        if store.in_batch() {
+            return Err("legacy edit batch in progress".into());
+        }
+        let before = store.revision();
+        let checkpoint = store.snapshot();
+        store.begin_batch();
+        let mut outcome = (|| -> Result<_, String> {
+            let imported = import_media_file_with_provenance(&mut store, &path, Some(provenance))
+                .map_err(|error| format!("{error:#}"))?;
+            let intent = DropIntent {
+                asset_id: imported.id, name: imported.name, file_type: imported.kind,
+                src: imported.path, duration_ms: imported.duration_ms.unwrap_or(0.0),
+                source_in_ms: None, source_out_ms: None,
+                width: imported.width.unwrap_or_default() as f64,
+                height: imported.height.unwrap_or_default() as f64,
+                fps: 0.0, drop_time_ms, target_track_id, color: None,
+            };
+            Ok(octavius_app::timeline_ops::commit_external_drop(&mut store, &intent))
+        })();
+        let mut invalidate = false;
+        if store.batch_depth() != 1 {
+            // Only this synchronous owner can be present under the lock.
+            // Unwind any leaked nested checkpoints before the outer one.
+            outcome = Err("IMPORT_BATCH_INVARIANT".into());
+        }
+        if matches!(&outcome, Ok(drop) if drop.success) {
+            store.end_batch();
+            let valid = matches!(&outcome, Ok(drop) if drop.clip_id.as_ref()
+                .is_some_and(|id| store.project.clips.contains_key(id)));
+            if store.in_batch() || !valid {
+                outcome = Err("IMPORT_COMMIT_INVARIANT".into());
+                invalidate = true;
+            } else {
+                invalidate = true;
             }
-        }
-        let before = store.revision();
-        store.begin_batch();
-        let hash = octavius_media::media_hash::sha256_of_file(&path)
-            .map_err(|error| format!("{error:#}"))?;
-        let provenance = browser_asset_provenance(source_url, page_url, session_id, filename, hash);
-        let imported = match import_media_file_with_provenance(&mut store, &path, Some(provenance))
-        {
-            Ok(value) => value,
-            Err(error) => {
-                store.end_batch();
-                return Err(format!("{error:#}"));
+        } else {
+            invalidate = true;
+            while store.in_batch() {
+                let depth = store.batch_depth();
+                store.cancel_batch(true);
+                if store.batch_depth() >= depth {
+                    outcome = Err("IMPORT_ROLLBACK_FAILED".into());
+                    break;
+                }
             }
-        };
-        let intent = DropIntent {
-            asset_id: imported.id,
-            name: imported.name,
-            file_type: imported.kind,
-            src: imported.path,
-            duration_ms: imported.duration_ms.unwrap_or(0.0),
-            source_in_ms: None,
-            source_out_ms: None,
-            width: imported.width.unwrap_or_default() as f64,
-            height: imported.height.unwrap_or_default() as f64,
-            fps: 0.0,
-            drop_time_ms,
-            target_track_id,
-            color: None,
-        };
-        let outcome = octavius_app::timeline_ops::commit_external_drop(&mut store, &intent);
-        store.end_batch();
+            if store.in_batch() || store.project != checkpoint {
+                outcome = Err("IMPORT_ROLLBACK_FAILED".into());
+                invalidate = true;
+            }
+        }
         let (after, changed, audio_revision) = revision_and_changed(&store);
-        (outcome, before, after, changed, audio_revision)
-    };
-    if outcome.success {
-        state.invalidate_render_caches();
-    }
+        (outcome, before, after, changed, audio_revision, invalidate)
+    };
+    if invalidate { state.invalidate_render_caches(); }
     if after != before {
         emit_project_changed(&app, after, changed, audio_revision);
     }
+    let outcome = outcome?;
     let project = {
         let store = state.store.lock();
         serde_json::to_value(&store.project).map_err(|error| error.to_string())?
--- a/rust/engine/crates/octavius-app/src/dispatch.rs
+++ b/rust/engine/crates/octavius-app/src/dispatch.rs
@@ -657,6 +657,11 @@
     /// Opaque state snapshot for batch abort (TS `snapshot()`).
     pub fn snapshot(&self) -> Project {
         self.project.clone()
+    }
+
+    /// Synchronous helper invariant checks while the caller holds the Store lock.
+    pub fn batch_depth(&self) -> usize {
+        self.batch_depth
     }
 
     pub fn in_batch(&self) -> bool {
```

## Exact initial working-tree status

Captured with `git status --porcelain=v1 --untracked-files=all` before document creation. 1414 entries. SHA-256 of the captured UTF-8 text with LF line endings is `ca9f6cb49da8d64ced4de0fb5253e90d7c5b49fd7f0b5d91d1bbb40a05b6d282`.

```text
 M apps/desktop/src-tauri/src/commands/audio.rs
 M apps/desktop/src-tauri/src/commands/media.rs
 M apps/desktop/src-tauri/src/commands/preview.rs
 M apps/desktop/src-tauri/src/commands/waveform_store.rs
 M apps/desktop/src-tauri/src/preview_loop/render.rs
 M apps/desktop/src-tauri/src/preview_pipeline/render.rs
 M apps/desktop/src-tauri/src/preview_pipeline/settings.rs
 M apps/desktop/src-tauri/src/state/transport.rs
 M apps/editor-ui/src/features/editor/control-item/floating-controls/font-family-picker.tsx
 M apps/editor-ui/src/features/editor/control-item/floating-controls/text-preset-picker.tsx
 M apps/editor-ui/src/features/editor/editor.tsx
 M apps/editor-ui/src/features/editor/panels/caption-preview.tsx
 M apps/editor-ui/src/features/editor/panels/components/format-section.tsx
 M apps/editor-ui/src/features/editor/panels/components/text-section.tsx
 M apps/editor-ui/src/features/editor/panels/text-properties-panel.tsx
 M apps/editor-ui/src/features/editor/player/native-audio-driver.ts
 M apps/editor-ui/src/features/editor/player/preview-blit-renderers.ts
 M apps/editor-ui/src/features/editor/player/webgpu-preview-canvas.tsx
 M apps/editor-ui/src/features/editor/render/export/snapshot.ts
 M apps/editor-ui/src/features/editor/scene/native-preview-surface.tsx
 M apps/editor-ui/src/features/editor/timeline/items/audio-waveform.tsx
 M apps/editor-ui/src/features/editor/timeline/items/timeline-clip.tsx
 M apps/editor-ui/src/features/editor/timeline/items/waveform-envelope.ts
 M apps/editor-ui/src/features/editor/timeline/timeline-tracks-layer.tsx
 M apps/editor-ui/src/features/editor/utils/fonts.ts
 M docs/master-system-reconstruction-2026-12-24/07_AUDIT_CLOSURE_REPORT.md
 M docs/master-system-reconstruction-2026-12-24/08_VERIFICATION_REPORT.md
 M docs/master-system-reconstruction-2026-12-24/09_FIX_PROPOSAL_VERIFICATION.md
 M docs/master-system-reconstruction-2026-12-24/MASTER_SYSTEM_DIAGRAM.html
 M docs/master-system-reconstruction-2026-12-24/README.md
 M docs/master-system-reconstruction-2026-12-24/data/coverage-matrix.json
 M docs/master-system-reconstruction-2026-12-24/data/discrepancy-register.json
 M docs/master-system-reconstruction-2026-12-24/data/failure-register.json
 M docs/master-system-reconstruction-2026-12-24/data/file-inventory.json
 M docs/master-system-reconstruction-2026-12-24/data/ipc-surface.json
 M docs/master-system-reconstruction-2026-12-24/data/ipc-usage-audit.json
 M docs/master-system-reconstruction-2026-12-24/data/system-model.json
 M docs/master-system-reconstruction-2026-12-24/data/system-model.source.txt
 M docs/master-system-reconstruction-2026-12-24/data/technology-map.json
 M docs/master-system-reconstruction-2026-12-24/data/traceability-index.json
 M docs/master-system-reconstruction-2026-12-24/data/verification-findings.json
 M rust/engine/crates/octavius-playback/src/audio_session.rs
 M rust/export/crates/audio/src/analysis/channel_waveform.rs
 M rust/export/crates/audio/src/analysis/mod.rs
 M rust/export/crates/audio/src/lib.rs
 M rust/export/crates/decoder/src/audio_provider.rs
?? .acl-recovery/acl-backup-37de17dbb4c649cbb3f16ce4ec402955.json
?? .acl-recovery/acl-backup-37de17dbb4c649cbb3f16ce4ec402955.json.ps1
?? .acl-recovery/acl-report-b5316c70d9214e629ce176089cffb8e8.jsonl
?? Trimora_v2-main.zip
?? apps/editor-ui/.next.cold-build-audit/BUILD_ID
?? apps/editor-ui/.next.cold-build-audit/app-path-routes-manifest.json
?? apps/editor-ui/.next.cold-build-audit/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/cache/.previewinfo
?? apps/editor-ui/.next.cold-build-audit/cache/.rscinfo
?? apps/editor-ui/.next.cold-build-audit/diagnostics/build-diagnostics.json
?? apps/editor-ui/.next.cold-build-audit/diagnostics/framework.json
?? apps/editor-ui/.next.cold-build-audit/diagnostics/route-bundle-stats.json
?? apps/editor-ui/.next.cold-build-audit/export-marker.json
?? apps/editor-ui/.next.cold-build-audit/fallback-build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/images-manifest.json
?? apps/editor-ui/.next.cold-build-audit/next-minimal-server.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/next-server.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/package.json
?? apps/editor-ui/.next.cold-build-audit/prerender-manifest.json
?? apps/editor-ui/.next.cold-build-audit/required-server-files.js
?? apps/editor-ui/.next.cold-build-audit/required-server-files.json
?? apps/editor-ui/.next.cold-build-audit/routes-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.html
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.meta
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/__PAGE__.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_full.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_head.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_index.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error.segments/_tree.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page.js
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page.js.map
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/next-font-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/react-loadable-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page/server-reference-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_global-error/page_client-reference-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.html
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.meta
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_full.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_head.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_index.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_not-found.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_not-found/__PAGE__.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found.segments/_tree.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page.js
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page.js.map
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/next-font-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/react-loadable-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page/server-reference-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/_not-found/page_client-reference-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.html
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.meta
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_full.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_head.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_index.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/_tree.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/edit.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/edit.segments/edit/__PAGE__.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page.js
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page.js.map
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/next-font-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/react-loadable-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page/server-reference-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/[...id]/page_client-reference-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page.js
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page.js.map
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page/next-font-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page/react-loadable-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page/server-reference-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/edit/page_client-reference-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/app/export.html
?? apps/editor-ui/.next.cold-build-audit/server/app/export.meta
?? apps/editor-ui/.next.cold-build-audit/server/app/export.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_full.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_head.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_index.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/export.segments/_tree.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/export.segments/export.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/export.segments/export/__PAGE__.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page.js
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page.js.map
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page/next-font-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page/react-loadable-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page/server-reference-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/export/page_client-reference-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/app/icon.png.body
?? apps/editor-ui/.next.cold-build-audit/server/app/icon.png.meta
?? apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route.js
?? apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route.js.map
?? apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/icon.png/route/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/index.html
?? apps/editor-ui/.next.cold-build-audit/server/app/index.meta
?? apps/editor-ui/.next.cold-build-audit/server/app/index.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/index.segments/__PAGE__.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_full.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_head.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_index.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/index.segments/_tree.segment.rsc
?? apps/editor-ui/.next.cold-build-audit/server/app/page.js
?? apps/editor-ui/.next.cold-build-audit/server/app/page.js.map
?? apps/editor-ui/.next.cold-build-audit/server/app/page.js.nft.json
?? apps/editor-ui/.next.cold-build-audit/server/app/page/app-paths-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/page/build-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/page/next-font-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/page/react-loadable-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/page/server-reference-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/app/page_client-reference-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/[externals]_next_dist_0iuj5m_._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/[externals]_next_dist_0iuj5m_._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/[root-of-the-server]__20siq8-._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/[root-of-the-server]__20siq8-._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/[turbopack]_runtime.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/[turbopack]_runtime.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/apps_editor-ui__next-internal_server_app_icon_png_route_actions_1m0j9fg.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/apps_editor-ui__next-internal_server_app_icon_png_route_actions_1m0j9fg.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0-87azu._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0-87azu._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0_ywog_._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/1v98__pnpm_0_ywog_._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_0twmp-n._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_0twmp-n._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_0k_fmus._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_0k_fmus._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_forbidden_1kq4xk2.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_forbidden_1kq4xk2.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_global-error_1598ilt.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_global-error_1598ilt.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_unauthorized_0etvk0y.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_client_components_builtin_unauthorized_0etvk0y.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0-d8h7e.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0-d8h7e.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_09sadqb.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_09sadqb.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0ahpql3.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0ahpql3.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0oqr1n9.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_0oqr1n9.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1bpwk-d.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1bpwk-d.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1oc4cpz.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/2142_next_dist_esm_build_templates_app-page_1oc4cpz.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0-abz2h._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0-abz2h._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__05-58-r._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__05-58-r._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0_j3_2r._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0_j3_2r._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0krc5uu._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0krc5uu._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0uc_zox._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0uc_zox._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0xq_nbd._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0xq_nbd._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0zodqqx._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__0zodqqx._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__111bg0j._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__111bg0j._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__13alwya._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__13alwya._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1hxfjm4._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1hxfjm4._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1pfz-89._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[root-of-the-server]__1pfz-89._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[turbopack]_runtime.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/[turbopack]_runtime.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_0ltr-ys._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_0ltr-ys._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1mn69h8._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1mn69h8._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1zx5r1s._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_1zx5r1s._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__global-error_page_actions_0pd7fm7.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__global-error_page_actions_0pd7fm7.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__not-found_page_actions_01idgp_.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app__not-found_page_actions_01idgp_.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_[___id]_page_actions_0w837rj.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_[___id]_page_actions_0w837rj.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_page_actions_1ujt0ft.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_edit_page_actions_1ujt0ft.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_export_page_actions_0rf1c9k.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_export_page_actions_0rf1c9k.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_page_actions_1wwpvbn.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui__next-internal_server_app_page_actions_1wwpvbn.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_app_export_page_tsx_02qoduq._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_app_export_page_tsx_02qoduq._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_diagnostics_ts_0ilkjuc._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_diagnostics_ts_0ilkjuc._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_132-8im._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_132-8im._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_1owwapd._.js
?? apps/editor-ui/.next.cold-build-audit/server/chunks/ssr/apps_editor-ui_src_features_editor_render_raf-monitor_ts_1owwapd._.js.map
?? apps/editor-ui/.next.cold-build-audit/server/functions-config-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/interception-route-rewrite-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/middleware-build-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/middleware-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/next-font-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/next-font-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/pages-manifest.json
?? apps/editor-ui/.next.cold-build-audit/server/pages/404.html
?? apps/editor-ui/.next.cold-build-audit/server/pages/500.html
?? apps/editor-ui/.next.cold-build-audit/server/prefetch-hints.json
?? apps/editor-ui/.next.cold-build-audit/server/server-reference-manifest.js
?? apps/editor-ui/.next.cold-build-audit/server/server-reference-manifest.json
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0-0ms0xswktcz.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0-_nuzr7co1kn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/00a2psdoj5i2g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/00agcd--k4_20.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/01bfrykvontu2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/01v9aqvdwawvm.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/02g04896brrml.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/031o9qbnsi7qe.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/03el7kcx3_esv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/04jboaykiwcpx.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/04wrwvdjbsh6x.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/069a67surbs5_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/06p-soesk8ibz.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/07bfzl6k0rsvr.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/082i5koq5dca3.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/08sby4oyydn59.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0920auram8t19.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0bdn3gwsxvonq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0bik76m3tkm7r.css
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0byjb28ck237k.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0cz1d0mv5g_q7.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0d0x1jc3re2y2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0d0xe5elhg404.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0d5hwpe-srvvu.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0d69r0qzv-w6l.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0dew57bickox1.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0e62x55mkv0sf.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0e7qdf10y-2cc.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0ebwjbhgvz3e2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0ekc6wsxeuv53.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0erxnft7-r4pu.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0f7k7hz8zuums.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0f9jx8rvs-fvk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0fyw7cl67ipvb.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0gg0ey0-ls1cv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0gmxqyl7-5wji.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0go1wk-l100v1.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0h5hmf8e1f597.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0h_hi682zbd4r.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0hczy87rdf4g6.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0hjg4wb_8o_c1.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0hpjnhi9xe6b5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0kg9jgmxl14n-.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0kgndy4dumh__.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0kiiup-ks7_74.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0klpt0apaaffp.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0kp_tnsd00768.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0kz8dteb9sbpz.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0lj1g38qs77qc.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0lmf9_y2azyt4.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0m1ekjpqza2lk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0m65lhf-fayet.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0mqd2pqxilwse.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0nioz3qeh6ax4.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0p4of1mj9d5vi.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0plrbj9j864f_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0pthp2nn-xoix.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0qhvysxar720b.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0qumea0o3rup3.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0qyqpta-1mq7s.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0r_nny90zunbb.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0rj_8pmw8_pjm.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0s5-9sh_ys_9q.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0si3demjcalam.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0srbnuxxec0pz.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0srs-9aire89k.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0sswqa-bsbtal.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0stmb5s8g414p.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0tbh-dk4q64w6.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0ui04jily3s29.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0v0zpqpie8bjk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0v9ub4r7mtd1q.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0vbgwnhfq8g_v.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0vvg6-qj71oe0.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0w8bavhqb7u5_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0wetj9aig8omg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0x-x-5brv5r7j.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0xejuctj5cxmo.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0xnjcy6vy8rmf.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0y95af5_p39z5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0ye2xr049ujmx.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0zuvp8b-we9pv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/0zwtx3fxinnkj.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1-2a9posluqe-.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1-36750-_0q7i.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/10rkk8arz9mi5.css
?? apps/editor-ui/.next.cold-build-audit/static/chunks/111gqcos7gepc.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/136tdnpjq76av.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/13yre6bkf19uq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/14fiyv-3h19ib.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/14kza7ff1fzjd.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/152n49zg-6k1g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/159xaakrk_5l6.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/15qw26bb7_p7a.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/17eoit4ux9tfu.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/17rrx3bjgfui-.css
?? apps/editor-ui/.next.cold-build-audit/static/chunks/18-a6s6k3qjji.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/185fnm6lec2tw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/18hqzk460pe4e.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1989g1_42ls4i.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/19h4o2ct448cv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/19jhqe2og__5z.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/19s_mzb6odtug.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1_1q9frqlvf5m.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1_5dtnzbn-aaj.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1_xwxqfrxdvnm.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1ar3_33ktenft.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1b2icsvxsjdd1.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1bw_z7fzxuik4.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1cd_-w4vvl1tt.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1d5y7t0pptj9y.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1d8pnpfg5qtl6.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1dcubakwv7cg8.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1e4efourpf3jl.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1egw5kw0j2znc.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1er4x31w9_ph5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1fdqx6yupo8yb.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1flrdy41ieufn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1fnbkzorur47u.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1h282jadu5x10.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1hkrqsxdj48qh.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1hyvggeqbyld2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1ke4bunfme9wr.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1khz5vaeowymk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1kv5gj_yuy1g9.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1l9hkhchduwmg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1lkbz78q2ca17.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1mq536_cyy5ue.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1mx20712vspw2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1nrvoi4asplo2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1owm9zl-qkr8_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1puget04p5edr.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1pv9z9upzip86.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1q0a7kiw-91ge.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1q9nzkp-v1d-d.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1qaw_s0hewy81.css
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1qmt26ezajm8w.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1qmyomcvd5cw1.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1r96ehf_29mx2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1rjadfnyngee_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1rof_-lklph9q.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1squ504-3_w7s.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1t6gx7cb_e--g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1tmxv1xa8haxr.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1tu6ugli5y8q5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1u2z75_4gddf5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1v11r7wcbl7g-.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1vf3u9ne0a226.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1virb1y4fma9r.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1vy99po2w6mkc.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1wjg2jb487w7c.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1x6cnc0tmlklg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1y_xag438bmyp.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1yfv2k99i4d6g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1yghcocx5jw2k.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1ysx4uk2b861m.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1z4l8a1xbkqbu.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1zcc4y35d9ukk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/1ze_6fs2mn8ym.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/20gdzyiode3wu.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/20hm6toc5yns3.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/210snpdxp3004.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/21xn7lxnrwr5p.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/21xtfhpuubpvg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/22y18hwip758w.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/23nnbbtwpj9dl.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/252vvdfsvn_z5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/257hm6uhiqfto.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/25d7gqiruc8cw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/25n5ho7gsvyu8.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/25som2tk_-n7g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2732r5nus93aw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/274k45kf14kgw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/276l6m7m-t7wq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/27jfxvp55hzsv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/28-nugevqjnfr.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/28apaomatpknk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/29chj3r2e5bmv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/29rqb29d5nxcs.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2_i-bj2ot8wfr.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2_znpqs74di-0.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2a-4udrt21zh1.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2bfo6n0cpz0os.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2bllif0cxg1k1.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2c06y64r0zp63.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2d50yo_5le3tm.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2d9n7_o1vfih-.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2dp-ggp2f33_l.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2fidyf2bz67hl.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2ft2g2py7c7j4.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2g7bkejwff0mb.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2gup8tk8gi7ml.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2h-shzwlw_eyp.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2hcx06kqqa30s.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2hh5abgcn-u2s.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2hi6hupzfej9w.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2hjdekhim8b3p.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2iqmm-j0t5nig.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2ivv4g0xjer5l.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2j4n9rfd2t33m.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2j5zbi4zpc2id.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2j9dsqzbm_fsv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2jf3tcs9ovhm3.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2jp1f0cfr3pf2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2jqivjkbbxl8v.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2jzm-7uuao1--.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2ketv9jfhcu86.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2l2wo8tjqfxat.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2l52k8cl102ti.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2lh-eq0quw2pu.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2lopl743zr3r2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2mcawchzx25wb.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2nfp832pa6hiq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2nyaz3o1cb448.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2oj0-72-t_s7o.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2p06cv_0oz7iu.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2p8jyfj506b0j.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2pl6ww1s_i8vk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2q_wqjnw85__-.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2r8u5es33selg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2r_7qtnfywc8o.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2ro3yn-_occa9.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2s256v1yfosgw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2sh812077t2pg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2sj57iibzoux7.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2sky_df93_5w2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2sn9tfy903p4b.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2tk1a9fg4a-wi.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2toerwrny7uol.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2uofj8o1rtpuk.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2v1kpt1inv5l9.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2v7nzu-x6j531.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2vu00uoh0vhqc.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2w54k9ho5996_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2wxunswkza6qo.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2yw05uamy1-du.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2z3sh82dl8glu.js.map
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2z6g4mfim56nn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2zbznfqoba09a.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2zhez-rmqv887.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/2zmup3i0jo7fz.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3-13cctviby18.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3-7crrr6q0khw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3-hjsjnxxevfg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/30ixp7ryqp-3s.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/30mfluvgndcmn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/31zlsx-mh1pk9.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3254xnc8qhi-g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/32uh6lev69-7a.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/33-xs3ffr4ddn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/334b8_d_dwr5q.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/34-lcxpwqw93m.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/34cvzimoexlde.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/35m0jrblcms9q.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/35ssan6exz_3g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/36fkd5nnph_eq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/36iktp38j2tix.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/36qtq681igsgs.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/375oye5urfqrm.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/37ey4sy8otdtt.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/38lvf-w9v-8yt.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/38pjmd-88j17w.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/392nbmqt37k-t.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/39d1bcomo3has.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/39qjh51-o0c9l.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3_abwjoidkxo2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3_n7y61p90968.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3adwsubof-ec9.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3amxdpzmw0ewq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3b1o1xjzf58sh.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3b9pt7zvk21pp.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3btarhpdqwv_h.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3d6_mzmwe6son.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3f05aflv8z-7-.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3gf35ywnyver9.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3gfbsfrqcq_j9.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3gidvecu7u73g.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3h453f16i09sq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3j-x8n7e-ns04.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3j_kzk5-i_b8_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3jt4_t9beiece.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3jv_83molv1w2.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3kp88ax9kny2j.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3kza3w0u84ibt.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3l3ct67i3h4mw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3ldcjsqnq5evn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3llcs7xn0c20x.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3mdj4eyuqip35.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3mn-abc3eorfa.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3mpzm6371053f.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3na62nfyssfbw.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3nbnc_g761qtn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3nz7n5ucf5snq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3ohf48p1ji4xg.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3p6v-3rcmlcip.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3qd0lfb2ienyz.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3qzx1fknwo3wl.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3r86sc46aagyq.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3snovh3n1f-ah.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3swzps12d-5oy.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3tjb-a41be1cv.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3trxnxu4l6-ln.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3u6pd-wducu4p.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3vfdt03bwpp5a.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3vihs709s80us.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3vlvigsjqcdh5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3w0es9__9nfzb.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3w4tiokbg06n7.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3y7nf3bwtxut5.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/3zvcddhxio9wz.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/40-dkr2v49se3.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/407fei3dzdup_.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/40c1atbnz52ud.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/40ca3ajm4ne80.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/40j_td35noct-.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/40z2xtyk9sjmn.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/41-uyf4w8p_s8.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/419syv9wcsia3.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/41bmqlaa1pmi0.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/41ep7ncqn4ddh.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/41wgqqw8wa62d.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/42334as8dzu59.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/44806smzvdgjc.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/44s5a6f42lk8o.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/turbopack-1k59hefwbua1e.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/turbopack-21ue20ijgyv64.js
?? apps/editor-ui/.next.cold-build-audit/static/chunks/turbopack-worker-2gqdcwp7k90ea.js
?? apps/editor-ui/.next.cold-build-audit/static/ib9nlnZL031LWFqvbBLOy/_buildManifest.js
?? apps/editor-ui/.next.cold-build-audit/static/ib9nlnZL031LWFqvbBLOy/_clientMiddlewareManifest.js
?? apps/editor-ui/.next.cold-build-audit/static/ib9nlnZL031LWFqvbBLOy/_ssgManifest.js
?? apps/editor-ui/.next.cold-build-audit/static/media/1bffadaabf893a1e-s.3fktc8x8zr9e8.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/2bbe8d2671613f1f-s.40nt-n84502dc.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/2c55a0e60120577a-s.374pt361uf0i1.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/4fa387ec64143e14-s.2tuy5pz7dlieh.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/5476f68d60460930-s.0l8w208wxq0b6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/5ce348bf30bf5439-s.31988l_ccedte.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/6306c77e7c8268e4-s.2dbetqa9o8jxf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/797e433ab948586e-s.p.0r6juujl39pe6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/7d817b4c03b0c5f1-s.1uyisp29ctx0d.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/83afe278b6a6bb3c-s.p.27fa3ydrbgk29.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/9c72aa0f40e4eef8-s.40cuxcnm0oaf2.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/ad66f9afd8947f86-s.32x6y39z_3rlw.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/anek-bangla-bengali-wght-normal.1qhttg1m_baex.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/anek-bangla-latin-ext-wght-normal.3i1qlz49-o8tb.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/anek-bangla-latin-wght-normal.23wgwz-v5o1km.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-400-normal.2a1s7hed12h_4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-400-normal.2akgy_ujbqx8_.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-ext-400-normal.117w6x8apt-q4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/bangers-latin-ext-400-normal.1qjavg414ib1u.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/bangers-vietnamese-400-normal.0ydlhtrs56m1v.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/bangers-vietnamese-400-normal.3ic2mxw_yxsiu.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/bbc41e54d2fcbd21-s.1rgnod-3esatf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-400-normal.2cmc76j2knfd_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-400-normal.366o6889yliib.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-ext-400-normal.13ygg3_i4iws_.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/bebas-neue-latin-ext-400-normal.1qm60_xdo907k.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-400-normal.04p2b1377vle2.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-400-normal.2vfkyx_ufxehh.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-700-normal.1fa8ivsk7jg7u.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-700-normal.3ox17telc49nw.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-400-normal.0iceskwztskd2.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-400-normal.368id_i9pi269.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-700-normal.01jrdi3u_l767.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-cyrillic-ext-700-normal.3e0pryymw5k5y.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-400-normal.058ck91smx8lk.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-400-normal.3r_2tlsk65eum.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-700-normal.05jlb5hscku72.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-700-normal.0r62mwb8etlhp.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-400-normal.2phajxqihfssk.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-400-normal.3huf8t1qmhq8o.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-700-normal.20roc3v3t_opq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/caveat-latin-ext-700-normal.2xkeu7jqe_l5j.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-400-normal.1j66mrznmjy8v.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-400-normal.3inys_a6icas8.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-600-normal.1zkzb5qdusjzm.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-600-normal.2fmgmbkm8z7r7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-700-normal.2ubedi6y8ncwh.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-700-normal.3uyk_n-6xa-3k.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-400-normal.13-qxyt2ndsce.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-400-normal.2cm1lmmxgyuzi.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-600-normal.17rt44mbdjop9.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-600-normal.2s_8-y3ia5w_g.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-700-normal.0lsjtbf3ea4im.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-cyrillic-ext-700-normal.3dvvxx0dk7dkz.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-400-normal.1fm7t8dmldrtt.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-400-normal.38f0-_0_stt74.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-600-normal.0ya_yl54k7n41.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-600-normal.2k7r9iymu8ux8.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-700-normal.0ehq3873lu_8h.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-700-normal.1-5xu_6todx-o.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-400-normal.3e1hzg9uz-984.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-400-normal.3l9zym-e3q4nf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-600-normal.17ydyk694bdhw.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-600-normal.3xa3r62iod_40.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-700-normal.1atdc8eh-vcv3.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-latin-ext-700-normal.3zn7gp99h80d6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-400-normal.2nfyw9kszoq2g.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-400-normal.3jk2oynaxz96y.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-600-normal.0zks6pg0392kd.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-600-normal.2qj53-v7i4ih5.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-700-normal.1t499zri-ajec.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/cormorant-garamond-vietnamese-700-normal.3-wx8s8fdmu8e.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-400-normal.00j-u3_4nefv7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-400-normal.04ut155c_0ygm.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-700-normal.23rzxyq__ds_4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-700-normal.3bfdrn-qpvdqt.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-400-normal.0af5e1ds6jel3.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-400-normal.227ctyvfxxw6d.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-700-normal.2clv94l3v4d3y.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-latin-ext-700-normal.2tv-fchtcpj--.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-400-normal.0j80f-og7a8bv.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-400-normal.2l3h51b774cpw.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-700-normal.16jaayni9wzd-.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/dancing-script-vietnamese-700-normal.3r0mxe094kjyd.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dm-sans-latin-ext-wght-normal.0hiocdn10l05a.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/dm-sans-latin-wght-normal.0tm8u-h63rec8.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-400-normal.3hpg-8-i0_7bh.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-400-normal.3p-4fft8y4ne4.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-600-normal.1d7tkf5zsq1q2.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-600-normal.3be88ba8ov1h9.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-400-normal.1udv00yu_q9lg.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-400-normal.3o174edr_29j4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-600-normal.2c9joz2zdxsax.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-cyrillic-ext-600-normal.2n0hbt579u4dq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-400-normal.12gh_gtugyahw.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-400-normal.21boiyw7hfouf.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-600-normal.1vq6ocvr57cpk.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-600-normal.2wzoasplqh-1m.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-400-normal.0uqonoyu0l63v.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-400-normal.42enyq82atj1s.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-600-normal.14mxnlk1qt207.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-greek-ext-600-normal.21isa_vezzl87.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-400-normal.1ze2dss3phfym.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-400-normal.2oexgdqe2k8tz.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-600-normal.380y9kjzobf7l.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-600-normal.3v-jid9olj94i.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-400-normal.12x1gduvj9qad.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-400-normal.3h4x_9wldil76.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-600-normal.0v-e3h7i6x6y0.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-latin-ext-600-normal.0zetrp516je5n.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-400-normal.2i3odeo153e--.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-400-normal.3z8_bpm14xquk.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-600-normal.3086p4zgr5uzb.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/fira-code-symbols2-600-normal.3fjzom7hv8dp3.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-400-normal.2t-5urx-uliyl.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-400-normal.3kza-gh19kva7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-ext-400-normal.3ck5-xpyz-bqq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-cyrillic-ext-400-normal.3nyrbfxv7m586.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-greek-ext-400-normal.16db7z_qeb9vm.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-greek-ext-400-normal.19kojqyk5mtzk.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-400-normal.3nz511_qzx7bj.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-400-normal.3sgi49med5vai.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-ext-400-normal.2o-lmz_li7gzd.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-latin-ext-400-normal.3wj082otg2fyg.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-vietnamese-400-normal.1c1id-dg-a5eo.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/great-vibes-vietnamese-400-normal.3oyo3yforrt6a.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/icon.3c33w1jt699te.png
?? apps/editor-ui/.next.cold-build-audit/static/media/inter-cyrillic-ext-wght-normal.20g3-bbbhdq0_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/inter-cyrillic-wght-normal.2cxlyxah-fd35.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/inter-greek-ext-wght-normal.0mkxydxl0e43d.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/inter-greek-wght-normal.1rx9vjatjkdar.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/inter-latin-ext-wght-normal.3gdi_th3seg1n.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/inter-latin-wght-normal.0gsaq8ukbf34m.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/inter-vietnamese-wght-normal.2kcj5i_8uff48.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-cyrillic-ext-wght-normal.1ladf10s224e1.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-cyrillic-wght-normal.0x7cg5h5x34js.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-greek-wght-normal.1k07jbkicvzf3.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-latin-ext-wght-normal.3rxtet6g9i1k3.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-latin-wght-normal.2rmhnsrc80fag.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jetbrains-mono-vietnamese-wght-normal.0a13tgqsi9z78.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jost-cyrillic-wght-normal.0q-st8qq75k6v.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jost-latin-ext-wght-normal.3hwlhy-7zi3w2.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/jost-latin-wght-normal.2_4ymh7gr-8lu.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-400-normal.1auyvic40g0h2.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-400-normal.1u9d3hhjcqy44.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-700-normal.066296j0mdg9u.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-devanagari-700-normal.1dei8wbf0seoq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-400-normal.0c2u9btsv1byy.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-400-normal.1-9e4vl8a8-if.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-700-normal.2iuhv1zyq6zeb.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-700-normal.41yr755lkswx3.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-400-normal.0-ppf4drhx8la.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-400-normal.2tuah9gsb36-i.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-700-normal.1anzhv-4dr2sa.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/kalam-latin-ext-700-normal.1zkm6x8i5obgk.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-400-normal.06xm0acgp3nvl.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-400-normal.379-vtpl7qgg-.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-700-normal.333d3z2fu_wmp.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-700-normal.3q8ipc2b_3lty.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-400-normal.3bwqxuvpybzko.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-400-normal.44-ypts28fi-j.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-700-normal.2qrlwv60u10a4.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lato-latin-ext-700-normal.3qg-baw7e5--u.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-400-normal.1-4ct5qbhf4z7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-400-normal.13b_ftw9bw7xn.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-ext-400-normal.2p0jnq8fhnyg6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-cyrillic-ext-400-normal.2u9jyfbrx1585.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-400-normal.2cu6uy4mrurem.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-400-normal.3o-rzwsc5buca.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-ext-400-normal.07i42s7y_c0vi.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-latin-ext-400-normal.2vl5-ch-mx4-1.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-vietnamese-400-normal.0p64rrnx-iipv.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/lobster-vietnamese-400-normal.1go8d8eg_adgo.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-400-normal.22hvy4ngl06j5.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-400-normal.2o1ovqic9mkua.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-ext-400-normal.13pg_2y-aa3gw.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/luckiest-guy-latin-ext-400-normal.272v8ai0oc3aj.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/manrope-cyrillic-ext-wght-normal.1dtltwig2y3wh.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/manrope-cyrillic-wght-normal.1hmx3sz6swr8m.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/manrope-greek-wght-normal.37b2k1x9f-55d.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/manrope-latin-ext-wght-normal.0-hru0xfwhnbp.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/manrope-latin-wght-normal.1p_a2k8qd5zhp.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/manrope-vietnamese-wght-normal.3xvzy9_grgcx4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-400-normal.1cd4mtzhyp-g4.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-400-normal.2vcx07kpo63_y.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-700-normal.37xx9fp589ls1.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-700-normal.43j0ybps8q_l7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-400-normal.0mwnw2eknexjc.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-400-normal.3rw8ourc0l8rq.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-700-normal.0en8ggkw2_ko8.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-cyrillic-ext-700-normal.10cy-0ziocsr_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-400-normal.15i_apm7eo5q0.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-400-normal.29_1cypd4-_1g.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-700-normal.1_6dc2uj3h-ao.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-700-normal.2i4ve5-s38qas.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-400-normal.0bq-v3zp3u6w-.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-400-normal.3q985d6h018q6.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-700-normal.07r6_54-o-qb3.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-latin-ext-700-normal.2l9_iklmmt9v1.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-400-normal.26csx_srxwcdv.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-400-normal.36ohs5bviavpj.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-700-normal.0o5wggltbi3qw.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/merriweather-vietnamese-700-normal.0z1_cq3er2rou.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/montserrat-cyrillic-ext-wght-normal.31kzpg2b0a5rp.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/montserrat-cyrillic-wght-normal.34sqywawp5ooo.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/montserrat-latin-ext-wght-normal.0qrnuj2_50brc.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/montserrat-latin-wght-normal.0s216eisv2o7-.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/montserrat-vietnamese-wght-normal.3-nce-jb_9bxk.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-400-normal.33g-_b0h_3fql.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-400-normal.3pa3x4ggliuha.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-700-normal.0_dm2kchmpv0g.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-devanagari-700-normal.0h-vtmeqmkcd5.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-400-normal.2w9_h5074rn2l.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-400-normal.437vy_zxyx1tq.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-700-normal.07kro3hclbw_q.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-700-normal.317ayjhhk-n3f.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-400-normal.2obqsa4kv314j.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-400-normal.3jwrp19zusu2-.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-700-normal.0p_gmk05koavs.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/mukta-latin-ext-700-normal.37b6-q5pkrnk7.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-400-normal.2xqq0_4u1iee9.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-400-normal.33mld4ujprgfn.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-600-normal.04qbk902l428p.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-600-normal.0fkysucbnyalt.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-700-normal.21l9819n87tz5.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-700-normal.2nesg71bhpi6_.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-400-normal.1i6zdaa700em1.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-400-normal.3irlv02bsrure.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-600-normal.2no-q5dbt0s8u.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-600-normal.3lv0basytg0t4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-700-normal.1l8o0t_ozib-q.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-cyrillic-ext-700-normal.3po0x89pdz_3l.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-400-normal.0glj47g98k-3p.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-400-normal.2axrm3niuufvy.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-600-normal.0h-c9bf4-ezfq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-600-normal.1a40513b5yil5.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-700-normal.071jv-ngpmj-3.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-700-normal.3lz4bdh9-kea_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-400-normal.1vynidhnjriyy.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-400-normal.2zxw1930j2lx4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-600-normal.1d8d6bwjo887w.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-600-normal.2_zj4e1kp-kcs.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-700-normal.18b449nd-vdu6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-greek-ext-700-normal.2frur6id5o_-n.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-400-normal.1e8x0qftjf_hl.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-400-normal.39_-3f2mo9-up.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-600-normal.034qbhmix8ydp.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-600-normal.1jfee_x13l5qm.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-700-normal.0sx7hjdolf88g.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-hebrew-700-normal.0ujmw4iz2y3n4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-400-normal.331jqme-8yluc.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-400-normal.34xmh-n4wgyp6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-600-normal.2lsxlfoxurs3n.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-600-normal.34baavpivw_qg.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-700-normal.1uxvf9mj3xor1.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-700-normal.3ljhf88d9rj6y.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-400-normal.0arxegv-90tg6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-400-normal.3gvg114s0iw_6.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-600-normal.1jx48i2d13d1b.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-600-normal.23w0e2qf7ti4d.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-700-normal.04r92qrn0d8j_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-latin-ext-700-normal.1ut0xxaouhvi2.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-400-normal.0dfkb1k6z3zim.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-400-normal.0mufra3xtozri.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-600-normal.0j5ilyimq8zc8.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-600-normal.3_g44v34ud0mj.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-700-normal.1qepln3rvq5w_.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-math-700-normal.3j-nv4x68r66w.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-400-normal.0ksxhl1-1fxwu.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-400-normal.34xb4v3c5atvz.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-600-normal.1-2qplkmj6gh8.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-600-normal.1mgzcocbtxeqt.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-700-normal.0xo47gvndkyvq.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-symbols-700-normal.2akq-syy9akly.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-400-normal.1xfx23c07hkgq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-400-normal.42w7s1ctjtmet.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-600-normal.0j1c63lucj2yf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-600-normal.30trm4behnia8.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-700-normal.0dpaxhvp56d6s.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/open-sans-vietnamese-700-normal.209d28spbz1q6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/oswald-cyrillic-ext-wght-normal.27d5fqdwirrc7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/oswald-cyrillic-wght-normal.0hrvobmxxmrlj.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/oswald-latin-ext-wght-normal.2n73w3fm9s7u8.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/oswald-latin-wght-normal.01c2-di5e_1xz.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/oswald-vietnamese-wght-normal.3nj0pa0cpiiwd.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/outfit-latin-ext-wght-normal.3tnx94v3g9ied.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/outfit-latin-wght-normal.3l9rzm26h_u0r.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-400-normal.0582-rdfsb6t5.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-400-normal.3jza_b43k_k3m.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-ext-400-normal.1z4d_logag_a-.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-cyrillic-ext-400-normal.26xqeuueow433.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-400-normal.0wjlr_z8cki_v.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-400-normal.14y50tihzqebd.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-ext-400-normal.1g5y56w5-qble.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-latin-ext-400-normal.2wn_0jzan17d7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-vietnamese-400-normal.203mi494-jzos.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/pacifico-vietnamese-400-normal.3ht0iew7zl-oi.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-cyrillic-wght-normal.2k45saqu94y7o.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-latin-ext-wght-normal.35b9e1hr6h5k1.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-latin-wght-normal.1izqcz-wkfvza.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/playfair-display-vietnamese-wght-normal.1uspqum1g73ck.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-400-normal.00hnp78sc5kb3.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-400-normal.1zudn0idao2xf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-500-normal.24jkpbk8cc_p_.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-500-normal.3lk4qg1ffz9fs.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-600-normal.1gdysnd3hwybd.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-600-normal.21r_bxb3vzlmx.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-700-normal.0b_a_2_q6uss_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-devanagari-700-normal.3cojj70chwa-9.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-400-normal.26axoheojcvao.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-400-normal.3ljb2hz1-w8db.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-500-normal.01tiwsu2c6vk3.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-500-normal.2oe8cx0p3dt__.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-600-normal.112z-3ilvt19k.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-600-normal.14nztc_w4mkh_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-700-normal.2_x1nd8dnflsk.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-700-normal.3raw8inii9jva.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-400-normal.3cid9bjc4mem4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-400-normal.3qnto_os8e_o_.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-500-normal.1bd884zhjda8t.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-500-normal.2bhmv-ax4l2ym.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-600-normal.0yfcb6wtd1b1y.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-600-normal.3akwhu8439i8g.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-700-normal.1x6ewect_y6lb.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/poppins-latin-ext-700-normal.2ytdket2kj8xv.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-400-normal.22_rcy8kzb80r.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-400-normal.3lh88y2ul26no.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-500-normal.03vgs_9u90ybh.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-500-normal.1_nnrihbvuqu6.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-700-normal.12mdecfqx_cch.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-700-normal.2u0235bnw72ex.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-400-normal.2b_t_gng0uazr.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-400-normal.2fpt8mvzrrlj3.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-500-normal.2-7vmy9pf6-cm.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-500-normal.2k6uelhkw2pqg.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-700-normal.0-vtri8lzaaz-.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-cyrillic-ext-700-normal.3axk300e_b8cn.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-400-normal.1yxjqivlqt6dh.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-400-normal.34ssg49-ia-1e.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-500-normal.2e_g0q9f_ckaa.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-500-normal.2n445yg1f7o73.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-700-normal.1ac3dosyjiczf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-700-normal.28q-cuohysapm.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-400-normal.0v5to2hh589f5.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-400-normal.0wl6hrck7nqdx.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-500-normal.0bne002wwukcq.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-500-normal.2ba7hju77sa25.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-700-normal.0agh_an354u3s.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-greek-ext-700-normal.1c-_xd8tnb9tq.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-400-normal.3748bjrmw_ck7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-400-normal.3jabhztqv7kn0.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-500-normal.02dq5aaovc5rh.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-500-normal.43162ka3da5dh.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-700-normal.25zm6111a02b_.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-700-normal.2atvad8fcocya.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-400-normal.1e7ss92pq4-d9.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-400-normal.37_vrwx_7lfmf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-500-normal.2z62v66tmcnyq.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-500-normal.407pgiuyayl77.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-700-normal.14nm1q636sw29.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-latin-ext-700-normal.26jf9n7wltccx.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-400-normal.34n7o2-tawz94.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-400-normal.3kt52j7_-7z83.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-500-normal.19jqerp-9fz7-.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-500-normal.3b8zqsq7ah6nh.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-700-normal.06hzp4cfxz0rf.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-math-700-normal.3jzi-87kixbce.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-400-normal.0e_mk9a9zcw9r.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-400-normal.2d_024w8rgmvq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-500-normal.0k_5kp5u-71be.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-500-normal.3ufgy23syykw_.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-700-normal.1vxd7aewf-ejz.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-symbols-700-normal.3kafyqzxgmcu2.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-400-normal.0el3w1f323_ft.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-400-normal.3yjogq51r79bs.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-500-normal.1dukhg-6a9_ds.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-500-normal.1ebuu7in76si4.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-700-normal.15rw8no6bdg-7.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/roboto-vietnamese-700-normal.2dskjprrc59sq.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/rotoscope.worker.0-hmitkq55t37.ts
?? apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-400-normal.1rqqvv-tpuy10.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-400-normal.2sq_ap69xq50f.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-ext-400-normal.06wtbre84qwrx.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/vt323-latin-ext-400-normal.1-w4l54-r-_iw.woff2
?? apps/editor-ui/.next.cold-build-audit/static/media/vt323-vietnamese-400-normal.1pijyhuxtu0rd.woff
?? apps/editor-ui/.next.cold-build-audit/static/media/vt323-vietnamese-400-normal.330sr21t4yt_e.woff2
?? apps/editor-ui/.next.cold-build-audit/trace
?? apps/editor-ui/.next.cold-build-audit/trace-build
?? apps/editor-ui/.next.cold-build-audit/turbopack
?? apps/editor-ui/.next.cold-build-audit/types/cache-life.d.ts
?? apps/editor-ui/.next.cold-build-audit/types/routes.d.ts
?? apps/editor-ui/.next.cold-build-audit/types/validator.ts
?? apps/editor-ui/src/features/editor/utils/font-faces.ts
?? apps/editor-ui/tests/preview-canvas-backing.test.ts
?? apps/editor-ui/tests/txt050-face-and-box-integrity.test.ts
?? apps/editor-ui/tests/waveform-signed-envelope.test.ts
?? "docs/Octavius VCS Technical Study/Octavius_VCS_Technical_Authority_Study_2026-12-26.md"
?? docs/Octavius_Audit_Handoff_20261226T195239Z.zip
?? docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/out-0.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/out-1.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/out-2.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/source.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/baseline-720p/source.wav
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/out-0.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/out-1.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/out-2.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/source.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo07-sequential-720p/source.wav
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/out-0.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/out-1.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/out-2.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/source.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/baseline/source.wav
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/out-0.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/out-1.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/out-2.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/source.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/eo10-audio-node-skip-720p/eo10/source.wav
?? docs/architecture-replacement-audit/execution-03/tepa-a/part-c-720p/out-0.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/part-c-720p/source.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/part-c-720p/source.wav
?? docs/architecture-replacement-audit/execution-03/tepa-a/smoke-640x360/out-0.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/smoke-640x360/source.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/smoke-640x360/source.wav
?? docs/architecture-replacement-audit/execution-03/tepa-a/variance-720p/out-0.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/variance-720p/source.mp4
?? docs/architecture-replacement-audit/execution-03/tepa-a/variance-720p/source.wav
?? docs/captioning-clipping-audit/README.md
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/DESKTOP_FOLLOWUP.md
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/REPORT.md
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/alignment.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/cached-held.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/diagnose.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/direct-results.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/ffmpeg-residual.txt
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/ffmpeg-timestamp-alignment.txt
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/fixed-final.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/fixed-single.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/fixed-two.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/held-probe.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/interrupted-build.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/packet-harness-2.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/preservation-check.txt
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/qualification-resources.jsonl
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/qualification.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/source-decoded-packets.txt
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/source-first-audio-packets.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/transport.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/unit-interruption.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/video-results.json
?? docs/implementation/audio-playback-waveform-investigation-2026-12-26/waveform.json
?? docs/master-system-reconstruction-2026-12-24/10_UPDATE_2026-12-26.md
?? docs/master-system-reconstruction-2026-12-24/11_CURRENT_ARCHITECTURE_2026-12-26.md
?? docs/master-system-reconstruction-2026-12-24/data/working-tree-evidence.json
?? docs/master-system-reconstruction-2026-12-24/generators/audit-ipc-usage.mjs
?? docs/master-system-reconstruction-2026-12-24/generators/build-diagram.mjs
?? docs/master-system-reconstruction-2026-12-24/generators/build-model.mjs
?? docs/master-system-reconstruction-2026-12-24/generators/extract-ipc-surface.mjs
?? docs/master-system-reconstruction-2026-12-24/generators/generate-file-inventory.mjs
?? docs/master-system-reconstruction-2026-12-24/generators/generate-indexes.mjs
?? docs/master-system-reconstruction-2026-12-24/generators/validate-deliverables.mjs
?? docs/native-professional-qualification-2026-12-26/ADDITIONAL_PANEL_BOUNDARIES.md
?? docs/native-professional-qualification-2026-12-26/ADJUSTMENT_RELOAD_FINDING.md
?? docs/native-professional-qualification-2026-12-26/ALPHA_COMPOSITION_FINDING.md
?? docs/native-professional-qualification-2026-12-26/ANIMATED_SPLIT_FINDING.md
?? docs/native-professional-qualification-2026-12-26/AUDIO_DECODER_PRIMING.md
?? docs/native-professional-qualification-2026-12-26/AUDIO_DEVICE_CLOCK_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/AUDIO_FADE_SPLIT.md
?? docs/native-professional-qualification-2026-12-26/AUDIO_LAB_REPOINT_FINDING.md
?? docs/native-professional-qualification-2026-12-26/AUDIO_PAN_LAW.md
?? docs/native-professional-qualification-2026-12-26/AUDIO_SPLIT_BOUNDARY.md
?? docs/native-professional-qualification-2026-12-26/CODEC_EDIT_DELIVERY.md
?? docs/native-professional-qualification-2026-12-26/COMMAND_CALL_INVENTORY.md
?? docs/native-professional-qualification-2026-12-26/CONTROL_EVIDENCE_REGISTER.md
?? docs/native-professional-qualification-2026-12-26/CONTROL_QUALIFICATION_GAPS.jsonl
?? docs/native-professional-qualification-2026-12-26/CONTROL_SYMBOL_TRACES.md
?? docs/native-professional-qualification-2026-12-26/CPU_DISSOLVE_COMPOSITION.md
?? docs/native-professional-qualification-2026-12-26/CURRENT_SOURCE_BUILD.md
?? docs/native-professional-qualification-2026-12-26/DEPENDENCY_GRAPH.md
?? docs/native-professional-qualification-2026-12-26/DEPTH_DELIVERY_FINDING.md
?? docs/native-professional-qualification-2026-12-26/DIAGNOSTIC_LEFTOVERS.md
?? docs/native-professional-qualification-2026-12-26/DOMAIN_QUALIFICATION.md
?? docs/native-professional-qualification-2026-12-26/EDIT_BATCH_OWNERSHIP_CORRECTION_SPEC.md
?? docs/native-professional-qualification-2026-12-26/EDIT_BATCH_OWNERSHIP_FINAL_QUALIFICATION.md
?? docs/native-professional-qualification-2026-12-26/EDIT_BATCH_OWNERSHIP_IMPLEMENTATION_PLAN.md
?? docs/native-professional-qualification-2026-12-26/EDIT_FORMAT_PARITY.md
?? docs/native-professional-qualification-2026-12-26/EQUAL_COUNT_BATCH_FINDING.md
?? docs/native-professional-qualification-2026-12-26/EXPORT_CONTROL_FINDING.md
?? docs/native-professional-qualification-2026-12-26/EXPORT_DESTINATION_SAFETY.md
?? docs/native-professional-qualification-2026-12-26/EXPORT_PIPELINE_EXPLORATION.md
?? docs/native-professional-qualification-2026-12-26/EXPORT_QUEUE_OWNERSHIP.md
?? docs/native-professional-qualification-2026-12-26/EXPORT_VALIDATION_GAPS.md
?? docs/native-professional-qualification-2026-12-26/EXTENDED_FOOTAGE_DELIVERY.md
?? docs/native-professional-qualification-2026-12-26/FAST_PREVIEW_FRAME_AGE.md
?? docs/native-professional-qualification-2026-12-26/FINAL_ARCHITECTURAL_VERDICT.md
?? docs/native-professional-qualification-2026-12-26/FOOTAGE_EDIT_COVERAGE.md
?? docs/native-professional-qualification-2026-12-26/FOOTAGE_PRECISION_QUALIFICATION.md
?? docs/native-professional-qualification-2026-12-26/HELD_CANONICAL_FRAME_FINDING.md
?? docs/native-professional-qualification-2026-12-26/HIGH_DEPTH_EDIT_PARITY.md
?? docs/native-professional-qualification-2026-12-26/HIGH_DEPTH_LIVE_PREVIEW.md
?? docs/native-professional-qualification-2026-12-26/HIGH_RESOLUTION_EXPORT_FINDING.md
?? docs/native-professional-qualification-2026-12-26/HOST_DEVICE_INVENTORY.md
?? docs/native-professional-qualification-2026-12-26/IMPORT_FORMAT_METADATA.md
?? docs/native-professional-qualification-2026-12-26/INDUSTRY_REFERENCE_CHECK.md
?? docs/native-professional-qualification-2026-12-26/INSPECTOR_AUDIO_VOLUME.md
?? docs/native-professional-qualification-2026-12-26/INSPECTOR_GEOMETRY_TIME.md
?? docs/native-professional-qualification-2026-12-26/INSPECTOR_TRANSFORM_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/IPC_AND_RECONCILIATION.md
?? docs/native-professional-qualification-2026-12-26/KEYED_SPLIT_FINDING.md
?? docs/native-professional-qualification-2026-12-26/KEYFRAME_PANEL_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/KEYFRAME_RECONCILIATION_FINDING.md
?? docs/native-professional-qualification-2026-12-26/LIVE_FRAME_MEMO_IDENTITY.md
?? docs/native-professional-qualification-2026-12-26/MASK_FALLBACK_FINDING.md
?? docs/native-professional-qualification-2026-12-26/MASK_SELECTION_TIME_FINDING.md
?? docs/native-professional-qualification-2026-12-26/MEDIA_RELINK_RECOVERY.md
?? docs/native-professional-qualification-2026-12-26/NATIVE_BATCH_REPRO.md
?? docs/native-professional-qualification-2026-12-26/PANEL_CONTROL_TRACES.md
?? docs/native-professional-qualification-2026-12-26/PANEL_QUALIFICATION.md
?? docs/native-professional-qualification-2026-12-26/PANEL_REACHABILITY.md
?? docs/native-professional-qualification-2026-12-26/PANEL_RUNTIME_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/PERFORMANCE_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/PINNED_MEDIA_INVENTORY.md
?? docs/native-professional-qualification-2026-12-26/PREVIEW_COMPOSITION_PARITY.md
?? docs/native-professional-qualification-2026-12-26/PREVIEW_WIRE_BOUNDARIES.md
?? docs/native-professional-qualification-2026-12-26/PROJECT_PANEL_ADD_FINDING.md
?? docs/native-professional-qualification-2026-12-26/README.md
?? docs/native-professional-qualification-2026-12-26/RENDER_AND_COLOR_CONTRACTS.md
?? docs/native-professional-qualification-2026-12-26/REQUIREMENT_REVIEW.md
?? docs/native-professional-qualification-2026-12-26/RESOURCE_ADMISSION_CALLERS.md
?? docs/native-professional-qualification-2026-12-26/RESOURCE_OVERLAP_MEASUREMENTS.md
?? docs/native-professional-qualification-2026-12-26/REVERSE_OVERWRITE_FINDING.md
?? docs/native-professional-qualification-2026-12-26/RUNTIME_OWNERSHIP.md
?? docs/native-professional-qualification-2026-12-26/RUN_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/SAVE_SWITCH_OWNERSHIP.md
?? docs/native-professional-qualification-2026-12-26/SCENE_RETIME_PARITY.md
?? docs/native-professional-qualification-2026-12-26/SCOPE_PANEL_PRESENTATION.md
?? docs/native-professional-qualification-2026-12-26/SCOPE_SAMPLING_FINDING.md
?? docs/native-professional-qualification-2026-12-26/SEQUENCE.md
?? docs/native-professional-qualification-2026-12-26/SOURCE_EDIT_FINDING.md
?? docs/native-professional-qualification-2026-12-26/SOURCE_MONITOR_OWNERSHIP.md
?? docs/native-professional-qualification-2026-12-26/SOURCE_RANGE_CLOCK_FINDING.md
?? docs/native-professional-qualification-2026-12-26/SOURCE_SHORTCUT_OWNERSHIP.md
?? docs/native-professional-qualification-2026-12-26/STAGE_OUTPUT_VERIFICATION.md
?? docs/native-professional-qualification-2026-12-26/TAURI_IPC_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/TIMELINE_DRAG_TRANSITION_FINDING.md
?? docs/native-professional-qualification-2026-12-26/TIMELINE_MARKER_DRAG_FINDING.md
?? docs/native-professional-qualification-2026-12-26/TIMELINE_TRIM_WINDOW_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/TIME_GRID_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/TIME_REMAP_FINDING.md
?? docs/native-professional-qualification-2026-12-26/TOOLBAR_SPLIT_ID_FINDING.md
?? docs/native-professional-qualification-2026-12-26/TRACK_HEADER_CONTROLS.md
?? docs/native-professional-qualification-2026-12-26/TRANSFORM_GEOMETRY.md
?? docs/native-professional-qualification-2026-12-26/TRANSITION_ROUNDTRIP.md
?? docs/native-professional-qualification-2026-12-26/VFR_EXPORT_FINDING.md
?? docs/native-professional-qualification-2026-12-26/VFR_IMPORT_FINDING.md
?? docs/native-professional-qualification-2026-12-26/WAVEFORM_RETIME_MAPPING.md
?? docs/native-professional-qualification-2026-12-26/WAVEFORM_SAMPLE_EVIDENCE.md
?? docs/native-professional-qualification-2026-12-26/WORKFLOW_TRACES.md
?? docs/native-professional-qualification-2026-12-26/WORKTREE_DELTA.md
?? docs/native-professional-qualification-2026-12-26/audio-lab-build-provenance.json
?? docs/native-professional-qualification-2026-12-26/audio-lab-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/audio-lab-panel-native.rs
?? docs/native-professional-qualification-2026-12-26/audit-cargo-graph.py
?? docs/native-professional-qualification-2026-12-26/audit-command-contracts.cjs
?? docs/native-professional-qualification-2026-12-26/audit-controls.cjs
?? docs/native-professional-qualification-2026-12-26/audit-ipc.cjs
?? docs/native-professional-qualification-2026-12-26/audit-keyboard.cjs
?? docs/native-professional-qualification-2026-12-26/audit-runtime-owners.py
?? docs/native-professional-qualification-2026-12-26/build-control-evidence-register.py
?? docs/native-professional-qualification-2026-12-26/build-panel-harness.cjs
?? docs/native-professional-qualification-2026-12-26/build-qualification-gaps.py
?? docs/native-professional-qualification-2026-12-26/cargo-dependency-graph.dot
?? docs/native-professional-qualification-2026-12-26/cargo-dependency-graph.json
?? docs/native-professional-qualification-2026-12-26/codec-output-profile-results.json
?? docs/native-professional-qualification-2026-12-26/command-call-coverage.json
?? docs/native-professional-qualification-2026-12-26/command-call-sites.jsonl
?? docs/native-professional-qualification-2026-12-26/command-contract-index.json
?? docs/native-professional-qualification-2026-12-26/command-control-candidates.json
?? docs/native-professional-qualification-2026-12-26/compare-audio-decoder-stages.py
?? docs/native-professional-qualification-2026-12-26/compare-hdr-transform-contracts.rs
?? docs/native-professional-qualification-2026-12-26/control-additional-counts.json
?? docs/native-professional-qualification-2026-12-26/control-additional-handlers.jsonl
?? docs/native-professional-qualification-2026-12-26/control-additional-reachability.jsonl
?? docs/native-professional-qualification-2026-12-26/control-additional-symbol-traces.jsonl
?? docs/native-professional-qualification-2026-12-26/control-command-candidates.jsonl
?? docs/native-professional-qualification-2026-12-26/control-component-props.jsonl
?? docs/native-professional-qualification-2026-12-26/control-evidence-register.jsonl
?? docs/native-professional-qualification-2026-12-26/control-evidence-summary.json
?? docs/native-professional-qualification-2026-12-26/control-import-traces.jsonl
?? docs/native-professional-qualification-2026-12-26/control-jsx-reachability.jsonl
?? docs/native-professional-qualification-2026-12-26/control-local-traces.json
?? docs/native-professional-qualification-2026-12-26/control-no-direct-handler.jsonl
?? docs/native-professional-qualification-2026-12-26/control-prop-caller-traces.jsonl
?? docs/native-professional-qualification-2026-12-26/control-source-index.json
?? docs/native-professional-qualification-2026-12-26/control-symbol-keyboard-traces.jsonl
?? docs/native-professional-qualification-2026-12-26/control-symbol-prop-traces.jsonl
?? docs/native-professional-qualification-2026-12-26/control-symbol-traces.jsonl
?? docs/native-professional-qualification-2026-12-26/dump-audio-decoder-stages.rs
?? docs/native-professional-qualification-2026-12-26/dump-canonical-frame.rs
?? docs/native-professional-qualification-2026-12-26/dump-gstreamer-canonical.rs
?? docs/native-professional-qualification-2026-12-26/effects-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/export-mov-under-mp4.json
?? docs/native-professional-qualification-2026-12-26/export-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/export-queue-harness.tsx
?? docs/native-professional-qualification-2026-12-26/fenced-ipc-audit.rs
?? docs/native-professional-qualification-2026-12-26/ffmpeg-capability-inventory.json
?? docs/native-professional-qualification-2026-12-26/inventory-additional-handlers.cjs
?? docs/native-professional-qualification-2026-12-26/inventory-command-calls.cjs
?? docs/native-professional-qualification-2026-12-26/inventory-ffmpeg-capabilities.py
?? docs/native-professional-qualification-2026-12-26/inventory-handlerless-controls.cjs
?? docs/native-professional-qualification-2026-12-26/inventory-pinned-media.py
?? docs/native-professional-qualification-2026-12-26/ipc-source-references.json
?? docs/native-professional-qualification-2026-12-26/join-control-contracts.py
?? docs/native-professional-qualification-2026-12-26/keyboard-registration-index.json
?? docs/native-professional-qualification-2026-12-26/keyframe-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/map-mounted-panel-candidates.cjs
?? docs/native-professional-qualification-2026-12-26/mask-overlay-adapter.tsx
?? docs/native-professional-qualification-2026-12-26/mask-overlay-harness.tsx
?? docs/native-professional-qualification-2026-12-26/modified-file-hashes.json
?? docs/native-professional-qualification-2026-12-26/panel-harness-entry.tsx
?? docs/native-professional-qualification-2026-12-26/panel-harness-facade-provider.tsx
?? docs/native-professional-qualification-2026-12-26/panel-harness-provider.tsx
?? docs/native-professional-qualification-2026-12-26/panel-jsx-graph.jsonl
?? docs/native-professional-qualification-2026-12-26/panel-native-bridge.rs
?? docs/native-professional-qualification-2026-12-26/pinned-media-inventory.json
?? docs/native-professional-qualification-2026-12-26/playback-build.jsonl
?? docs/native-professional-qualification-2026-12-26/project-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/register-depth-delivery.py
?? docs/native-professional-qualification-2026-12-26/register-source-shortcut.py
?? docs/native-professional-qualification-2026-12-26/relink-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/run-aac-priming-trace.ps1
?? docs/native-professional-qualification-2026-12-26/run-alpha-composition.ps1
?? docs/native-professional-qualification-2026-12-26/run-audio-lab-panel.py
?? docs/native-professional-qualification-2026-12-26/run-audio-waveform-evidence.ps1
?? docs/native-professional-qualification-2026-12-26/run-bounded-export-profile.py
?? docs/native-professional-qualification-2026-12-26/run-depth-delivery.ps1
?? docs/native-professional-qualification-2026-12-26/run-dissolve-export.ps1
?? docs/native-professional-qualification-2026-12-26/run-export-destination-probe.ps1
?? docs/native-professional-qualification-2026-12-26/run-export-profile-carry.ps1
?? docs/native-professional-qualification-2026-12-26/run-export-profile-ffmpeg.ps1
?? docs/native-professional-qualification-2026-12-26/run-isolated-tauri-ipc.py
?? docs/native-professional-qualification-2026-12-26/run-mask-overlay.cjs
?? docs/native-professional-qualification-2026-12-26/run-media-classification.ps1
?? docs/native-professional-qualification-2026-12-26/run-mixed-device-workload.ps1
?? docs/native-professional-qualification-2026-12-26/run-mixed-footage-export.ps1
?? docs/native-professional-qualification-2026-12-26/run-mounted-inspector-probe.py
?? docs/native-professional-qualification-2026-12-26/run-native-relink-roundtrip.py
?? docs/native-professional-qualification-2026-12-26/run-panel-harness.cjs
?? docs/native-professional-qualification-2026-12-26/run-panel-harness.ps1
?? docs/native-professional-qualification-2026-12-26/run-resource-overlap.ps1
?? docs/native-professional-qualification-2026-12-26/run-scope-panel.cjs
?? docs/native-professional-qualification-2026-12-26/run-timeline-drag-stage.py
?? docs/native-professional-qualification-2026-12-26/run-transition-roundtrip.ps1
?? docs/native-professional-qualification-2026-12-26/runtime-owner-sites.jsonl
?? docs/native-professional-qualification-2026-12-26/runtime-owner-summary.json
?? docs/native-professional-qualification-2026-12-26/save-switch-audit.rs
?? docs/native-professional-qualification-2026-12-26/scope-panel-adapter.tsx
?? docs/native-professional-qualification-2026-12-26/scope-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/source-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/stage-register.json
?? docs/native-professional-qualification-2026-12-26/sweep-codec-output-profiles.py
?? docs/native-professional-qualification-2026-12-26/sweep-footage-codecs.py
?? docs/native-professional-qualification-2026-12-26/sweep-still-precision.py
?? docs/native-professional-qualification-2026-12-26/sweep-video-sampling.py
?? docs/native-professional-qualification-2026-12-26/timeline-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/toolbar-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/trace-aac-priming.py
?? docs/native-professional-qualification-2026-12-26/trace-component-props.cjs
?? docs/native-professional-qualification-2026-12-26/trace-control-imports.cjs
?? docs/native-professional-qualification-2026-12-26/trace-control-symbols.cjs
?? docs/native-professional-qualification-2026-12-26/trace-controls.cjs
?? docs/native-professional-qualification-2026-12-26/trace-prop-callers.cjs
?? docs/native-professional-qualification-2026-12-26/trace-symphonia-packets.rs
?? docs/native-professional-qualification-2026-12-26/tracked-diff-stat.txt
?? docs/native-professional-qualification-2026-12-26/tracks-panel-harness.tsx
?? docs/native-professional-qualification-2026-12-26/transition-source-build.jsonl
?? docs/native-professional-qualification-2026-12-26/validate-stage-register.py
?? docs/native-professional-qualification-2026-12-26/verify-actual-time-remap.mjs
?? docs/native-professional-qualification-2026-12-26/verify-alpha-composition.py
?? docs/native-professional-qualification-2026-12-26/verify-alpha-composition.rs
?? docs/native-professional-qualification-2026-12-26/verify-alpha-export.py
?? docs/native-professional-qualification-2026-12-26/verify-alpha-export.rs
?? docs/native-professional-qualification-2026-12-26/verify-alpha-precision.py
?? docs/native-professional-qualification-2026-12-26/verify-alpha-precision.rs
?? docs/native-professional-qualification-2026-12-26/verify-audio-device-enumeration.rs
?? docs/native-professional-qualification-2026-12-26/verify-audio-lab-mix.rs
?? docs/native-professional-qualification-2026-12-26/verify-audio-lab-repoint.py
?? docs/native-professional-qualification-2026-12-26/verify-audio-lab-repoint.rs
?? docs/native-professional-qualification-2026-12-26/verify-bt709-matrix.py
?? docs/native-professional-qualification-2026-12-26/verify-codec-edit-delivery.py
?? docs/native-professional-qualification-2026-12-26/verify-codec-output-profiles.rs
?? docs/native-professional-qualification-2026-12-26/verify-depth-delivery.py
?? docs/native-professional-qualification-2026-12-26/verify-depth-delivery.rs
?? docs/native-professional-qualification-2026-12-26/verify-desktop-export-paths.py
?? docs/native-professional-qualification-2026-12-26/verify-dissolve-export.py
?? docs/native-professional-qualification-2026-12-26/verify-dissolve-export.rs
?? docs/native-professional-qualification-2026-12-26/verify-dnxhd-bitrate.py
?? docs/native-professional-qualification-2026-12-26/verify-edit-delivery.rs
?? docs/native-professional-qualification-2026-12-26/verify-edit-format-parity.py
?? docs/native-professional-qualification-2026-12-26/verify-edit-format-parity.rs
?? docs/native-professional-qualification-2026-12-26/verify-equal-count-batch.ts
?? docs/native-professional-qualification-2026-12-26/verify-export-capability-menu.rs
?? docs/native-professional-qualification-2026-12-26/verify-export-capability-menu.ts
?? docs/native-professional-qualification-2026-12-26/verify-export-decoder-geometry.py
?? docs/native-professional-qualification-2026-12-26/verify-export-decoder-geometry.rs
?? docs/native-professional-qualification-2026-12-26/verify-export-destination.rs
?? docs/native-professional-qualification-2026-12-26/verify-export-matrix.py
?? docs/native-professional-qualification-2026-12-26/verify-export-outputs.py
?? docs/native-professional-qualification-2026-12-26/verify-export-pcm-depth.py
?? docs/native-professional-qualification-2026-12-26/verify-export-precision.py
?? docs/native-professional-qualification-2026-12-26/verify-export-profile-carry.rs
?? docs/native-professional-qualification-2026-12-26/verify-export-queue-mounted.cjs
?? docs/native-professional-qualification-2026-12-26/verify-export-window.py
?? docs/native-professional-qualification-2026-12-26/verify-exr-extended.py
?? docs/native-professional-qualification-2026-12-26/verify-exr-extended.rs
?? docs/native-professional-qualification-2026-12-26/verify-extended-footage-delivery.py
?? docs/native-professional-qualification-2026-12-26/verify-extended-provider.rs
?? docs/native-professional-qualification-2026-12-26/verify-footage-edit-scene.rs
?? docs/native-professional-qualification-2026-12-26/verify-footage-precision.py
?? docs/native-professional-qualification-2026-12-26/verify-footage-precision.rs
?? docs/native-professional-qualification-2026-12-26/verify-fractional-export.rs
?? docs/native-professional-qualification-2026-12-26/verify-full-depth-working.rs
?? docs/native-professional-qualification-2026-12-26/verify-geometry-depth.py
?? docs/native-professional-qualification-2026-12-26/verify-geometry-origins.py
?? docs/native-professional-qualification-2026-12-26/verify-geometry-renderer.rs
?? docs/native-professional-qualification-2026-12-26/verify-gstreamer-cold-seek.py
?? docs/native-professional-qualification-2026-12-26/verify-gstreamer-depth-boundaries.py
?? docs/native-professional-qualification-2026-12-26/verify-gstreamer-precision.py
?? docs/native-professional-qualification-2026-12-26/verify-gstreamer-precision.rs
?? docs/native-professional-qualification-2026-12-26/verify-hdr-transfer.py
?? docs/native-professional-qualification-2026-12-26/verify-import-format-metadata.py
?? docs/native-professional-qualification-2026-12-26/verify-keyframe-reconciliation.mjs
?? docs/native-professional-qualification-2026-12-26/verify-mask-fallback.rs
?? docs/native-professional-qualification-2026-12-26/verify-mask-source-time.py
?? docs/native-professional-qualification-2026-12-26/verify-media-classification.py
?? docs/native-professional-qualification-2026-12-26/verify-media-classification.rs
?? docs/native-professional-qualification-2026-12-26/verify-media-relink-retry.ts
?? docs/native-professional-qualification-2026-12-26/verify-mixed-device-workload.py
?? docs/native-professional-qualification-2026-12-26/verify-mixed-device-workload.rs
?? docs/native-professional-qualification-2026-12-26/verify-mixed-footage-export.py
?? docs/native-professional-qualification-2026-12-26/verify-mixed-footage-export.rs
?? docs/native-professional-qualification-2026-12-26/verify-mounted-export-wire.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-admission.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-animated-split.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-audio-split.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-batch-ownership.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-keyed-split.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-overwrite.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-relink-noop.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-time-grid.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-time-remap.rs
?? docs/native-professional-qualification-2026-12-26/verify-native-waveform.rs
?? docs/native-professional-qualification-2026-12-26/verify-overwrite-reverse.mjs
?? docs/native-professional-qualification-2026-12-26/verify-preview-admission.mjs
?? docs/native-professional-qualification-2026-12-26/verify-preview-wire.mjs
?? docs/native-professional-qualification-2026-12-26/verify-preview-wire.rs
?? docs/native-professional-qualification-2026-12-26/verify-prores-range.py
?? docs/native-professional-qualification-2026-12-26/verify-prores-raw-profile.py
?? docs/native-professional-qualification-2026-12-26/verify-prores-raw-profile.rs
?? docs/native-professional-qualification-2026-12-26/verify-ramp-export.py
?? docs/native-professional-qualification-2026-12-26/verify-ramp-export.rs
?? docs/native-professional-qualification-2026-12-26/verify-resource-overlap.py
?? docs/native-professional-qualification-2026-12-26/verify-resource-overlap.rs
?? docs/native-professional-qualification-2026-12-26/verify-scene-retime-parity.rs
?? docs/native-professional-qualification-2026-12-26/verify-scope-sampling.mjs
?? docs/native-professional-qualification-2026-12-26/verify-sequence-cleanup.py
?? docs/native-professional-qualification-2026-12-26/verify-source-replay.mjs
?? docs/native-professional-qualification-2026-12-26/verify-text-boundaries.py
?? docs/native-professional-qualification-2026-12-26/verify-time-remap.cjs
?? docs/native-professional-qualification-2026-12-26/verify-timeline-drag-scene.rs
?? docs/native-professional-qualification-2026-12-26/verify-track-audio-export.py
?? docs/native-professional-qualification-2026-12-26/verify-track-audio-export.rs
?? docs/native-professional-qualification-2026-12-26/verify-track-lock.rs
?? docs/native-professional-qualification-2026-12-26/verify-track-mix.rs
?? docs/native-professional-qualification-2026-12-26/verify-transform-geometry.rs
?? docs/native-professional-qualification-2026-12-26/verify-transition-roundtrip.rs
?? docs/native-professional-qualification-2026-12-26/verify-vfr-export.py
?? docs/native-professional-qualification-2026-12-26/verify-vfr-frames.py
?? docs/native-professional-qualification-2026-12-26/verify-vfr-import.py
?? docs/native-professional-qualification-2026-12-26/verify-waveform-retime.mjs
?? docs/native-professional-qualification-2026-12-26/verify-working-precision.rs
?? docs/native-professional-qualification-2026-12-26/worktree-status.txt
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/12_CINEMATIC_PRODUCTION/OFS-20261223-AUDIO-MIX-10S-01-mix.wav
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/12_CINEMATIC_PRODUCTION/OFS-20261223-AUDIO-MIX-60S-02-mix.wav
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/audio_48k_stereo_10s.wav
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_1080p60_shortgop_5s.mp4
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_720p30_300s.mp4
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_720p30_intra_5s.mp4
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/fixture_720p30_longgop_10s.mp4
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/ramp10_ffv1.mkv
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/ramp10_hevc.mkv
?? docs/performance-investigation/OCTAVIUS_FULL_STRESS_TEST/media-fixtures/ramp8_ffv1.mkv
?? docs/text-subtitle-workstream/TXT-050_VISUAL_QUALITY_REPORT.md
?? docs/text-subtitle-workstream/TXT-060_PROGRAM_MONITOR_QUALITY.md
?? docs/text-subtitle-workstream/evidence/fonts/Poppins-BlackItalic.ttf
?? docs/text-subtitle-workstream/evidence/fonts/Poppins-BoldItalic.ttf
?? docs/text-subtitle-workstream/evidence/fonts/Poppins-ExtraBoldItalic.ttf
?? docs/text-subtitle-workstream/evidence/fonts/Poppins-Regular.ttf
?? docs/text-subtitle-workstream/evidence/frames/box-after-preset.png
?? docs/text-subtitle-workstream/evidence/frames/box-stale.png
?? docs/text-subtitle-workstream/evidence/frames/effect-outline-shadow.png
?? docs/text-subtitle-workstream/evidence/frames/face-exact-700-italic.png
?? docs/text-subtitle-workstream/evidence/frames/face-exact-800-italic.png
?? docs/text-subtitle-workstream/evidence/frames/face-exact-900-italic.png
?? docs/text-subtitle-workstream/evidence/frames/face-missing-900-italic.png
?? docs/text-subtitle-workstream/evidence/monitor-backing/native-monitor-texture-1280x720.png
?? docs/text-subtitle-workstream/evidence/monitor-backing/old-css-upscaled-presentation-1280x720.png
?? docs/text-subtitle-workstream/evidence/monitor-backing/old-layout-backed-canvas-640x360.png
?? docs/text-subtitle-workstream/evidence/monitor-backing/old-vs-native-crop-100pct.png
?? docs/text-subtitle-workstream/monitor_backing_compare.py
?? packaging/output.msi
?? power-word-detection-main.zip
?? rust/engine/crates/octavius-playback/src/audio_session_probe.rs
?? rust/export/crates/evaluation/examples/text_quality_frames.rs
?? rust/export/test_output.txt
```
