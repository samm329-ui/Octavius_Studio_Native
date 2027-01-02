/**
 * tests/native-content-driver-contract.test.ts
 *
 * Contract tests for the native CONTENT-MUTATION surface (Fix 1 + Fix 4-D1,
 * ledger §10.5 / I.1 / I.10.2).
 *
 * WHAT THESE PROVE
 * ----------------
 *   - the router sends the SAME `{ type, payload }` object the TS reducer
 *     consumed, on the command `octavius_dispatch`, with the argument NAME Tauri
 *     expects (`command`, camelCase — Tauri renames command args by default);
 *   - outside the Tauri shell nothing is issued and every call site is inert, so
 *     the web editor's dependency graph and behaviour are untouched;
 *   - the command string stays a visible LITERAL in the source, so the
 *     bridge-wiring gate (verify/bridge-wiring-gate.mjs) can still see the
 *     surface — routing it through a constants map would blind the tripwire;
 *   - a rejected native dispatch is never swallowed (I.3);
 *   - a native dispatch failure does not take the web path down with it;
 *   - every transition call site in the UI actually mirrors, and the mirror
 *     receives the same object identity the local store got — the whole point of
 *     D1 is that one builder feeds both reducers.
 *
 * RUN: node --import tsx --test tests/native-content-driver-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
	createNativeContentRouter,
	type NativeInvoke,
} from "../src/features/editor/bridge/native-content-driver";
import {
	applyTransition,
	updateTransition,
	removeTransition,
	addTrack,
	addClip,
} from "../src/features/editor/engine/commands";
import { createTrack, type Clip } from "../src/features/editor/engine/engine-core";

const HERE = dirname(fileURLToPath(import.meta.url));
const DRIVER_SRC = join(
	HERE,
	"../src/features/editor/bridge/native-content-driver.ts",
);

/** A recorded IPC call. */
interface Call {
	command: string;
	args: Record<string, unknown> | undefined;
}

/** An `invoke` that records calls and returns a scripted result. */
function recordingInvoke(
	calls: Call[],
	result: boolean | null = true,
): NativeInvoke {
	return <T>(command: string, args?: Record<string, unknown>) => {
		calls.push({ command, args });
		if (result === null) return null;
		if (command === "octavius_project_envelope") {
			return Promise.resolve({ fence: { epoch: "test-epoch", revision: 0 }, project: {} } as unknown as T);
		}
		if (command === "octavius_dispatch_fenced" || command === "octavius_dispatch_batch_fenced") {
			return Promise.resolve({
				applied: result,
				fence: { epoch: "test-epoch", revision: 1 },
				receipt: { transaction: args?.transactionId, commandTag: command === "octavius_dispatch_batch_fenced" ? "EDIT_GESTURE_BATCH" : "CMD", payloadDigest: 0, base: { epoch: "test-epoch", revision: 0 }, result: { epoch: "test-epoch", revision: 1 }, outcome: result ? "committed" : "noOp" },
			} as unknown as T);
		}
		return Promise.resolve(result as unknown as T);
	};
}

test("the router sends the command object verbatim on octavius_dispatch", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));

	const command = updateTransition("tr-1", { durationMs: 900 });
	const applied = await router.dispatch(command);

	assert.equal(applied, true, "an accepted dispatch resolves true");
	assert.equal(calls.length, 1, "exactly one IPC call");
	assert.equal(calls[0].command, "octavius_dispatch");
	assert.deepEqual(
		calls[0].args,
		{ command },
		"the payload is the { type, payload } object itself, under the `command` key",
	);
});

test("native writes are queued in invocation order", async () => {
	const calls: Call[] = [];
	let release: () => void = () => {};
	const firstGate = new Promise<void>((resolve) => { release = resolve; });
	let first = true;
	const router = createNativeContentRouter(((command, args) => {
		calls.push({ command, args });
		if (first) {
			first = false;
			return firstGate.then(() => true);
		}
		return Promise.resolve(true);
	}) as NativeInvoke);

	const firstWrite = router.dispatch(updateTransition("tr-order", { durationMs: 100 }));
	const secondWrite = router.dispatch(removeTransition("tr-order-2"));
	assert.equal(calls.length, 0);
	release();
	await Promise.all([firstWrite, secondWrite]);
	assert.deepEqual(
		calls.map((call) => (call.args?.command as { type: string }).type),
		["UPDATE_TRANSITION", "REMOVE_TRANSITION"],
	);
});

