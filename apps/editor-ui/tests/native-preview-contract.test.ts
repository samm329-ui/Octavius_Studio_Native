/**
 * tests/native-preview-contract.test.ts
 *
 * Contract tests for GATE 1.3 — the `octavius://preview-frame` program-monitor
 * surface (ledger I.10.2: one surface per change, each with its own contract
 * test; App. H.11 wiring set).
 *
 * WHAT THESE PROVE
 * ----------------
 * The scene surface is judged on the same locked constraints as the transport
 * surface, plus its own payload shape:
 *   (b) the shell's streamed frames reach React,
 *   (c) they arrive **without polling**,
 *   (d) **no second playback clock** is created — this surface is pixels only,
 *   (e) no project serialization per frame,
 *   (f) disabling the bridge cannot break the UI,
 *   plus: the four wire fields and the nested transport shape match the Rust
 *   `PreviewFrame` byte-for-byte, and the base64 body is wrapped in a data URL
 *   exactly once (a doubled prefix paints nothing).
 *
 * The wire protocol is asserted against a fake `window.__TAURI_INTERNALS__`
 * built from the real Tauri 2.11.5 source, not from `@tauri-apps/api` — the
 * whole point of the shim is that the package is absent.
 *
 * RUN: node --import tsx --test tests/native-preview-contract.test.ts
 */

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import {
	isNativeShell,
	listenNativeEvent,
} from "../src/features/editor/bridge/native-event-bridge";
import {
	NATIVE_PREVIEW_FRAME_EVENT,
	NATIVE_PREVIEW_FRAME_FIELDS,
	NATIVE_PREVIEW_IMAGE_FIELDS,
	type NativePreviewFrame,
	type NativePreviewImage,
	clearNativePreviewImage,
	getNativePreviewDeliveryStats,
	getNativePreviewImage,
	getVisibleNativePreviewImage,
	installNativePreview,
	isNativePreviewAvailable,
	isNativePreviewGateOpen,
	isNativePreviewInstalled,
	nativePreviewDataUrl,
	nativePreviewStreamState,
	publishNativePreviewImage,
	reportNativePreviewDecodeError,
	reportNativePreviewDecoded,
	retryNativePreviewStream,
	setNativePreviewGate,
	subscribeNativePreview,
	subscribeNativePreviewChange,
	uninstallNativePreview,
} from "../src/features/editor/player/native-preview";
import {
	type NativeRenderedFrame,
	setNativePreviewEnabled,
} from "../src/features/editor/player/native-preview-driver";
import { noteNativePreviewTransport } from "../src/features/editor/player/native-preview-scrub";
import {
	NATIVE_PLAYBACK_TICK_EVENT,
	NATIVE_TRANSPORT_FIELDS,
	type NativePlaybackTransport,
	getNativeTransport,
	installNativeTransport,
	uninstallNativeTransport,
} from "../src/features/editor/player/native-transport";

const HERE = dirname(fileURLToPath(import.meta.url));
const BRIDGE_SRC = join(
	HERE,
	"../src/features/editor/bridge/native-event-bridge.ts",
);
const PREVIEW_SRC = join(
	HERE,
	"../src/features/editor/player/native-preview.ts",
);

// ---------------------------------------------------------------------------
// Fake Tauri host (same shape as native-transport-contract.test.ts)
// ---------------------------------------------------------------------------

interface InvokeCall {
	cmd: string;
	payload: unknown;
}

interface FakeHost {
	invokes: InvokeCall[];
	completeListen(eventId?: number): void;
	completeAllListens(eventId?: number): void;
	deliver(event: string, payload: unknown, eventId?: number): void;
	callbackIds(): number[];
	isRegistered(id: number): boolean;
	teardown(): void;
}

interface FakeHostOptions {
	onInvoke?: (cmd: string, payload: unknown) => Promise<unknown> | unknown;
}

function installFakeHost(options: FakeHostOptions = {}): FakeHost {
	const invokes: InvokeCall[] = [];
	const callbacks = new Map<number, (data: unknown) => void>();
	const registrations = new Map<number, string>();
	const pendingListens: Array<{
		event: string;
		resolve: (id: number) => void;
	}> = [];
	let nextCallbackId = 1;
	let nextEventId = 7;

	const internals = {
		invoke(cmd: string, payload?: unknown): Promise<unknown> {
			invokes.push({ cmd, payload });
			if (cmd === "plugin:event|listen") {
				const override = options.onInvoke?.(cmd, payload);
				if (override !== undefined) return Promise.resolve(override);
				return new Promise<number>((resolve) => {
					const event =
						typeof payload === "object" &&
						payload !== null &&
						"event" in payload
							? String((payload as { event: unknown }).event ?? "")
							: "";
					const handler =
						typeof payload === "object" &&
						payload !== null &&
						"handler" in payload
							? Number((payload as { handler: unknown }).handler)
							: -1;
					if (Number.isInteger(handler) && handler >= 0)
						registrations.set(handler, event);
					pendingListens.push({ event, resolve });
				});
			}
			const override = options.onInvoke?.(cmd, payload);
			if (override !== undefined) return Promise.resolve(override);
			return Promise.resolve(undefined);
		},
		transformCallback(callback: (data: unknown) => void): number {
			const id = nextCallbackId++;
			callbacks.set(id, callback);
			return id;
		},
		unregisterCallback(id: number): void {
			callbacks.delete(id);
			registrations.delete(id);
		},
	};

	(globalThis as unknown as { window: unknown }).window = {
		__TAURI_INTERNALS__: internals,
	};

	return {
		invokes,
		completeListen(eventId?: number) {
			const id = eventId ?? nextEventId++;
			pendingListens.shift()?.resolve(id);
		},
		completeAllListens(eventId?: number) {
			let id = eventId ?? nextEventId;
			while (pendingListens.length > 0) {
				pendingListens.shift()?.resolve(id);
				id += 1;
			}
			nextEventId = id;
		},
		deliver(event: string, payload: unknown, eventId = 7) {
			for (const [id, callback] of callbacks.entries()) {
				if (registrations.get(id) === event) {
					callback({ event, payload, id: eventId });
				}
			}
		},
		callbackIds: () => [...callbacks.keys()],
		isRegistered: (id: number) => callbacks.has(id),
		teardown() {
			delete (globalThis as unknown as { window?: unknown }).window;
		},
	};
}

