import assert from "node:assert/strict";
import test from "node:test";
import {
	CommandMailbox,
	MailboxSaturatedError,
	UnifiedParamScheduler,
} from "../src/features/editor/bridge/command-mailbox";
import { createNativeContentRouter } from "../src/features/editor/bridge/native-content-driver";
import { AudioParamSyncController } from "../src/features/editor/bridge/audio-param-sync";
import { setAudioSessionToken } from "../src/features/editor/bridge/audio-session-owner";

function deferred<T = void>() {
	let resolve!: (value: T) => void;
	let reject!: (reason?: unknown) => void;
	const promise = new Promise<T>((res, rej) => {
		resolve = res;
		reject = rej;
	});
	return { promise, resolve, reject };
}

test("CommandMailbox supersedes obsolete slider values per key across 6 concurrent controls", async () => {
	const mailbox = new CommandMailbox();
	const gate = deferred<void>();
	const executed: string[] = [];

	// Hold the drain loop with an initial P0 command so concurrent updates queue up.
	const first = mailbox.enqueue(
		async () => {
			await gate.promise;
			executed.push("init");
			return true;
		},
		{ priority: "critical" },
	);

	const promises: Array<Promise<boolean | null>> = [];
	for (let tick = 1; tick <= 20; tick++) {
		for (let ctrl = 1; ctrl <= 6; ctrl++) {
			const label = `ctrl${ctrl}@${tick}`;
			promises.push(
				mailbox.enqueue(
					async () => {
						executed.push(label);
						return true;
					},
					{ priority: "interactive", coalesceKey: `ctrl${ctrl}` },
				),
			);
		}
	}

	gate.resolve();
	await first;
	await Promise.all(promises);

	// Only 1 initial + 6 final values should execute (114 intermediate values superseded).
	assert.equal(executed.length, 7);
	for (let ctrl = 1; ctrl <= 6; ctrl++) {
		assert.ok(executed.includes(`ctrl${ctrl}@20`));
	}
	const stats = mailbox.getStats();
	assert.equal(stats.coalesced, 114);
	assert.equal(stats.superseded, 114);
});

test("CommandMailbox respects P0 transaction barriers while letting P1 overtake queued P2", async () => {
	const mailbox = new CommandMailbox();
	const gate = deferred<void>();
	const log: string[] = [];

	const head = mailbox.enqueue(
		async () => {
			await gate.promise;
			log.push("head");
			return true;
		},
		{ priority: "normal" },
	);
	await Promise.resolve();

	// Queue a P2 structural command on clip-a, then a P1 interactive update on
	// clip-b (independent scope -> can overtake), then a P0 batchEnd.
	const p2 = mailbox.enqueue(
		async () => {
			log.push("normal-p2");
			return true;
		},
		{ priority: "normal", dependencyScope: "clip-a" },
	);
	const p1 = mailbox.enqueue(
		async () => {
			log.push("interactive-p1");
			return true;
		},
		{ priority: "interactive", coalesceKey: "slider:gain", dependencyScope: "clip-b" },
	);
	const p0 = mailbox.enqueue(
		async () => {
			log.push("critical-batchEnd");
			return true;
		},
		{ priority: "critical" },
	);
	// A second P1 enqueued AFTER P0 barrier must wait until after P0.
	const p1After = mailbox.enqueue(
		async () => {
			log.push("interactive-after-p0");
			return true;
		},
		{ priority: "interactive", coalesceKey: "slider:gain2", dependencyScope: "clip-b" },
	);

	gate.resolve();
	await Promise.all([head, p2, p1, p0, p1After]);

	assert.equal(log[0], "head");
	// P1 enqueued before P0 runs ahead of P2, and before P0; P1 after P0 runs after P0.
	assert.ok(log.indexOf("interactive-p1") < log.indexOf("normal-p2"));
	assert.ok(log.indexOf("interactive-p1") < log.indexOf("critical-batchEnd"));
	assert.ok(log.indexOf("critical-batchEnd") < log.indexOf("interactive-after-p0"));
});

