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

import { engineStore } from "../engine/engine-core";
import { syncStoreTruthToNativeClock } from "../player/native-transport-driver";
import { showEditorNotice } from "../editor-notice";
import { nativePersistenceClient } from "./native-persistence-client";
import { nativeHistoryClient } from "./native-history-client";
import { hydrateFromNativeProject } from "./native-authority-hydrate";
import { isPreviewModeActive } from "../preview-mode";

async function applyNativeHistory(direction: "undo" | "redo"): Promise<void> {
	const label = direction === "undo" ? "Undo" : "Redo";
	if (isPreviewModeActive()) {
		showEditorNotice(`${label} is disabled during historical preview.`);
		return;
	}
	const applied =
		direction === "undo"
			? await nativeHistoryClient.undo()
			: await nativeHistoryClient.redo();

	if (applied === null) {
		if (direction === "undo") engineStore.undo();
		else engineStore.redo();
		syncStoreTruthToNativeClock();
		return;
	}
	if (!applied) return; // empty native stack: buttons already reflect it

	const project = await nativePersistenceClient.getProject();
	if (!project) {
		showEditorNotice(`${label} applied natively but the project could not be re-read.`);
		return;
	}
	await hydrateFromNativeProject(project);
}

export async function performUndo(): Promise<void> {
	try {
		await applyNativeHistory("undo");
	} catch (error) {
		console.error("[history] native undo failed", error);
		showEditorNotice(`Undo failed: ${error instanceof Error ? error.message : error}`);
	}
}

export async function performRedo(): Promise<void> {
	try {
		await applyNativeHistory("redo");
	} catch (error) {
		console.error("[history] native redo failed", error);
		showEditorNotice(`Redo failed: ${error instanceof Error ? error.message : error}`);
	}
}
