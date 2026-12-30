# Edit-batch ownership — focused final qualification

## Decision

**Hold B1–B5. No implementation is authorized.** Preserve the [correction baseline](EDIT_BATCH_OWNERSHIP_CORRECTION_SPEC.md), [implementation plan](EDIT_BATCH_OWNERSHIP_IMPLEMENTATION_PLAN.md) and [reproduction](NATIVE_BATCH_REPRO.md). This revision supersedes their proposed cutover gates. It does not change production code, tests, configuration, caption/text work or Save-owned files.

The native failure is established by the existing reproduction. The Store's stack has no independent owner identity. One IPC lock covers one call. An unrelated close can consume a different checkpoint. A completed fenced batch is atomic under one lock, but is insufficient for continuous preview or an asynchronous task spanning multiple calls.

| Change | Classification | Decision |
| --- | --- | --- |
| B1 native admission and endpoint removal | Requires additional source audit and runtime qualification; blocked by Save and caller migration | Hold. The earlier guards miss direct import, drop and provenance writes. Remove endpoints only after all callers migrate. |
| B2 Auto Cut | Requires runtime qualification | Replace the earlier lifetime-only patch with analysis ownership, revalidation and failure handling. Candidate below. |
| B3 linked trim | Requires runtime qualification and unresolved task policy | Verify every companion against canonical native state. The earlier primary-only check is inadequate. |
| B4 descriptor ambiguity | Ready for implementation after authorization as a defensive measure only | Does not solve dependent IDs or replay ownership. |
| B5/B6 browser and clipping import | Requires runtime qualification | B5 guards are incomplete. B6 specifies browser rollback, including notification and file ownership. |
| Effect, keyframe and mask gestures | Requires runtime qualification and unresolved preview API decision | Preserve live native preview until measured. |
| Agent task ownership | Requires unresolved product/API decision | Preserve read-after-write, cancellation and undo requirements before choosing a migration. |
| Batch ID references and receipt base | Requires unresolved API decision | Prove deterministic IDs or add explicit command-indexed results to the existing batch contract. |
| Save, recovery and project replacement | Blocked by another owner's work | Independent Save evidence is required before cutover. |

## Native mutation inventory and admission

Paths below are relative to apps/desktop/src-tauri/src unless stated otherwise. The appendix lists direct Store access and the command roots found by a source walk. This inventory covers the inspected checkout's Rust syntax and explicit call paths. It does not prove dynamic dispatch, macro expansion, platform-specific builds or runtime reachability. Re-run after the Save change and before cutover.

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

### Direct mutation and bypass findings

* commands/media.rs:487–492 calls commit_import_as; media_ops.rs:161–183 calls commit_import and update_media_asset_name. The latter writes project.media_assets directly after dispatch. commands/media.rs:1273–1290 and commands/audio_lab.rs:395 onward directly set asset.probe after asynchronous work. An open-batch guard at dispatch_content cannot protect these writes.
* commands/browser_cmd/research_acquisition.rs:755–765 calls the import helper; its callers include asynchronous network and download operations. commands/media.rs:651 and 695–704 show a project-ID capture and later registration on one branch; other paths must carry the same ownership. An ID alone cannot distinguish replacement with the same project.
* commands/media.rs:1317–1319 and clipping/browser import call commit_external_drop. The native helper at timeline_ops/drop.rs:459–542 opens a batch, dispatches nested edits and writes sequence duration directly. Its exclusive lock permits nesting. Caller admission must precede it.
* commands/project.rs:23,239,315 and commands/vcs.rs:62 call replace_project directly. replace_project_lifecycle exists and refuses an open batch, but these paths currently bypass it. Project and VCS ownership remain protected.
* commands/dispatch.rs:558–560 is the shared dispatch_content boundary. The 11 wrappers above all use it. Direct command dispatch at 244–246 and fenced IPC at 858–860 and 967–972 are separate boundaries.
* state/core.rs:54 exposes pub store: Mutex<Store>. No type-level restriction prevents new bypasses. A future encapsulation change requires an explicit compatibility audit of internal readers and writers. Until then use a source inventory and targeted tests as a cutover gate.

### Transport policy

The proposed B1 rejects all single fenced and ordinary dispatch during a residual batch. This can reject playhead, playing and rate changes. Direct clock writes bypass that guard. Do not ship that behavior unqualified. First migrate all cross-IPC batches and prove no synchronous helper releases the lock with a batch open. Then test the residual case with playback running, seek, pause, rate, selection, undo and redo. Capture clock, audio device position, Store UI time and preview frame at the same time. If transport must remain writable during a residual batch, specify how rollback preserves current transport state and test it; simply exempting command classes can rewind it. Hold B1 until that policy is proven.

## Auto Cut qualification

The analysis in auto-cut-silence-panel.tsx runAnalysis is asynchronous. Its clip is memoized by clipId. handleApply auditions with 120 ms waits before planning. A clip can change during analysis or audition, even when its ID remains the same. The old B2 only closes the local batch before awaiting native completion.

The candidate B2Q below captures an analysis owner and clip signature at analysis start. It rejects a changed clip, project generation or panel target after awaits. It also rejects timeline changes during audition, including linked clips and ripple targets. Planning and local grouping run synchronously after the final check. The complete clip/track signature is deliberately conservative. A later optimization can use a validated dependency set. This candidate still depends on the router carrying the originating native fence through its mailbox. The current batch router uses its confirmed fence at execution time. A native replacement with an unchanged frontend generation must also be rejected.