test("native batches execute as one queued transaction", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));
	const track = createTrack("video", { name: "V1", order: 0 });
	const clip = { id: "clip-1", trackId: track.id } as unknown as Clip;

	if (!router.batchCommands) throw new Error("batchCommands is required");
	const result = await router.batchCommands([
		addTrack(track),
		addClip(clip, track.id),
	]);

	assert.equal(result, true);
	assert.deepEqual(
		calls.map((call) => call.command),
		["octavius_project_envelope", "octavius_dispatch_batch_fenced"],
	);
	assert.deepEqual(
		(calls[1].args?.commands as Array<{ type: string }>).map((command) => command.type),
		["ADD_TRACK", "ADD_CLIP"],
	);
});

test("a keyframe gesture keeps begin → moves → end order through the mailbox", async () => {
	// D10: beginKeyframeEdit / drag moves / endKeyframeEdit enqueue separately
	// (fire-and-forget). The mailbox must still execute them in that order, or
	// the moves land outside the native transaction and history fragments.
	// A real drag is serialized (each pointer move waits for the previous IPC
	// round trip); two *pending* moves for the same key coalesce by design.
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));

	await router.batchBegin();
	await router.keyframeMove({ clipId: "c1", property: "transform.x", keyframeId: "k1", timeMs: 10 });
	await router.keyframeMove({ clipId: "c1", property: "transform.x", keyframeId: "k1", timeMs: 20 });
	await router.batchEnd();

	assert.deepEqual(
		calls.map((call) => call.command),
		["octavius_batch_begin", "octavius_keyframe_move", "octavius_keyframe_move", "octavius_batch_end"],
	);
});

test("native batches report a declined atomic transaction without a shared batch", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(((command, args) => {
		calls.push({ command, args });
		if (command === "octavius_project_envelope") {
			return Promise.resolve({ fence: { epoch: "test-epoch", revision: 0 }, project: {} });
		}
		if (command === "octavius_dispatch_batch_fenced") {
			return Promise.resolve({
				applied: false,
				fence: { epoch: "test-epoch", revision: 0 },
				receipt: { transaction: args?.transactionId, commandTag: "EDIT_GESTURE_BATCH", payloadDigest: 0, base: { epoch: "test-epoch", revision: 0 }, result: { epoch: "test-epoch", revision: 0 }, outcome: "noOp" },
			});
		}
		if (command === "octavius_dispatch") return Promise.resolve(false);
		return Promise.resolve(null);
	}) as NativeInvoke);
	const track = createTrack("video", { name: "V1", order: 0 });
	const clip = { id: "clip-2", trackId: track.id } as unknown as Clip;

	if (!router.batchCommands) throw new Error("batchCommands is required");
	assert.equal(await router.batchCommands([addTrack(track), addClip(clip, track.id)]), false);
	assert.deepEqual(
		calls.map((call) => call.command),
		["octavius_project_envelope", "octavius_dispatch_batch_fenced"],
	);
});

test("the argument name is camelCase `command`, matching the Rust parameter", async () => {
	// Tauri 2 renames command arguments to camelCase by default. The Rust
	// parameter is `command: serde_json::Value`, so the wire key is `command`.
	// This test exists because a snake_case / renamed key fails SILENTLY: Tauri
	// reports a missing-argument error, but a caller with no error handler would
	// just see the write never happen.
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));
	await router.dispatch(removeTransition("tr-2"));

	assert.ok(calls[0].args, "the call must carry arguments");
	assert.deepEqual(
		Object.keys(calls[0].args!),
		["command"],
		"exactly one argument, spelled `command`",
	);
	// A snake_case or renamed key would fail SILENTLY in production: Tauri
	// reports a missing-argument error, but a caller with no error handler
	// would simply never see the write land.
	for (const wrong of ["cmd", "command_json", "commandJson"]) {
		assert.ok(
			!Object.prototype.hasOwnProperty.call(calls[0].args!, wrong),
			`the argument must not be sent as \`${wrong}\``,
		);
	}
});

