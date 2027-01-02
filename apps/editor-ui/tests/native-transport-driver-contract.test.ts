/**
 * tests/native-transport-driver-contract.test.ts
 *
 * Contract tests for W7.1 — the native transport authority (GATE 1.2's write
 * half, ledger I.10.2 / App. H.11).
 *
 * WHAT THESE PROVE
 * ----------------
 *   - every transport intent maps to the right native command, with the right
 *     argument NAMES (Tauri renames command args to camelCase, so `time_ms` on
 *     the Rust side must be sent as `timeMs` — an easy and silent failure);
 *   - outside the Tauri shell the router issues nothing and the driver is inert;
 *   - the playhead latch is single-writer: while the native clock drives, the web
 *     drivers cannot write, but user intent (`{ force: true }`) still can;
 *   - the call sites stay VISIBLE to the bridge-wiring gate, so the tripwire
 *     cannot be blinded by routing commands through a constants map;
 *   - no timers, and no per-tick project serialization (I.2).
 *
 * RUN: node --import tsx --test tests/native-transport-driver-contract.test.ts
 */

import { test } from "node:test";
import { nativeAiTest } from "./ai-native-fixture";
import { performUndo, performRedo } from "../src/features/editor/bridge/native-history-actions";
import { nativeProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
	createNativeTransportRouter,
	applyNativeTransport,
	driveNativeTransport,
	installNativeTransportDriver,
	isNativeTransportPlayPending,
	isNativeTransportDriving,
	subscribeNativePlayPending,
	uninstallNativeTransportDriver,
	type NativeInvoke,
} from "../src/features/editor/player/native-transport-driver";
import {
	__resetNativePlayheadClockForTests,
	hasNativePlayheadAuthority,
	livePlayheadRef,
	pushLivePlayhead,
	pushNativePlayhead,
	pushPlayheadStore,
	setNativePlayheadAuthority,
	stepNativePlayheadClock,
} from "../src/features/editor/player/live-playhead";
import { adoptTransportAnchor } from "../src/features/editor/player/native-playhead-anchor";
import {
	getVisibleNativePreviewImage,
	installNativePreview,
	publishNativePreviewImage,
	setNativePreviewGate,
	uninstallNativePreview,
} from "../src/features/editor/player/native-preview";
import { engineStore } from "../src/features/editor/engine/engine-core";
import { setPlaying } from "../src/features/editor/engine/commands";
import { stage5Telemetry } from "../src/features/editor/bridge/stage5-telemetry";
import type { NativePlaybackTransport } from "../src/features/editor/player/native-transport";

const HERE = dirname(fileURLToPath(import.meta.url));
const DRIVER_SRC = join(HERE, "../src/features/editor/player/native-transport-driver.ts");

const SAMPLE: NativePlaybackTransport = {
	sequence: 11,
	playing: true,
	playhead_ms: 1234.5,
	playback_rate: 1,
	loop_enabled: false,
	loop_in_ms: 0,
	loop_out_ms: 5000,
};

interface RecordedCall {
	command: string;
	args?: Record<string, unknown>;
}

/** A recording `invoke` that always resolves to `SAMPLE`. */
function recordingInvoke(): {
	calls: RecordedCall[];
	invoke: NativeInvoke;
	setResponse(t: NativePlaybackTransport): void;
} {
	const calls: RecordedCall[] = [];
	let response = SAMPLE;
	const invoke = ((command: string, args?: Record<string, unknown>) => {
		calls.push({ command, args });
		return Promise.resolve(response);
	}) as NativeInvoke;
	return {
		calls,
		invoke,
		setResponse(t) {
			response = t;
		},
	};
}

/** An `invoke` that reports "not in the native shell". */
const absentInvoke: NativeInvoke = () => null;

/**
 * A minimal fake Tauri host: enough for the driver to install (a
 * `transformCallback` id, an event subscription, and a way to deliver a tick).
 */
function installFakeHost(): {
	completeListen(eventId?: number): void;
	deliver(payload: NativePlaybackTransport): void;
	setResponse(payload: NativePlaybackTransport): void;
	teardown(): void;
} {
	const callbacks = new Map<number, (data: unknown) => void>();
	let nextCallbackId = 1;
	let pendingListen: ((id: number) => void) | null = null;
	let response: NativePlaybackTransport = SAMPLE;

	(globalThis as unknown as { window: unknown }).window = {
		__TAURI_INTERNALS__: {
			invoke(command: string): Promise<unknown> {
				if (command === "plugin:event|listen") {
					return new Promise<number>((resolve) => {
						pendingListen = resolve;
					});
				}
				return Promise.resolve(response);
			},
			transformCallback(callback: (data: unknown) => void): number {
				const id = nextCallbackId++;
				callbacks.set(id, callback);
				return id;
			},
			unregisterCallback(id: number): void {
				callbacks.delete(id);
			},
		},
	};

	return {
		completeListen(eventId = 1) {
			const resolve = pendingListen;
			pendingListen = null;
			resolve?.(eventId);
		},
		deliver(payload) {
			// Mirrors `event_initialization_script`'s `{event, payload, id}` envelope.
			for (const callback of callbacks.values()) {
				callback({ event: "octavius://playback-tick", payload, id: 1 });
			}
		},
		setResponse(payload) {
			response = payload;
		},
		teardown() {
			delete (globalThis as unknown as { window?: unknown }).window;
		},
	};
}