function listenCall(host: FakeHost): InvokeCall {
	const call = host.invokes.find((c) => c.cmd === "plugin:event|listen");
	assert.ok(
		call,
		`no plugin:event|listen call; saw ${JSON.stringify(host.invokes)}`,
	);
	return call;
}

/** A 1x1 transparent PNG — the smallest real payload the shell can send. */
const TINY_PNG_B64 =
	"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const SAMPLE_TRANSPORT: NativePlaybackTransport = {
	sequence: 11,
	playing: true,
	playhead_ms: 1234.5,
	playback_rate: 1,
	loop_enabled: false,
	loop_in_ms: 0,
	loop_out_ms: 5000,
};

/**
 * A source the shell could not decode — the `blob:` case.
 *
 * Deliberately NON-empty in the sample: an empty list would let the field be
 * dropped somewhere along the wire→narrow→mirror path and every assertion here
 * would still pass. With a real value, "the mirror kept it" is falsifiable.
 */
const SKIPPED_SOURCES = ["blob:http://localhost/abc"];

const SAMPLE_FRAME: NativePreviewFrame = {
	transport: SAMPLE_TRANSPORT,
	width: 640,
	height: 360,
	png_base64: TINY_PNG_B64,
	frame_index: 37,
	transport_sequence: 7,
	ring_sequence: 92,
	generation: 4,
	timestamp_us: 1_234_500,
	skipped_sources: SKIPPED_SOURCES,
	// The live stream carries the worker's snapshot revision (playback-path
	// stale-frame diagnosis) — same field the scrub path already sent.
	revision: 41,
};

/**
 * What the mirror should hold after that frame arrives.
 *
 * The mirror is deliberately narrower than the wire payload: the on-demand
 * `octavius_render_frame` path produces pixels with **no** transport, so the
 * stored value is the part both sources share. Asserting the narrowed shape here
 * is what stops the stream from silently re-widening it.
 *
 * `skipped_sources` IS part of the narrowed shape, and deliberately so: it
 * describes the pixels (`this frame is missing these clips`), not the transport.
 * Dropping it in the narrowing step would leave the execution readout unable to
 * tell a frame containing the user's clip from a black frame that skipped it.
 */
const SAMPLE_IMAGE: NativePreviewImage = {
	width: SAMPLE_FRAME.width,
	height: SAMPLE_FRAME.height,
	png_base64: SAMPLE_FRAME.png_base64,
	frame_index: SAMPLE_FRAME.frame_index,
	transport_sequence: SAMPLE_FRAME.transport_sequence,
	ring_sequence: SAMPLE_FRAME.ring_sequence,
	generation: SAMPLE_FRAME.generation,
	timestamp_us: SAMPLE_FRAME.timestamp_us,
	skipped_sources: SAMPLE_FRAME.skipped_sources,
	// The stream revision narrows into the mirror with the pixels (stale
	// playback frames stay attributable). A scrub frame WITH a revision must
	// still narrow too — pinned by the dedicated revision test below.
	revision: SAMPLE_FRAME.revision,
};

function reset(): void {
	uninstallNativePreview();
	uninstallNativeTransport();
	// P1: uninstall early-returns when never installed, which would leak an
	// open gate across tests — close it explicitly so every test starts OFF.
	setNativePreviewGate(false);
}

/**
 * Drain pending microtasks. A macrotask is used deliberately: the teardown path
 * has three links (the `invoke` promise, `.catch`, `.finally`), so a fixed
 * number of `await Promise.resolve()` calls is brittle.
 */
function flush(): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, 0));
}

// ---------------------------------------------------------------------------
// (f) inert outside the native shell
// ---------------------------------------------------------------------------

