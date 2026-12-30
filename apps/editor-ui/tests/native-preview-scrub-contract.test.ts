/**
 * tests/native-preview-scrub-contract.test.ts
 *
 * Contract tests for the on-demand frame path — the thing that stops the native
 * preview from freezing the moment the user pauses.
 *
 * WHY THIS EXISTS
 * ---------------
 * `octavius://preview-frame` only streams while the transport is **playing**. The
 * gap is invisible in every other test: the mirror is correct, the consumer
 * paints correctly, and the monitor still shows a stale frame whenever the user
 * is not playing. Only the *trigger rule* and the *coalescing* can be wrong here,
 * so those are what is pinned — with every dependency injected, because a
 * module-level coalescer that cannot be driven from a test is a module-level
 * coalescer nobody has ever seen work.
 *
 * RUN: node --import tsx --test tests/native-preview-scrub-contract.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
	createNativePreviewScrubber,
	isRenderRelevantChange,
	noteNativePreviewTransport,
	refreshNativePreviewNow,
	SUPERSEDED_RENDER_MESSAGE,
	type NativePreviewScrubDeps,
} from "../src/features/editor/player/native-preview-scrub";
import type { NativePreviewImage } from "../src/features/editor/player/native-preview";
import type { NativePlaybackTransport } from "../src/features/editor/player/native-transport";

const HERE = dirname(fileURLToPath(import.meta.url));
const SRC = join(HERE, "../src/features/editor");
const SCRUB_SRC = join(SRC, "player/native-preview-scrub.ts");
const TRANSPORT_DRIVER_SRC = join(SRC, "player/native-transport-driver.ts");
const PREVIEW_SRC = join(SRC, "player/native-preview.ts");

test("unavailable scrub frames do not open the development error overlay", () => {
	const source = readFileSync(SCRUB_SRC, "utf8");
	assert.match(source, /frameUnavailable = .*NATIVE_PREVIEW_NOT_PRESENTED.*DecodeError/);
	assert.match(source, /if \(frameUnavailable\) \{[\s\S]*?console\.warn\(/);
	assert.match(source, /else \{\s*console\.error\("\[octavius\] native preview scrub failed"/);
});

const TINY_PNG_B64 =
	"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

const IMAGE: NativePreviewImage = {
	width: 640,
	height: 360,
	png_base64: TINY_PNG_B64,
};

function transport(playing: boolean, playhead_ms: number): NativePlaybackTransport {
	return {
		sequence: 11,
		playing,
		playhead_ms,
		playback_rate: 1,
		loop_enabled: false,
		loop_in_ms: 0,
		loop_out_ms: 5000,
	};
}

interface Harness {
	deps: NativePreviewScrubDeps;
	requests: number[];
	published: NativePreviewImage[];
	errors: unknown[];
	/** Resolve the n-th outstanding request. */
	settle(index: number, image?: NativePreviewImage | null): void;
	reject(index: number, err?: unknown): void;
	outstanding(): number;
}

function harness(overrides: Partial<NativePreviewScrubDeps> = {}): Harness {
	const requests: number[] = [];
	const published: NativePreviewImage[] = [];
	const errors: unknown[] = [];
	const pending: Array<{
		resolve: (v: NativePreviewImage | null) => void;
		reject: (e: unknown) => void;
	}> = [];

	const deps: NativePreviewScrubDeps = {
		requestFrame: (ms: number) => {
			requests.push(ms);
			return new Promise<NativePreviewImage | null>((resolve, reject) => {
				pending.push({ resolve, reject });
			});
		},
		publish: (image) => {
			published.push(image);
		},
		isEnabled: () => true,
		isInstalled: () => true,
		playheadMs: () => 0,
		onError: (err) => {
			errors.push(err);
		},
		...overrides,
	};

	return {
		deps,
		requests,
		published,
		errors,
		settle(index, image = IMAGE) {
			const entry = pending[index];
			assert.ok(entry, `no outstanding request at index ${index}`);
			entry.resolve(image);
		},
		reject(index, err = new Error("ipc exploded")) {
			const entry = pending[index];
			assert.ok(entry, `no outstanding request at index ${index}`);
			entry.reject(err);
		},
		outstanding: () => pending.length,
	};
}

/** Drain microtasks so the drain loop can pick up its queued target. */
function flush(): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, 0));
}

// ---------------------------------------------------------------------------
// The trigger rule — "request only when the stream is silent"
// ---------------------------------------------------------------------------

