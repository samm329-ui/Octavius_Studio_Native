/**
 * tests/project-switch-barrier.test.ts
 *
 * TL-D14 / B7.2: a project switch (Open / New / agent restore) replaces both
 * stores, so it is one transition with an explicit ordering contract:
 *
 *   1. commands already in the native mailbox run BEFORE the switch IPC
 *      (the switch is enqueued on the same FIFO mailbox, TL-D14 / B1);
 *   2. editor dispatches are REFUSED between "native replaced" and "TS
 *      hydrated" - a command built against the outgoing project must never
 *      mutate the incoming one;
 *   3. the barrier clears even when the transition fails;
 *   4. stragglers from direct router callers are cancelled by the epoch fence
 *      that hydration performs;
 *   5. an open undo batch is safe: the switch runs between its commands and
 *      its close (the Rust store resets batch depth on replace).
 *
 * RUN: node --import tsx --test tests/project-switch-barrier.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
	createNativeContentRouter,
	type NativeInvoke,
} from "../src/features/editor/bridge/native-content-driver";
import { createNativePersistenceClient } from "../src/features/editor/bridge/native-persistence-client";
import { createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import {
	isProjectSwitchInProgress,
	runProjectSwitch,
} from "../src/features/editor/bridge/project-switch";
import { moveClip, setPlayhead } from "../src/features/editor/engine/commands";
import { ProjectionTransactions, nativeProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";
import { nativeAiTest } from "./ai-native-fixture";
import type { ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";

function deferred<T = void>() {
	let resolve!: (value: T) => void;
	const promise = new Promise<T>((res) => {
		resolve = res;
	});
	return { promise, resolve };
}

test("dispatches are refused while a project switch is in progress and resume after", async () => {
	const local: string[] = [];
	const native: string[] = [];
	const projection = new ProjectionTransactions<ProjectEnvelope>({
		read: async () => ({ fence: { epoch: "test", revision: 0 }, project: {} }), apply: () => {}, generation: () => 0,
		switching: isProjectSwitchInProgress, report: () => {},
	});
	const dispatcher = createEditorDispatcher(
		(command) => {
			local.push(command.type);
		},
		{
			projection,
			isShell: () => true,
			isAuthority: () => true,
			router: {
				dispatch: async (command) => {
					native.push(command.type);
					return true;
				},
			},
			reportError: () => {},
		},
	);

	await runProjectSwitch(async () => {
		assert.equal(isProjectSwitchInProgress(), true);
		// Neither leg may run: the local mirror is about to be replaced too.
		assert.equal(await dispatcher(moveClip("c1", 500)), false);
		assert.deepEqual(local, []);
		assert.deepEqual(native, []);
	});

	assert.equal(isProjectSwitchInProgress(), false);
	assert.equal(await dispatcher(moveClip("c1", 500)), true);
	assert.deepEqual(local, [], "content is projected from native truth");
	assert.deepEqual(native, ["MOVE_CLIP"]);
	nativeProjectionTransactions.reset();
});

nativeAiTest("a failed switch reconciles native truth before editing resumes", async () => {
	await assert.rejects(() => runProjectSwitch(async () => {
		assert.equal(nativeProjectionTransactions.isEditingBlocked(), true);
		throw new Error("load failed");
	}), /load failed/);
	assert.equal(await nativeProjectionTransactions.waitForReconciled(), true);
	assert.equal(nativeProjectionTransactions.isEditingBlocked(), false);
});

test("the barrier clears even when the transition fails", async () => {
	await assert.rejects(
		() =>
			runProjectSwitch(async () => {
				throw new Error("load failed");
			}),
		/load failed/,
	);
	assert.equal(isProjectSwitchInProgress(), false);
});

test("Open is mailbox-ordered behind an in-flight command (never interleaved)", async () => {
	const gate = deferred<void>();
	const log: string[] = [];
	const invoke: NativeInvoke = <T,>(command: string) => {
		if (command === "octavius_dispatch") {
			return gate.promise.then(() => {
				log.push("dispatch:done");
				return true as T;
			});
		}
		log.push(`ipc:${command}`);
		return Promise.resolve({} as T);
	};
	const router = createNativeContentRouter(invoke);
	const client = createNativePersistenceClient(invoke, (operation) =>
		router.enqueuePersistence(operation),
	);

	const inFlight = router.dispatch(setPlayhead(100));
	const opened = client.loadProject("token");

	await Promise.resolve();
	await Promise.resolve();
	assert.deepEqual(log, [], "the load must wait for the in-flight dispatch");

	gate.resolve();
	await inFlight;
	await opened;
	assert.deepEqual(log, ["dispatch:done", "ipc:octavius_project_load"]);
});

test("the router refuses direct sends during a switch (gesture callers bypass the facade)", async () => {
	const sent: string[] = [];
	const invoke: NativeInvoke = <T,>(command: string) => {
		sent.push(command);
		return Promise.resolve(true as T);
	};
	const router = createNativeContentRouter(invoke);

	await runProjectSwitch(async () => {
		// `null` = no native leg, the honest signal for a command not sent.
		assert.equal(await router.dispatch(setPlayhead(1)), null);
	});
	assert.deepEqual(sent, []);

	assert.equal(await router.dispatch(setPlayhead(1)), true);
	assert.deepEqual(sent, ["octavius_dispatch"]);
});

test("a switch runs between an open batch's commands and its close", async () => {
	const gate = deferred<void>();
	const log: string[] = [];
	const invoke: NativeInvoke = <T,>(command: string) => {
		if (command === "octavius_dispatch") {
			return gate.promise.then(() => {
				log.push("dispatch");
				return true as T;
			});
		}
		log.push(`ipc:${command}`);
		return Promise.resolve(null as T);
	};
	const router = createNativeContentRouter(invoke);
	const client = createNativePersistenceClient(invoke, (operation) =>
		router.enqueuePersistence(operation),
	);

	const begun = router.batchBegin();
	const edited = router.dispatch(setPlayhead(1));
	const opened = client.loadProject("token");
	const closed = router.batchEnd();

	gate.resolve();
	await Promise.all([begun, edited, opened, closed]);
	assert.deepEqual(log, [
		"ipc:octavius_batch_begin",
		"dispatch",
		"ipc:octavius_project_load",
		"ipc:octavius_batch_end",
	]);
});

test("a straggler enqueued during the switch is cancelled by the completion fence", async () => {
	const gate = deferred<void>();
	const log: string[] = [];
	const invoke: NativeInvoke = <T,>(command: string) => {
		if (command === "octavius_dispatch") {
			return gate.promise.then(() => {
				log.push("straggler");
				return true as T;
			});
		}
		return Promise.resolve(null as T);
	};
	const router = createNativeContentRouter(invoke);

	const switching = router.enqueuePersistence(() => gate.promise);
	// A direct router caller slips past the barrier...
	const straggler = router.dispatch(setPlayhead(1));
	// ...and the hydration completion performs the epoch fence.
	router.resetForProjectSwitch?.();
	gate.resolve();

	await switching;
	assert.equal(await straggler, null);
	assert.deepEqual(log, [], "the straggler must never run");
});