/** Drain pending microtasks (the listen promise chain). */
function flush(): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, 0));
}

// ---------------------------------------------------------------------------
// Routing
// ---------------------------------------------------------------------------

test('play issues exactly "octavius_playback_play" with no arguments', async () => {
	const { calls, invoke } = recordingInvoke();
	const router = createNativeTransportRouter(invoke);

	const t = await router.play();

	assert.deepEqual(calls, [{ command: "octavius_playback_play", args: undefined }]);
	assert.deepEqual(t, SAMPLE, "the router returns the command's transport");
});

test('pause issues exactly "octavius_playback_pause"', async () => {
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).pause();
	assert.deepEqual(calls, [{ command: "octavius_playback_pause", args: undefined }]);
});

test("a paused Play response keeps preroll pending until native playback starts", async () => {
	uninstallNativeTransportDriver();
	const host = installFakeHost();
	try {
		installNativeTransportDriver();
		host.completeListen(1);
		await flush();
		host.setResponse({ ...SAMPLE, sequence: 12, playing: false, playhead_ms: 800 });

		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), true);

		host.deliver({ ...SAMPLE, sequence: 13, playing: true, playhead_ms: 800 });
		assert.equal(isNativeTransportPlayPending(), false);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("toggle mirrors the current UI state instead of guessing", async () => {
	const playing = recordingInvoke();
	await createNativeTransportRouter(playing.invoke).toggle(true);
	assert.equal(playing.calls[0].command, "octavius_playback_pause");

	const paused = recordingInvoke();
	await createNativeTransportRouter(paused.invoke).toggle(false);
	assert.equal(paused.calls[0].command, "octavius_playback_play");
});

test("seek with an origin forwards both timeMs and origin", async () => {
	// P1: the origin is what lets a "click stopped playback" report prove
	// whether the pause came from a ruler click or a drag scrub.
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).seek(1234.5, "rulerClick");

	assert.deepEqual(calls, [
		{ command: "octavius_playback_seek", args: { timeMs: 1234.5, origin: "rulerClick" } },
	]);
});

test("timeline click while playing seeks then resumes (no second Play press)", () => {
	// Seek-while-playing contract: paused clicks stay paused, playing clicks
	// resume from the NEW position. The native seek rebases the clock, but the
	// TS handler must not park-then-leave-paused — it seeks, then plays when
	// the pre-click state was playing.
	const src = readFileSync(
		join(HERE, "../src/features/editor/timeline/timeline.tsx"),
		"utf8",
	);
	assert.ok(
		src.includes("wasPlaying"),
		"timeline click handler must capture the pre-click playing state",
	);
	assert.ok(
		src.includes('origin: "timelineClick"'),
		"timeline clicks must carry the timelineClick origin",
	);
	// The old park-then-stay-paused sequence must be gone from the click path.
	const clickBlock = src.slice(src.indexOf("handleTimelineClick"));
	assert.ok(
		!clickBlock.includes('await driveNativeTransport({ type: "pause" })'),
		"timeline click must not pause-then-leave-paused; it seeks then resumes when wasPlaying",
	);
});

test("a timeline empty-area click seeks with the timelineClick origin", async () => {
	// The 15 Oct capture showed every seek arriving as `origin=unknown`:
	// timeline empty-area clicks omitted the origin entirely. They now send
	// `timelineClick` so the native log attributes the pause to the gesture.
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).seek(2000, "timelineClick");

	assert.deepEqual(calls, [
		{ command: "octavius_playback_seek", args: { timeMs: 2000, origin: "timelineClick" } },
	]);
});

test("seek without an origin keeps the legacy wire shape exactly", async () => {
	// Legacy callers must not grow an `origin: undefined` field: Tauri-side
	// `Option<String>` binding and `deepEqual` wire-shape tests both depend on
	// the args object staying `{ timeMs }`.
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).seek(100);

	assert.deepEqual(calls, [{ command: "octavius_playback_seek", args: { timeMs: 100 } }]);
});
test("seek sends camelCase timeMs — not the Rust snake_case name", async () => {
	// Tauri 2 renames command arguments to camelCase by default
	// (tauri-macros ArgumentCase::Camel), so `time_ms: f64` must arrive as
	// `timeMs`. Sending `time_ms` fails at the boundary, and these commands had
	// never been called from JS before this wiring.
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).seek(1234.5);

	assert.deepEqual(calls, [
		{ command: "octavius_playback_seek", args: { timeMs: 1234.5 } },
	]);
	assert.ok(
		!("time_ms" in (calls[0].args ?? {})),
		"snake_case would be dropped by Tauri's argument binding",
	);
});

test("a single-frame step issues one step_frame call with camelCase direction", async () => {
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).stepFrames(1);

	assert.deepEqual(calls, [
		{ command: "octavius_playback_step_frame", args: { direction: 1 } },
	]);
});

test("a multi-frame step issues one call per frame and returns the last transport", async () => {
	const { calls, invoke, setResponse } = recordingInvoke();
	const router = createNativeTransportRouter(invoke);
	setResponse({ ...SAMPLE, playhead_ms: 999 });

	const t = await router.stepFrames(-3);

	assert.equal(calls.length, 3, "the native step is ±1 frame, so 3 frames = 3 calls");
	assert.deepEqual(
		calls.map((c) => c.args),
		[{ direction: -1 }, { direction: -1 }, { direction: -1 }],
		"backward steps send direction -1",
	);
	assert.equal(t?.playhead_ms, 999, "the final transport is what the caller adopts");
});