test("requests a frame when the transport is paused", () => {
	const h = harness();
	createNativePreviewScrubber(h.deps).noteTransport(transport(false, 1234.5));
	assert.deepEqual(h.requests, [1234.5]);
});

test("does NOT request while playing — the stream already covers it", () => {
	const h = harness();
	createNativePreviewScrubber(h.deps).noteTransport(transport(true, 1234.5));
	assert.deepEqual(
		h.requests,
		[],
		"requesting during playback would render the same pixels twice",
	);
});

test("does not issue a paused still request while Play preroll is pending", () => {
	const h = harness();
	createNativePreviewScrubber(h.deps).noteTransport(transport(false, 1234.5), true);
	assert.deepEqual(
		h.requests,
		[],
		"Rust intentionally reports paused until the preroll frame is ready; a still render here can cancel that preroll",
	);
});

test("does not request when preview is switched off", () => {
	const h = harness({ isEnabled: () => false });
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.noteTransport(transport(false, 500));
	scrubber.refreshAt(900);
	assert.deepEqual(h.requests, [], "a disabled preview must not render frames");
});

test("does not request when the mirror is not installed", () => {
	const h = harness({ isInstalled: () => false });
	createNativePreviewScrubber(h.deps).refreshAt(900);
	assert.deepEqual(h.requests, []);
});

test("defers frames while a matte revision is still staging", () => {
	let ready = false;
	const h = harness({ isReady: () => ready });
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.noteTransport(transport(false, 700));
	assert.deepEqual(
		h.requests,
		[],
		"a render now would resolve missingMatte: fail against frames that are still transferring",
	);
	// The stager releases the gate and asks for a frame once its pass settles.
	ready = true;
	scrubber.refreshNow();
	assert.deepEqual(h.requests, [0]);
});

test("publishes the rendered frame into the mirror", async () => {
	const h = harness();
	createNativePreviewScrubber(h.deps).refreshAt(700);
	h.settle(0, IMAGE);
	await flush();
	assert.deepEqual(h.published, [IMAGE]);
});

test("refreshNow uses the authoritative playhead", () => {
	const h = harness({ playheadMs: () => 4321 });
	createNativePreviewScrubber(h.deps).refreshNow();
	assert.deepEqual(h.requests, [4321]);
});

test("refreshNow does not compete with an active stream", () => {
	const h = harness({ isPlaying: () => true, playheadMs: () => 4321 });
	createNativePreviewScrubber(h.deps).refreshNow();
	assert.deepEqual(h.requests, []);
});

test("a frame that resolves after disable is not published (P1)", async () => {
	// The `await` between request and publish lets a Native-OFF slip in.
	// Publishing then would repaint a stale frame over a monitor the user
	// released — Native OFF must mean zero native pixels.
	let enabled = true;
	const h = harness({ isEnabled: () => enabled });
	createNativePreviewScrubber(h.deps).refreshAt(700);
	assert.deepEqual(h.requests, [700], "precondition: request issued while on");

	enabled = false; // user toggles Native OFF mid-flight
	h.settle(0, IMAGE);
	await flush();
	assert.deepEqual(
		h.published,
		[],
		"a late frame must not repaint a released monitor",
	);
});

// ---------------------------------------------------------------------------
// Coalescing — a drag-scrub must not queue dozens of renders
// ---------------------------------------------------------------------------

test("while one request is in flight, only the LATEST target survives", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100);
	assert.deepEqual(h.requests, [100], "the first request starts immediately");

	// A drag emits a seek per pointer move.
	scrubber.refreshAt(200);
	scrubber.refreshAt(300);
	assert.deepEqual(h.requests, [100], "nothing new is requested while one is in flight");

	h.settle(0);
	await flush();
	assert.deepEqual(
		h.requests,
		[100, 300],
		"the intermediate position 200 is dropped — only the newest is worth rendering",
	);
});

test("the queue is bounded at one however many updates arrive", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(1);
	for (let ms = 2; ms <= 50; ms += 1) scrubber.refreshAt(ms);

	h.settle(0);
	await flush();
	assert.deepEqual(h.requests, [1, 50], "50 updates must not become 50 renders");
});

test("a new request starts once the queue is empty again", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(10);
	h.settle(0);
	await flush();
	assert.equal(scrubber.isBusy(), false, "the drain must finish when nothing is queued");

	scrubber.refreshAt(20);
	assert.deepEqual(h.requests, [10, 20]);
});