One additional existing risk needs qualification before B2Q. planAutoCutSilence constructs replacement clips from a ClipSlice and does not copy every Clip field. The primary slice in the current caller and B2Q omits assetId, transform, effects and keyframe references, while the planner supplies defaults for some of them. It also constructs new IDs and links. Verify source media identity, transforms, effects, keyframes, metadata, linked membership and source ranges on actual output. If these are lost, preserve the required fields and remap dependent entities through the qualified ID contract. Do not interpret B2Q as proving content preservation.

For native failure, request guarded canonical reconciliation for the originating generation and leave the panel open with an error. Do not restore a whole local project after an await. If a synchronous local dispatch throws, cancel only its synchronous group. The web path requires separate verification of local no-op and history behavior. A frontend generation alone cannot prove ownership if native replacement bypasses the frontend switch path. B2Q and B3Q must be gated on the lifecycle correction correlating the hydrated frontend generation with the native epoch, including same-ID reload. Otherwise a preflight envelope could belong to a replacement project with identical clip fields. The current facade returns null for both off-shell and certain native failures, so native success must be explicit.

## Linked trim qualification

The absolute TRIM_CLIP reducer sets display and sets trim only when supplied. The companion commands in B3 omit trim, so the expected source range is each companion's original trim. Capture all expected IDs, linkGroupId, display and trim before dispatch. Verify the primary and every companion, and the complete linked membership when syncLinked is enabled. A changed or missing companion is a failed postcondition.

The optimistic engineStore is insufficient evidence of native success. After a committed native batch, obtain octavius_project_envelope through getProjectEnvelope and compare the canonical clips. Bind the submission to the originating epoch and fence and validate the returned receipt. If another edit changes the revision before the read, report an unverified result and reconcile. A false or null native result is not success. For web, inspect local state after the synchronous group. The task envelope currently opens a legacy native batch, so this fenced tool remains blocked until task ownership is resolved. The earlier B3 is withdrawn.

## Preview qualification

For each effect slider, keyframe drag and mask edit, record the owner, project epoch, target, base revision and input value. Compare local draft, native evaluated parameters, actual render parameters, Program Monitor output, final native state, then undo/redo. Use the same media, timestamp, dimensions, colour space, scale, backend and rendering settings. Capture image differences and audio samples for volume/effect keyframes at the same clip-local time. Include pointer-up, Escape, pointer cancel, unmount, wheel, keyboard, overlap and project switch.

The existing ProjectionTransaction tracks local identity and generation; commitProjectionBatch submits a completed list. It does not deliver incremental native preview. Option one is deferred commit only if the actual rendered and audio outputs match during interaction. Option two is a narrowly scoped owner-aware preview on the existing Store/render path, with per-target conflict rules, epoch validation, cancellation and no durable history until commit. This requires an API decision and cache invalidation qualification. No replacement API signature is approved.

## Task and ID decisions

Agent task begin/end currently spans awaited tools and uses a global flag. A per-tool fenced commit preserves read-after-write but changes task-wide undo and abort. A deferred task draft requires tools to read that draft and must accurately report pending versus committed results. An owner-aware incremental approach requires conflict-aware undo that preserves unrelated user edits. Choose the product contract before removing the task envelope. Test a paused task, a user edit, then task abort and project replacement.

The native split reducer validates temporary IDs but generates piece IDs. The TypeScript reducer can use temporary IDs for the selected clip. Batch receipts currently return no mappings. B4 rejects ambiguous descriptor matches and remains a temporary defense. Choose proven shared deterministic IDs or a command-indexed result-reference contract inside the existing locked batch. Include linked split pieces, paste and source edits, missing references, duplicate IDs, wrong kinds, failure rollback and idempotent replay. Preserve the exact base and payload in transaction identity. Unknown receipt lookup cannot establish non-execution.

## Save dependency

The inspected save_project_to_path_async in commands/project.rs captures project and revision under the lock, writes a clone in spawn_blocking, then updates current_project_path, clears recovery_first_dirty and calls mark_clean on the current recovery session. The source does not by itself establish that those writes belong to the same epoch or that no newer edit exists. RecoverySession::mark_clean clears dirty_since and can remove the recovery snapshot. The Save owner must independently prove the following before B1.

| Controlled sequence | Required evidence |
| --- | --- |
| Save A at revision R; edit to R+1 before write completes | The file contains R; the current project stays dirty and its newer recovery state survives. |
| Save A; switch to B before completion | A's completion cannot change B's path, dirty state, recovery session or VCS state. |
| Two saves to the same path complete out of order | An older write cannot replace a newer durable file or clean its metadata. Qualify write ordering as well as completion checks. |
| Save during a live gesture | Define committed snapshot versus working state. Reject or save the committed snapshot consistently; prove revision identifies the saved content. |
| Recovery snapshot and save overlap | Recovery metadata and snapshot deletion remain owned by the correct project and revision. Crash/reopen recovers the intended state. |
| Load, hydrate, new and VCS replacement | Verify epoch and path ownership, including failure after replacement and same-ID reload. |

Plain file save and VCS saved_revision have distinct semantics in the source. Keep them distinct. Save owner must supply the completed diff, controlled interleaving results and independent review. No Save-owned files were edited here.

## Import rollback and filesystem ownership

B6 is a candidate against the original browser source, superseding the browser portion of B5. It keeps the Store lock across the synchronous batch, hashes before begin, cancels on import error or unsuccessful drop, and publishes the rollback's revision. cancel_batch(true) restores the project and advances revision and audio revision under the existing contract. It does not promise an unchanged fence. No undo entry should be added for the failed outer batch.

The import helper probes and hashes an existing path, then dispatches the asset. It does not own the input file. Do not delete user files, shared content-addressed assets or pre-existing downloads on rollback. The download/staging owner must track any newly created unreferenced temporary files and clean them up only after checking ownership. Test failure before begin, after asset registration, and after nested drop failure. Check project, history, revision, audio revision, notifications and file retention. Verify clipping import's existing cancel path with the same tests.