test("installNativePreview is a no-op outside the native shell", () => {
	reset();
	assert.equal(typeof (globalThis as { window?: unknown }).window, "undefined");
	const stop = installNativePreview();
	assert.equal(
		typeof stop,
		"function",
		"must still hand back a callable uninstall",
	);
	assert.equal(getNativePreviewImage(), null, "mirror stays empty on web");
	assert.equal(isNativePreviewAvailable(), false);
	stop();
	reset();
});

test("installNativePreview is a no-op on a partial injection", () => {
	reset();
	// A stale/partial host must read as "no shell" rather than throw deep inside
	// a render callback.
	(globalThis as unknown as { window: unknown }).window = {
		__TAURI_INTERNALS__: { invoke: () => Promise.resolve() },
	};
	assert.equal(isNativeShell(), false);
	const stop = installNativePreview();
	assert.equal(getNativePreviewImage(), null);
	stop();
	delete (globalThis as unknown as { window?: unknown }).window;
	reset();
});

test("installNativePreview does not subscribe when there is no shell", () => {
	reset();
	const host = installFakeHost();
	host.teardown();
	installNativePreview();
	// No host at all: nothing to assert on the host, but the mirror must stay
	// empty and teardown must be safe.
	assert.equal(getNativePreviewImage(), null);
	reset();
});

// ---------------------------------------------------------------------------
// (b) the wire protocol
// ---------------------------------------------------------------------------

test("the surface subscribes to the exact event name the shell emits", () => {
	reset();
	const host = installFakeHost();
	try {
		const stop = installNativePreview();
		const payload = listenCall(host).payload as { event: string };
		assert.equal(payload.event, "octavius://preview-frame");
		assert.equal(NATIVE_PREVIEW_FRAME_EVENT, "octavius://preview-frame");
		stop();
	} finally {
		host.teardown();
		reset();
	}
});

test("the listen payload uses EventTarget::Any and a bare callback id", () => {
	reset();
	const host = installFakeHost();
	try {
		const stop = installNativePreview();
		const payload = listenCall(host).payload as {
			event: string;
			target: { kind: string };
			handler: number;
		};
		// `EventTarget` is `#[serde(tag = "kind")]`; `app.emit` only reaches
		// listeners whose target satisfies `match_any_or_filter` with no filter.
		assert.deepEqual(payload.target, { kind: "Any" });
		assert.equal(
			typeof payload.handler,
			"number",
			"CallbackFn(pub u32) is a bare integer",
		);
		assert.ok(host.callbackIds().includes(payload.handler));
		stop();
	} finally {
		host.teardown();
		reset();
	}
});

test("the handler receives the {event, payload, id} envelope and unwraps the payload", () => {
	reset();
	const host = installFakeHost();
	try {
		const seen: Array<{
			frame: NativePreviewFrame;
			event: string;
			id: number;
		}> = [];
		const stop = listenNativeEvent<NativePreviewFrame>(
			NATIVE_PREVIEW_FRAME_EVENT,
			(frame, envelope) => {
				seen.push({ frame, event: envelope.event, id: envelope.id });
			},
		);
		assert.ok(stop);
		host.completeListen(11);
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 11);

		assert.equal(seen.length, 1, "exactly one delivery");
		assert.deepEqual(
			seen[0].frame,
			SAMPLE_FRAME,
			"payload is unwrapped for the caller",
		);
		assert.equal(seen[0].event, "octavius://preview-frame");
		assert.equal(seen[0].id, 11);
		stop();
	} finally {
		host.teardown();
		reset();
	}
});

// ---------------------------------------------------------------------------
// the payload contract (Rust `PreviewFrame`)
// ---------------------------------------------------------------------------

test("the wire shape is exactly the Rust `PreviewFrame` fields", () => {
	assert.deepEqual(
		[...NATIVE_PREVIEW_FRAME_FIELDS],
		[
			"transport",
			"width",
			"height",
			"png_base64",
			"frame_index",
			"transport_sequence",
			"ring_sequence",
			"generation",
			"timestamp_us",
			"skipped_sources",
			"revision",
		],
		"a renamed Rust field must break this, not arrive as undefined",
	);
	// The declared field list must match the interface at runtime.
	assert.deepEqual(
		[...NATIVE_PREVIEW_FRAME_FIELDS].sort(),
		Object.keys(SAMPLE_FRAME).sort(),
	);
});

test("the mirror's field contract matches the mirror, not just the wire", () => {
	// `NATIVE_PREVIEW_IMAGE_FIELDS` was declared as "the mirror's contract, from
	// either source" and then never asserted anywhere — a guard with no test is
	// indistinguishable from no guard. The mirror is the thing the UI actually
	// reads (the execution readout reads it), so pin it.
	assert.deepEqual(
		[...NATIVE_PREVIEW_IMAGE_FIELDS].sort(),
		[...Object.keys(SAMPLE_IMAGE)].sort(),
		"the mirror's declared fields must be exactly what the mirror holds",
	);

	// And it must be a STRICT SUBSET of the wire payload: the mirror drops
	// `transport` (it describes why a frame exists, not what to draw) but
	// must keep `skipped_sources` (which describes these pixels) AND
	// `revision` (which attributes the pixels to a project state).
	for (const field of NATIVE_PREVIEW_IMAGE_FIELDS) {
		assert.ok(
			(NATIVE_PREVIEW_FRAME_FIELDS as readonly string[]).includes(field),
			`the mirror field "${field}" must exist on the wire payload too`,
		);
	}
	assert.ok(
		(NATIVE_PREVIEW_IMAGE_FIELDS as readonly string[]).includes("revision"),
		"the mirror MUST carry the revision: it proves which slider value — or which playback project state — reached the screen",
	);
	assert.ok(
		!(NATIVE_PREVIEW_IMAGE_FIELDS as readonly string[]).includes("transport"),
		"the mirror must not carry the transport — the narrowing is the contract",
	);
	assert.ok(
		(NATIVE_PREVIEW_IMAGE_FIELDS as readonly string[]).includes(
			"skipped_sources",
		),
		"the mirror MUST carry skipped_sources: the readout reads the mirror, so " +
			"dropping it here would make a black frame report as fully native",
	);
});