test("a paused response resolving after play is not published", async () => {
	let playing = false;
	const h = harness({ isPlaying: () => playing });
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshNow();
	assert.deepEqual(h.requests, [0], "precondition: paused request is in flight");
	playing = true;
	scrubber.noteTransport(transport(true, 1000));
	h.settle(0, IMAGE);
	await flush();

	assert.deepEqual(
		h.published,
		[],
		"a paused response that outlives Play must not overwrite the live stream",
	);
	assert.equal(scrubber.isBusy(), false, "the invalidated drain must finish");
});

test("a stale paused response is discarded when a newer target arrives", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);
	const stale = { ...IMAGE, png_base64: "stale" };
	const current = { ...IMAGE, png_base64: "current" };

	scrubber.refreshAt(0);
	scrubber.refreshAt(100);
	h.settle(0, stale);
	await flush();
	assert.deepEqual(h.requests, [0, 100], "the newer target must still be requested");
	assert.deepEqual(h.published, [], "the superseded first response must not flash");

	h.settle(1, current);
	await flush();
	assert.deepEqual(h.published, [current], "only the newest paused frame publishes");
});

// ---------------------------------------------------------------------------
// Failure handling (I.3 — never silently pretend it worked)
// ---------------------------------------------------------------------------

test("a rejected request is reported and stops the drain", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100);
	scrubber.refreshAt(200);
	h.reject(0, new Error("ipc exploded"));
	await flush();

	assert.equal(h.errors.length, 1, "the failure must be surfaced, not swallowed");
	assert.deepEqual(h.requests, [100], "a dead pipe must not be retried in a loop");
	assert.equal(scrubber.isBusy(), false, "the scrubber must not stay stuck busy");
});

test("a target captured before a failure is not resurrected", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100);
	scrubber.refreshAt(200); // queued behind the failing request
	h.reject(0);
	await flush();
	assert.deepEqual(h.requests, [100], "the queued 200 must be dropped with the failure");

	// The next user action must still work.
	scrubber.refreshAt(300);
	assert.deepEqual(h.requests, [100, 300]);
});

test("a null frame (no shell) publishes nothing", async () => {
	const h = harness();
	createNativePreviewScrubber(h.deps).refreshAt(700);
	h.settle(0, null);
	await flush();
	assert.deepEqual(h.published, []);
});

// ---------------------------------------------------------------------------
// Structural guards
// ---------------------------------------------------------------------------

test("the scrubber never writes the playhead, the store or the project", () => {
	const source = readFileSync(SCRUB_SRC, "utf8")
		.replace(/\/\*[\s\S]*?\*\//g, " ")
		.replace(/(^|[^:])\/\/.*$/gm, "$1 ");

	for (const forbidden of [
		"engine-core",
		"engine-provider",
		"engine/commands",
		"setNativePlayheadAuthority",
		"pushLivePlayhead",
		"setInterval",
		"setTimeout",
		"requestAnimationFrame",
	]) {
		assert.ok(
			!source.includes(forbidden),
			`the scrub path produces pixels only; it must not reference "${forbidden}"`,
		);
	}
	// It reads the playhead — that is the point — but only as a source of truth.
	assert.ok(source.includes("livePlayheadRef.current"));
});

test("the transport driver feeds the scrubber from the one place a transport lands", () => {
	const source = readFileSync(TRANSPORT_DRIVER_SRC, "utf8");
	assert.ok(
		source.includes("noteNativePreviewTransport(t, nativePlayPending)"),
		"applyNativeTransport must tell the scrubber when native preroll owns the pixels",
	);
	// One call site, so pause / seek-while-paused / step-while-paused are all
	// covered by the same rule rather than by three hand-written hooks.
	const calls = source.match(/noteNativePreviewTransport\(/g) ?? [];
	assert.equal(calls.length, 1, "exactly one call — no scattered hooks");
	assert.ok(
		source.includes('from "./native-preview-scrub"'),
		"and it must come from the scrub module",
	);
});

test("the mirror has exactly one publisher per source", () => {
	const scrub = readFileSync(SCRUB_SRC, "utf8");
	const preview = readFileSync(PREVIEW_SRC, "utf8");
	assert.ok(
		scrub.includes("publish: publishNativePreviewImage"),
		"the scrub path must publish through the mirror's writer, not its own slot",
	);
	assert.ok(
		preview.includes("export function publishNativePreviewImage"),
		"and that writer must live in the mirror",
	);
	// A second storage slot for scrub frames is the failure mode this guards.
	assert.ok(
		!scrub.includes("let latest") && !scrub.includes("let currentImage"),
		"the scrubber must not keep its own copy of the pixels",
	);
});

test("the production exports are wired to the real dependencies", () => {
	// Outside the shell these must be inert rather than throwing — the same
	// property every other native surface has.
	assert.doesNotThrow(() => {
		refreshNativePreviewNow();
		noteNativePreviewTransport(transport(false, 123));
	});
});

// ---------------------------------------------------------------------------
// Supersession — a newer request wins, the older one vanishes silently
// ---------------------------------------------------------------------------

test("a superseded render is dropped silently and the queued target proceeds", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100);
	scrubber.refreshAt(200); // queued behind the request about to be superseded
	h.reject(0, new Error(SUPERSEDED_RENDER_MESSAGE));
	await flush();

	assert.deepEqual(h.errors, [], "supersession is by design, not a failure");
	assert.deepEqual(
		h.requests,
		[100, 200],
		"the drain must continue with the newer target",
	);
	assert.equal(scrubber.isBusy(), true, "the newer request is still in flight");

	h.settle(1);
	await flush();
	assert.deepEqual(h.published, [IMAGE], "the newer frame still publishes");
});