## Candidate diffs

These are proposals only. Applicability was checked against the current checkout. Compilation and runtime behavior remain unverified.

### F1 — Carry an originating fence through batch submission

Requires API review. This extends the existing router and facade. It rejects filtered required commands before optimistic application and carries the original fence into the mailbox. The receipt callback is available for full postcondition checks. Existing callers retain their current behavior. Use only after task ownership and project lifecycle are qualified. The native fence is checked under the Store lock.

```diff
--- a/apps/editor-ui/src/features/editor/bridge/native-content-driver.ts
+++ b/apps/editor-ui/src/features/editor/bridge/native-content-driver.ts
@@ -221,6 +221,7 @@
 	 */
 	batchCommands?(commands: readonly EditorCommand[], options?: {
 		transactionId: string;
+		expectedFence?: RevisionFence;
 		onReceipt?: (receipt: TransactionReceipt) => void;
 	}): Promise<boolean | null>;
 	batchBegin(): Promise<null>;
@@ -594,13 +595,15 @@
 		// invoke("<command>"), and routing through a helper would blind it.
 		batchCommands: (commands, options) => {
 			if (isProjectSwitchInProgress()) return Promise.resolve(null);
+			const requestedFence = options?.expectedFence ? { ...options.expectedFence } : undefined;
 			const routable = commands
 				.filter((command) => !isNativeUiOnly(command) && !isBlockedDuringPreview(command.type))
 				.map(snapshotCommand);
+			if (requestedFence && routable.length !== commands.length) return Promise.resolve(false);
 			if (routable.length === 0) return Promise.resolve(null);
 			return mailbox.enqueue(
 				async () => {
-					if (!confirmedFence) {
+					if (!requestedFence && !confirmedFence) {
 						const envPending = invokeNative<ProjectEnvelope>("octavius_project_envelope");
 						if (!envPending) return null;
 						const env = await envPending;
@@ -610,7 +613,7 @@
 					const transactionId = options?.transactionId ?? crypto.randomUUID();
 					try {
 						const pending = invokeNative<FencedDispatchResponse>("octavius_dispatch_batch_fenced", {
-							transactionId, expectedFence: confirmedFence, commands: routable,
+							transactionId, expectedFence: requestedFence ?? confirmedFence, commands: routable,
 						});
 						if (pending === null) return null;
 						const result = await pending;
--- a/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts
+++ b/apps/editor-ui/src/features/editor/bridge/dispatch-facade.ts
@@ -52,6 +52,8 @@
 import {
 	nativeContentRouter,
 	type NativeContentRouter,
+	type RevisionFence,
+	type TransactionReceipt,
 } from "./native-content-driver";
 import type { EditorCommand } from "../engine/engine-core";
 import { engineStore } from "../engine/engine-core";
@@ -65,6 +67,9 @@
 
 /** Extra knobs per dispatch; all optional. */
 export interface FacadeDispatchOpts {
+	/** Originating native fence for a required, complete batch. */
+	expectedFence?: RevisionFence;
+	onNativeReceipt?: (receipt: TransactionReceipt) => void;
 	skipHistory?: boolean;
 	/** Receives native-leg failures. Defaults to console.error (never silent). */
 	onNativeError?: (error: unknown) => void;
@@ -444,7 +449,11 @@
 		if (isProjectSwitchInProgress()) return Promise.resolve(false);
 
 		const localSkipHistory = deps.isAuthority() ? true : (opts?.skipHistory ?? false);
+		if (opts?.expectedFence && (!deps.isShell() || !deps.router.batchCommands)) return Promise.resolve(false);
 		const frozenCommands = commands.map(snapshotCommand);
+		if (opts?.expectedFence && frozenCommands.some((command) =>
+			!isNativelyRoutable(command) || isBlockedDuringPreview(command.type)
+		)) return Promise.resolve(false);
 		for (const command of frozenCommands) {
 			dispatchLocal(command, { skipHistory: localSkipHistory });
 		}
@@ -479,7 +488,11 @@
 
 	if (router.batchCommands) {
 		try {
-			const applied = await router.batchCommands(commands);
+			const applied = await router.batchCommands(commands, opts?.expectedFence ? {
+				transactionId: crypto.randomUUID(),
+				expectedFence: opts.expectedFence,
+				onReceipt: opts.onNativeReceipt,
+			} : undefined);
 			if (applied !== true) {
 				deps.reconcileDecline?.(commands[0]?.type ?? "command", generation);
 			}
```

### B6 — Browser import rollback

Supersedes the browser part of B5. Combine with the clipping guard from B5 only. The existing cancel contract advances the revision; publication happens before propagating an import error. Drop failure remains a successful IPC response with success=false. The input file is never deleted by this function. Ownership of asynchronous staging still requires a separate check.

```diff
--- a/apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs
+++ b/apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs
@@ -814,50 +814,54 @@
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
-        let imported = match import_media_file_with_provenance(&mut store, &path, Some(provenance))
-        {
-            Ok(value) => value,
-            Err(error) => {
-                store.end_batch();
-                return Err(format!("{error:#}"));
-            }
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
+        let outcome = (|| -> Result<_, String> {
+            let imported = import_media_file_with_provenance(&mut store, &path, Some(provenance))
+                .map_err(|error| format!("{error:#}"))?;
+            let intent = DropIntent {
+                asset_id: imported.id,
+                name: imported.name,
+                file_type: imported.kind,
+                src: imported.path,
+                duration_ms: imported.duration_ms.unwrap_or(0.0),
+                source_in_ms: None,
+                source_out_ms: None,
+                width: imported.width.unwrap_or_default() as f64,
+                height: imported.height.unwrap_or_default() as f64,
+                fps: 0.0,
+                drop_time_ms,
+                target_track_id,
+                color: None,
+            };
+            Ok(octavius_app::timeline_ops::commit_external_drop(&mut store, &intent))
+        })();
+        if matches!(&outcome, Ok(drop) if drop.success) {
+            store.end_batch();
+        } else {
+            store.cancel_batch(true);
+        }
         let (after, changed, audio_revision) = revision_and_changed(&store);
         (outcome, before, after, changed, audio_revision)
     };
-    if outcome.success {
+    if matches!(&outcome, Ok(drop) if drop.success) {
         state.invalidate_render_caches();
     }
     if after != before {
         emit_project_changed(&app, after, changed, audio_revision);
     }
+    let outcome = outcome?;
     let project = {
         let store = state.store.lock();
         serde_json::to_value(&store.project).map_err(|error| error.to_string())?
```