test("the nested transport reuses the playback-tick field set — one contract, two surfaces", () => {
	// The shell serializes `PreviewFrame.transport` with the same
	// `PlaybackTransport` struct the tick event uses, so the two surfaces must
	// never drift apart. Sharing the constant is what makes that structural.
	assert.deepEqual(
		Object.keys(SAMPLE_TRANSPORT).sort(),
		[...NATIVE_TRANSPORT_FIELDS].sort(),
	);
	// Two distinct events: the tick carries scalars, this one carries pixels.
	// Pinned as literals rather than compared to each other — comparing two
	// disjoint literal types is a compile error, not a test.
	assert.equal(NATIVE_PLAYBACK_TICK_EVENT, "octavius://playback-tick");
	assert.equal(NATIVE_PREVIEW_FRAME_EVENT, "octavius://preview-frame");
});

test("width/height are numbers and png_base64 is a bare base64 body", () => {
	const frame: NativePreviewFrame = { ...SAMPLE_FRAME };
	assert.equal(typeof frame.width, "number");
	assert.equal(typeof frame.height, "number");
	assert.equal(typeof frame.png_base64, "string");
	assert.ok(
		!frame.png_base64.startsWith("data:"),
		"the body must NOT carry the data-url prefix; the UI adds it once",
	);
	// Real base64 (the PNG magic survives a decode).
	const decoded = Buffer.from(frame.png_base64, "base64");
	assert.equal(decoded.subarray(1, 4).toString("latin1"), "PNG");
});

// ---------------------------------------------------------------------------
// the data URL — the one thing the consumer paints
// ---------------------------------------------------------------------------

test("nativePreviewDataUrl adds the data-url prefix exactly once", () => {
	const url = nativePreviewDataUrl(SAMPLE_FRAME);
	assert.equal(url, `data:image/png;base64,${TINY_PNG_B64}`);
	assert.equal(
		url.split("data:image/png;base64,").length - 1,
		1,
		"a doubled prefix paints nothing",
	);
});

test("nativePreviewDataUrl is stable for the same frame", () => {
	assert.equal(
		nativePreviewDataUrl(SAMPLE_FRAME),
		nativePreviewDataUrl({ ...SAMPLE_FRAME }),
	);
});

// ---------------------------------------------------------------------------
// (c) push-only delivery
// ---------------------------------------------------------------------------

test("a streamed frame reaches subscribers synchronously, with no polling", () => {
	reset();
	const host = installFakeHost();
	try {
		const seen: NativePreviewImage[] = [];
		installNativePreview();
		const off = subscribeNativePreview((f) => seen.push(f));
		host.completeListen(3);

		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 3);
		assert.equal(seen.length, 1, "delivery is synchronous — no tick, no timer");
		assert.deepEqual(getNativePreviewImage(), SAMPLE_IMAGE);

		// A second frame replaces the mirror rather than accumulating.
		const second: NativePreviewFrame = {
			...SAMPLE_FRAME,
			width: 360,
			height: 640,
		};
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, second, 3);
		assert.equal(seen.length, 2);
		assert.equal(getNativePreviewImage()?.width, 360);

		off();
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 3);
		assert.equal(seen.length, 2, "unsubscribed listeners stop receiving");
	} finally {
		host.teardown();
		reset();
	}
});

test("subscribing after a frame has arrived still fires immediately", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen(4);
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 4);

		const seen: NativePreviewImage[] = [];
		subscribeNativePreview((f) => seen.push(f));
		assert.equal(
			seen.length,
			1,
			"a mid-playback subscriber must not be left blank",
		);
		assert.deepEqual(seen[0], SAMPLE_IMAGE);
	} finally {
		host.teardown();
		reset();
	}
});

test("a listener may unsubscribe itself during delivery", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen(5);
		let calls = 0;
		const off = subscribeNativePreview(() => {
			calls += 1;
			off();
		});
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 5);
		assert.equal(calls, 1);
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 5);
		assert.equal(
			calls,
			1,
			"self-unsubscribe during iteration must not throw or re-fire",
		);
	} finally {
		host.teardown();
		reset();
	}
});

// ---------------------------------------------------------------------------
// lifecycle
// ---------------------------------------------------------------------------