test("a superseded render arriving as a raw string is equally benign", async () => {
	const h = harness();
	createNativePreviewScrubber(h.deps).refreshAt(100);
	// Tauri rejections surface as raw strings, not always `Error` instances.
	h.reject(0, SUPERSEDED_RENDER_MESSAGE);
	await flush();
	assert.deepEqual(h.errors, []);
	assert.deepEqual(h.published, []);
});

test("a decode rejection from a request invalidated by Play is treated as superseded", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.refreshAt(1234.5);
	scrubber.noteTransport(transport(true, 1234.5));
	h.reject(0, new Error("DecodeError: preview generation superseded mid-wait"));
	await flush();
	assert.deepEqual(h.errors, [], "a stale seek's decode cancellation is not a live playback failure");
	assert.deepEqual(h.published, [], "the cancelled seek frame must not paint over the stream");
});

test("a queued target cancels the in-flight render exactly once per wait", async () => {
	// The shell supersedes an in-flight render only when the preview
	// generation moves; without an out-of-band cancel a slow decode would
	// block the queued newest target until it settles on its own. The cancel
	// must also coalesce: one per queued wait, not one per pointer move.
	const cancels: number[] = [];
	const h = harness({
		cancelInFlight: () => {
			cancels.push(cancels.length);
		},
	});
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100);
	assert.equal(cancels.length, 0, "the first request is not a cancellation");
	scrubber.refreshAt(200);
	scrubber.refreshAt(300);
	scrubber.refreshAt(400);
	assert.equal(cancels.length, 1, "one cancel for the whole queued wait");

	// The cancel is what makes the in-flight request reject benignly...
	h.reject(0, new Error(SUPERSEDED_RENDER_MESSAGE));
	await flush();
	assert.deepEqual(h.errors, [], "cancellation is supersession, not a failure");
	assert.deepEqual(h.requests, [100, 400], "the drain proceeds to the newest target");

	// ...and the newly issued request is armed for its own single cancel.
	scrubber.refreshAt(500);
	assert.equal(cancels.length, 2, "the next queued wait cancels once more");
});

test("a revision refresh queues WITHOUT cancelling the in-flight render", async () => {
	// PREVIEW_FIX 2.1/2.3: content revisions at the same time pass
	// hardCancel:false — the in-flight render finishes against its snapshot,
	// its stale result is discarded at publish, and the queued target renders
	// next. Seeks keep the default hard cancel (previous test).
	const cancels: number[] = [];
	const h = harness({
		cancelInFlight: () => {
			cancels.push(cancels.length);
		},
	});
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100);
	scrubber.refreshAt(100, { hardCancel: false });
	scrubber.refreshAt(100, { hardCancel: false });
	assert.equal(cancels.length, 0, "revision refreshes must not cancel in-flight work");

	h.settle(0);
	await flush();
	assert.deepEqual(h.requests, [100, 100], "the queued revision target still renders");
	h.settle(1);
	await flush();
	assert.deepEqual(h.published.length, 1, "only the current revision publishes");
});

test("the scrubber's superseded message matches the Rust coordinator", () => {
	// The two sides agree on one string: Rust's `RENDER_SUPERSEDED_MESSAGE`
	// and the scrubber's benign-rejection match. A rename on either side must
	// break this test rather than silently resurface supersession as errors.
	const lib = readFileSync(
		join(HERE, "../../desktop/src-tauri/src/commands/preview.rs"),
		"utf8",
	);
	const match = lib.match(/pub const RENDER_SUPERSEDED_MESSAGE: &str = "([^"]+)"/);
	assert.ok(match, "Rust must define RENDER_SUPERSEDED_MESSAGE");
	assert.equal(SUPERSEDED_RENDER_MESSAGE, match[1]);
});