test("stepFrames(0) issues nothing", async () => {
	const { calls, invoke } = recordingInvoke();
	const t = await createNativeTransportRouter(invoke).stepFrames(0);
	assert.deepEqual(calls, []);
	assert.equal(t, null);
});

// ---------------------------------------------------------------------------
// Inert outside the native shell (GATE 1 constraint f)
// ---------------------------------------------------------------------------

test("outside the native shell every route resolves null and issues nothing", async () => {
	const router = createNativeTransportRouter(absentInvoke);
	assert.equal(await router.play(), null);
	assert.equal(await router.pause(), null);
	assert.equal(await router.toggle(false), null);
	assert.equal(await router.seek(100), null);
	assert.equal(await router.stepFrames(2), null);
});

test("a multi-frame step aborts as soon as the shell reports absent", async () => {
	const router = createNativeTransportRouter(absentInvoke);
	assert.equal(await router.stepFrames(5), null, "must not spin once invoke is absent");
});

test("installing the driver outside the native shell is a no-op", () => {
	uninstallNativeTransportDriver();
	const teardown = installNativeTransportDriver();
	assert.equal(typeof teardown, "function");
	assert.equal(isNativeTransportDriving(), false, "must not claim to be driving");
	assert.equal(hasNativePlayheadAuthority(), false, "must not take the playhead latch");
	teardown();
});

test("driveNativeTransport before install issues nothing", () => {
	uninstallNativeTransportDriver();
	// Not installed → the intent must be dropped, not sent as an unauthenticated
	// command.
	assert.doesNotThrow(() => {
		driveNativeTransport({ type: "play" });
		driveNativeTransport({ type: "seek", timeMs: 500 });
		driveNativeTransport({ type: "stepFrames", frames: 1 });
	});
});

// ---------------------------------------------------------------------------
// The playhead latch — single writer (I.1 / constraint d)
// ---------------------------------------------------------------------------

test("while the native clock drives, web drivers cannot write the playhead", () => {
	setNativePlayheadAuthority(false);
	livePlayheadRef.current = 0;

	// Web driver writes freely when it owns the playhead.
	pushLivePlayhead(111);
	assert.equal(livePlayheadRef.current, 111, "web write lands when not driving");

	// Native takes over.
	setNativePlayheadAuthority(true);
	assert.equal(hasNativePlayheadAuthority(), true);

	pushLivePlayhead(222);
	assert.equal(
		livePlayheadRef.current,
		111,
		"a non-forced web write must be ignored while the native clock is the authority",
	);

	// User intent still wins — a scrub is not a clock tick.
	pushLivePlayhead(333, { force: true });
	assert.equal(livePlayheadRef.current, 333, "forced writes always land");

	setNativePlayheadAuthority(false);
});

test("the native writer always lands, latch or not", () => {
	setNativePlayheadAuthority(false);
	pushNativePlayhead(444);
	assert.equal(livePlayheadRef.current, 444, "lands while the latch is off");

	setNativePlayheadAuthority(true);
	pushNativePlayhead(555);
	assert.equal(livePlayheadRef.current, 555, "lands while the latch is on");

	setNativePlayheadAuthority(false);
});

test("the Remotion store clock cannot write while native owns the playhead", () => {
	const originalDispatch = engineStore.dispatch;
	let dispatches = 0;
	engineStore.dispatch = ((command, opts) => {
		dispatches += 1;
		return originalDispatch.call(engineStore, command, opts);
	}) as typeof engineStore.dispatch;
	setNativePlayheadAuthority(true);
	try {
		pushPlayheadStore(1234.5);
		assert.equal(dispatches, 0, "an automatic Remotion write must not reach the store");
		pushPlayheadStore(1250.5, { force: true });
		assert.equal(dispatches, 1, "an explicit forced write still lands");
	} finally {
		setNativePlayheadAuthority(false);
		engineStore.dispatch = originalDispatch;
	}
});

test("releasing the latch restores the web drivers", () => {
	setNativePlayheadAuthority(true);
	pushLivePlayhead(1000);
	assert.notEqual(livePlayheadRef.current, 1000, "suppressed while driving");

	setNativePlayheadAuthority(false);
	pushLivePlayhead(1000);
	assert.equal(livePlayheadRef.current, 1000, "restored after release");
});

