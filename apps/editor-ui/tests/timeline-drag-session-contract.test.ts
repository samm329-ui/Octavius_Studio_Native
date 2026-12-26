/**
 * tests/timeline-drag-session-contract.test.ts
 *
 * D12: `finalizeDrag` commits a drag through a planner + several dispatches.
 * Before the fix, any exception in that sequence skipped `endBatch`, the
 * preview commit, the UI reset AND the native mirror - leaving the local store
 * permanently batched (all later history suppressed) and Rust describing a
 * different timeline. The commit is now wrapped in try/finally.
 *
 * There is no DOM harness for the hook itself, so the structural guarantee is
 * pinned at the source level, like the other UI lifecycle contracts.
 *
 * RUN: node --import tsx --test tests/timeline-drag-session-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { mirrorGestureToNativeWithDeps } from "../src/features/editor/timeline/timeline-drag-session";
import { moveClip } from "../src/features/editor/engine/commands";

const HERE = dirname(fileURLToPath(import.meta.url));
const code = readFileSync(
	join(HERE, "../src/features/editor/timeline/timeline-drag-session.ts"),
	"utf8",
);

test("D12: finalizeDrag closes the batch and mirrors inside a finally", () => {
	const finalize = code.slice(
		code.indexOf("const finalizeDrag"),
		code.indexOf("// Latest-callback refs"),
	);
	assert.match(finalize, /try \{/, "the commit is guarded");
	assert.match(finalize, /\} finally \{/, "cleanup is guaranteed");
	const cleanup = finalize.slice(finalize.indexOf("} finally {"));
	assert.match(cleanup, /engineStore\.endBatch\("Move clip"\)/, "batch always closes");
	assert.match(cleanup, /mirrorGestureToNative\(commands, session\.transaction\)/, "native mirror retains the gesture identity");
});

// ── EA-04: drag-commit mirror recovery ─────────────────────────────────────
//
// mirrorGestureToNative used to ignore dispatch results: a `false`/`null`
// still reached batchEnd (committing a partial batch natively) and the
// cancel+hydrate recovery ran only on a thrown exception. The mirror now
// inspects every result and routes failures into that same recovery, once.

function makeMirrorDeps(results: Array<boolean | null | Error>) {
	const events: string[] = [];
	const reported: unknown[] = [];
	const hydrated: Array<Record<string, unknown>> = [];
	let dispatchCount = 0;
	const deps = {
		router: {
			batchBegin: async () => {
				events.push("begin");
				return null;
			},
			batchEnd: async () => {
				events.push("end");
				return null;
			},
			batchCancel: async (restore: boolean) => {
				events.push(`cancel:${restore}`);
				return null;
			},
			dispatch: async (command: { type: string }) => {
				events.push(`dispatch:${command.type}`);
				const index = dispatchCount++;
				const next = index < results.length ? results[index] : true;
				if (next instanceof Error) throw next;
				return next;
			},
		},
		getProject: async () => {
			events.push("getProject");
			return { id: "rust-truth" };
		},
		hydrate: async (project: Record<string, unknown>) => {
			events.push("hydrate");
			hydrated.push(project);
		},
		reportError: (error: unknown) => {
			reported.push(error);
		},
	};
	return { deps, events, reported, hydrated };
}

const dragCmds = () => [moveClip("c1", 100), moveClip("c2", 200), moveClip("c3", 300)];

test("drag uses one mailbox batch and reconciles a rejected batch", async () => {
	for (const outcome of [true, false, null, new Error("ipc")]) {
		const { deps, events, reported, hydrated } = makeMirrorDeps([]);
		const router = Object.assign(deps.router, {
			batchCommands: async (commands: readonly unknown[]) => {
				events.push(`batch:${commands.length}`);
				if (outcome instanceof Error) throw outcome;
				return outcome;
			},
		});
		await mirrorGestureToNativeWithDeps(dragCmds(), { ...deps, router } as never);
		assert.deepEqual(events, outcome === true ? ["batch:3"] : ["batch:3", "getProject", "hydrate"]);
		assert.equal(reported.length, outcome === true ? 0 : 1);
		assert.equal(hydrated.length, outcome === true ? 0 : 1);
	}
});

test("EA-04: successful drag commits the batch and recovers nothing", async () => {
	const { deps, events, reported, hydrated } = makeMirrorDeps([true, true, true]);
	await mirrorGestureToNativeWithDeps(dragCmds(), deps as never);
	assert.deepEqual(events, [
		"begin",
		"dispatch:MOVE_CLIP",
		"dispatch:MOVE_CLIP",
		"dispatch:MOVE_CLIP",
		"end",
	]);
	assert.deepEqual(reported, []);
	assert.deepEqual(hydrated, [], "no hydration on the success path");
});

test("EA-04: native false cancels with restore and hydrates exactly once", async () => {
	const { deps, events, reported, hydrated } = makeMirrorDeps([true, false, true]);
	await mirrorGestureToNativeWithDeps(dragCmds(), deps as never);
	assert.deepEqual(events, [
		"begin",
		"dispatch:MOVE_CLIP",
		"dispatch:MOVE_CLIP",
		"cancel:true",
		"getProject",
		"hydrate",
	], "no batchEnd on decline; later commands never dispatch");
	assert.equal(reported.length, 1, "the decline is reported once");
	assert.match(String((reported[0] as Error)?.message ?? reported[0]), /declined MOVE_CLIP/);
	assert.equal(hydrated.length, 1, "recovery hydrates exactly once");
});

test("EA-04: native null cancels with restore and hydrates exactly once", async () => {
	const { deps, events, reported, hydrated } = makeMirrorDeps([null, true, true]);
	await mirrorGestureToNativeWithDeps(dragCmds(), deps as never);
	assert.deepEqual(events, [
		"begin",
		"dispatch:MOVE_CLIP",
		"cancel:true",
		"getProject",
		"hydrate",
	], "null (not sent) must not reach batchEnd either");
	assert.equal(reported.length, 1);
	assert.equal(hydrated.length, 1);
});

test("EA-04: rejected dispatch cancels with restore and hydrates exactly once", async () => {
	const boom = new Error("ipc down");
	const { deps, events, reported, hydrated } = makeMirrorDeps([true, boom, true]);
	await mirrorGestureToNativeWithDeps(dragCmds(), deps as never);
	assert.deepEqual(events, [
		"begin",
		"dispatch:MOVE_CLIP",
		"dispatch:MOVE_CLIP",
		"cancel:true",
		"getProject",
		"hydrate",
	]);
	assert.equal(reported.length, 1);
	assert.equal(reported[0], boom, "the original rejection is reported verbatim");
	assert.equal(hydrated.length, 1, "recovery executes at most once per failed drag");
});

test("EA-04: a failing batchCancel does not block or repeat recovery", async () => {
	const { deps, events, hydrated } = makeMirrorDeps([false]);
	deps.router.batchCancel = async () => {
		events.push("cancel:true");
		throw new Error("cancel failed");
	};
	await mirrorGestureToNativeWithDeps(dragCmds(), deps as never);
	assert.equal(hydrated.length, 1, "hydrate still runs exactly once after a failed cancel");
	assert.equal(events.filter((e) => e.startsWith("cancel")).length, 1);
});

test("D12: cancelDrag rolls the batch back to the pre-drag snapshot", () => {
	const cancel = code.slice(
		code.indexOf("const cancelDrag"),
		code.indexOf("const finalizeDrag"),
	);
	assert.match(cancel, /engineStore\.cancelBatch\(session\.snapshot\)/);
});