// ---------------------------------------------------------------------------
// Revision relevance — what a paused preview must refresh for
// ---------------------------------------------------------------------------

test("content slices are render-relevant; transport mirrors are not", () => {
	for (const slice of [
		"clips",
		"tracks",
		"sequences",
		"transitions",
		"effects",
		"keyframesByClip",
		"fonts",
		"mediaAssets",
		"background",
		"globalGrading",
		"project",
	]) {
		assert.equal(isRenderRelevantChange([slice]), true, `${slice} must refresh paused preview`);
	}
	assert.equal(isRenderRelevantChange([]), false);
	assert.equal(isRenderRelevantChange(["ui"]), false);
	assert.equal(isRenderRelevantChange(["selection", "zoom"]), false);
	assert.equal(
		isRenderRelevantChange(["ui", "clips"]),
		true,
		"one relevant slice is enough",
	);
});

// ---------------------------------------------------------------------------
// Latest-value dedup — identical (playhead, revision, size) while idle
// ---------------------------------------------------------------------------

test("an identical revision request while idle renders once, not twice", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	h.settle(0);
	await flush();
	assert.deepEqual(h.requests, [100]);

	// Same playhead, same revision, settled: identical pixels — skip.
	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	await flush();
	assert.deepEqual(h.requests, [100], "duplicate state must not re-render");
	assert.deepEqual(h.published.length, 1);
});

test("an advanced revision always re-renders, and unknown revisions never dedup", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	h.settle(0);
	await flush();
	scrubber.refreshAt(100, { reason: "revision", rev: 10 });
	h.settle(1);
	await flush();
	assert.deepEqual(h.requests, [100, 100], "a newer revision must render");

	// No rev attached (seeks, transports, manual): always fire.
	scrubber.refreshAt(100, { reason: "seek" });
	h.settle(2);
	await flush();
	scrubber.refreshAt(100, { reason: "seek" });
	h.settle(3);
	await flush();
	assert.deepEqual(h.requests, [100, 100, 100, 100]);
});

test("dedup never skips a queued target while a render is in flight", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	// Identical state, but the first request has not settled: queue, don't skip.
	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	h.settle(0);
	await flush();
	assert.deepEqual(h.requests, [100, 100], "in-flight duplicates must queue, never vanish");
	h.settle(1);
	await flush();
});

test("a failed request clears the watermark so the retry renders", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	h.reject(0, new Error("decode exploded"));
	await flush();
	assert.equal(h.errors.length, 1);

	// Identical state after a failure must retry, not dedup-skip.
	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	await flush();
	assert.deepEqual(h.requests, [100, 100], "post-failure recovery must not be deduped away");
	h.settle(1);
	await flush();
	assert.deepEqual(h.published.length, 1, "the retry recovers the preview");
});

test("an output-size change breaks dedup for otherwise identical state", async () => {
	let size = { width: 640, height: 360 };
	const h = harness({ outputSize: () => size });
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	h.settle(0);
	await flush();
	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	await flush();
	assert.deepEqual(h.requests, [100], "same size must dedup");

	size = { width: 1280, height: 720 };
	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	h.settle(1);
	await flush();
	assert.deepEqual(h.requests, [100, 100], "a resize must re-render identical state");
});

// ---------------------------------------------------------------------------
// Failure reporting — the timer-free handoff to the revision module
// ---------------------------------------------------------------------------

test("a failed request reports reason + playhead for bounded recovery", async () => {
	const failed: Array<{ reason: string; ms: number }> = [];
	const h = harness({ onRequestFailed: (info) => { failed.push(info); } });
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100, { reason: "revision", rev: 9 });
	h.reject(0, new Error("decode exploded"));
	await flush();
	assert.equal(h.errors.length, 1);
	assert.deepEqual(failed, [{ reason: "revision", ms: 100 }]);
});

test("a superseded render is not a failure and reports nothing", async () => {
	const failed: unknown[] = [];
	const h = harness({ onRequestFailed: (info) => { failed.push(info); } });
	const scrubber = createNativePreviewScrubber(h.deps);

	scrubber.refreshAt(100);
	scrubber.refreshAt(200);
	h.reject(0, SUPERSEDED_RENDER_MESSAGE);
	await flush();
	assert.deepEqual(failed, [], "supersession is coordination, not failure");
	assert.equal(h.errors.length, 0);
});