test("installNativePreview is idempotent", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		installNativePreview();
		installNativePreview();
		const listens = host.invokes.filter((c) => c.cmd === "plugin:event|listen");
		assert.equal(listens.length, 1, "one subscription, not three");
	} finally {
		host.teardown();
		reset();
	}
});

test("uninstallNativePreview unlistens and clears the mirror", async () => {
	reset();
	const host = installFakeHost();
	try {
		const stop = installNativePreview();
		const handlerId = (listenCall(host).payload as { handler: number }).handler;
		host.completeListen(42);
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 42);
		assert.deepEqual(getNativePreviewImage(), SAMPLE_IMAGE);

		stop();
		await flush();

		const unlisten = host.invokes.find(
			(c) => c.cmd === "plugin:event|unlisten",
		);
		assert.ok(unlisten, "must tell Rust to stop emitting to us");
		assert.deepEqual(unlisten.payload, {
			event: "octavius://preview-frame",
			eventId: 42,
		});
		assert.equal(
			host.isRegistered(handlerId),
			false,
			"callback id must not be retained",
		);
		assert.equal(getNativePreviewImage(), null, "mirror is cleared");
	} finally {
		host.teardown();
		reset();
	}
});

test("disposing before listen resolves still releases the Rust-side listener", async () => {
	reset();
	const host = installFakeHost();
	try {
		const stop = installNativePreview();
		// Unmount while `plugin:event|listen` is still in flight — normal under
		// React StrictMode's double-mount.
		stop();
		host.completeListen(99);
		await flush();

		const unlisten = host.invokes.find(
			(c) => c.cmd === "plugin:event|unlisten",
		);
		assert.ok(unlisten, "the late-resolving listen must still be released");
		assert.deepEqual(unlisten.payload, {
			event: "octavius://preview-frame",
			eventId: 99,
		});
	} finally {
		host.teardown();
		reset();
	}
});

test("teardown leaves no subscribers behind", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen(6);
		const seen: NativePreviewImage[] = [];
		subscribeNativePreview((f) => seen.push(f));

		uninstallNativePreview();
		// Re-install with a fresh host: a stale subscriber from the previous
		// lifetime must not receive the new stream.
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 6);
		assert.equal(
			seen.length,
			0,
			"teardown must not leak subscribers into the next install",
		);
	} finally {
		host.teardown();
		reset();
	}
});

test("the install handle performs the FULL teardown, not just the Rust unlisten", async () => {
	// Regression: the handle used to be the raw `plugin:event|unlisten` result,
	// which left the mirror populated and `installed` true. The next install was
	// then a silent no-op — the program monitor would stay frozen forever with no
	// error anywhere. The handle must be indistinguishable from the named
	// uninstall.
	reset();
	const host = installFakeHost();
	try {
		const handle = installNativePreview();
		host.completeListen(21);
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 21);
		assert.deepEqual(
			getNativePreviewImage(),
			SAMPLE_IMAGE,
			"precondition: a frame is mirrored",
		);

		handle();
		await flush();

		assert.equal(
			getNativePreviewImage(),
			null,
			"the handle must clear the mirror",
		);
		assert.equal(isNativePreviewAvailable(), true, "still inside the shell");

		installNativePreview();
		const listens = host.invokes.filter((c) => c.cmd === "plugin:event|listen");
		assert.equal(
			listens.length,
			2,
			"re-install after the handle must actually re-subscribe",
		);
	} finally {
		host.teardown();
		reset();
	}
});

test("a torn-down surface can be re-installed and streams again", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen(31);
		uninstallNativePreview();

		// Second lifetime — a fresh callback is registered.
		installNativePreview();
		host.completeListen(32);

		const seen: NativePreviewImage[] = [];
		subscribeNativePreview((f) => seen.push(f));
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 32);
		assert.equal(seen.length, 1, "the second lifetime must receive frames");
		assert.deepEqual(getNativePreviewImage(), SAMPLE_IMAGE);
	} finally {
		host.teardown();
		reset();
	}
});

test("a frame arriving after teardown is ignored", () => {
	// The Rust-side unlisten is asynchronous, so the JS callback can still fire
	// once more after teardown. A torn-down surface must not resurrect.
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen(41);
		uninstallNativePreview();

		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 41);
		assert.equal(getNativePreviewImage(), null, "teardown must be final");
	} finally {
		host.teardown();
		reset();
	}
});

// ---------------------------------------------------------------------------
// The single writer (added 2026-09-18 with the on-demand scrub path)
//
// There are two sources of native pixels — the stream and `octavius_render_frame`
// — and they must share ONE slot. A second slot would be duplicate state, and a
// consumer choosing between them could show a stale scrub frame over live
// playback. These pin the shared writer's two halves: it stores, and it refuses.
// ---------------------------------------------------------------------------

test("the writer is dropped when the surface is not installed", () => {
	reset();
	assert.equal(
		isNativePreviewInstalled(),
		false,
		"precondition: not installed",
	);
	publishNativePreviewImage(SAMPLE_IMAGE);
	assert.equal(
		getNativePreviewImage(),
		null,
		"a scrub request that outlived a teardown must not repaint the monitor",
	);
});

