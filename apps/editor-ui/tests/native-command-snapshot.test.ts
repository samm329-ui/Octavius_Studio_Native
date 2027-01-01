/**
 * tests/native-command-snapshot.test.ts
 *
 * D16: `octavius_dispatch` is serialized LATER than the local dispatch - the
 * command goes into the mailbox and the IPC payload is built when the drain
 * runs. The command object is captured by reference, so a caller that mutates
 * a payload after dispatching changes what Rust receives while the local
 * reducer already applied the original.
 *
 * This exercises the real router over an injected invoke (no Tauri needed):
 * dispatch, mutate synchronously, then let the microtask drain run.
 *
 * RUN: node --import tsx --test tests/native-command-snapshot.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { createNativeContentRouter } from "../src/features/editor/bridge/native-content-driver";
import { setSelection } from "../src/features/editor/engine/commands";

function makeCapturingInvoke() {
	const calls: Array<{ command: string; args?: Record<string, unknown> }> = [];
	const invoke = async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
		calls.push({ command, args });
		if (command === "octavius_project_envelope") {
			return { fence: { epoch: "test-epoch", revision: 0 }, project: {} } as T;
		}
		if (command === "octavius_dispatch_fenced" || command === "octavius_dispatch_batch_fenced") {
			const request = args as { transactionId: string; expectedFence: { epoch: string; revision: number } };
			const fence = { epoch: request.expectedFence.epoch, revision: request.expectedFence.revision + 1 };
			return {
				applied: true,
				fence,
				receipt: { transaction: request.transactionId,
					commandTag: command === "octavius_dispatch_batch_fenced" ? "EDIT_GESTURE_BATCH" : "SET_SELECTION",
					payloadDigest: 0, base: request.expectedFence, result: fence, outcome: "committed" },
			} as T;
		}
		return true as T;
	};
	return { calls, invoke };
}

test("D16: a command mutated after dispatch is serialized in its original form", async () => {
	const { calls, invoke } = makeCapturingInvoke();
	const router = createNativeContentRouter(invoke);

	const command = setSelection(["a"]);
	const pending = router.dispatch(command);
	// The caller keeps editing the array it handed over, before the drain.
	(command as { payload: { clipIds: string[] } }).payload.clipIds.push("b");
	await pending;

	assert.equal(calls.length, 1);
	const sent = (calls[0].args as { command: { payload: { clipIds: string[] } } }).command;
	assert.deepEqual(sent.payload.clipIds, ["a"], "the native leg must see dispatch-time data");
});

test("D16: batchCommands snapshots at call time too", async () => {
	const { calls, invoke } = makeCapturingInvoke();
	const router = createNativeContentRouter(invoke);

	const command = setSelection(["x"]);
	assert.ok(router.batchCommands, "the router exposes the batch path");
	const pending = router.batchCommands([command]);
	(command as { payload: { clipIds: string[] } }).payload.clipIds.push("y");
	await pending;

	const dispatchCall = calls.find((c) => c.command === "octavius_dispatch_batch_fenced");
	assert.ok(dispatchCall, "the batch dispatched the command");
	const sent = (dispatchCall.args as { commands: Array<{ payload: { clipIds: string[] } }> }).commands[0];
	assert.deepEqual(sent.payload.clipIds, ["x"]);
});