### B2Q — Auto Cut ownership and revalidation

Candidate for review with F1. Analysis captures the original native fence and target. Audition never keeps a local batch open. A changed timeline is rejected before planning. Failed native submission requests guarded reconciliation. A project switch must cancel queued work through F1 and the existing switch barrier. Runtime qualification remains required.

```diff
--- a/apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx
+++ b/apps/editor-ui/src/features/editor/timeline/auto-cut-silence-panel.tsx
@@ -20,11 +20,16 @@
 } from "@/components/ui/dialog";
 import { Label } from "@/components/ui/label";
 import { AlertCircle, Scissors } from "lucide-react";
-import { useCallback, useEffect, useMemo, useState } from "react";
+import { useCallback, useEffect, useMemo, useRef, useState } from "react";
 import { measureClipSpeechWindows } from "../engine/silence-native";
 import { seekToTimeMs } from "../player/native-seek";
 import { engineStore } from "../engine/engine-core";
-import { applyAutoCutSilence, formatTime } from "../engine/silence-apply";
+import { planAutoCutSilence, formatTime } from "../engine/silence-apply";
+import { dispatchEditorCommands } from "../bridge/dispatch-facade";
+import { isNativeShell } from "../bridge/native-event-bridge";
+import { nativeContentRouter, type RevisionFence } from "../bridge/native-content-driver";
+import { nativeProjectionTransactions } from "../bridge/native-projection-transactions";
+import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "../bridge/project-switch";
 import {
 	MODE_CONFIGS,
 	analyzeClipSpeechIslands,
@@ -40,6 +45,28 @@
 import FadeCurve from "./fade-curve";
 import InteractiveWaveform from "./interactive-waveform";
 
+interface AnalysisOwner {
+  clipId: string;
+  generation: number;
+  clipSignature: string;
+  fence: RevisionFence | null;
+}
+
+function matchesAnalysisClip(raw: unknown, local: ReturnType<typeof engineStore.getState>["clips"][string]): boolean {
+  if (!raw || typeof raw !== "object") return false;
+  const c = raw as typeof local;
+  return c.id === local.id && c.trackId === local.trackId &&
+    c.assetId === local.assetId && c.linkGroupId === local.linkGroupId &&
+    c.display?.from === local.display.from && c.display?.to === local.display.to &&
+    c.trim?.from === local.trim.from && c.trim?.to === local.trim.to &&
+    JSON.stringify(c.details) === JSON.stringify(local.details);
+}
+
+function timelineSignature() {
+  const s = engineStore.getState();
+  return JSON.stringify([s.id, s.clips, s.tracks, s.transitions, s.keyframesByClip]);
+}
+
 interface AutoCutSilencePanelProps {
 	clipId: string;
 	onClose: () => void;
@@ -53,6 +80,16 @@
 	clipId,
 	onClose,
 }: AutoCutSilencePanelProps) {
+  const analysisOwner = useRef<AnalysisOwner | null>(null);
+  const panelClipId = useRef(clipId);
+  panelClipId.current = clipId;
+  const isCurrentPanel = useCallback((owner: AnalysisOwner) =>
+    analysisOwner.current === owner && panelClipId.current === owner.clipId &&
+    !isProjectSwitchInProgress() && getProjectSwitchGeneration() === owner.generation, []);
+  const isCurrentAnalysis = useCallback((owner: AnalysisOwner) =>
+    isCurrentPanel(owner) &&
+    JSON.stringify(engineStore.getState().clips[owner.clipId]) === owner.clipSignature,
+  [isCurrentPanel]);
 	// â”€â”€ Threshold slider (dB) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 	const [thresholdDb, setThresholdDb] = useState(-38);
 
@@ -88,6 +125,17 @@
 
 	// --- Native measurement + analysis (no browser decode) ---
 	const runAnalysis = useCallback(async () => {
+    if (!clip || isProjectSwitchInProgress()) return;
+    const owner: AnalysisOwner = {
+      clipId, generation: getProjectSwitchGeneration(),
+      clipSignature: JSON.stringify(clip), fence: null,
+    };
+    analysisOwner.current = owner;
+    if (!isCurrentAnalysis(owner)) {
+      setError("The clip changed. Reopen Auto Cut and analyze it again.");
+      setIsAnalyzing(false);
+      return;
+    }
 		setIsAnalyzing(true);
 		setError(null);
 		setProgress(0);
@@ -102,6 +150,17 @@
 		setFadeOutMs(0);
 
 		try {
+    if (isNativeShell()) {
+      const envelope = await nativeContentRouter.getProjectEnvelope?.();
+      const clips = envelope?.project.clips as Record<string, unknown> | undefined;
+      if (!isCurrentAnalysis(owner) || !envelope ||
+          envelope.project.id !== engineStore.getState().id ||
+          !matchesAnalysisClip(clips?.[clipId], clip)) {
+        if (isCurrentPanel(owner)) setError("The native clip changed. Analyze it again.");
+        return;
+      }
+      owner.fence = { ...envelope.fence };
+    }
 			const measured = await measureClipSpeechWindows(
 				{
 					assetId: clip?.assetId,
@@ -109,6 +168,7 @@
 				},
 				clipDurationMs || 0,
 			);
+			if (!isCurrentAnalysis(owner)) return;
 			setPeaks(measured.peaks);
 			setProgress(60);
 			setStatusText("Detecting speech islands...");
@@ -122,6 +182,7 @@
 				},
 			);
 
+			if (!isCurrentAnalysis(owner)) return;
 			setResult(analysisResult);
 			setPreviewRegions(
 				buildPreviewRegions(
@@ -131,11 +192,12 @@
 				),
 			);
 		} catch (err) {
-			setError(err instanceof Error ? err.message : "Analysis failed.");
+			if (isCurrentPanel(owner)) setError(err instanceof Error ? err.message : "Analysis failed.");
 		} finally {
-			setIsAnalyzing(false);
+			if (analysisOwner.current === owner) setIsAnalyzing(false);
 		}
 	}, [
+    clip, isCurrentAnalysis, isCurrentPanel,
 		clipId,
 		clip?.assetId,
 		clip?.details,
@@ -148,7 +210,8 @@
 		// A re-show of the panel for the SAME clip should not re-measure; a
 		// DIFFERENT clip must never inherit this panel's analysis (the cut
 		// plan would be applied to the wrong audio).
-		runAnalysis();
+		void runAnalysis();
+    return () => { analysisOwner.current = null; };
 		// eslint-disable-next-line react-hooks/exhaustive-deps
 	}, [clipId]);
 
@@ -249,47 +312,62 @@
 	}, []);
 
 	// â”€â”€ Apply cuts â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
-	const handleApply = useCallback(async () => {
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
+  const handleApply = useCallback(async () => {
+    const owner = analysisOwner.current;
+    if (!clip || !result || !owner || !isCurrentAnalysis(owner)) {
+      setError("The clip changed. Analyze it again before applying.");
+      return;
+    }
+    const signature = timelineSignature();
+    const removeRegions = cutPlan.regions
+      .filter((r) => r.action === "remove" && !r.excluded)
+      .sort((a, b) => a.startMs - b.startMs);
+    try {
+      for (const region of removeRegions) {
+        if (!isCurrentAnalysis(owner)) return;
+        seekToTimeMs((cmd) => { engineStore.dispatch(cmd); }, region.startMs);
+        await new Promise((r) => setTimeout(r, 120));
+      }
+      if (!isCurrentPanel(owner)) return;
+      if (!isCurrentAnalysis(owner) || timelineSignature() !== signature) {
+        setError("The timeline changed. Analyze it again before applying.");
+        return;
+      }
+      const live = engineStore.getState().clips[owner.clipId];
+      if (!live || (isNativeShell() && !owner.fence)) return;
+      const commands = planAutoCutSilence({
+        id: live.id, display: live.display, trim: live.trim, trackId: live.trackId,
+        name: live.name || "", type: live.type,
+        details: live.details as Record<string, unknown>, linkGroupId: live.linkGroupId,
+      }, cutPlan, engineStore.getState() as unknown as Parameters<typeof planAutoCutSilence>[2]);
+      if (!commands.length) {
+        setError("The cut plan contains no changes.");
+        return;
+      }
+      const before = engineStore.captureForBatch();
+      let pending: Promise<boolean | null>;
+      engineStore.beginBatch();
+      try {
+        pending = dispatchEditorCommands(commands, owner.fence ? { expectedFence: owner.fence } : undefined);
+      } catch (error) {
+        engineStore.cancelBatch(before);
+        throw error;
+      }
+      engineStore.endBatch("Auto Cut Silence");
+      const applied = await pending;
+      if (!isCurrentPanel(owner)) return;
+      if (applied === false || (isNativeShell() && applied !== true)) {
+        if (isNativeShell()) nativeProjectionTransactions.request(owner.generation);
+        setError("The cut was not confirmed. Review the current timeline before retrying.");
+        return;
+      }
+      onClose();
+    } catch (error) {
+      if (!isCurrentPanel(owner)) return;
+      if (isNativeShell()) nativeProjectionTransactions.request(owner.generation);
+      setError(error instanceof Error ? error.message : "Auto Cut failed.");
+    }
+  }, [clip, result, cutPlan, onClose, isCurrentAnalysis, isCurrentPanel]);
 
 	// â”€â”€ Error states â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
 	if (!clip) {
```

