/**
 * bridge/native-history-actions.ts
 *
 * One undo/redo implementation shared by the navbar buttons, menu bar and
 * keyboard shortcuts. In the shell Rust owns history; off-shell the local
 * engine stacks still drive undo.
 *
 * Wire contract (matches native-history-client / native-authority-hydrate):
 *   null   → off-shell, use the local engine stack
 *   false  → native stack empty, nothing to apply
 *   true   → Rust applied it; hydrate Rust truth into the local stores
 */



import { showEditorNotice } from "../editor-notice";
import { nativeHistoryClient } from "./native-history-client";
import { nativeProjectionTransactions } from "./native-projection-transactions";
import { nativeContentRouter } from "./native-content-driver";
import { isProjectSessionReady } from "./project-session-safety";
import { refreshNativeHistoryState } from "./native-history-state";
import { isPreviewModeActive } from "../preview-mode";
import { syncStoreTruthToNativeClock } from "../player/native-transport-driver";

/**
 * AX-5: resolves whether anything was actually undone/redone. Callers that
 * report an outcome to the user or the model (slash commands, AI tools)
 * must branch on this — unconditional "Undid last action." over an empty
 * stack was a fake success.
 */
async function applyNativeHistory(direction: "undo" | "redo"): Promise<boolean> {
	const label = direction === "undo" ? "Undo" : "Redo";
  if (!isProjectSessionReady() || nativeProjectionTransactions.isEditingBlocked()) return false;
	if (isPreviewModeActive()) {
		showEditorNotice(`${label} is disabled during historical preview.`);
		return false;
	}
  const applied = await nativeContentRouter.enqueuePersistence(() =>
    direction === "undo" ? nativeHistoryClient.undo() : nativeHistoryClient.redo());

	if (applied === null) {
		showEditorNotice(`${label} requires the native editor engine.`);
		return false;
	}
	if (!applied) return false; // empty native stack: buttons already reflect it

  nativeProjectionTransactions.request();
  if (!await nativeProjectionTransactions.waitForReconciled())
    showEditorNotice(`${label} was applied. Retry refreshing the project view.`);
  else syncStoreTruthToNativeClock();
  await refreshNativeHistoryState().catch(console.error);
	return true;
}

export async function performUndo(): Promise<boolean> {
	try {
		return await applyNativeHistory("undo");
	} catch (error) {
		console.error("[history] native undo failed", error);
		showEditorNotice(`Undo failed: ${error instanceof Error ? error.message : error}`);
		return false;
	}
}

export async function performRedo(): Promise<boolean> {
	try {
		return await applyNativeHistory("redo");
	} catch (error) {
		console.error("[history] native redo failed", error);
		showEditorNotice(`Redo failed: ${error instanceof Error ? error.message : error}`);
		return false;
	}
}