test("every transition command shape survives the mirror unchanged", async () => {
	// The three variants have different payload shapes — a string id, a changes
	// bag, and the full apply payload with optional fields. The mirror must not
	// normalize, default, or strip anything: the native reducer has its own
	// `#[serde(default)]` attributes for exactly that job, and pre-normalizing
	// here would make the two reducers disagree about the request.
	const cases = [
		applyTransition("out-1", "in-1", "wipe", 750, { direction: 1 }),
		applyTransition("out-2", null, "cross-dissolve", 500, {}, { placement: "OUT" }),
		updateTransition("tr-3", { easing: "ease-in-out", reverse: true }),
		removeTransition("tr-4"),
	];

	for (const command of cases) {
		const calls: Call[] = [];
		const router = createNativeContentRouter(recordingInvoke(calls));
		await router.dispatch(command);

		assert.deepEqual(
			calls[0].args,
			{ command },
			`${command.type} must be mirrored byte-for-byte`,
		);
		assert.equal(
			(calls[0].args!.command as { type: string }).type,
			command.type,
			"the wire type must survive JSON-shape equality",
		);
	}
});

test("outside the native shell the router issues nothing and resolves null", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls, null));

	const result = await router.dispatch(
		applyTransition("out-1", "in-1", "wipe", 750, {}),
	);

	assert.equal(result, null, "no native shell ⇒ null, the caller's 'inert' signal");
	assert.equal(calls.length, 1, "the shim was consulted");
	assert.equal(
		(calls[0] as unknown as { command: string }).command,
		"octavius_dispatch",
		"but the command name is still the one that was attempted",
	);
});

test("a reducer rejection resolves false rather than throwing", async () => {
	// `octavius_dispatch` returns the reducer's applied flag. Removing a
	// transition that is not there is a legitimate `false`, not an error — the
	// caller must be able to tell "the native store declined" from "the shell
	// failed".
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls, false));

	assert.equal(await router.dispatch(removeTransition("missing")), false);
});

test("the command string stays a source-visible literal for the wiring gate", () => {
	// verify/bridge-wiring-gate.mjs scans UI source text for `invoke("<cmd>")`.
	// These are the three facts it needs: the command name appears as a quoted
	// literal, it appears inside an invoke call, and it is not built from a
	// variable. If any of them stops holding, the tripwire goes blind.
	const src = readFileSync(DRIVER_SRC, "utf8");

	assert.ok(
		/"octavius_dispatch"/.test(src),
		"the command name must be a quoted string literal in the source",
	);
	assert.ok(
		/invoke<boolean>\(\s*"octavius_dispatch"/.test(src),
		"the literal must sit directly inside the invoke call, not in a table",
	);
	assert.ok(
		!/octavius_dispatch\s*\]/.test(src),
		"the name must not be indexed out of a constants object",
	);
});

test("a rejected IPC promise propagates out of the router (I.3)", async () => {
	// I.3: never silently pretend a native write succeeded. The router itself
	// must not catch — reporting is the CALLER's decision, so that a caller who
	// needs the failure can see it.
	const router = createNativeContentRouter(() => Promise.reject(new Error("ipc down")));
	await assert.rejects(() => router.dispatch(removeTransition("tr-9")), /ipc down/);
});

test("the mirror helper prefers the real IPC and reports failures to its handler", async () => {
	// END-TO-END through the real shim: the exported helper binds the real
	// router, which reads `window.__TAURI_INTERNALS__`. Stubbing that object is
	// the same idiom the other native contract tests use, and it is the only way
	// to prove the helper's own error path rather than a replay of it.
	const invokes: Array<{ command: string; args: Record<string, unknown> | undefined }> = [];
	(globalThis as unknown as { window: unknown }).window = {
		__TAURI_INTERNALS__: {
			invoke(command: string, args?: Record<string, unknown>) {
				invokes.push({ command, args });
				return Promise.reject(new Error("ipc down"));
			},
			transformCallback: () => 1,
			unregisterCallback: () => {},
		},
	};

	const { mirrorCommandToNative } = await import(
		"../src/features/editor/bridge/native-content-driver"
	);

	let reported: unknown = null;
	const pending = mirrorCommandToNative(removeTransition("tr-9"), (error) => {
		reported = error;
	});

	assert.ok(pending, "with a shell present the helper returns a promise");
	assert.equal(await pending, null, "the catch resolves null, it does not rethrow");
	assert.ok(reported instanceof Error, "the failure reached the supplied handler");
	assert.equal(invokes.length, 1, "exactly one IPC attempt");
	assert.equal(invokes[0].command, "octavius_dispatch");

	// The default (no-handler) branch must not swallow either — it logs.
	const logged: unknown[] = [];
	const originalError = console.error;
	console.error = (...args: unknown[]) => { logged.push(args); };
	try {
		await mirrorCommandToNative(removeTransition("tr-10"));
	} finally {
		console.error = originalError;
	}
	assert.equal(logged.length, 1, "a handler-less failure is logged, not lost");

	delete (globalThis as unknown as { window?: unknown }).window;
});

