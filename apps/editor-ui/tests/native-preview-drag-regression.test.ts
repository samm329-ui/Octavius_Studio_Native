/**
 * tests/native-preview-drag-regression.test.ts
 *
 * Regression for the interactive effect-slider drag, reproduced from the field
 * log this suite was failing against:
 *
 *   - 48 UPDATE_EFFECT dispatches, 107 render requests, 53 superseded/cancelled
 *   - renders needing ~220 ms were killed ~40 ms after starting, on every tick
 *   - so a slider moved, the value applied, and the image never caught up
 *
 * The log's timing is reproduced here deterministically:
 *   - an effect tick arrives every ~19 ms (the observed cadence)
 *   - one render takes ~220 ms and must be allowed to finish
 *   - 10+ ticks therefore land inside a single render
 *
 * What is proven:
 *   1. exactly ONE render executes at a time — requests never pile up;
 *   2. the executing render is NEVER cancelled or aborted by later ticks
 *      (no `cancelInFlight`, and every issue carries `hardCancel: false`);
 *   3. the newest state always renders — first from the queue drain after the
 *      in-flight render completes, then from the trailing full-quality
 *      refresh — so the released slider value is what ends up on screen.
 *
 * The Rust half of the same invariant (a content edit must not bump the
 * generation on every tick) is pinned by the shell's
 * `soft_content_edit_preserves_in_flight_still_but_obsoletes_worker_output`.
 *
 * RUN: node --import tsx --test tests/native-preview-drag-regression.test.ts
 */

import assert from "node:assert/strict";
import { test } from "node:test";

import {
	DRAG_PREVIEW_THROTTLE_MS,
	REVISION_REFRESH_DEBOUNCE_MS,
	__resetRevisionRefreshForTests,
	__setClockForTests,
	noteNativeProjectRevision,
} from "../src/features/editor/player/native-preview-revision";
import {
	createNativePreviewScrubber,
} from "../src/features/editor/player/native-preview-scrub";
import type { NativePreviewImage } from "../src/features/editor/player/native-preview";
import type {
	NativePreviewScrubDeps,
	PreviewRefreshOpts,
} from "../src/features/editor/player/native-preview-scrub";

/** The observed slider cadence from the log (~52 Hz). */
const TICK_MS = 19;
/** The observed full-canvas interactive render cost from the log. */
const RENDER_MS = 220;

function sleep(ms: number): Promise<void> {
	return new Promise((resolve) => setTimeout(resolve, ms));
}

interface Drag {
	/** Advance the virtual clock the scheduler reads. */
	advance(ms: number): void;
	/** The current virtual time. */
	now(): number;
	/** One effect tick: a render-relevant native revision at the current time. */
	tick(): void;
	/** Complete the oldest executing render, delivering the frame it rasterized. */
	settle(): Promise<void>;
	/** Renders still executing. */
	executing(): number;
	/** Identifiers (`rev:quality`) of the frames published, in order. */
	published(): string[];
	/** Identifiers (`rev:quality`) of the renders started, in order. */
	starts(): string[];
	/** The newest revision the gesture has produced so far. */
	rev(): number;
	/** Times the in-flight render was asked to abort. */
	cancels(): number;
	/** Every issue the scheduler emitted. */
	issued(): PreviewRefreshOpts[];
	busy(): boolean;
}

function dragHarness(): Drag {
	// Seeded above zero so the first tick's throttle check behaves like
	// production, where `Date.now()` dwarfs the `lastIssuedAt = 0` watermark.
	let now = 10_000;
	let rev = 100;
	let cancels = 0;
	/** Renders started, oldest first; each carries the state it rasterized. */
	const executing: Array<{
		renderedRev: number;
		interactive: boolean;
		resolve: (image: NativePreviewImage) => void;
	}> = [];
	const issued: PreviewRefreshOpts[] = [];
	const published: string[] = [];
	const starts: string[] = [];
	/** Revision of the most recent issue, i.e. what a render started now shows. */
	let lastIssueRev = 100;
	/** Quality tier of the most recent issue (`true` = interactive/drag). */
	let lastIssueInteractive = false;

	const deps: NativePreviewScrubDeps = {
		requestFrame: () =>
			new Promise((resolve) => {
				starts.push(`${lastIssueRev}:${lastIssueInteractive ? "interactive" : "full"}`);
				executing.push({
					renderedRev: lastIssueRev,
					interactive: lastIssueInteractive,
					resolve,
				});
			}),
		// The frame is identified by the revision and quality it carries.
		publish: (image) => {
			if (image) published.push(image.png_base64);
		},
		isEnabled: () => true,
		isInstalled: () => true,
		playheadMs: () => 2450,
		isPlaying: () => false,
		onError: () => {},
		cancelInFlight: () => {
			cancels += 1;
		},
	};

	const scrubber = createNativePreviewScrubber(deps);

	return {
		advance(ms) {
			now += ms;
		},
		now: () => now,
		tick() {
			rev += 1;
			// The production wiring: a dispatched, render-relevant revision.
			noteNativeProjectRevision(
				["effects"],
				(opts) => {
					issued.push({ ...opts });
					lastIssueRev = opts.rev ?? rev;
					lastIssueInteractive = opts.reason === "drag";
					scrubber.refreshNow(opts);
				},
				() => rev,
			);
		},
		async settle() {
			const pending = executing.shift();
			assert.ok(pending, "a render must be executing to settle");
			pending.resolve({
				width: 640,
				height: 360,
				png_base64: `${pending.renderedRev}:${pending.interactive ? "interactive" : "full"}`,
				skipped_sources: [],
			});
			await sleep(0); // let the drain pick up the queued target
		},
		executing: () => executing.length,
		published: () => [...published],
		starts: () => [...starts],
		rev: () => rev,
		cancels: () => cancels,
		issued: () => issued.map((o) => ({ ...o })),
		busy: () => scrubber.isBusy(),
	};
}