// ---------------------------------------------------------------------------
// Paused-transport dedup — one pause transition, one still render
// ---------------------------------------------------------------------------

test("a repeated paused snapshot with the same sequence requests only once", () => {
	// A pause lands twice: the command response, then the clock's own final
	// tick with the same sequence and frozen playhead. The second used to
	// cancel the first render ~40 ms in and start over.
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.noteTransport({ ...transport(false, 500), sequence: 21 });
	scrubber.noteTransport({ ...transport(false, 500), sequence: 21 });
	assert.deepEqual(h.requests, [500], "same paused sequence must not re-render");
});

test("a newer paused sequence requests again", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.noteTransport({ ...transport(false, 500), sequence: 21 });
	scrubber.noteTransport({ ...transport(false, 500), sequence: 22 });
	assert.deepEqual(h.requests, [500], "the second target queues behind the flight");
	h.settle(0);
	await flush();
	assert.deepEqual(h.requests, [500, 500], "a new transition is new work");
});

test("playing resets the paused-sequence dedup", async () => {
	const h = harness({ isPlaying: () => false });
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.noteTransport({ ...transport(false, 500), sequence: 21 });
	scrubber.noteTransport({ ...transport(true, 600), sequence: 22 });
	// A pause after playback is new work even at a previously seen sequence:
	// the playing transition cleared the watermark.
	scrubber.noteTransport({ ...transport(false, 700), sequence: 21 });
	h.settle(0);
	await flush();
	assert.deepEqual(h.requests, [500, 700]);
});

// ---------------------------------------------------------------------------
// PLAY-001B — a gate-dropped or failed refresh must not consume the watermark
// ---------------------------------------------------------------------------

test("refreshAt reports whether the request was accepted", () => {
	const on = createNativePreviewScrubber(harness().deps);
	assert.equal(on.refreshAt(100), true, "enabled+installed+paused accepts");
	const off = createNativePreviewScrubber(harness({ isEnabled: () => false }).deps);
	assert.equal(off.refreshAt(100), false, "disabled preview drops");
	const playing = createNativePreviewScrubber(harness({ isPlaying: () => true }).deps);
	assert.equal(playing.refreshAt(100), false, "playing gate drops");
});

test("PLAY-001B: a gate-dropped paused refresh is retried by the duplicate final tick", () => {
	// The isPlaying mirror can lag an applied pause (tick-only mirror), so the
	// first paused snapshot is gate-dropped. The clock's duplicate final tick
	// (same sequence) must be able to serve the frame once the gate clears —
	// the watermark must only be consumed by an ACCEPTED request.
	let playingMirror = true;
	const h = harness({ isPlaying: () => playingMirror });
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.noteTransport({ ...transport(false, 900), sequence: 31 });
	assert.deepEqual(h.requests, [], "precondition: first attempt gate-dropped");
	playingMirror = false;
	scrubber.noteTransport({ ...transport(false, 900), sequence: 31 });
	assert.deepEqual(h.requests, [900], "same sequence must retry after a dropped refresh");
});

test("PLAY-001B: a failed paused render does not consume the watermark", async () => {
	const h = harness();
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.noteTransport({ ...transport(false, 900), sequence: 32 });
	assert.deepEqual(h.requests, [900]);
	h.reject(0, new Error("render superseded by generation bump"));
	await flush();
	// The duplicate final tick (same sequence) must re-request instead of
	// being deduped against a frame that never landed.
	scrubber.noteTransport({ ...transport(false, 900), sequence: 32 });
	assert.deepEqual(h.requests, [900, 900], "failure must clear the paused watermark");
});

test("PLAY-001: refreshNow honours an explicit timeMs over the playhead ref", () => {
	// Drag release: the store already holds the final position, but the live
	// playhead ref still lags until the seek response lands. The caller that
	// knows the exact drop position passes it explicitly.
	const h = harness({ playheadMs: () => 111 });
	const scrubber = createNativePreviewScrubber(h.deps);
	scrubber.refreshNow({ timeMs: 999 });
	assert.deepEqual(h.requests, [999]);
});

test("native presentation acknowledgements do not publish WebView pixels", async () => {
  const h = harness();
  createNativePreviewScrubber(h.deps).refreshAt(700);
  h.settle(0, { width: 640, height: 360, png_base64: "", native_presented: true });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(h.published.length, 0);
});