test("the writer stores and notifies while installed", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();

		const seen: NativePreviewImage[] = [];
		subscribeNativePreview((image) => seen.push(image));
		publishNativePreviewImage(SAMPLE_IMAGE);

		assert.deepEqual(getNativePreviewImage(), SAMPLE_IMAGE);
		assert.deepEqual(seen, [SAMPLE_IMAGE]);
	} finally {
		host.teardown();
		reset();
	}
});

test("a scrub frame and a stream frame share one slot — newest write wins", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 7);
		assert.equal(
			getNativePreviewImage()?.width,
			640,
			"precondition: the stream frame landed",
		);

		// The two pixel sources need not share dimensions, so the size identifies
		// which source is stored in this regression.
		publishNativePreviewImage({
			width: 320,
			height: 180,
			png_base64: TINY_PNG_B64,
			revision: 42,
		});

		const held = getNativePreviewImage();
		assert.equal(
			held?.width,
			320,
			"one slot: the newest write replaces the older",
		);
		assert.equal(held?.height, 180);
		assert.equal(
			held?.revision,
			42,
			"the scrub-path revision travels with the pixels it describes",
		);
	} finally {
		host.teardown();
		reset();
	}
});

test("a stream frame's revision narrows into the mirror with its pixels", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();
		// SAMPLE_FRAME carries revision 41 on the STREAM path (the worker's
		// snapshot revision). After narrowing, the mirror must still say 41:
		// a frozen playback frame stays attributable to its project state.
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 9);
		assert.equal(
			getNativePreviewImage()?.revision,
			41,
			"the stream-path revision travels with the pixels it describes",
		);
	} finally {
		host.teardown();
		reset();
	}
});

test("a burst of arrivals before paint delivers only the newest frame", () => {
	reset();
	const host = installFakeHost();
	// A browser frame loop: capture scheduled flushes instead of running them.
	const pending: FrameRequestCallback[] = [];
	(globalThis as any).requestAnimationFrame = (cb: FrameRequestCallback) => {
		pending.push(cb);
		return pending.length;
	};
	try {
		installNativePreview();
		host.completeListen();

		const seen: NativePreviewImage[] = [];
		subscribeNativePreview((image) => seen.push(image));
		const before = getNativePreviewDeliveryStats();

		const a = { width: 640, height: 360, png_base64: TINY_PNG_B64 };
		const b = { width: 320, height: 180, png_base64: TINY_PNG_B64 };
		const c = { width: 160, height: 90, png_base64: TINY_PNG_B64 };
		publishNativePreviewImage(a);
		publishNativePreviewImage(b);
		publishNativePreviewImage(c);

		assert.deepEqual(seen, [], "nothing delivered before the browser paints");
		assert.deepEqual(
			getNativePreviewImage(),
			c,
			"the store always holds the newest arrival",
		);

		// The browser paints once: every pending flush is the same newest frame.
		for (const flush of pending.splice(0)) flush(16);
		assert.equal(seen.length, 1, "one delivery for three arrivals");
		assert.deepEqual(seen[0], c, "and it is the newest frame");

		const after = getNativePreviewDeliveryStats();
		assert.equal(after.arrived - before.arrived, 3);
		assert.equal(after.delivered - before.delivered, 1);
		assert.equal(after.coalesced - before.coalesced, 2);
		assert.equal(after.decoded - before.decoded, 0);

		reportNativePreviewDecoded();
		reportNativePreviewDecodeError();
		const decoded = getNativePreviewDeliveryStats();
		assert.equal(decoded.decoded - before.decoded, 1);
		assert.equal(decoded.decodeErrors - before.decodeErrors, 1);
	} finally {
		delete (globalThis as any).requestAnimationFrame;
		host.teardown();
		reset();
	}
});

test("the overlay decode reports an arrival-to-decode span", () => {
	// P2: the only UI-display latency number measurable without a shared
	// clock with Rust — arrival (publish) to image decode (onLoad).
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();

		publishNativePreviewImage({ width: 64, height: 36, png_base64: TINY_PNG_B64 });
		reportNativePreviewDecoded();
		const { lastArrivalToDecodeMs } = getNativePreviewDeliveryStats();
		assert.equal(typeof lastArrivalToDecodeMs, "number");
		assert.ok(
			(lastArrivalToDecodeMs ?? -1) >= 0,
			`decode span must be non-negative, got ${lastArrivalToDecodeMs}`,
		);
	} finally {
		host.teardown();
		reset();
	}
});

