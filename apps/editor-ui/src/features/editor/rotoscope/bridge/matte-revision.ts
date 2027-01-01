/**
 * Project-side matte revision pointers.
 *
 * A matte set's pixels are immutable per revision (see browser/revision-chain).
 * What the project stores is only a POINTER: every clip that references the
 * set names the revision it should render. Publishing a correction therefore
 * has two halves:
 *
 *   1. the panel appends the new revision to IndexedDB, then
 *   2. this module moves every referencing clip to it — in ONE gesture batch,
 *      so both undo stacks record exactly one entry for one finished stroke.
 *
 * Undo restores the previous pointers without touching any pixels; the
 * published revision stays readable, which is what lets an export that started
 * on it finish on it. The pure planning half lives in matte-revision-plan.ts.
 */

import { engineStore, type Clip, type EditorCommand } from "../../engine/engine-core";
import { dispatchEditorCommands } from "../../bridge/dispatch-facade";
import {
	planMatteRevisionBump,
} from "./matte-revision-plan";

export {
	findMatteReferenceVersion,
	findSubjectMatteSet,
	planMatteRevisionBump,
} from "./matte-revision-plan";

/** Every clip in the live project (the render-affecting set). */
export function projectClips(): Clip[] {
	return Object.values(engineStore.getState().clips ?? {}) as Clip[];
}

/**
 * Move every clip that references `setId` to `version`.
 *
 * One gesture batch on both stacks: the user's finished stroke is one undo
 * entry, and undo puts every clip back on the revision it rendered before.
 * Returns how many clips changed (0 = nothing referenced the set).
 */
export function commitMatteRevision(setId: string, version: number): number {
	const plans: EditorCommand[][] = [];
	for (const clip of projectClips()) {
		const commands = planMatteRevisionBump(clip, setId, version);
		if (commands.length > 0) plans.push(commands);
	}
	if (plans.length === 0) return 0;

	// The native batch owns one history boundary without opening a global batch
	// that could absorb or cancel unrelated edits.
	void dispatchEditorCommands(plans.flat()).catch(console.error);
	return plans.length;
}
