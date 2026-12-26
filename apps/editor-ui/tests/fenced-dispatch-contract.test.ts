/**
 * tests/fenced-dispatch-contract.test.ts
 *
 * Verifies Priority A — Fenced dispatch integration across:
 *   - createNativeContentRouter.dispatchFenced
 *   - createEditorDispatcher (dispatch-facade.ts)
 *   - Epoch & revision fence advancement, NoOp, StateDiverged resync,
 *     and timeout/unknown receipt lookup + envelope resynchronization.
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
	createNativeContentRouter,
	type FencedDispatchResponse,
	type ProjectEnvelope,
	type ReceiptLookup,
} from "../src/features/editor/bridge/native-content-driver";
import { createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import { setProjectName } from "../src/features/editor/engine/commands";

test("dispatchFenced bootstraps envelope, advances fence on commit, and preserves fence on noOp", async () => {
	const epoch = "11111111-1111-4111-8111-111111111111";
	const seenCalls: Array<{ cmd: string; args?: Record<string, unknown> }> = [];
	let serverRev = 3;

	const router = createNativeContentRouter(<T>(cmd: string, args?: Record<string, unknown>) => {
		seenCalls.push({ cmd, args });
		if (cmd === "octavius_project_envelope") {
			const env: ProjectEnvelope = {
				fence: { epoch, revision: serverRev },
				project: { name: "Initial" },
			};
			return Promise.resolve(env as unknown as T);
		}
		if (cmd === "octavius_dispatch_fenced") {
			const expected = args?.expectedFence as { epoch: string; revision: number };
			assert.equal(expected.epoch, epoch);
			assert.equal(expected.revision, serverRev);
			const nextRev = serverRev === 3 ? 4 : 4;
			const applied = serverRev === 3;
			serverRev = nextRev;
			const res: FencedDispatchResponse = {
				applied,
				fence: { epoch, revision: nextRev },
				receipt: {
					transaction: String(args?.transactionId),
					commandTag: "SET_PROJECT_NAME",
					payloadDigest: 123,
					base: expected,
					result: { epoch, revision: nextRev },
					outcome: applied ? "committed" : "noOp",
				},
				changed: applied ? ["project"] : [],
			};
			return Promise.resolve(res as unknown as T);
		}
		throw new Error(`unexpected command ${cmd}`);
	});

	const first = await router.dispatchFenced!(setProjectName("A"));
	assert.equal(first.status, "applied");
	if (first.status === "applied") {
		assert.equal(first.fence.revision, 4);
	}

	const second = await router.dispatchFenced!(setProjectName("A"));
	assert.equal(second.status, "noop");
	if (second.status === "noop") {
		assert.equal(second.fence.revision, 4);
	}
	assert.equal(seenCalls.filter((c) => c.cmd === "octavius_project_envelope").length, 1);
});

test("dispatchFenced rejects stale fence (stateDiverged) and resynchronizes from envelope", async () => {
	const epoch1 = "11111111-1111-4111-8111-111111111111";
	const epoch2 = "22222222-2222-4222-8222-222222222222";
	let envelopeCalls = 0;
	const hydratedProjects: Array<Record<string, unknown>> = [];
	const reportedErrors: unknown[] = [];

	const router = createNativeContentRouter(<T>(cmd: string): Promise<T> | null => {
		if (cmd === "octavius_project_envelope") {
			envelopeCalls++;
			const env: ProjectEnvelope =
				envelopeCalls === 1
					? { fence: { epoch: epoch1, revision: 1 }, project: { name: "Old" } }
					: { fence: { epoch: epoch2, revision: 5 }, project: { name: "Authoritative" } };
			return Promise.resolve(env as unknown as T);
		}
		if (cmd === "octavius_dispatch_fenced") {
			return Promise.reject({ code: "stateDiverged", message: "stale fence", retryable: true });
		}
		throw new Error(`unexpected command ${cmd}`);
	});

	const dispatch = createEditorDispatcher(() => {}, {
		isShell: () => true,
		isAuthority: () => true,
		router,
		reportError: (e) => reportedErrors.push(e),
		hydrateEnvelope: (p) => hydratedProjects.push(p),
	});

	const result = await dispatch(setProjectName("Stale"));
	assert.equal(result, false);
	assert.equal(envelopeCalls, 2);
	assert.deepEqual(hydratedProjects, [{ name: "Authoritative" }]);
	assert.equal(reportedErrors.length, 1);
});

test("dispatchFenced queries receipt on timeout and resynchronizes when outcome is unknown", async () => {
	const epoch = "33333333-3333-4333-8333-333333333333";
	let statusQueried = false;
	const resynced: Array<Record<string, unknown>> = [];

	const router = createNativeContentRouter(<T>(cmd: string): Promise<T> | null => {
		if (cmd === "octavius_project_envelope") {
			const env: ProjectEnvelope = {
				fence: { epoch, revision: 2 },
				project: { name: "Recovered" },
			};
			return Promise.resolve(env as unknown as T);
		}
		if (cmd === "octavius_dispatch_fenced") {
			return Promise.reject(new Error("IPC transport timeout"));
		}
		if (cmd === "octavius_transaction_status") {
			statusQueried = true;
			const lookup: ReceiptLookup = "unknown";
			return Promise.resolve(lookup as unknown as T);
		}
		throw new Error(`unexpected command ${cmd}`);
	});

	const outcome = await router.dispatchFenced!(setProjectName("Timeout"), {
		onResync: (env) => resynced.push(env.project),
	});
	assert.equal(statusQueried, true);
	assert.equal(outcome.status, "unknown");
	if (outcome.status === "unknown") {
		assert.equal(outcome.resynced, true);
	}
	assert.deepEqual(resynced, [{ name: "Recovered" }]);
});

test("batchCommands sends one atomic request and retains the returned fence", async () => {
	const epoch = "44444444-4444-4444-8444-444444444444";
	let serverRev = 1;
	const calls: string[] = [];

	const router = createNativeContentRouter(<T>(cmd: string, args?: Record<string, unknown>) => {
		calls.push(cmd);
		if (cmd === "octavius_project_envelope") {
			return Promise.resolve({ fence: { epoch, revision: serverRev }, project: {} } as unknown as T);
		}
		if (cmd === "octavius_dispatch_batch_fenced") {
			assert.equal((args?.commands as unknown[]).length, 2);
			assert.deepEqual(args?.expectedFence, { epoch, revision: 1 });
			serverRev = 2;
			const res: FencedDispatchResponse = {
				applied: true,
				fence: { epoch, revision: serverRev },
				receipt: {
					transaction: String(args?.transactionId),
					commandTag: "SET_PROJECT_NAME",
					payloadDigest: 1,
					base: { epoch, revision: serverRev },
					result: { epoch, revision: serverRev },
					outcome: "committed",
				},
				changed: ["project"],
			};
			return Promise.resolve(res as unknown as T);
		}
		throw new Error(`unexpected command ${cmd}`);
	});

	const applied = await router.batchCommands!([setProjectName("Batch1"), setProjectName("Batch2")]);
	assert.equal(applied, true);
	assert.deepEqual(calls, [
		"octavius_project_envelope",
		"octavius_dispatch_batch_fenced",
	]);
});