test("the log's drag timing: 10 ticks in one render, no cancellations, newest state wins", async () => {
	__resetRevisionRefreshForTests();
	const d = dragHarness();
	__setClockForTests(() => d.now());

	d.tick();
	assert.equal(d.executing(), 1, "the leading edge must start the first render");

	// ~190 ms of continuous slider movement: 10 more ticks inside the render.
	for (let i = 0; i < 10; i += 1) {
		d.advance(TICK_MS);
		d.tick();
	}

	assert.equal(
		d.executing(),
		1,
		"exactly one render may execute — later ticks must queue, never stack",
	);
	assert.equal(d.cancels(), 0, "a content tick must never abort the executing render");
	assert.ok(
		d.issued().every((o) => o.hardCancel === false),
		"revision/drag issues must never hard-cancel",
	);

	// One more tick INSIDE the throttle window: by construction its value is
	// dropped (the throttle has not elapsed since the last issue), so the
	// release owes a full-quality render of it. This is the case the original
	// log showed — a value the interactive throttle never got to.
	d.advance(DRAG_PREVIEW_THROTTLE_MS - TICK_MS);
	d.tick();
	const droppedRev = d.rev();
	assert.ok(
		!d.issued().some((o) => o.rev === droppedRev),
		"the last tick must land inside the throttle window so its revision is dropped",
	);

	// The executing render finishes at its real cost (~220 ms of virtual time).
	// Its result is shown as an intermediate frame at the same playhead.
	d.advance(RENDER_MS - DRAG_PREVIEW_THROTTLE_MS);
	await d.settle();
	assert.equal(
		d.executing(),
		1,
		"the newest queued target must render immediately after the in-flight render",
	);
	assert.deepEqual(
		d.published(),
		["101:interactive"],
		"continuous edits must show intermediate frames",
	);

	const newestDragRev = d.issued().at(-1)?.rev ?? -1;
	assert.ok(newestDragRev > 100, "the scheduler must know the newest drag revision");

	// The queued target renders the NEWEST state (that is what "latest wins"
	// means) and publishes it.
	await d.settle();
	assert.deepEqual(
		d.published(),
		["101:interactive", `${newestDragRev}:interactive`],
		"the newest state must reach the monitor at interactive quality",
	);

	// Releasing the slider ends the burst: the trailing full-quality refresh
	// must still render the NEWEST revision — including a value the throttle
	// dropped between the last interactive issue and the release. The dedup key
	// must not treat "same revision, sharper quality" as identical work.
	await sleep(REVISION_REFRESH_DEBOUNCE_MS + 60);
	assert.ok(
		d.issued().some((o) => o.reason === "revision"),
		"the trailing final refresh must fire after the gesture",
	);
	const finalRev = d.issued().at(-1)?.rev ?? -1;
	assert.equal(finalRev, d.rev(), "the final refresh targets the newest revision");
	assert.ok(
		finalRev >= newestDragRev,
		"the trailing refresh must cover the newest revision, never an older one",
	);
	assert.equal(d.executing(), 1, "the final full-quality refresh must render");

	await d.settle();
	assert.deepEqual(
		d.published(),
		["101:interactive", `${newestDragRev}:interactive`, `${finalRev}:full`],
		"the interactive frame, then the sharper final frame, are what the monitor shows",
	);
	assert.equal(d.executing(), 0);
	assert.equal(d.busy(), false, "the scheduler must drain to idle");
	assert.equal(d.cancels(), 0, "the whole gesture must cost zero cancellations");

	__setClockForTests(null);
	__resetRevisionRefreshForTests();
});

test("the interactive throttle bounds requests — a slow render cannot fan out", async () => {
	__resetRevisionRefreshForTests();
	const d = dragHarness();
	__setClockForTests(() => d.now());

	d.tick();
	// A full second+ of dragging at the observed cadence, nothing released.
	const started = d.now();
	for (let i = 0; i < 60; i += 1) {
		d.advance(TICK_MS);
		d.tick();
	}
	d.advance(600);
	const elapsed = d.now() - started;

	// The first render is still executing the whole time: starts must be
	// bounded by the throttle window, never by the tick rate.
	assert.equal(d.executing(), 1, "exactly one render may be executing");
	const issued = d.issued().length;
	assert.ok(
		issued <= 1 + Math.ceil(elapsed / DRAG_PREVIEW_THROTTLE_MS),
		`issues must be bounded by the throttle window, not the tick rate (got ${issued} in ${elapsed}ms)`,
	);
	assert.ok(
		issued < 61,
		"the throttle must coalesce the 61 ticks into far fewer issues",
	);
	assert.equal(d.cancels(), 0);
	// Draining the queued target (and any follow-up it queues) must reach idle.
	let guard = 0;
	while (d.busy() && guard < 8) {
		guard += 1;
		await d.settle();
	}
	assert.equal(d.busy(), false, "the gesture must drain to idle once it ends");
	assert.ok(d.published().length >= 1, "at least the newest state must have published");

	__setClockForTests(null);
	__resetRevisionRefreshForTests();
});