test("CommandMailbox handles saturation explicitly without evicting another key's latest edit", async () => {
	const mailbox = new CommandMailbox({
		maxInteractiveSlots: 2,
		maxDiscreteQueue: 2,
		maxCriticalQueue: 2,
	});
	const gate = deferred<void>();

	const hold = mailbox.enqueue(
		async () => {
			await gate.promise;
			return true;
		},
		{ priority: "critical" },
	);
	await Promise.resolve();

	// P0 critical capacity: 1 regular slot + 1 reserved closing slot.
	const c1 = mailbox.enqueue(async () => true, { priority: "critical" });
	await assert.rejects(
		mailbox.enqueue(async () => true, { priority: "critical" }),
		MailboxSaturatedError,
	);
	const cEnd = mailbox.enqueue(async () => true, {
		priority: "critical",
		allowReservedCriticalSlot: true,
	});

	const d1 = mailbox.enqueue(async () => true, { priority: "normal" });
	const d2 = mailbox.enqueue(async () => true, { priority: "normal" });
	await assert.rejects(
		mailbox.enqueue(async () => true, { priority: "normal" }),
		MailboxSaturatedError,
	);

	const executedKeys: string[] = [];
	const i1 = mailbox.enqueue(
		async () => {
			executedKeys.push("k1");
			return true;
		},
		{ priority: "interactive", coalesceKey: "k1" },
	);
	const i2 = mailbox.enqueue(
		async () => {
			executedKeys.push("k2");
			return true;
		},
		{ priority: "interactive", coalesceKey: "k2" },
	);
	// Third distinct key must reject explicitly, NEVER evict k1's latest edit.
	await assert.rejects(
		mailbox.enqueue(async () => true, {
			priority: "interactive",
			coalesceKey: "k3",
		}),
		MailboxSaturatedError,
	);

	gate.resolve();
	await Promise.all([hold, c1, cEnd, d1, d2, i1, i2]);

	assert.deepEqual(executedKeys, ["k1", "k2"]);
	const stats = mailbox.getStats();
	assert.equal(stats.droppedOverflow, 3);
});

test("CommandMailbox enforces P2 dependency scope before allowing P1 overtake", async () => {
	const mailbox = new CommandMailbox();
	const gate = deferred<void>();
	const log: string[] = [];

	const head = mailbox.enqueue(
		async () => {
			await gate.promise;
			log.push("head");
			return true;
		},
		{ priority: "normal", dependencyScope: "clip-init" },
	);
	await Promise.resolve();

	// Structural P2 targeting clipA, followed by P1 targeting clipA (must NOT overtake)
	// and P1 targeting clipB (CAN overtake clipA's P2).
	const p2ClipA = mailbox.enqueue(
		async () => {
			log.push("p2-clipA");
			return true;
		},
		{ priority: "normal", dependencyScope: "clipA" },
	);
	const p1ClipA = mailbox.enqueue(
		async () => {
			log.push("p1-clipA");
			return true;
		},
		{ priority: "interactive", coalesceKey: "k:clipA", dependencyScope: "clipA" },
	);
	const p1ClipB = mailbox.enqueue(
		async () => {
			log.push("p1-clipB");
			return true;
		},
		{ priority: "interactive", coalesceKey: "k:clipB", dependencyScope: "clipB" },
	);

	gate.resolve();
	await Promise.all([head, p2ClipA, p1ClipA, p1ClipB]);

	assert.ok(log.indexOf("p1-clipB") < log.indexOf("p2-clipA"));
	assert.ok(log.indexOf("p2-clipA") < log.indexOf("p1-clipA"));
});

test("Stage 1 stress: 6 concurrent controls x 500 updates + structural edits + undo", async () => {
	const mailbox = new CommandMailbox();
	const applied = new Map<string, number>();
	let executedCount = 0;
	let undoRan = false;

	const t0 = performance.now();
	const promises: Array<Promise<unknown>> = [];
	const totalPerControl = 500;

	for (let step = 1; step <= totalPerControl; step++) {
		for (let ctrl = 1; ctrl <= 6; ctrl++) {
			const key = `ctrl-${ctrl}`;
			promises.push(
				mailbox.enqueue(
					async () => {
						executedCount += 1;
						applied.set(key, step);
						return true;
					},
					{
						priority: "interactive",
						coalesceKey: key,
						dependencyScope: `clip-${ctrl}`,
					},
				),
			);
		}
		if (step % 100 === 0) {
			promises.push(
				mailbox.enqueue(async () => true, {
					priority: "normal",
					dependencyScope: "clip-other",
				}),
			);
		}
	}
	promises.push(
		mailbox.enqueue(
			async () => {
				undoRan = true;
				return true;
			},
			{ priority: "critical" },
		),
	);

	await Promise.all(promises);
	const elapsedMs = performance.now() - t0;
	const stats = mailbox.getStats();

	assert.equal(undoRan, true);
	for (let ctrl = 1; ctrl <= 6; ctrl++) {
		assert.equal(applied.get(`ctrl-${ctrl}`), totalPerControl);
	}
	assert.ok(stats.superseded > 2900, `expected high supersession, got ${stats.superseded}`);
	assert.ok(executedCount < 100, `expected coalesced execution, got ${executedCount}`);
	assert.equal(stats.pendingInteractive, 0);
	assert.equal(stats.pendingDiscrete, 0);
	assert.equal(stats.pendingCritical, 0);
	assert.ok(elapsedMs < 2000, `stress drain took too long: ${elapsedMs}ms`);
});

