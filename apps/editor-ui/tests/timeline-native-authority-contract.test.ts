/**
 * timeline-native-authority-contract.test.ts
 *
 * Timeline gestures are ONE user intent. The contract they must keep:
 *
 *   1. a gesture that touches many timeline objects (a transition resize, an
 *      add-tracks modal, a delete-tracks modal) costs ONE undo entry on the
 *      local stack AND one on the native stack — not one per mousemove, not
 *      one per renamed track;
 *   2. the render-affecting part of a gesture reaches RUST. A local-only
 *      write makes the editor show the edit and the Program Monitor show the
 *      old timeline, silently;
 *   3. the timeline's zoom Fit uses ONE canonical formula, shared by the
 *      header and the AI tool, so the two can never disagree;
 *   4. the hand tool moves the REAL viewport. `ui.scrollX` has no render
 *      consumer, so writing it moved nothing.
 *
 * These are source-level contracts (the repo's idiom for gesture wiring —
 * see `text-native-dispatch-contract.test.ts`): the behaviour is a DOM
 * gesture, and the property under test is the WIRING.
 */

import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const editor = join(HERE, "../src/features/editor");

function source(path: string): string {
	// Tolerate split modules: fall back to joining the split module directory.
	try {
		return readFileSync(join(editor, path), "utf8");
	} catch {
		const dir = path.replace(/\.tsx$|\.ts$/, "");
		const children = readdirSync(join(editor, dir), { withFileTypes: true });
		return children
			.filter((d) => d.isFile() && /\.(ts|tsx)$/.test(d.name))
			.sort()
			.map((d) => readFileSync(join(editor, dir, d.name), "utf8"))
			.join("\n");
	}
}

// ─── 1. one gesture = one undo entry ─────────────────────────────────────────

test("a transition resize is one batch, not one history entry per mousemove", () => {
	const code = source("timeline/timeline.tsx");
	const resize = source("timeline/use-transition-resize.ts");
	assert.match(code, /resizeTransition\(e\.clientX, t\.id, t\.durationMs, 1,/);
	assert.match(code, /resizeTransition\(e\.clientX, t\.id, t\.durationMs, -1,/);
	assert.match(resize, /skipHistory: true/, "pointer moves are local drafts");
	assert.match(resize, /commitProjectionBatch\(tx, \[command\(last\)\]\)/, "release submits one owned command");
	assert.match(resize, /event\.key === "Escape"/, "Escape cancels the draft");
	assert.doesNotMatch(resize, /batchBegin|batchEnd|beginBatch/);
});

test("track gestures submit one owned batch without opening a native global batch", () => {
  const code = source("timeline/track-headers.tsx");
  assert.match(code, /commitTrackCommands\(commands, allTracks, "Add tracks"\)/);
  assert.match(code, /commitTrackCommands\(commands, allTracks, "Delete tracks"\)/);
  assert.match(code, /commitTrackCommands\(commands, allTracks, "Toggle all output"\)/);
  assert.match(code, /submitOwnedNativeBatch\(commands, owner\.fence\)/);
  assert.doesNotMatch(code, /nativeContentRouter\.batch(Begin|End|Cancel)/);
});

// ─── 2. render-affecting timeline edits reach Rust ────────────────────────────

test("Auto Cut Silence reaches the native store as one ordered batch", () => {
	const code = source("engine/silence-apply.ts");
	assert.match(code, /dispatch-facade/, "the cut imports the dispatch facade");
	assert.doesNotMatch(
		code,
		/engineStore\.dispatch\(/,
		"the cut must not bypass Rust — the native monitor would keep the uncut timeline",
	);
	assert.match(code, /submitOwnedNativeBatch\(/, "the cut uses an owned native batch");
	assert.match(code, /AUTO_CUT_SILENCE/, "the cut uses the native semantic command");
	assert.doesNotMatch(code, /function planAutoCutSilence/, "no browser timeline planner remains");
});

test("the Lumetri eyedropper writes through the dispatch facade", () => {
	const code = source("player/components/hsl-eyedropper-overlay.tsx");
	assert.match(code, /dispatch-facade/, "the eyedropper imports the dispatch facade");
	assert.match(code, /dispatchEditorCommand\(/, "the eyedropper colour write goes through the facade");
	assert.doesNotMatch(
		code,
		/engineStore\.dispatch\(/,
		"the eyedropper must not bypass Rust",
	);
});

test("a clip drag move reaches the native store", () => {
	// The legacy `engine/subsystems/drag-engine.ts` was removed; the live
	// gesture path is `timeline-drag-session.ts`. Live moves paint into the
	// local projection per frame, and the release commit mirrors the whole
	// gesture to Rust as one batch (batchBegin → per-command dispatch →
	// batchEnd), which is why the assertion targets the mirror helper.
	const code = source("timeline/timeline-drag-session.ts");
	assert.match(code, /mirrorGestureToNative\(/, "the release commit hands the gesture to the native mirror");
	// The mirror is dependency-injected (`DragMirrorDeps.router`); production
	// supplies `nativeContentRouter`. Pin the DI calls, not the singleton name.
	assert.match(code, /deps\.router\.batchBegin\(/, "the mirror opens one native batch per gesture");
	assert.match(code, /deps\.router\.dispatch\(/, "every committed command is dispatched to the native store");
	assert.match(code, /deps\.router\.batchEnd\(/, "the mirror closes the batch, publishing one undoable step");
});

// ─── 3. one canonical zoom Fit formula ────────────────────────────────────────

test("the zoom Fit formula lives in exactly one place and both callers use it", () => {
	const scale = source("engine/time-scale.ts");
	assert.match(
		scale,
		/export function fitZoom\(/,
		"the canonical Fit lives in engine/time-scale.ts",
	);
	assert.match(
		scale,
		/targetWidthPx\s*\/\s*\(100\s*\*\s*durationSeconds\)/,
		"zoom = targetWidthPx / (100 × durationSeconds) — pixelsPerSecond = zoom × 100",
	);
	// The retired formula divided by 1000, which pinned the span at 200 px.
	assert.doesNotMatch(
		scale,
		/durationSeconds\s*\*\s*1000/,
		"the retired /1000 formula must not come back",
	);

	for (const path of ["timeline/header.tsx", "ai/tools/view-tools.ts"]) {
		const code = source(path);
		assert.match(code, /fitZoom\(/, `${path} uses the canonical Fit`);
		assert.doesNotMatch(
			code,
			/durationSeconds\s*\*\s*1000/,
			`${path} must not keep its own Fit formula`,
		);
	}
});

// ─── 4. the hand tool moves the real viewport ─────────────────────────────────

test("the hand tool pans the viewport, not a write-only store field", () => {
	const code = source("timeline/timeline.tsx");
	const panBlock = code.slice(
		code.indexOf("const runPanFlush"),
		code.indexOf("const runPanFlush") + 1200,
	);
	assert.match(panBlock, /timelineRef\.current/, "the pan reads the scroll container");
	assert.match(panBlock, /\.scrollLeft\s*=/, "the pan writes the real scroll offset");
	assert.match(panBlock, /timelineScrollSync\.set\(/, "the pan mirrors into the scroll-sync store");
	assert.doesNotMatch(
		panBlock,
		/setScroll\(/,
		"the pan must not write ui.scrollX — nothing reads it for the viewport",
	);
});

// `hooks/use-tool-behavior.ts` was deleted by dead-code commit `aab698d4d`;
// the inert write-only pan helper it contained is therefore gone, and its old
// source assertion is retired with the file. The live pan contract is pinned
// by "the hand tool pans the viewport" above.