### B3Q — Verify the complete linked trim

Candidate requires F1 and the task lifecycle decision. Capture the full expected group before the optimistic dispatch. The native receipt and a matching canonical envelope establish the verified result. A later revision or missing receipt is unverified, even if the local UI looks correct. The original source trim is retained when the absolute trim command omits it. A committed but unverified result must be reconciled without automatic replay.

```diff
--- a/apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts
+++ b/apps/editor-ui/src/features/editor/ai/tools/timeline-tools.ts
@@ -1,13 +1,43 @@
 import { tool, zodSchema } from "ai";
 import { z } from "zod";
 import { engineStore, trimClip, splitClip, moveClip, deleteClip, deleteClips } from "@/features/editor/engine";
-import { getLinkedClipIds } from "@/features/editor/engine/engine-core";
+import { getLinkedClipIds, type Clip } from "@/features/editor/engine/engine-core";
 import { cloneClip } from "@/features/editor/engine/commands";
 import { addFileToTimeline, addVideoWithAudioExtraction } from "@/store/upload-store";
 import { resolveClipStrict, resolveMediaStrict, resolutionError } from "./resolve";
 import { resolveClipSet } from "./semantic-resolve";
 import { requiresApproval } from "./approval-policy";
-import { dispatchEditorCommand } from "@/features/editor/bridge/dispatch-facade";
+import { dispatchEditorCommand, dispatchEditorCommands } from "@/features/editor/bridge/dispatch-facade";
+import { isNativeShell } from "@/features/editor/bridge/native-event-bridge";
+import { nativeContentRouter, type TransactionReceipt } from "@/features/editor/bridge/native-content-driver";
+import { nativeProjectionTransactions } from "@/features/editor/bridge/native-projection-transactions";
+import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "@/features/editor/bridge/project-switch";
+
+type TrimPostcondition = {
+  display: { from: number; to: number };
+  trim: { from: number; to: number };
+  linkGroupId: string | null;
+};
+
+function verifyTrimGroup(
+  clips: Record<string, Clip> | undefined,
+  expected: ReadonlyMap<string, TrimPostcondition>,
+  primaryId: string,
+  linkedIds: readonly string[] | null,
+): boolean {
+  if (!clips || !clips[primaryId]) return false;
+  for (const [id, target] of expected) {
+    const c = clips[id];
+    if (!c || c.id !== id || (c.linkGroupId ?? null) !== target.linkGroupId ||
+        c.display?.from !== target.display.from || c.display?.to !== target.display.to ||
+        c.trim?.from !== target.trim.from || c.trim?.to !== target.trim.to) return false;
+  }
+  if (linkedIds) {
+    const actual = getLinkedClipIds({ clips }, primaryId);
+    if (actual.length !== linkedIds.length || actual.some((id) => !linkedIds.includes(id))) return false;
+  }
+  return true;
+}
 
 export function buildTimelineTools() {
   return {
@@ -70,42 +100,92 @@
           trimStartMs != null && trimEndMs != null
             ? { from: trimStartMs, to: trimEndMs }
             : undefined;
-        void dispatchEditorCommand(trimClip(clip.id, display, trim));
-
-        // Linked A/V sync — mirrors the manual trim engine (trimClipEdge
-        // syncs linked companions; the absolute TRIM_CLIP path does not).
-        // Apply the same timeline delta to each linked companion so the
-        // audio stays aligned with the video.
+        const generation = getProjectSwitchGeneration();
+        const initial = engineStore.getState();
+        const projectId = initial.id;
+        const linkedIds = syncLinked ? getLinkedClipIds(initial, clip.id) : null;
+        const ids = linkedIds ?? [clip.id];
+        const original = new Map<string, TrimPostcondition>();
+        for (const id of ids) {
+          const c = initial.clips[id];
+          if (!c) return { ok: false, verified: false, error: "Linked clip missing." };
+          original.set(id, {
+            display: { ...c.display }, trim: { ...c.trim }, linkGroupId: c.linkGroupId ?? null,
+          });
+        }
+        const expected = new Map(original);
+        const primary = original.get(clip.id);
+        if (!primary) return { ok: false, verified: false, error: "Primary clip missing." };
+        expected.set(clip.id, { ...primary, display, trim: trim ?? primary.trim });
+        const commands = [trimClip(clip.id, display, trim)];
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
+        const deltaFrom = startMs - clip.display.from;
+        const deltaDur = endMs - startMs - (clip.display.to - clip.display.from);
+        if (linkedIds && (deltaFrom !== 0 || deltaDur !== 0)) {
+          for (const id of linkedIds) {
+            if (id === clip.id) continue;
+            const c = original.get(id);
+            if (!c) return { ok: false, verified: false, error: "Linked clip missing." };
+            const from = Math.max(0, c.display.from + deltaFrom);
+            const to = Math.max(from + 1, c.display.to + deltaFrom + deltaDur);
+            const next = { from, to };
+            expected.set(id, { ...c, display: next });
+            commands.push(trimClip(id, next));
+            synced.push(id);
+          }
+        }
+        const current = () => !isProjectSwitchInProgress() &&
+          getProjectSwitchGeneration() === generation && engineStore.getState().id === projectId;
+        const unverified = (error: string) => ({ ok: false, verified: false, error });
+        const receipt: { value?: TransactionReceipt } = {};
+        try {
+          const native = isNativeShell();
+          const base = native ? await nativeContentRouter.getProjectEnvelope?.() : null;
+          if (!current() || !verifyTrimGroup(engineStore.getState().clips, original, clip.id, linkedIds))
+            return unverified("The timeline changed before trim.");
+          if (native && (!base || base.project.id !== projectId ||
+              !verifyTrimGroup(base.project.clips as Record<string, Clip> | undefined, original, clip.id, linkedIds)))
+            return unverified("The native timeline changed before trim.");
+          const before = engineStore.captureForBatch();
+          let pending: Promise<boolean | null>;
+          engineStore.beginBatch();
+          try {
+            pending = dispatchEditorCommands(commands, base ? {
+              expectedFence: base.fence, onNativeReceipt: (r) => { receipt.value = r; },
+            } : undefined);
+          } catch (error) {
+            engineStore.cancelBatch(before);
+            throw error;
+          }
+          engineStore.endBatch("Trim clip");
+          const applied = await pending;
+          if (!current()) return unverified("The project changed during trim.");
+          if (applied === false || (native && applied !== true)) {
+            if (native) nativeProjectionTransactions.request(generation);
+            return unverified("Trim was not confirmed.");
+          }
+          let clips = engineStore.getState().clips;
+          if (native) {
+            const r = receipt.value;
+            const after = await nativeContentRouter.getProjectEnvelope?.();
+            if (!current() || !base || !r || r.outcome !== "committed" || !r.result || !after ||
+                r.base.epoch !== base.fence.epoch || r.base.revision !== base.fence.revision ||
+                after.fence.epoch !== r.result.epoch || after.fence.revision !== r.result.revision ||
+                after.project.id !== projectId) {
+              if (current()) nativeProjectionTransactions.request(generation);
+              return unverified("Trim committed state could not be verified. Re-read the timeline.");
             }
-          }
-        }
-
-        const after = engineStore.getState().clips[clip.id];
-        return {
-          ok: true,
-          verified: after != null && after.display.from === startMs && after.display.to === endMs,
-          clipId: clip.id,
-          display: after?.display,
-          syncedLinkedClips: synced,
-        };
+            clips = after.project.clips as Record<string, Clip>;
+          }
+          if (!verifyTrimGroup(clips, expected, clip.id, linkedIds)) {
+            if (native) nativeProjectionTransactions.request(generation);
+            return unverified("The linked trim postcondition did not match. Re-read the timeline.");
+          }
+          return { ok: true, verified: true, clipId: clip.id, display, syncedLinkedClips: synced };
+        } catch (error) {
+          if (current() && isNativeShell()) nativeProjectionTransactions.request(generation);
+          return unverified(error instanceof Error ? error.message : "Trim failed.");
+        }
       },
     }),
 
```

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