test("uninstalling the driver releases the latch, so disabling the bridge cannot wedge the UI", async () => {
	// The real guarantee (constraint f): tear down mid-playback — the worst case,
	// a native clock engaged when the component unmounts — and prove the web
	// drivers get the playhead back.
	uninstallNativeTransportDriver();
	const host = installFakeHost();
	try {
		const teardown = installNativeTransportDriver();
		assert.equal(isNativeTransportDriving(), true, "install engages inside the shell");

		host.completeListen(1);
		await flush();

		host.deliver({ ...SAMPLE, playing: true });
		assert.equal(
			hasNativePlayheadAuthority(),
			true,
			"a playing tick puts the native clock in charge",
		);

		teardown();

		assert.equal(hasNativePlayheadAuthority(), false, "teardown must release the latch");
		assert.equal(isNativeTransportDriving(), false);

		// And the web driver can write again.
		pushLivePlayhead(4242);
		assert.equal(livePlayheadRef.current, 4242, "web writes are restored after teardown");
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("a tick reporting playing=false hands the playhead back", async () => {
	// The latch is driven by the transport's own `playing` flag — event-driven,
	// no timer. A pause tick must release it, or the web drivers would stay
	// suppressed after the native transport stopped.
	uninstallNativeTransportDriver();
	const host = installFakeHost();
	try {
		installNativeTransportDriver();
		host.completeListen(1);
		await flush();

		host.deliver({ ...SAMPLE, playing: true });
		assert.equal(hasNativePlayheadAuthority(), true);

		host.deliver({ ...SAMPLE, sequence: 12, playing: false, playhead_ms: 800 });
		assert.equal(hasNativePlayheadAuthority(), false, "pause releases the latch");
		assert.equal(livePlayheadRef.current, 800, "the final native playhead still lands");
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("a stale tick cannot rewind a newer transition", async () => {	uninstallNativeTransportDriver();
	const host = installFakeHost();
	try {
		installNativeTransportDriver();
		host.completeListen(1);
		await flush();

		host.deliver({ ...SAMPLE, sequence: 12, playing: false, playhead_ms: 800 });
		host.deliver({ ...SAMPLE, sequence: 11, playing: true, playhead_ms: 1_200 });
		assert.equal(hasNativePlayheadAuthority(), false);
		assert.equal(livePlayheadRef.current, 800);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("resume keeps the last frame until the stream replaces it", async () => {
	// Regression pin: resume used to clear the mirror, so a slow stream
	// start painted "waiting"/black for the whole worker spin-up on every
	// play press. The last valid frame must stay until a replacement lands.
	// (The fake host broadcasts every event to every listener, so driving
	// this through `host.deliver` would also trip the preview-stream
	// narrowing with a transport shaped like a frame — harness noise the
	// real event router never sends. Applying the snapshots directly
	// exercises the exact resume path without the broadcast artifact.)
	uninstallNativeTransportDriver();
	uninstallNativePreview();
	const host = installFakeHost();
	try {
		installNativePreview();
		setNativePreviewGate(true);
		installNativeTransportDriver();
		host.completeListen(1);
		await flush();

		applyNativeTransport({ ...SAMPLE, sequence: 12, playing: false, playhead_ms: 800 });
		const frame = { width: 4, height: 4, png_base64: "AAAA" };
		publishNativePreviewImage(frame);
		applyNativeTransport({ ...SAMPLE, sequence: 13, playing: true, playhead_ms: 800 });
		assert.deepEqual(
			getVisibleNativePreviewImage(),
			frame,
			"the playing transition must not clear the last good frame",
		);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		uninstallNativePreview();
		setNativePlayheadAuthority(false);
	}
});

// ---------------------------------------------------------------------------
// Phase 3 — remaining transport surface (plan V2)
// ---------------------------------------------------------------------------

test('stop issues exactly "octavius_playback_stop" with no arguments', async () => {
	const { calls, invoke } = recordingInvoke();
	const t = await createNativeTransportRouter(invoke).stop();

	assert.deepEqual(calls, [{ command: "octavius_playback_stop", args: undefined }]);
	assert.deepEqual(t, SAMPLE, "the router returns the command's transport");
});

test("setRate sends camelCase rate (clamped natively to 0.1–4)", async () => {
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).setRate(1.5);

	assert.deepEqual(calls, [{ command: "octavius_playback_set_rate", args: { rate: 1.5 } }]);
	assert.ok(
		!("rate_ms" in (calls[0].args ?? {})),
		"snake_case would be dropped by Tauri's argument binding",
	);
});

test("setLoop sends enabled/inMs/outMs camelCase (Rust in_ms/out_ms)", async () => {
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).setLoop(true, 1000, 5000);

	assert.deepEqual(calls, [
		{
			command: "octavius_playback_set_loop",
			args: { enabled: true, inMs: 1000, outMs: 5000 },
		},
	]);
});

test('getTransport issues exactly "octavius_playback_get_transport"', async () => {
	const { calls, invoke } = recordingInvoke();
	const t = await createNativeTransportRouter(invoke).getTransport();

	assert.deepEqual(calls, [{ command: "octavius_playback_get_transport", args: undefined }]);
	assert.deepEqual(t, SAMPLE);
});

test("syncFromStore pushes playhead/playing/rate camelCase (Rust playhead_ms)", async () => {
	const { calls, invoke } = recordingInvoke();
	await createNativeTransportRouter(invoke).syncFromStore(2500, false, 1.25);

	assert.deepEqual(calls, [
		{
			command: "octavius_playback_sync_from_store",
			args: { playheadMs: 2500, playing: false, rate: 1.25 },
		},
	]);
	assert.ok(
		!("playhead_ms" in (calls[0].args ?? {})),
		"snake_case would be dropped by Tauri's argument binding",
	);
});

test("outside the shell the Phase 3 routes resolve null and issue nothing", async () => {
	const router = createNativeTransportRouter(absentInvoke);
	assert.equal(await router.stop(), null);
	assert.equal(await router.setRate(2), null);
	assert.equal(await router.setLoop(true, 0, 1000), null);
	assert.equal(await router.getTransport(), null);
	assert.equal(await router.syncFromStore(0, false, 1), null);
});

test("undo/redo reconcile the projection and resync the native clock", () => {
	// Static guards. Undo/redo rewrite playhead and history outside the
	// transport commands, so the native clock must be re-synced afterwards or
	// it keeps playing/seeking from stale truth.
	//
	// The re-sync lives in ONE place now (`bridge/native-history-actions.ts`);
	// every entry point routes through it. Asserting the string in each caller
	// was the old shape and let a caller re-sync the clock while still undoing
	// only the LOCAL stack — which inside the shell is a no-op, because Rust
	// owns history (Lock 2 makes the local leg a non-undoable preview).
	const shared = readFileSync(
		join(HERE, "..", "src/features/editor/bridge/native-history-actions.ts"),
		"utf8",
	);
	assert.ok(
		shared.includes("syncStoreTruthToNativeClock") &&
			shared.includes("waitForReconciled"),
		"the shared history action must re-sync the clock (off-shell) or hydrate Rust truth (on-shell)",
	);
	for (const file of [
		"src/features/editor/navbar.tsx",
		"src/features/editor/editor.tsx",
		"src/features/editor/ai/tools/control-tools.ts",
	]) {
		const src = readFileSync(join(HERE, "..", file), "utf8");
		assert.ok(
			src.includes("performUndo") && src.includes("performRedo"),
			`${file}: undo/redo must route through the shared native history action`,
		);
		assert.ok(
			!/engineStore\.(undo|redo)\(\)/.test(src),
			`${file}: undoing the local stack directly is a no-op inside the shell`,
		);
	}
});

nativeAiTest("native undo and redo reconcile the project before returning", async (store) => {
	const before = (await store.project()).name;
	await store.dispatch({ type: "SET_PROJECT_NAME", payload: { name: "History test" } });
	engineStore.replaceProjection(await store.project());
	assert.equal(await performUndo(), true);
	assert.equal(await nativeProjectionTransactions.waitForReconciled(), true);
	assert.equal(engineStore.getState().name, before);
	assert.equal(await performRedo(), true);
	assert.equal(await nativeProjectionTransactions.waitForReconciled(), true);
	assert.equal(engineStore.getState().name, "History test");
});

test("the AI rate tool drives the native rate (no clock divergence)", () => {
	const src = readFileSync(
		join(HERE, "..", "src/features/editor/ai/tools/sequence-tools.ts"),
		"utf8",
	);
	assert.ok(
		src.includes("setRate") ||
			src.includes("octavius_playback_set_rate") ||
			src.includes('type: "rate"'),
		"sequence-tools set_timeline_playback_rate must also drive the native transport rate",
	);
});

// ---------------------------------------------------------------------------
// Structural guards
// ---------------------------------------------------------------------------

test("the gate can SEE every command this driver issues", () => {
	// The bridge-wiring gate scans source text for `invoke("<command>")`. If the
	// commands were routed through a constants map, the tripwire would be blind to
	// this whole surface. Assert the gate's own pattern finds them.
	const GATE_INVOKE_RE =
		/invoke(?:Native)?\s*(?:<[^>]*>)?\s*\(\s*['"`]([A-Za-z0-9_:.|-]+)['"`]/g;
	const src = readFileSync(DRIVER_SRC, "utf8");
	const seen = [...src.matchAll(GATE_INVOKE_RE)].map((m) => m[1]);

	for (const expected of [
		"octavius_playback_play",
		"octavius_playback_pause",
		"octavius_playback_seek",
		"octavius_playback_step_frame",
		"octavius_playback_stop",
		"octavius_playback_set_rate",
		"octavius_playback_set_loop",
		"octavius_playback_get_transport",
		"octavius_playback_sync_from_store",
	]) {
		assert.ok(
			seen.includes(expected),
			`the gate must be able to see "${expected}"; it found ${JSON.stringify([...new Set(seen)])}`,
		);
	}
});

test("the driver does not poll", () => {
	const src = readFileSync(DRIVER_SRC, "utf8");
	for (const token of ["setInterval", "setTimeout", "requestAnimationFrame", "setImmediate"]) {
		assert.ok(!src.includes(token), `native-transport-driver.ts must not use ${token}`);
	}
});

test("the driver never serializes the project (I.2)", () => {
	// The per-tick path carries seven scalars. Any project round-trip here would
	// reintroduce exactly the cost I.2 forbids.
	const src = readFileSync(DRIVER_SRC, "utf8");
	for (const forbidden of ["octavius_get_project", "octavius_dispatch", "JSON.stringify"]) {
		assert.ok(
			!src.includes(forbidden),
			`native-transport-driver.ts must not reference ${forbidden}`,
		);
	}
});

// ---------------------------------------------------------------------------
// Same-sequence ordering — a late tick must not rewind the playhead
// ---------------------------------------------------------------------------

test("a same-sequence tick behind the applied playhead is rejected", async () => {
	uninstallNativeTransportDriver();
	const host = installFakeHost();
	try {
		installNativeTransportDriver();
		host.completeListen(1);
		await flush();

		host.deliver({ ...SAMPLE, sequence: 21, playing: true, playhead_ms: 1200 });
		const landed = livePlayheadRef.current;
		assert.ok(landed >= 1199, `precondition: first tick lands (got ${landed})`);

		// A duplicate/late tick from the same transition, behind the truth.
		host.deliver({ ...SAMPLE, sequence: 21, playing: true, playhead_ms: 900 });
		assert.equal(
			livePlayheadRef.current,
			landed,
			"the stale same-sequence sample must not move the playhead backward",
		);
		assert.equal(hasNativePlayheadAuthority(), true);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("a same-sequence loop wrap is accepted, not mistaken for a rewind", async () => {
	uninstallNativeTransportDriver();
	const host = installFakeHost();
	try {
		installNativeTransportDriver();
		host.completeListen(1);
		await flush();

		host.deliver({
			...SAMPLE,
			sequence: 31,
			playing: true,
			playhead_ms: 4990,
			loop_enabled: true,
			loop_in_ms: 1000,
			loop_out_ms: 5000,
		});
		host.deliver({
			...SAMPLE,
			sequence: 31,
			playing: true,
			playhead_ms: 1010,
			loop_enabled: true,
			loop_in_ms: 1000,
			loop_out_ms: 5000,
		});
		assert.ok(
			livePlayheadRef.current < 2000,
			`the loop wrap must land near the loop-in point (got ${livePlayheadRef.current})`,
		);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

// ---------------------------------------------------------------------------
// rAF anchor clock — motion without waiting for ticks
// ---------------------------------------------------------------------------

test("the rAF clock derives motion from the anchor with no further ticks", () => {
	__resetNativePlayheadClockForTests();
	setNativePlayheadAuthority(true);
	try {
		adoptTransportAnchor({
			sequence: 900,
			anchor_playhead_ms: 1000,
			anchor_epoch_ms: 0,
			playback_rate: 1,
			playing: true,
			loop_enabled: false,
			loop_in_ms: 0,
			loop_out_ms: 1_600,
		});
		const t0 = performance.now();
		const first = stepNativePlayheadClock(t0);
		assert.ok(
			first !== null && first >= 1000 && first < 1100,
			`clock starts at the anchor (got ${first})`,
		);
		assert.equal(livePlayheadRef.current, first);

		// Half a second later, with no tick arriving in between.
		const later = stepNativePlayheadClock(t0 + 500);
		assert.ok(
			later !== null && later >= (first ?? 0) + 400,
			`the playhead advances on rAF alone (got ${later})`,
		);
	} finally {
		setNativePlayheadAuthority(false);
	}
});

test("the rAF clock is inert without authority or without an anchor", () => {
	__resetNativePlayheadClockForTests();
	setNativePlayheadAuthority(false);
	livePlayheadRef.current = 777;
	assert.equal(stepNativePlayheadClock(performance.now()), null);
	assert.equal(livePlayheadRef.current, 777, "no authority means no write");
});

// ---------------------------------------------------------------------------
// PRA-06 — pause during native preroll
// ---------------------------------------------------------------------------
//
// Runtime reproduction (real UI, 2026 PRA-06 pass): pressing the program
// play/pause button again inside the ≤500 ms preroll window re-issued
// `play` instead of pausing, because the header branches on store
// `isPlaying`, which stays false until promotion dispatches SetPlaying.
// Playback started despite the user's pause press (3/3 trials; preroll
// promoted via the forced path, abandoned counter stayed 0). The driver
// already converts toggle→pause while pending; the header surface never
// sent toggle. These tests pin both halves of the fix.

test("toggle during native preroll routes pause and clears the pending latch", async () => {
	uninstallNativeTransportDriver();
	const calls: string[] = [];
	const callbacks = new Map<number, (data: unknown) => void>();
	let nextCallbackId = 1;
	let pendingListen: ((id: number) => void) | null = null;
	(globalThis as unknown as { window: unknown }).window = {
		__TAURI_INTERNALS__: {
			invoke(command: string): Promise<unknown> {
				calls.push(command);
				if (command === "plugin:event|listen") {
					return new Promise<number>((resolve) => {
						pendingListen = resolve;
					});
				}
				// Preroll-armed response: still paused at the start frame.
				return Promise.resolve({ ...SAMPLE, sequence: 42, playing: false, playhead_ms: 800 });
			},
			transformCallback(callback: (data: unknown) => void): number {
				const id = nextCallbackId++;
				callbacks.set(id, callback);
				return id;
			},
			unregisterCallback(id: number): void {
				callbacks.delete(id);
			},
		},
	};
	try {
		installNativeTransportDriver();
		// TS control-flow narrows the closure-assigned variable to null;
		// widen explicitly (the listen promise above assigned it).
		const resolveListen = pendingListen as ((id: number) => void) | null;
		pendingListen = null;
		resolveListen?.(1);
		await flush();

		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), true, "preroll window latches pending");

		calls.length = 0;
		await driveNativeTransport({ type: "toggle", currentlyPlaying: false });
		assert.deepEqual(
			calls.filter((c) => c.startsWith("octavius_playback_")),
			["octavius_playback_pause"],
			"a second press inside the preroll window must route PAUSE, not a redundant play",
		);
		assert.equal(isNativeTransportPlayPending(), false, "pause abandons the pending play");
	} finally {
		delete (globalThis as unknown as { window?: unknown }).window;
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("header transport surface branches on the pending-aware predicate (button + Space)", () => {
	const src = readFileSync(join(HERE, "../src/features/editor/timeline/header.tsx"), "utf8");
	assert.ok(src.includes("isNativeTransportPlayPending"), "header must consult the pending latch");
	const decisions = src.split("isPlaying || isNativeTransportPlayPending()").length - 1;
	assert.equal(decisions, 2, "both the button onClick and the Space handler must be pending-aware");
});

test("timeline-events audio toggle leg is pending-aware", () => {
	const src = readFileSync(join(HERE, "../src/features/editor/hooks/use-timeline-events.ts"), "utf8");
	assert.ok(
		src.includes("isPlaying || isNativeTransportPlayPending()"),
		"the audio leg of TOGGLE_PLAY must pause (not play) during native preroll",
	);
});

// ---------------------------------------------------------------------------
// Phase 1 (Issue #1) — pending-state subscription + surface labelling
// ---------------------------------------------------------------------------

test("play-pending subscription notifies on latch set and release", async () => {
	uninstallNativeTransportDriver();
	const host = installFakeHost();
	try {
		installNativeTransportDriver();
		host.completeListen(1);
		await flush();
		const seen: boolean[] = [];
		const unsubscribe = subscribeNativePlayPending(() => {
			seen.push(isNativeTransportPlayPending());
		});
		host.setResponse({ ...SAMPLE, sequence: 21, playing: false, playhead_ms: 800 });
		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), true, "paused play response latches pending");

		host.deliver({ ...SAMPLE, sequence: 22, playing: true, playhead_ms: 800 });
		assert.equal(isNativeTransportPlayPending(), false, "playing tick releases pending");
		assert.deepEqual(seen, [true, false], "subscribers observe latch set, then release");
		unsubscribe();
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("preview-transport surface renders pending-aware buffering state", () => {
	const src = readFileSync(join(HERE, "../src/features/editor/scene/preview-transport.tsx"), "utf8");
	assert.ok(src.includes("subscribeNativePlayPending"), "monitor transport must subscribe to the pending latch");
	assert.ok(src.includes("LoaderCircle"), "monitor transport must show a buffering indicator while preroll is pending");
	assert.ok(src.includes("Buffering playback"), "pending state must be labelled, not silent");
	assert.ok(src.includes("isPlaying || playPending"), "monitor toggle + audio leg must branch on pending");
});

test("header transport surface labels the pending state", () => {
	const src = readFileSync(join(HERE, "../src/features/editor/timeline/header.tsx"), "utf8");
	assert.ok(src.includes("subscribeNativePlayPending"), "header must subscribe to the pending latch");
	assert.ok(src.includes("Buffering playback"), "header play button must label preroll pending");
});

// ---------------------------------------------------------------------------
// PRA-06-FU1 — refused play must not latch nativePlayPending
// ---------------------------------------------------------------------------
//
// Before FU1, `octavius_playback_play` on an empty timeline resolved to a
// paused snapshot — byte-identical to a preroll-armed response — so the
// driver latched pending forever (until an unrelated press cleared it).
// The command now REJECTS refusals explicitly; the driver's existing
// failure path clears the latch. These tests pin that reconciliation.

function recordingRefusalHost(): {
	calls: string[];
	setMode(mode: "refuse" | "armed"): void;
	deliver(payload: NativePlaybackTransport): void;
	completeListen(): void;
	teardown(): void;
} {
	const calls: string[] = [];
	const callbacks = new Map<number, (data: unknown) => void>();
	let nextCallbackId = 1;
	let pendingListen: ((id: number) => void) | null = null;
	let mode: "refuse" | "armed" = "refuse";
	let seqNow = 10;
	(globalThis as unknown as { window: unknown }).window = {
		__TAURI_INTERNALS__: {
			invoke(command: string, args?: Record<string, unknown>): Promise<unknown> {
				calls.push(command);
				if (command === "plugin:event|listen") {
					return new Promise<number>((resolve) => {
						pendingListen = resolve;
					});
				}
				if (command === "octavius_playback_play") {
					if (mode === "refuse") {
						return Promise.reject(new Error("play-refused-empty-timeline"));
					}
					seqNow += 1;
					return Promise.resolve({ ...SAMPLE, sequence: seqNow, playing: false, playhead_ms: 800 });
				}
				if (command === "octavius_playback_pause") {
					seqNow += 1;
					return Promise.resolve({ ...SAMPLE, sequence: seqNow, playing: false, playhead_ms: 800 });
				}
				if (command === "octavius_playback_seek") {
					seqNow += 1;
					return Promise.resolve({ ...SAMPLE, sequence: seqNow, playing: false, playhead_ms: 100 });
				}
				seqNow += 1;
				return Promise.resolve({ ...SAMPLE, sequence: seqNow });
			},
			transformCallback(callback: (data: unknown) => void): number {
				const id = nextCallbackId++;
				callbacks.set(id, callback);
				return id;
			},
			unregisterCallback(id: number): void {
				callbacks.delete(id);
			},
		},
	};
	return {
		calls,
		setMode(m) {
			mode = m;
		},
		deliver(payload) {
			for (const callback of callbacks.values()) {
				callback({ event: "octavius://playback-tick", payload, id: 1 });
			}
		},
		completeListen() {
			const resolveListen = pendingListen as ((id: number) => void) | null;
			pendingListen = null;
			resolveListen?.(1);
		},
		teardown() {
			delete (globalThis as unknown as { window?: unknown }).window;
		},
	};
}

test("FU1: refused play on an empty timeline leaves no pending latch (repeated)", async () => {
	uninstallNativeTransportDriver();
	const host = recordingRefusalHost();
	try {
		installNativeTransportDriver();
		host.completeListen();
		await flush();

		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), false, "refusal must not latch pending");

		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), false, "repeated refusal stays unlatched");
		assert.equal(
			host.calls.filter((c) => c === "octavius_playback_pause").length,
			0,
			"no pause may be routed by refused plays",
		);

		// The next toggle must be interpreted as Play (not inverted pause).
		host.calls.length = 0;
		await driveNativeTransport({ type: "toggle", currentlyPlaying: false });
		assert.deepEqual(
			host.calls.filter((c) => c.startsWith("octavius_playback_")),
			["octavius_playback_play"],
			"after refusal, toggle(False) routes Play again",
		);
		assert.equal(isNativeTransportPlayPending(), false);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

test("FU1: refusal then valid play — preroll latches, promotion/seek/stale events reconcile", async () => {
	uninstallNativeTransportDriver();
	const host = recordingRefusalHost();
	try {
		installNativeTransportDriver();
		host.completeListen();
		await flush();

		// Refused first (empty timeline).
		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), false);

		// Media becomes available: play arms preroll (paused response).
		host.setMode("armed");
		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), true, "armed preroll latches pending");

		// Promotion event clears it.
		host.deliver({ ...SAMPLE, sequence: 50, playing: true, playhead_ms: 810 });
		assert.equal(isNativeTransportPlayPending(), false, "promotion clears pending");

		// Re-arm, then seek cancels the pending intent.
		await driveNativeTransport({ type: "play" });
		assert.equal(isNativeTransportPlayPending(), true);
		await driveNativeTransport({ type: "seek", timeMs: 100 });
		assert.equal(isNativeTransportPlayPending(), false, "seek abandons pending play");

		// Out-of-order stale events must not restore an obsolete pending state.
		host.deliver({ ...SAMPLE, sequence: 40, playing: false, playhead_ms: 800 });
		assert.equal(isNativeTransportPlayPending(), false);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
	}
});

// ---------------------------------------------------------------------------
// Local acknowledgement — play/pause flips local state at intent time
// ---------------------------------------------------------------------------

test("local ack: play intent flips store playing synchronously before invoke resolves", async () => {
	uninstallNativeTransportDriver();
	const host = recordingRefusalHost();
	try {
		host.setMode("armed");
		installNativeTransportDriver();
		host.completeListen();
		await flush();
		engineStore.dispatch(setPlaying(false), { skipHistory: true });

		const pending = driveNativeTransport({ type: "play" });
		assert.equal(
			engineStore.getState().ui?.isPlaying,
			true,
			"local ack must flip synchronously at intent time",
		);
		await pending;
		assert.equal(
			engineStore.getState().ui?.isPlaying,
			true,
			"preroll paused snapshot must not clear optimistic playing",
		);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
		engineStore.dispatch(setPlaying(false), { skipHistory: true });
	}
});

test("local ack rollback: refused play restores paused local state", async () => {
	uninstallNativeTransportDriver();
	const host = recordingRefusalHost();
	try {
		installNativeTransportDriver();
		host.completeListen();
		await flush();
		engineStore.dispatch(setPlaying(false), { skipHistory: true });

		const pending = driveNativeTransport({ type: "play" });
		assert.equal(engineStore.getState().ui?.isPlaying, true, "optimistic ack applies first");
		await pending;
		assert.equal(
			engineStore.getState().ui?.isPlaying,
			false,
			"refused play must roll back optimistic ack",
		);
		assert.equal(isNativeTransportPlayPending(), false);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
		engineStore.dispatch(setPlaying(false), { skipHistory: true });
	}
});

test("local ack rapid toggle: stale play failure cannot resurrect playing", async () => {
	uninstallNativeTransportDriver();
	const host = recordingRefusalHost();
	try {
		installNativeTransportDriver();
		host.completeListen();
		await flush();
		engineStore.dispatch(setPlaying(false), { skipHistory: true });

		const playPending = driveNativeTransport({ type: "play" });
		assert.equal(engineStore.getState().ui?.isPlaying, true);
		const pausePending = driveNativeTransport({ type: "pause" });
		assert.equal(
			engineStore.getState().ui?.isPlaying,
			false,
			"pause intent acknowledges synchronously",
		);
		await Promise.all([playPending, pausePending]);
		assert.equal(
			engineStore.getState().ui?.isPlaying,
			false,
			"stale refused play must not roll back over the newer pause",
		);
	} finally {
		host.teardown();
		uninstallNativeTransportDriver();
		setNativePlayheadAuthority(false);
		engineStore.dispatch(setPlaying(false), { skipHistory: true });
	}
});

test("transport router records latency samples into stage5 telemetry", async () => {
	stage5Telemetry.reset();
	const { invoke } = recordingInvoke();
	const router = createNativeTransportRouter(invoke);
	const result = await router.play();
	assert.deepEqual(result, SAMPLE);
	const collected = await stage5Telemetry.collectNativeTelemetry();
	assert.ok(
		collected.command_latency_ms.samples >= 1,
		"transport invoke must record a stage5 latency sample",
	);
});
