/**
 * tests/native-gesture-batch.test.ts
 *
 * Gesture batch contract (D10): one gesture = one undo entry on BOTH stacks.
 * `createGestureBatch` is the primitive keyframe edits (and slider drags) use
 * to open the local AND native transaction around a gesture. These tests pin
 * its lifecycle with injected deps - no store, no Tauri:
 *   - begin is idempotent (a second begin joins, never nests);
 *   - end/cancel close exactly once and are safe when already closed;
 *   - a failed native leg never breaks the gesture or re-opens it;
 *   - a web build (not a shell) never touches the native legs.
 *
 * RUN: node --import tsx --test tests/native-gesture-batch.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { createGestureBatch } from "../src/features/editor/bridge/native-gesture-batch";

function recordingDeps(isShell = true) {
	const calls: string[] = [];
	return {
		calls,
		deps: {
			isShell: () => isShell,
			beginLocal: () => calls.push("beginLocal"),
			endLocal: (description?: string) => calls.push(`endLocal:${description ?? ""}`),
			cancelLocal: () => calls.push("cancelLocal"),
			beginNative: () => {
				calls.push("beginNative");
				return Promise.resolve();
			},
			endNative: () => {
				calls.push("endNative");
				return Promise.resolve();
			},
			cancelNative: () => {
				calls.push("cancelNative");
				return Promise.resolve();
			},
		},
	};
}

test("begin opens both legs once; a second begin joins instead of nesting", () => {
	const { calls, deps } = recordingDeps();
	const batch = createGestureBatch(deps);
	batch.begin();
	batch.begin();
	assert.equal(batch.isOpen(), true);
	assert.deepEqual(calls, ["beginLocal", "beginNative"]);
});

test("end closes both legs exactly once and is safe when closed", () => {
	const { calls, deps } = recordingDeps();
	const batch = createGestureBatch(deps);
	batch.begin();
	batch.end("move keyframe");
	batch.end("again");
	assert.equal(batch.isOpen(), false);
	assert.deepEqual(calls, [
		"beginLocal",
		"beginNative",
		"endLocal:move keyframe",
		"endNative",
	]);
});

test("cancel closes both legs without recording and blocks a later end", () => {
	const { calls, deps } = recordingDeps();
	const batch = createGestureBatch(deps);
	batch.begin();
	batch.cancel();
	batch.end("late");
	assert.equal(batch.isOpen(), false);
	assert.deepEqual(calls, [
		"beginLocal",
		"beginNative",
		"cancelLocal",
		"cancelNative",
	]);
});

test("cancel with a snapshot restores both sides of the gesture", () => {
	const { deps, calls } = recordingDeps();
	const before = { revision: 7 };
	const batch = createGestureBatch({
		...deps,
		cancelLocal: (snapshot) => {
			assert.equal(snapshot, before);
			calls.push("restoreLocal");
		},
		cancelNative: (restore) => {
			assert.equal(restore, true);
			calls.push("restoreNative");
			return Promise.resolve();
		},
	});
	batch.begin();
	batch.cancel(before);
	batch.end();
	assert.deepEqual(calls, ["beginLocal", "beginNative", "restoreLocal", "restoreNative"]);
});

test("a rejected native leg is swallowed and the gesture still closes", async () => {
	const calls: string[] = [];
	const batch = createGestureBatch({
		isShell: () => true,
		beginLocal: () => calls.push("beginLocal"),
		endLocal: () => calls.push("endLocal"),
		cancelLocal: () => calls.push("cancelLocal"),
		beginNative: () => Promise.reject(new Error("mailbox saturated")),
		endNative: () => Promise.reject(new Error("mailbox saturated")),
		cancelNative: () => Promise.reject(new Error("mailbox saturated")),
	});
	batch.begin();
	batch.end("gesture");
	// Let the rejected promises settle: the batch's own state is already closed.
	await new Promise((resolve) => setImmediate(resolve));
	assert.equal(batch.isOpen(), false);
	assert.deepEqual(calls, ["beginLocal", "endLocal"]);
});

test("a web build never touches the native legs", () => {
	const { calls, deps } = recordingDeps(false);
	const batch = createGestureBatch(deps);
	batch.begin();
	batch.end("gesture");
	assert.deepEqual(calls, ["beginLocal", "endLocal:gesture"]);
});

test("native failure reconciles once after the gesture closes and operations settle", async () => {
	const { deps } = recordingDeps();
	const failures: unknown[] = [];
	const error = new Error("begin failed");
	const batch = createGestureBatch({
		...deps,
		beginNative: () => Promise.reject(error),
		reconcileNative: (failure) => { failures.push(failure); },
	});
	batch.begin();
	await new Promise((resolve) => setImmediate(resolve));
	assert.deepEqual(failures, []);
	batch.end();
	await new Promise((resolve) => setImmediate(resolve));
	assert.deepEqual(failures, [error]);
});