### Source fingerprints

* `apps/desktop/src-tauri/src/commands/audio.rs` `ccd80354e680dba2d6c48e75c069dab2b8a9b2173732c3d5336722ed8611a7f7`
* `apps/desktop/src-tauri/src/commands/audio_lab.rs` `129f1364de8f962d2c910f4b4ec92c1a2a86a2c59263fbb35dd18eadb346bcc7`
* `apps/desktop/src-tauri/src/commands/browser_cmd/media.rs` `5740a755d62a0e762ce43c905d3b13e4f5cea7ce7a4139f6fb22ba2f4dcf164b`
* `apps/desktop/src-tauri/src/commands/browser_cmd/research_acquisition.rs` `a9c0494ee65c42dd35cb768834036e9574ca268f8455dafd883dc5d912b191de`
* `apps/desktop/src-tauri/src/commands/cache.rs` `d32f2b619be0045a2abe8a500d5e5219c78ebeca492d6a5b8c93fea971438803`
* `apps/desktop/src-tauri/src/commands/clipping.rs` `29869ff96528756a93c27354da51a52f98b6906bee1b1051eacfc0d0e2ea1f8d`
* `apps/desktop/src-tauri/src/commands/clipping_import.rs` `c361613c24467eae29b00aa255757a9b5a8a8eddf0ad121cb80ccfe0b0ca5649`
* `apps/desktop/src-tauri/src/commands/dispatch.rs` `ccc7f1f31f555b818c74a3fdf51b79869dec2c2bdf2621625f164d34c25ab826`
* `apps/desktop/src-tauri/src/commands/mask_intel.rs` `0fac5f04c1e8107f732551b8be478014e23d02f81680fbed0dd11f1ddddc2b1d`
* `apps/desktop/src-tauri/src/commands/media.rs` `5b2c6e75acd174eab628f447f943c35480f1de13e70bb53769e282333afc9081`
* `apps/desktop/src-tauri/src/commands/playback.rs` `7568d50da3e1b1b61b5eef49451d65c9e326fa3bf716219d4626c331e61bf43c`
* `apps/desktop/src-tauri/src/commands/preview.rs` `37b50cdb5b91dd76e71f1e2a2dce680f2caa3f6fce5ec56bfde9e24707d17f12`
* `apps/desktop/src-tauri/src/commands/project.rs` `395fb172fe40f86899a1065bc7105880db8f040009b2486b5081f3fb5244cd93`
* `apps/desktop/src-tauri/src/commands/system.rs` `c3f11c731cced207f1e2181e201cf6142fdebaece3b8b5cdc1896cf305a5a91e`
* `apps/desktop/src-tauri/src/commands/track_forward.rs` `686e62fc05a329f468d1388399c28d3612e4a2ca8d556b6e52e23c49d265915f`
* `apps/desktop/src-tauri/src/commands/vcs.rs` `21847d93f3b8d77a6b8bc8e2b47580d795270b1689ac422cdd83d71b453932d8`
* `apps/desktop/src-tauri/src/playback_clock.rs` `c1bdfb0e3bfeee490ac27b047cae5fc5fbccd0411b9987c08385d80f9f9e05d0`
* `apps/desktop/src-tauri/src/state/core.rs` `0f07fcd314ec3f9e9c615a80416e5d43a6c8dc1055232e0df9821377af311914`
* `apps/desktop/src-tauri/src/state/transport.rs` `352b92cbdd085d12b7c22545864048a1e115d8c3fb0b478f2a5ee3cb275d97f3`
* `rust/engine/crates/octavius-app/src/dispatch.rs` `40bc1398a409342295e18dff5378d5c9b6ba075ea96686c4e5889f5b9dcfc427`
* `rust/engine/crates/octavius-app/src/dispatch_fenced.rs` `e850bd1d3adea874cb73ea9f4ed7dc2c9f36e6de5df9870aeb14eada0607099e`
* `rust/engine/crates/octavius-app/src/media_ops.rs` `f4e765711c8116fb037d0fe7ac79f6a14747c58d80cf0a4ec78d07ce68414049`
* `rust/engine/crates/octavius-app/src/timeline_ops/drop.rs` `552c9771706277832a704c279cd6e65f2a584a4473767a12c3d578093d64d543`
* `rust/engine/crates/octavius-format/src/recovery.rs` `6d5b704e1affbd729cad42ce8d9a1f0d82fab34aa2b515f8714f9332ff527988`