test("createNativeContentRouter preserves undo/redo and cancels stale work on project switch", async () => {
	const gate = deferred<void>();
	const invoked: Array<{ command: string; type?: string }> = [];

	const router = createNativeContentRouter(((command, args) => {
		if (command === "octavius_dispatch") {
			const inner = args?.command as { type?: string } | undefined;
			invoked.push({ command, type: inner?.type });
			if (inner?.type === "HOLD") {
				return gate.promise.then(() => true) as Promise<never>;
			}
			return Promise.resolve(true) as Promise<never>;
		}
		invoked.push({ command });
		return Promise.resolve(null) as Promise<never>;
	}) as Parameters<typeof createNativeContentRouter>[0]);

	const holdP = router.dispatch({ type: "HOLD" } as never);
	const staleMove = router.keyframeMove({
		clipId: "c1",
		property: "opacity",
		keyframeId: "k1",
		timeMs: 100,
	});

	// Switch project: staleMove must be cancelled and never invoke native.
	router.resetForProjectSwitch?.();
	gate.resolve();
	await Promise.all([holdP, staleMove]);

	assert.equal(
		invoked.some((e) => e.command === "octavius_keyframe_move"),
		false,
	);

	// Undo/Redo on new epoch still executes normally.
	await router.dispatch({ type: "UNDO" } as never);
	assert.equal(
		invoked.some((e) => e.type === "UNDO"),
		true,
	);
});

test("AudioParamSyncController rejects stale in-flight completions when superseded or reset", async (t) => {
	setAudioSessionToken("test-session");
	t.after(() => setAudioSessionToken(null));
	const firstGate = deferred<void>();
	let currentCalls = 0;
	let callCount = 0;

	const sync = new AudioParamSyncController({
		transport: {
			sessionSetEffectParam: () => {
				callCount += 1;
				if (callCount === 1) return firstGate.promise;
				return Promise.resolve(true);
			},
		} as never,
		scheduleFrame: (cb) => {
			queueMicrotask(cb);
			return 1;
		},
		cancelFrame: () => {},
		onSessionCurrent: () => {
			currentCalls += 1;
		},
	});

	sync.queue({
		type: "effect-param",
		clipId: "c1",
		effectId: "e1",
		param: "gain",
		value: 1,
	});
	await new Promise((r) => setTimeout(r, 5));

	// While first call is in-flight, queue a newer value for the same key.
	sync.queue({
		type: "effect-param",
		clipId: "c1",
		effectId: "e1",
		param: "gain",
		value: 2,
	});

	firstGate.resolve();
	await sync.flush();

	assert.equal(sync.getStaleResponsesRejected(), 1);
	assert.equal(currentCalls, 1);
});

test("UnifiedParamScheduler batches multiple callers into one scheduled frame", () => {
	let scheduledCount = 0;
	let frameCb: (() => void) | null = null;
	const scheduler = new UnifiedParamScheduler({
		schedule: (cb) => {
			scheduledCount += 1;
			frameCb = cb;
			return scheduledCount;
		},
		cancel: () => {},
	});

	let ran = 0;
	scheduler.schedule(() => {
		ran += 1;
	});
	scheduler.schedule(() => {
		ran += 1;
	});
	scheduler.schedule(() => {
		ran += 1;
	});

	assert.equal(scheduledCount, 1);
	assert.equal(scheduler.pendingCallbackCount, 3);
	frameCb!();
	assert.equal(ran, 3);
	assert.equal(scheduler.pendingCallbackCount, 0);
});

