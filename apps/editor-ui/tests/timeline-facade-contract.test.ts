/**
 * tests/timeline-facade-contract.test.ts
 *
 * Contract: timeline context-menu commits, transient intents, and the
 * context-menu paste path route through the ONE dispatch facade (plan V2
 * Lock 1 / Phase 2), so the native store stays in step. Static guards in the
 * repo's site-list idiom; converted region by region (region 1: context menu
 * + paste + bake-pause transient).
 *
 * RUN: node --import tsx --test tests/timeline-facade-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const TL_SRC = join(HERE, "../src/features/editor/timeline/timeline.tsx");
// The move-gesture (flush + commit) lives in its own hook; the guards that used
// to read timeline.tsx for it follow the code.
const DRAG_SRC = join(HERE, "../src/features/editor/timeline/timeline-drag-session.ts");

function codeOnly(src: string): string {
	return src
		.replace(/\/\*[\s\S]*?\*\//g, "")
		.replace(/\/\/.*$/gm, "");
}

test("region 1: bake-pause transient does not bypass the facade", () => {
	const src = codeOnly(readFileSync(TL_SRC, "utf8"));
	assert.ok(
		!src.includes("engineStore.dispatch(setPlaying"),
		"timeline transient setPlaying must go through the facade (native learns transport state)",
	);
});

test("region 1: context-menu commits route through the facade dispatch", () => {
	const src = codeOnly(readFileSync(TL_SRC, "utf8"));
	for (const bypass of [
		'engineStore.dispatch({ type: "DELETE_CLIP"',
		"engineStore.dispatch(linkClips",
		"engineStore.dispatch(unlinkClips",
		'engineStore.dispatch({ type: "UPDATE_CLIP", payload: { clipId: renameTarget.clipId',
		"engineStore.dispatch(setPlaybackRate",
		"engineStore.dispatch(updateTransform",
	]) {
		assert.ok(
			!src.includes(bypass),
			`context-menu commit must not bypass the facade: ${bypass}`,
		);
	}
});

test("region 1: context-menu paste mirrors in ONE native batch", () => {
	const src = readFileSync(TL_SRC, "utf8");
	const paste = codeOnly(src.slice(src.indexOf("const handlePaste"), src.indexOf("const handleCut")));
	assert.equal((paste.match(/dispatchEditorCommands\(/g) ?? []).length, 1);
	assert.match(paste, /dispatchEditorCommands\(nativeCmds\)/);
	assert.doesNotMatch(paste, /nativeContentRouter\.batch(?:Begin|End|Cancel)/);
});

test("region 2: drag and trim commit scoped native batches", () => {
	const drag = codeOnly(readFileSync(DRAG_SRC, "utf8"));
	const trim = codeOnly(readFileSync(join(HERE, "../src/features/editor/timeline/timeline-trim-handler.ts"), "utf8"));
	for (const source of [drag, trim]) {
		assert.match(source, /nativeProjectionTransactions\.begin\(/);
		assert.match(source, /commitProjectionBatch\(/);
		assert.match(source, /nativeProjectionTransactions\.cancel\(/);
		assert.match(source, /nativeProjectionTransactions\.settle\(/);
	}
});

test("region 2: gesture commits route through the facade, not direct store", () => {
	const src = codeOnly(readFileSync(TL_SRC, "utf8"));
	for (const bypass of [
		"engineStore.dispatch(trimClipEdge",
		"engineStore.dispatch(addTrack(newTrack))",
		"engineStore.dispatch(moveClip(dragClipId",
		"engineStore.dispatch(command);",
		"engineStore.dispatch(removeTrack(",
		"engineStore.dispatch(addUploadCmd(",
		"engineStore.dispatch(setRotoscopePanelOpen(",
	]) {
		assert.ok(
			!src.includes(bypass),
			`gesture commit must not bypass the facade: ${bypass}`,
		);
	}
});

test("region 3: drag lane-switch is a destination-lane single pass (Rust commit_move_full)", () => {
	// The old flush dispatched (current from, new lane) and only moved
	// horizontally on the NEXT flush, snapping the switch flush against the
	// ORIGIN lane — one frame of snap jitter plus a wasted dispatch. Parity
	// demands: resolve the lane first, snap on the destination lane, commit
	// position + lane in ONE moveClip.
	//
	// The gesture moved out of timeline.tsx into the drag-session hook, so the
	// guard reads the module that owns the flush now.
	const src = codeOnly(readFileSync(DRAG_SRC, "utf8"));
	// The live-drag flush is the hot path (one pass per animation frame); the
	// new-lane drop belongs to finalizeDrag and is a single end-of-gesture
	// commit, so the guards below scope themselves to the flush body.
	const flushStart = src.search(/const flush = useCallback\(/);
	const flushBody = src.slice(flushStart, src.indexOf("const flushRef"));
	assert.ok(flushStart >= 0, "the drag session must own a single flush path");
	assert.ok(
		!/moveClip\([^)]*\.display\.from,\s*\w+\)/.test(flushBody),
		"the flush must not dispatch a lane-only move at the current position — " +
			"that was the two-pass snap jitter against the origin lane",
	);
	// The lane is resolved BEFORE snapping, and the snap is measured against
	// that destination lane — otherwise the switch frame snaps to the origin.
	const laneBeforeSnap = flushBody.search(/resolveDragTargetLane\(/);
	const snapCall = flushBody.search(/snapEngine\.magneticSnap\(/);
	assert.ok(laneBeforeSnap >= 0, "flush must resolve the destination lane");
	assert.ok(snapCall > laneBeforeSnap, "the snap must follow the lane resolution");
	assert.ok(
		/moveLane \?\? clip\.trackId/.test(flushBody),
		"magneticSnap must use the destination lane, not the origin lane",
	);
	assert.ok(
		/moveClip\(session\.clipId, newStart, moveLane\)/.test(flushBody),
		"flush must commit position + lane in one moveClip",
	);
	// And exactly one dispatch per flush tick: a second leg would be the old
	// two-pass jitter coming back.
	assert.equal(
		(flushBody.match(/dispatchDragPreview\(moveClip\(/g) ?? []).length,
		1,
		"the flush must issue one local move per tick (the commit mirrors natively as one batch)",
	);
});

test("region 2: drop effect-apply and selection travel with the facade", () => {
	const src = codeOnly(readFileSync(TL_SRC, "utf8"));
	assert.ok(
		!src.includes('engineStore.dispatch({\n        type: "APPLY_EFFECT"'),
		"drop APPLY_EFFECT must travel via the facade (effect STATE stays in step; kernels parked per Lock 8)",
	);
});