### Inventory limits

The registration macro in app.rs contains 296 distinct octavius command names. A separate syntax-tree pass found a definition for all 296 and confirmed all 80 inventory names are registered. Screening the other 216 definitions for explicit Store access and known mutation calls found read-only project snapshots in commands/preview_stream.rs octavius_preview_attach_stream and commands/source_monitor.rs octavius_source_open, plus unrelated atomic cancellation stores. This screen does not prove indirect calls or conditional compilation safe. Include these two readers in the supported-target review.

The syntax walk found a parse error in browser/host/imp/stub.rs. It did not identify a Store mutation there. Function-name matching can miss ambiguous names, callbacks, macros and trait calls. This is a source inventory, not a proof of all runtime paths. Close the remaining audit by reviewing compiled command registration for supported targets, all Store field accesses and mutable Store arguments, then enforcing the approved routes with a targeted guard test. Re-scan after the Save merge. No native or UI tests were run for this revision.


## Qualification and regression matrix

These are proposed tests and observations for the authorized implementation owners. None were executed for this revision. Check the source and API decisions before applying any candidate. A passing patch applicability check establishes only that the text applies to this checkout.

| Control | Controlled sequence | Required result and evidence |
| --- | --- | --- |
| Legacy ownership | Begin A, mutate A, begin B, mutate B, cancel A, complete B. Repeat with reversed completion and cancellation. | Reproduce the baseline first. After migration each owner affects only its own changes. Compare the project, history and receipt at every boundary. No unrelated edit is restored. |
| Fenced admission | Submit a new single command and a batch while a legacy batch is open. Retry an already committed transaction with the same payload, then with a different payload. | Reject new foreign work without mutation. Replay the matching receipt without another edit. Reject changed identity. Check revision, history, notifications and lock release. |
| Transport | Play through a residual batch, seek, change rate, pause and cancel. Repeat on the supported desktop backend with audio active. | Capture native playhead, clock, device sample position and displayed frame at equivalent times. No unexplained rewind, stall or stale presentation. Approve the transport policy before B1. |
| Browser import | Fail hashing before begin, fail after registration, return an unsuccessful nested drop, then succeed. Repeat with an existing shared asset. | Failures leave no partial project edit or undo entry. After cancellation account for the existing revision/audio-revision increments and publish the matching notification. Retain input and shared files. Remove only demonstrably owned unreferenced staging. Success creates one history entry. |
| Clipping import | Fail on a later candidate after an earlier successful import, or fail relationship validation. | Restore the entire project checkpoint, publish rollback as required, preserve external files and create no partial undo entry. |
| Auto Cut analysis | Pause measurement, replace or alter the target, switch projects, reload the same ID, or start a second analysis. | Old work cannot update the new panel or dispatch edits. Verify frontend generation and native epoch against the originating owner. Reanalyze when source identity, ranges or relevant settings change. |
| Auto Cut audition | Pause between seeks, change a linked clip or ripple target, switch project, unmount, or press Escape. | No stale commands are sent. No local batch spans an await. Verify that pending seeks cannot target a replacement project. A changed native fence rejects the complete batch. |
| Auto Cut result | Cut linked media with non-default transforms, effects, keyframes and source trims. Inject a native rejection and a lost response. | Compare every output piece, media identity, ranges, links and rendered frame/audio against expected results. Verify one undo/redo group. Reconcile only the originating generation on rejection or unknown outcome. Do not blindly replay. |
| Linked trim | Trim a linked video/audio group, then separately remove or relink a companion before submission or before canonical readback. | Check each expected clip, display range, unchanged or supplied source trim, link identity and complete group membership. Require the matching native receipt and fence. A later revision or missing receipt is unverified. Reconcile without automatic retry. |
| ID dependencies | Split linked clips, reference a generated piece in the next command, and repeat with duplicate descriptors, missing IDs and a retry after response loss. | Resolve references deterministically within the one native batch or reject atomically. Verify command-indexed results or the shared ID contract, base/payload identity, and replay. B4 alone does not pass this gate. |
| Live preview | Drag an effect slider, keyframe and mask. Repeat with Escape, pointer cancel, unmount, keyboard, wheel, overlap and project switch. | Trace input, local draft, native evaluated parameters, actual render parameters, Program Monitor frame, canonical commit and undo/redo. Compare the same media, timestamp, dimensions, colour space, scale and backend. Measure audio at the same sample position where relevant. |
| Save and recovery | Run the interleavings in the Save dependency table, including out-of-order writes to one path and same-ID replacement. | The Save owner supplies independent evidence of file content, dirty state, path, recovery metadata and epoch ownership. An earlier completion cannot clean or replace newer work. B1 remains blocked until reviewed. |
| Task lifecycle | Pause an agent task after a tool write, perform an unrelated user edit, then abort or switch projects. | Demonstrate read-after-write, the approved task-wide undo/abort semantics, and preservation of unrelated edits. Qualify B3Q inside the chosen lifecycle before enabling it. |

### Evidence collection

Capture the original input and parameters, producer output, transport representation, consumer execution, composition and final output. Record identity, frame/sample position, dimensions, pixel or sample format, colour space, transformations, CPU/GPU backend, copies, readbacks, errors and timing. Compare equivalent outputs and identify the first incorrect boundary. A receipt or a plausible UI alone cannot establish rendered or device output correctness.

For an authorized implementation, run the existing fenced dispatch tests and targeted new tests after the source gates close. The proposed Rust test command is shown below. Verify the package and test names against the implementation checkout before running it.

```powershell
cargo test --offline --locked --manifest-path rust/engine/Cargo.toml -p octavius-app --lib dispatch_fenced -- --test-threads=1
```

Run TypeScript checking and targeted frontend tests for the actual changed files, then qualify playback, preview and export on the supported desktop backends. Record unavailable hardware and unverified controls explicitly. No candidate diff has been compiled or applied in this revision.