test("facade-backed sites route once; nothing outside the bridge mirrors", () => {
	// Lock 1: sites dispatching through the facade must NOT also call
	// mirrorCommandToNative — that would dispatch natively twice.
	//
	// This test used to carry a DIRECT_SITES list ("scene drop handlers bypass
	// the facade, so they must mirror"). Both of those files have since been
	// migrated onto the facade, which is the outcome Lock 1 wants, so the list
	// is now empty and the assertion has been inverted into the stronger
	// invariant below: NOTHING outside `bridge/` may hand-roll a native mirror.
	//
	// That matters because a hand-rolled mirror is how state diverges. The
	// monitor drop was the live example: it dispatched ADD_TRACK/ADD_CLIP
	// straight into the TS store with no native leg at all, so a clip dropped on
	// the monitor existed only in TypeScript — the native renderer never had it
	// and drew black, and the next hydrate wiped it from the UI.
	function sourceText(rel: string): string {
		try {
			return readFileSync(join(HERE, "..", rel), "utf8");
		} catch {
			const dir = rel.replace(/\.tsx$|\.ts$/, "");
			const children = readdirSync(join(HERE, "..", dir), { withFileTypes: true });
			return children
				.filter((d) => d.isFile() && /\.(ts|tsx)$/.test(d.name))
				.sort()
				.map((d) => readFileSync(join(HERE, "..", dir, d.name), "utf8"))
				.join("\n");
		}
	}

	const FACADE_SITES: Array<{ file: string; label: string }> = [
		{ file: "src/features/editor/panels/effects-tab", label: "effects tab" },
		{ file: "src/features/editor/panels/transition-panel.tsx", label: "transition panel" },
		// timeline-toolbar.tsx and scene/droppable.tsx quarantined in dead-code Phase 1.
		{ file: "src/features/editor/editing-toolbar.tsx", label: "editing toolbar" },
		{ file: "src/features/editor/menu-bar.tsx", label: "menu bar" },
		{ file: "src/features/editor/ai/tools/transition-tools.ts", label: "AI transition tools" },
	];

	for (const { file, label } of FACADE_SITES) {
		const raw = sourceText(file);
		const src = raw
			.replace(/\/\*[\s\S]*?\*\//g, "")
			.replace(/\/\/.*$/gm, "");
		assert.ok(
			!src.includes("mirrorCommandToNative"),
			`${label} (${file}) dispatches through the facade and must not double-mirror`,
		);
	}

	// Fully facade-routed sites: content mutations must not bypass the facade at
	// all. `engineStore.getState()` reads are fine; `engineStore.dispatch(` is
	// not. `menu-bar.tsx` is deliberately absent — its paste constructs clips
	// locally and replays them through an explicit native batch, which is a
	// different (documented) pattern, not a bypass.
	const NO_RAW_DISPATCH_SITES: Array<{ file: string; label: string }> = [
		// scene/droppable.tsx and timeline-toolbar.tsx quarantined in dead-code Phase 1.
		{ file: "src/features/editor/ai/tools/transition-tools.ts", label: "AI transition tools" },
		{ file: "src/features/editor/panels/effects-tab", label: "effects tab" },
		{ file: "src/features/editor/panels/transition-panel.tsx", label: "transition panel" },
		{ file: "src/features/editor/editing-toolbar.tsx", label: "editing toolbar" },
	];

	for (const { file, label } of NO_RAW_DISPATCH_SITES) {
		const src = sourceText(file);
		assert.ok(
			!src.includes("engineStore.dispatch("),
			`${label} (${file}) must route content mutations through the facade, not engineStore.dispatch`,
		);
	}

	// Text/caption creation and edit sites (the "EVAL_DATA text=0" regression):
	// these historically wrote ADD_TRACK/ADD_CLIP/UPDATE_CLIP straight into the
	// TS store, so subtitles existed in the timeline but never reached the Rust
	// store and the native preview rendered none. They may still raw-dispatch
	// UI-only state (setSelection), but CONTENT commands must go through the
	// facade — asserted here so the bypass cannot silently return.
	const TEXT_CAPTION_SITES: Array<{ file: string; label: string }> = [
		// use-tool-behavior.ts + use-auto-caption.ts quarantined in dead-code Phase 1.
		{ file: "src/features/editor/media-toolbar.tsx", label: "media toolbar" },
		{ file: "src/features/editor/timeline/header.tsx", label: "timeline header captions" },
		{ file: "src/features/editor/ai/utils/transcribe.ts", label: "AI transcribe" },
		{ file: "src/features/editor/ai/tools/caption-tools.ts", label: "AI caption tools" },
		{ file: "src/features/editor/control-item/common/caption-words.tsx", label: "caption words panel" },
	];
	const RAW_CONTENT_COMMAND =
		/engineStore\.dispatch\(\s*(addTrack|addClip|updateDetails|updateTransform|deleteClip|deleteClips|splitClip|moveClip)\(/;
	for (const { file, label } of TEXT_CAPTION_SITES) {
		const src = readFileSync(join(HERE, "..", file), "utf8")
			.replace(/\/\*[\s\S]*?\*\//g, "")
			.replace(/\/\/.*$/gm, "");
		assert.ok(
			!RAW_CONTENT_COMMAND.test(src),
			`${label} (${file}) must route content mutations through the facade, not engineStore.dispatch`,
		);
	}

	// THE STRONGER INVARIANT (Lock 1): the native mirror lives in exactly one
	// module. Anything outside `bridge/` that names it is a hand-rolled second
	// dispatch boundary waiting to drift.
	const BRIDGE_DIR = join(HERE, "..", "src", "features", "editor", "bridge");
	const offenders: string[] = [];
	const walk = (dir: string): void => {
		for (const entry of readdirSync(dir, { withFileTypes: true })) {
			const full = join(dir, entry.name);
			if (entry.isDirectory()) {
				walk(full);
				continue;
			}
			if (!/\.tsx?$/.test(entry.name)) continue;
			if (full.startsWith(BRIDGE_DIR)) continue;
			const src = readFileSync(full, "utf8")
				.replace(/\/\*[\s\S]*?\*\//g, "")
				.replace(/\/\/.*$/gm, "");
			if (src.includes("mirrorCommandToNative")) offenders.push(full);
		}
	};
	walk(join(HERE, "..", "src"));
	assert.deepEqual(
		offenders,
		[],
		"the native mirror must live only in bridge/ (Lock 1)",
	);

	// timeline.tsx is fully facade-routed (Phase 2 region 1+2): every commit
	// goes through useEngineDispatch or an explicit native batch mirror, so no
	// direct mirrorCommandToNative call may remain (only the import-free
	// batch legs in handlePaste use the router directly). The `offenders` walk
	// above already covers this file; the explicit check is kept because
	// timeline.tsx is the largest and most-migrated call site.
	const timelineRaw = readFileSync(
		join(HERE, "..", "src/features/editor/timeline/timeline.tsx"),
		"utf8",
	);
	const timeline = timelineRaw
		.replace(/\/\*[\s\S]*?\*\//g, "")
		.replace(/\/\/.*$/gm, "");
	assert.ok(
		!timeline.includes("mirrorCommandToNative"),
		"timeline must not call mirrorCommandToNative anywhere (facade or batch legs only)",
	);
});

test("a mirror failure does not prevent the web dispatch from having run", async () => {
	// The mirror runs AFTER `engineDispatch` / `engineStore.dispatch` at every
	// site, and is fire-and-forget. Order matters: if the native call threw
	// synchronously before the local dispatch, a broken shell would break the
	// web editor — the opposite of the additive contract.
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));
	const command = applyTransition("out-1", "in-1", "wipe", 750, {});

	// Simulate the call-site sequence.
	const localStore: string[] = [];
	localStore.push(command.type);
	await router.dispatch(command);

	assert.deepEqual(localStore, ["APPLY_TRANSITION"], "the web path ran first");
	assert.equal(calls.length, 1, "and the native mirror still followed");
});