test("nativeAudioTransport coalesces overlapping sessionTap and sessionTrackTap polls", async () => {
	const { createNativeAudioTransport } = await import(
		"../src/features/editor/bridge/native-audio-transport"
	);
	const tapGate = deferred<{
		rmsDb: number;
		peakDb: number;
		hasSignal: boolean;
		waveform: number[];
		spectrum: number[];
		lufsMomentary: number;
		lufsShortTerm: number;
		lufsIntegrated: number;
		lufsRange: number;
		truePeakDb: number;
	}>();
	const trackGate = deferred<{
		leftRmsDb: number;
		leftPeakDb: number;
		hasSignal: boolean;
	}>();
	let sessionTapCalls = 0;
	let trackTapCalls = 0;

	const transport = createNativeAudioTransport(((command) => {
		if (command === "octavius_audio_session_tap") {
			sessionTapCalls += 1;
			return tapGate.promise as Promise<never>;
		}
		if (command === "octavius_audio_session_track_tap") {
			trackTapCalls += 1;
			return trackGate.promise as Promise<never>;
		}
		return Promise.resolve(null) as Promise<never>;
	}) as Parameters<typeof createNativeAudioTransport>[0]);

	// Simulate 4 independent meter/analysis panels polling concurrently.
	const p1 = transport.sessionTap({ frames: 2048, columns: 16, fftSize: 256 });
	const p2 = transport.sessionTap({ frames: 2048, columns: 16, fftSize: 256 });
	const p3 = transport.sessionTap({ frames: 2048, columns: 16, fftSize: 256 });
	const t1 = transport.sessionTrackTap("track-1");
	const t2 = transport.sessionTrackTap("track-1");

	assert.equal(sessionTapCalls, 1);
	assert.equal(trackTapCalls, 1);

	tapGate.resolve({
		rmsDb: -12,
		peakDb: -6,
		hasSignal: true,
		waveform: [],
		spectrum: [],
		lufsMomentary: -14,
		lufsShortTerm: -14,
		lufsIntegrated: -14,
		lufsRange: 3,
		truePeakDb: -6,
	});
	trackGate.resolve({
		leftRmsDb: -15,
		leftPeakDb: -8,
		hasSignal: true,
	});

	const [r1, r2, r3, tr1, tr2] = await Promise.all([p1, p2, p3, t1, t2]);
	assert.equal(r1?.rmsDb, -12);
	assert.equal(r2?.rmsDb, -12);
	assert.equal(r3?.rmsDb, -12);
	assert.equal(tr1?.leftRmsDb, -15);
	assert.equal(tr2?.leftRmsDb, -15);

	const stats = transport.getTapPollStats?.();
	assert.equal(stats?.initiated, 2);
	assert.equal(stats?.coalesced, 3);
	assert.equal(stats?.inFlight, 0);
});

test("nativeAudioTransport separates sessionTap coalescing by request shape", async () => {
	const { createNativeAudioTransport } = await import(
		"../src/features/editor/bridge/native-audio-transport"
	);
	const seenShapes: Array<Record<string, unknown>> = [];
	const transport = createNativeAudioTransport((async (_cmd: string, args?: unknown) => {
		const a = (args ?? {}) as Record<string, unknown>;
		seenShapes.push(a);
		return {
			rmsDb: -10,
			peakDb: -5,
			hasSignal: true,
			spectrumDb: new Array(Number(a.columns ?? 0)).fill(0.5),
			lufsMomentary: -14,
			lufsShortTerm: -14,
			lufsIntegrated: -14,
			lufsRange: 3,
			truePeakDb: -5,
		} as never;
	}) as never);

	const [a, b, c] = await Promise.all([
		transport.sessionTap({ frames: 256, columns: 8, fftSize: 256 }),
		transport.sessionTap({ frames: 256, columns: 8, fftSize: 256 }),
		transport.sessionTap({ frames: 2048, columns: 32, fftSize: 1024 }),
	]);
	assert.equal(seenShapes.length, 2);
	assert.equal(a?.spectrumDb?.length, 8);
	assert.equal(b?.spectrumDb?.length, 8);
	assert.equal(c?.spectrumDb?.length, 32);
});