test("production handoff: a late paused response cannot overwrite a newer live frame", async () => {
	reset();
	const renders: Array<(frame: NativeRenderedFrame) => void> = [];
	const host = installFakeHost({
		onInvoke: (cmd) => {
			if (cmd === "octavius_preview_config") {
				return Promise.resolve({ enabled: true, width: 640, height: 360 });
			}
			if (cmd === "octavius_render_frame") {
				return new Promise<NativeRenderedFrame>((resolve) => {
					renders.push(resolve);
				});
			}
			return undefined;
		},
	});

	try {
		installNativePreview();
		installNativeTransport();
		host.completeAllListens(20);
		setNativePreviewGate(true);
		const config = await setNativePreviewEnabled(true);
		await flush();
		assert.deepEqual(config, { enabled: true, width: 640, height: 360 });
		assert.equal(nativePreviewStreamState(), "ready");

		const paused: NativePlaybackTransport = {
			sequence: 11,
			playing: false,
			playhead_ms: 0,
			playback_rate: 1,
			loop_enabled: false,
			loop_in_ms: 0,
			loop_out_ms: 5000,
		};
		noteNativePreviewTransport(paused);
		assert.equal(
			renders.length,
			1,
			"the paused preview request must be in flight",
		);

		const playing: NativePlaybackTransport = {
			...paused,
			sequence: 12,
			playing: true,
			playhead_ms: 1000,
		};
		host.deliver(NATIVE_PLAYBACK_TICK_EVENT, playing, 22);
		assert.equal(
			getNativeTransport()?.playing,
			true,
			"the production scrubber must see Play",
		);

		const liveFrame: NativePreviewFrame = {
			transport: playing,
			width: 640,
			height: 360,
			png_base64: "live-frame",
			skipped_sources: [],
		};
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, liveFrame, 23);
		assert.equal(
			getNativePreviewImage()?.png_base64,
			"live-frame",
			"precondition: the live frame arrived before the old response resolved",
		);

		renders[0]({
			width: 320,
			height: 180,
			png_base64: "old-frame",
			skipped_sources: [],
		});
		await flush();
		assert.equal(
			getNativePreviewImage()?.png_base64,
			"live-frame",
			"the late paused response must not overwrite the live stream",
		);
		assert.equal(
			getVisibleNativePreviewImage()?.png_base64,
			"live-frame",
			"the overlay must keep showing the live frame",
		);

		await setNativePreviewEnabled(false);
	} finally {
		host.teardown();
		reset();
	}
});

test("a failed live subscription is reported and can be retried without reinstalling", async () => {
	reset();
	let listenAttempts = 0;
	const host = installFakeHost({
		onInvoke: (cmd) => {
			if (cmd === "plugin:event|listen") {
				listenAttempts += 1;
				if (listenAttempts === 1)
					return Promise.reject(new Error("listen down"));
			}
			return undefined;
		},
	});

	try {
		installNativePreview();
		await flush();
		assert.equal(listenAttempts, 1);
		assert.equal(
			nativePreviewStreamState(),
			"failed",
			"a rejected subscription must not masquerade as a live surface",
		);

		assert.equal(
			retryNativePreviewStream(),
			true,
			"the same lifetime must be able to retry",
		);
		assert.equal(listenAttempts, 2, "retry must issue a second listen");
		host.completeListen(77);
		await flush();
		assert.equal(nativePreviewStreamState(), "ready");

		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 77);
		assert.deepEqual(
			getNativePreviewImage(),
			SAMPLE_IMAGE,
			"the retried stream must deliver",
		);
	} finally {
		host.teardown();
		reset();
	}
});

// ---------------------------------------------------------------------------
// (c)/(d)/(e) structural guards
// ---------------------------------------------------------------------------

test("the preview surface does not poll", () => {
	for (const file of [PREVIEW_SRC, BRIDGE_SRC]) {
		const src = readFileSync(file, "utf8");
		for (const token of ["setInterval", "setTimeout", "setImmediate"]) {
			assert.ok(
				!src.includes(token),
				`${file} must not use ${token} — delivery is push-only (criterion c)`,
			);
		}
	}
	// Newest-frame-wins coalescing schedules at most one rAF flush per burst
	// of arrivals. That is still push-only — the flush exists solely because
	// an arrival scheduled it, never on a timer — so requestAnimationFrame is
	// allowed in the mirror only in that shape: scheduled from the publish
	// path, never self-perpetuating.
	const mirror = readFileSync(PREVIEW_SRC, "utf8");
	assert.ok(
		mirror.includes("requestAnimationFrame(flushCoalesced)"),
		"the single rAF must be the arrival-driven coalescing flush",
	);
	assert.equal(
		(mirror.match(/requestAnimationFrame\(/g) ?? []).length,
		1,
		"exactly one rAF scheduling site — no render loop may live here",
	);
});

test("the surface is pixels-only: it cannot touch the store, the playhead or the transport driver", () => {
	// Structural proof of criteria (d) and (e): with no import edge to the store,
	// the commands module, the playhead writer or the transport driver, this
	// module *cannot* create a second clock, dispatch a command, or drive the
	// transport, no matter what a future edit intends.
	const src = readFileSync(PREVIEW_SRC, "utf8");
	for (const forbidden of [
		"engine-core",
		"engine/commands",
		"live-playhead",
		"native-transport-driver",
		"engineStore",
		"dispatch(",
	]) {
		assert.ok(
			!src.includes(forbidden),
			`native-preview.ts must not reference ${forbidden} — it is an observer of pixels only`,
		);
	}
});

test("the surface never serializes the project", () => {
	const src = readFileSync(PREVIEW_SRC, "utf8");
	for (const token of ["JSON.stringify", "JSON.parse"]) {
		assert.ok(
			!src.includes(token),
			`native-preview.ts must not use ${token} — no per-frame project work (I.2)`,
		);
	}

	// The strongest form of the same claim: the module has exactly four import
	// edges — the bridge, the diagnostics logger (shell-only console output,
	// no store/clock/dispatcher reach), the type-only transport contract
	// (erased at runtime), and the streaming canvas state holder (a leaf
	// module with no imports of its own) — so there is no reachable path to
	// the store, the persistence layer or the dispatcher. Anchored to
	// `import` so prose like `from "never installed"` cannot match.
	const froms = [...src.matchAll(/^\s*import[\s\S]*?from\s+"([^"]+)"/gm)].map(
		(m) => m[1],
	);
	assert.deepEqual(
		froms.sort(),
		[
			"../bridge/native-event-bridge",
			"../bridge/preview-diag",
			"./native-transport",
			"./playback-diagnostics",
			"./webgpu-preview-state",
		],
		"only the bridge, the diagnostics logger, the transport field contract, the" +
			" inert canvas-state leaf and the presentation-based diagnostics module may be imported",
	);
	assert.ok(
		src.includes(
			'import type { NativePlaybackTransport } from "./native-transport"',
		),
		"the transport import must stay type-only so it adds no runtime edge",
	);
});

