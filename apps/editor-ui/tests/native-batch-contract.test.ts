/**
 * tests/native-batch-contract.test.ts
 *
 * Batch contract (plan V2 Phase 1/2: multi-command gestures must cost ONE native
 * undo entry, mirroring TS beginBatch/endBatch).
 *
 * THE CONTRACT:
 *   - the content router exposes batchBegin/batchEnd/batchCancel issuing the
 *     literals `octavius_batch_begin`, `octavius_batch_end`,
 *     `octavius_batch_cancel` (cancel carries `{ restore: boolean }`);
 *   - menu-bar onPaste wraps its N ADD_CLIP dispatches in a native batch, so a
 *     12-clip paste costs ONE native history entry, not twelve;
 *   - on native failure the batch is cancelled with restore=true (native store
 *     rolls back to pre-paste) and the failure is reported, never silent
 *     (Lock 7); the local TS batch already committed, so the divergence is
 *     explicit and diagnosed, not hidden.
 *
 * TDD: written BEFORE the endpoints exist. Failures prove the gap.
 *
 * RUN: node --import tsx --test tests/native-batch-contract.test.ts
 */

import { test } from "node:test";
import { nativeAiTest, seedNativeAiProject } from "./ai-native-fixture";
import { createTrack } from "../src/features/editor/engine/engine-core";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
	createNativeContentRouter,
	type NativeInvoke,
} from "../src/features/editor/bridge/native-content-driver";

const HERE = dirname(fileURLToPath(import.meta.url));

interface Call {
	command: string;
	args: Record<string, unknown> | undefined;
}

function recordingInvoke(calls: Call[]): NativeInvoke {
	return <T>(command: string, args?: Record<string, unknown>) => {
		calls.push({ command, args });
		return Promise.resolve(undefined as unknown as T);
	};
}

test("the router opens and closes a native batch with command literals", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));

	await router.batchBegin();
	await router.batchEnd();

	assert.deepEqual(
		calls.map((c) => c.command),
		["octavius_batch_begin", "octavius_batch_end"],
		"batch legs must be source-visible literals for the wiring gate",
	);
});

test("batchCancel carries the restore flag under its own name", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));

	await router.batchCancel(true);
	await router.batchCancel(false);

	assert.deepEqual(calls[0], {
		command: "octavius_batch_cancel",
		args: { restore: true },
	});
	assert.deepEqual(calls[1], {
		command: "octavius_batch_cancel",
		args: { restore: false },
	});
});

test("outside the shell the batch legs resolve null and issue nothing native", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(() => null);

	assert.equal(await router.batchBegin(), null);
	assert.equal(await router.batchEnd(), null);
	assert.equal(await router.batchCancel(true), null);
	assert.equal(calls.length, 0, "inert off-shell like every other surface");
});

test("menu paste uses the native clipboard and hydrates its result", () => {
  const src = readFileSync(join(HERE, "../src/features/editor/menu-bar.tsx"), "utf8");
  const start = src.indexOf("onPaste: () => {");
  assert.ok(start >= 0);
  const paste = src.slice(start, src.indexOf("onClear: () => {", start));
  assert.match(paste, /nativeContentRouter\.pasteFromClipboard\(/);
  assert.match(paste, /hydrateFromNativeProject\(/);
});

nativeAiTest("native clipboard paste is one undoable operation", async (store) => {
  const track = createTrack("video");
  const base = { type: "video", trackId: track.id, name: "Clip",
    display: { from: 0, to: 1000 }, trim: { from: 0, to: 1000 },
    transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
    details: {}, appliedEffects: [], effectIds: [], keyframeIds: [] } as const;
  await seedNativeAiProject({ tracks: { [track.id]: track }, clips: { a: { ...base, id: "a" }, b: { ...base, id: "b" } } } as never);
  assert.equal(await store.invoke("octavius_clipboard_copy", { clipIds: ["a", "b"] }), true);
  assert.equal(await store.invoke("octavius_clipboard_paste", { playheadMs: 2000 }), true);
  assert.equal(Object.keys((await store.project()).clips).length, 4);
  assert.equal(await store.invoke("octavius_undo"), true);
  assert.equal(Object.keys((await store.project()).clips).length, 2);
});