// ---------------------------------------------------------------------------
// P1 — the Native-OFF invariant: the gate, the clear, and the change signal
// ---------------------------------------------------------------------------

test("the gate is closed by default: Native OFF means no native pixels", () => {
	reset();
	uninstallNativePreview();
	setNativePreviewGate(false);
	assert.equal(isNativePreviewGateOpen(), false);
	assert.equal(
		getVisibleNativePreviewImage(),
		null,
		"the paintable read is null while the gate is closed",
	);
});

test("closing the gate drops the stored pixels atomically", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 7);
		assert.notEqual(
			getNativePreviewImage(),
			null,
			"precondition: pixels stored",
		);

		setNativePreviewGate(true);
		assert.notEqual(
			getVisibleNativePreviewImage(),
			null,
			"precondition: visible while open",
		);

		setNativePreviewGate(false);
		assert.equal(
			getNativePreviewImage(),
			null,
			"close must drop the pixels, not just hide them",
		);
		assert.equal(getVisibleNativePreviewImage(), null);
		assert.equal(isNativePreviewGateOpen(), false);
	} finally {
		host.teardown();
		reset();
	}
});

test("a closed gate hides a stored frame from the paintable read", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();
		// Publish while the gate is closed (e.g. a stream frame that landed
		// after disable): the raw read keeps it for diagnostics, but the
		// paintable read must stay null so it can never cover the web view.
		setNativePreviewGate(false);
		publishNativePreviewImage(SAMPLE_IMAGE);
		assert.notEqual(
			getNativePreviewImage(),
			null,
			"raw read keeps stored pixels",
		);
		assert.equal(
			getVisibleNativePreviewImage(),
			null,
			"paintable read hides stored pixels while the gate is closed",
		);
	} finally {
		host.teardown();
		reset();
		setNativePreviewGate(false);
	}
});

test("clear drops pixels and notifies change subscribers", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 7);
		assert.notEqual(
			getNativePreviewImage(),
			null,
			"precondition: pixels stored",
		);

		let changes = 0;
		const off = subscribeNativePreviewChange(() => {
			changes += 1;
		});
		clearNativePreviewImage();
		assert.equal(getNativePreviewImage(), null);
		assert.equal(changes, 1, "React must re-read the snapshot on clear");
		off();
	} finally {
		host.teardown();
		reset();
	}
});

test("publish notifies change subscribers (the overlay's re-render path)", () => {
	reset();
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();
		let changes = 0;
		const off = subscribeNativePreviewChange(() => {
			changes += 1;
		});
		host.deliver(NATIVE_PREVIEW_FRAME_EVENT, SAMPLE_FRAME, 7);
		assert.equal(changes, 1);
		off();
	} finally {
		host.teardown();
		reset();
	}
});

test("uninstall resets the gate", () => {
	reset();
	setNativePreviewGate(true);
	assert.equal(isNativePreviewGateOpen(), true, "precondition: gate open");
	const host = installFakeHost();
	try {
		installNativePreview();
		host.completeListen();
		uninstallNativePreview();
		assert.equal(
			isNativePreviewGateOpen(),
			false,
			"teardown must not leave the gate open",
		);
	} finally {
		host.teardown();
		reset();
		setNativePreviewGate(false);
	}
});

test("the gate's own pattern can see the event literal this module allow-lists", () => {
	// The bridge-wiring gate finds `octavius://` URLs by scanning the UI source.
	// If the literal were assembled (e.g. from a constants map), the tripwire
	// would go blind exactly as it did for `invokeNative`. Assert it is visible.
	const src = readFileSync(PREVIEW_SRC, "utf8");
	const urls = [...src.matchAll(/octavius:\/\/[A-Za-z0-9_-]+/g)].map(
		(m) => m[0],
	);
	assert.ok(
		urls.includes("octavius://preview-frame"),
		`the gate must see the literal; saw ${JSON.stringify(urls)}`,
	);
});
