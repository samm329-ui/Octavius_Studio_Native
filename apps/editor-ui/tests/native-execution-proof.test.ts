/**
 * native-execution-proof.test.ts — Fix 7
 *
 * The defect this answers is invisible by construction: every gated playback
 * surface falls through to the TypeScript implementation when the native path
 * is unavailable, and the editor still works. So "is the native path actually
 * running?" cannot be answered by watching the UI, and the fix must NOT be a
 * natively-only reimplementation of anything.
 *
 * These tests pin the properties that make the proof trustworthy:
 *
 *   1. off by default, and un-enable-able outside the shell
 *   2. an empty record is NOT a pass — `enabled` and `unreached` are distinct
 *      from `typescript`, so "never ran" cannot masquerade as "TS is fine"
 *   3. recording is per-surface, counted, and last-writer-wins per surface
 *   4. no gated site branches on the module's output
 *   5. every named surface is actually reported by a real site
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";

import {
	EXECUTION_SURFACES,
	classifyPreviewRaster,
	describeSurface,
	getExecutionProofSnapshot,
	isExecutionProofEnabled,
	proofLines,
	proofTone,
	recordExecution,
	resetExecutionProof,
	reviseExecution,
	setExecutionProofEnabled,
	type ExecutionProofSnapshot,
	type ExecutionSurface,
} from "../src/features/editor/player/native-execution-proof";
import { notePreviewTransport } from "../src/features/editor/player/preview-transport-proof";

const here = dirname(fileURLToPath(import.meta.url));
const read = (rel: string) => readFileSync(join(here, "..", rel), "utf8");

// ─── 1. off by default, and only the shell can turn it on ───────────────────

test("the proof is off by default and writes nothing", () => {
	resetExecutionProof();
	setExecutionProofEnabled(false);

	assert.equal(isExecutionProofEnabled(), false, "off by default");

	recordExecution("live.playhead", "native", "should-not-be-recorded");

	const snap = getExecutionProofSnapshot();
	assert.equal(snap.enabled, false);
	assert.deepEqual(snap.surfaces, {}, "nothing recorded while disabled");
	assert.equal(describeSurface(snap, "live.playhead"), "proof off");
});

test("outside the shell it cannot be enabled, so the frozen web build is untouched", () => {
	// The test environment has no Tauri shell, so `isNativeShell()` is false and
	// enabling must be refused regardless of how it is requested.
	setExecutionProofEnabled(true);
	assert.equal(
		isExecutionProofEnabled(),
		false,
		"setExecutionProofEnabled(true) is a no-op outside the shell",
	);
});

// ─── 2. an empty record is not a pass ───────────────────────────────────────

test("unreached is distinct from typescript", () => {
	// On the web build the proof stays off, so this asserts the SHAPE of the
	// contract rather than a live record: a surface that never reported must
	// read as `unreached`, never as a passing `typescript` verdict.
	resetExecutionProof();
	setExecutionProofEnabled(false);

	const snap = getExecutionProofSnapshot();
	assert.equal(snap.enabled, false);
	assert.deepEqual(
		snap.unreached,
		[...EXECUTION_SURFACES],
		"every surface is unreached when nothing ran",
	);

	for (const s of EXECUTION_SURFACES) {
		assert.equal(
			describeSurface(snap, s),
			"proof off",
			`${s} must not read as a pass when the proof is off`,
		);
	}
});

// ─── 3. per-surface accounting ─────────────────────────────────────────────

test("describeSurface names path, reason and count per surface", () => {
	// Exercise the formatter directly with a synthetic snapshot so the
	// per-surface accounting is verified without needing a live shell.
	const snap = {
		enabled: true,
		inShell: true,
		surfaces: {
			"live.playhead": {
				path: "native" as const,
				reason: "native-clock-writer",
				count: 7,
				at: 123,
			},
			"player.preview-raster": {
				path: "typescript" as const,
				reason: "no-native-frame",
				count: 1,
				at: 456,
			},
		},
		unreached: ["timeline.transport", "preview.transport"] as ExecutionSurface[],
	};

	assert.equal(
		describeSurface(snap, "live.playhead"),
		"native (native-clock-writer, n=7)",
	);
	assert.equal(
		describeSurface(snap, "player.preview-raster"),
		"typescript (no-native-frame, n=1)",
	);
	assert.equal(describeSurface(snap, "timeline.transport"), "unreached");
	assert.equal(describeSurface(snap, "preview.transport"), "unreached");
});

test("the snapshot always reports every surface, present or not", () => {
	const snap = getExecutionProofSnapshot();
	assert.equal(snap.inShell, false, "no shell in the test environment");
	assert.ok(Array.isArray(snap.unreached));

	const accounted = new Set([
		...Object.keys(snap.surfaces),
		...snap.unreached,
	]);
	assert.equal(
		accounted.size,
		EXECUTION_SURFACES.length,
		"surfaces are partitioned into recorded and unreached",
	);
	for (const s of EXECUTION_SURFACES) {
		assert.ok(accounted.has(s), `${s} is accounted for exactly once`);
	}
});

// ─── 4. no gated site may branch on the proof ──────────────────────────────

test("no gated site reads the proof back to make a decision", () => {
	const sites = [
		"src/features/editor/player/native-transport-driver.ts",
		"src/features/editor/player/live-playhead.ts",
		// Phase 5: the Remotion player is deleted. The preview-raster record
		// moved to the native surface in Phase 4, so that is the gated site
		// that must not branch on the proof.
		"src/features/editor/scene/native-preview-surface.tsx",
		"src/features/editor/scene/preview-transport.tsx",
	];

	for (const rel of sites) {
		const src = read(rel);
		// The module is imported for the two write-only recorders
		// (`recordExecution`, `reviseExecution`) and the PURE classifier
		// `classifyPreviewRaster` only. Reading the state accessors back would
		// mean the diagnostic could influence behaviour, which is the one thing
		// it must never do; the recorders return `void` and the classifier takes
		// its input as an argument and returns a value, so none of them can.
		assert.ok(
			!src.includes("isExecutionProofEnabled"),
			`${rel} must not read isExecutionProofEnabled`,
		);
		assert.ok(
			!src.includes("getExecutionProofSnapshot"),
			`${rel} must not read the snapshot to decide`,
		);
		assert.ok(
			!src.includes("describeSurface"),
			`${rel} must not call describeSurface`,
		);
	}

	// Make the "these names only" claim checked rather than prose: every
	// proof-module import in a gated site must be one of the allowed names.
	//
	// All three are permitted for the same reason — a gated site cannot BRANCH on
	// any of them. `recordExecution` and `reviseExecution` return `void` and write
	// only to the diagnostic's own map; `classifyPreviewRaster` is pure (argument
	// in, value out). Nothing a site imports here can change which path runs.
	const ALLOWED = new Set(["recordExecution", "reviseExecution", "classifyPreviewRaster"]);
	for (const rel of sites) {
		const src = read(rel);
		for (const m of src.matchAll(
			/import\s*\{([^}]*)\}\s*from\s*["'][^"']*native-execution-proof["']/g,
		)) {
			for (const raw of m[1].split(",")) {
				const name = raw.replace(/^\s*type\s+/, "").trim();
				if (!name) continue;
				assert.ok(
					ALLOWED.has(name),
					`${rel} imports "${name}" from the proof module. Gated sites may ` +
						`import only ${[...ALLOWED].join(" / ")} — anything else risks the ` +
						`diagnostic influencing behaviour, and the classifier is allowed ` +
						`precisely because it is pure (input argument → return value).`,
				);
			}
		}
	}
});

// ─── 5. every surface is reported by a real site ───────────────────────────

test("all four surfaces are wired at their real decision points", () => {
	const expectations: Array<[ExecutionSurface, string, string]> = [
		[
			"timeline.transport",
			"src/features/editor/player/native-transport-driver.ts",
			'"timeline.transport"',
		],
		[
			"live.playhead",
			"src/features/editor/player/live-playhead.ts",
			'"live.playhead"',
		],
		[
			"player.preview-raster",
			"src/features/editor/scene/native-preview-surface.tsx",
			'"player.preview-raster"',
		],
		[
			"preview.transport",
			"src/features/editor/player/preview-transport-proof.ts",
			'"preview.transport"',
		],
	];

	for (const [surface, rel, token] of expectations) {
		const src = read(rel);
		assert.ok(
			src.includes("recordExecution"),
			`${rel} imports/uses recordExecution for ${surface}`,
		);
		assert.ok(
			src.includes(token),
			`${rel} reports the ${surface} surface by name`,
		);
	}

	// `preview.transport` is the one surface whose record was extracted out of its
	// React component (which this environment cannot mount) so it could be tested.
	// The extraction is only safe while the component still ROUTES THROUGH it —
	// otherwise the module would be dead code and the surface would report
	// nothing at all in the app while every test stayed green.
	const strip = read("src/features/editor/scene/preview-transport.tsx");
	assert.ok(
		strip.includes("notePreviewTransport("),
		"the preview transport must route its verdict through the extracted module",
	);
	for (const kind of ['"seek"', '"step"']) {
		assert.ok(
			strip.includes(`notePreviewTransport(${kind}`),
			`the ${kind} gesture must report through notePreviewTransport`,
		);
	}
});

test("the preview-raster record observes the same fact the painter paints on", () => {
	// Phase 4: the record moved from the Remotion player to the native surface,
	// which is now the composition site that decides the monitor's pixels.
	const src = read("src/features/editor/scene/native-preview-surface.tsx");

	// The record must be driven by the preview mirror, because that is exactly
	// the condition `NativePreviewOverlay` renders on — anything else would be
	// reporting a different fact than the pixels show.
	assert.ok(
		src.includes("getNativePreviewImage"),
		"the record reads the preview mirror",
	);
	assert.ok(
		src.includes("subscribeNativePreview"),
		"and keeps up with new frames rather than sampling once",
	);
	// The classification itself was extracted into a pure function so it is
	// testable (this component cannot be mounted here). The site must go through
	// it rather than re-deriving the rule inline.
	assert.ok(
		src.includes("classifyPreviewRaster("),
		"the record classifies the frame through the extracted pure function",
	);

	// The canvas stays a pure painter: the record lives in the surface, which
	// owns the mirror subscription and the renderer-agnostic classifier. The
	// canvas must not couple to the diagnostics bus at all.
	const canvas = read("src/features/editor/player/webgpu-preview-canvas.tsx");
	assert.ok(
		!canvas.includes("recordExecution"),
		"the canvas stays a pure painter — no diagnostic coupling",
	);
});

// ─── 5b. the raster classifier must not report a skipped frame as native ───

test("a frame that skipped media reports degraded, not native", () => {
	// THE FALSE GREEN: `ner_renderer` skips a media clip whose source it cannot
	// resolve (a `blob:` URL from the old web import path is the live case), so
	// a native frame IS produced and the monitor IS black. Reporting `native`
	// there tells the user it worked while they look at nothing.
	const skipped = classifyPreviewRaster({
		skipped_sources: ["blob:http://localhost/abc"],
	});
	assert.equal(skipped.path, "degraded");
	assert.match(skipped.reason, /blob:http:\/\/localhost\/abc/);

	// Several missing clips: name the first, count the rest.
	const many = classifyPreviewRaster({
		skipped_sources: ["blob:a", "gone.mp4", "blob:b"],
	});
	assert.equal(many.path, "degraded");
	assert.equal(many.reason, "media-source-unresolvable: blob:a (+2 more)");
});

test("a frame with nothing skipped is still native, and no frame is typescript", () => {
	// The negative control. Without it, a classifier that returned `degraded`
	// unconditionally would pass the test above — and the readout would cry wolf
	// on every working project.
	const clean = classifyPreviewRaster({ skipped_sources: [] });
	assert.equal(clean.path, "native");
	assert.equal(clean.reason, "native-frame-painted");

	// A payload from a shell that predates the field must read as native, not
	// degraded: absence of the field is not evidence of missing media.
	const absent = classifyPreviewRaster({});
	assert.equal(absent.path, "native");
	assert.equal(absent.reason, "native-frame-painted");

	const none = classifyPreviewRaster(null);
	assert.equal(none.path, "typescript");
	assert.equal(none.reason, "no-native-frame");
});

// ─── 5c. a FAILED dispatch must not read as native ─────────────────────────

/**
 * Run `fn` with a minimal fake Tauri shell installed.
 *
 * `setExecutionProofEnabled(true)` refuses outside the shell (asserted above),
 * so the only way to exercise the recorders' real semantics is to satisfy
 * `isNativeShell()`. `getInternals()` checks for exactly three functions, and
 * nothing else in these paths touches the internals.
 */
function withFakeShell<T>(fn: () => T): T {
	const g = globalThis as unknown as { window?: unknown };
	const previous = g.window;
	g.window = {
		__TAURI_INTERNALS__: {
			invoke: () => Promise.resolve(null),
			transformCallback: () => 0,
			unregisterCallback: () => {},
		},
	};
	try {
		return fn();
	} finally {
		if (previous === undefined) delete g.window;
		else g.window = previous;
	}
}

/** Enable the proof for one test, then restore the off state. */
function withProofOn(fn: () => void): void {
	withFakeShell(() => setExecutionProofEnabled(true));
	try {
		resetExecutionProof();
		fn();
	} finally {
		setExecutionProofEnabled(false);
	}
}

/**
 * Let the microtask queue drain, so a `settled.then(...)` correction has run.
 *
 * `notePreviewTransport` reports the decision synchronously and corrects it
 * from a promise callback, so a test that asserts immediately after the call
 * would only ever see the DECISION — which is the bug being fixed, not the fix.
 */
const flush = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

/**
 * `withProofOn` for a test that must AWAIT the async correction before
 * asserting. Same setup and teardown; the only difference is that the body is
 * awaited, so `notePreviewTransport`'s `settled.then(...)` has run by the time
 * the assertions execute.
 */
async function withProofOnAsync(fn: () => Promise<void>): Promise<void> {
	withFakeShell(() => setExecutionProofEnabled(true));
	try {
		resetExecutionProof();
		await fn();
	} finally {
		// Drain a macrotask before tearing down. A test that deliberately hands
		// the module a REJECTED promise (see "corrects a dispatch that rejected")
		// creates an unhandled rejection if — and only if — the code under test
		// dropped its rejection handler. Node attributes that rejection to
		// whichever test is running when it notices, which would otherwise be the
		// NEXT test: one failure, reported against the wrong code. A red that
		// points at the wrong line is worse than no red, so the stray settlement
		// is forced to land inside the test that created it.
		await flush();
		setExecutionProofEnabled(false);
	}
}

test("a failed dispatch corrects the verdict WITHOUT double-counting the invocation", () => {
	// The defect: `driveNativeTransport` records `native` when the intent is
	// ISSUED, but the IPC round-trip can reject afterwards (the `SET_PLAYER_REF`
	// class). Before `reviseExecution`, that rejection only reached the console,
	// so the readout kept claiming the native path was running. The correction
	// must not inflate the invocation count, or "did it keep running" breaks.
	withProofOn(() => {
		recordExecution("timeline.transport", "native", "intent:play");
		let rec = getExecutionProofSnapshot().surfaces["timeline.transport"];
		assert.equal(rec?.path, "native");
		assert.equal(rec?.count, 1);

		reviseExecution("timeline.transport", "typescript", "native-dispatch-failed");

		rec = getExecutionProofSnapshot().surfaces["timeline.transport"];
		assert.equal(rec?.path, "typescript", "a rejected dispatch is not `native`");
		assert.equal(rec?.reason, "native-dispatch-failed");
		assert.equal(rec?.count, 1, "one gesture is ONE invocation — revision must not increment");
	});
});

test("a deliberate stand-down revises to degraded, still without double-counting", () => {
	// `driveNativeAudio`'s double-covered branch used to call `recordExecution`
	// a SECOND time, so one gesture counted as two invocations and the count
	// stopped meaning "how many times did this surface run".
	withProofOn(() => {
		recordExecution("timeline.audio", "native", "intent:play");
		reviseExecution("timeline.audio", "degraded", "double-covered-clip");

		const rec = getExecutionProofSnapshot().surfaces["timeline.audio"];
		assert.equal(rec?.path, "degraded");
		assert.equal(rec?.reason, "double-covered-clip");
		assert.equal(rec?.count, 1, "the stand-down is the SAME invocation, not a second one");
	});
});

test("revision cannot invent a verdict for a surface that never ran", () => {
	// `unreached` and "ran the TS path" are different findings. A revision with
	// nothing to revise must therefore be a no-op rather than conjuring a record,
	// or a surface nobody exercised would start reporting a verdict.
	withProofOn(() => {
		reviseExecution("preview.transport", "typescript", "native-seek-not-confirmed");

		const snap = getExecutionProofSnapshot();
		assert.equal(
			snap.surfaces["preview.transport"],
			undefined,
			"no record existed, so none may be created",
		);
		assert.ok(
			snap.unreached.includes("preview.transport"),
			"the surface must stay `unreached`, not acquire a verdict",
		);
	});
});

test("revision is inert while the proof is off", () => {
	resetExecutionProof();
	setExecutionProofEnabled(false);
	reviseExecution("timeline.transport", "typescript", "native-dispatch-failed");
	assert.deepEqual(getExecutionProofSnapshot().surfaces, {}, "nothing recorded while disabled");
});

test("every surface that can dispatch asynchronously corrects its own verdict", () => {
	// The three sites that route to native fire-and-forget. Without the
	// correction each one records the DECISION and can never retract it, which
	// is how a failed dispatch stayed invisible while the table said `native`.
	const expectations: Array<[string, string, string[]]> = [
		[
			"src/features/editor/player/native-transport-driver.ts",
			'"timeline.transport"',
			["native-dispatch-failed", "native-invoke-unavailable"],
		],
		[
			"src/features/editor/player/native-audio-driver.ts",
			'"timeline.audio"',
			["native-audio-dispatch-failed", "native-buffer-unavailable"],
		],
		[
			// The record was extracted out of the React component so it could be
			// tested (see `preview-transport-proof.ts`). Its reasons are TEMPLATES
			// keyed on the gesture, so the literals below are the template source
			// rather than one string per gesture — the per-gesture spellings are
			// asserted behaviourally in the `notePreviewTransport` tests.
			"src/features/editor/player/preview-transport-proof.ts",
			'"preview.transport"',
			["`native-${kind}-not-confirmed`", "`native-${kind}-dispatch-failed`"],
		],
	];

	for (const [rel, surface, reasons] of expectations) {
		const src = read(rel);
		assert.ok(
			src.includes(`reviseExecution(${surface}`),
			`${rel} must correct the ${surface} verdict when the native dispatch fails`,
		);
		for (const reason of reasons) {
			assert.ok(
				src.includes(reason),
				`${rel} must name the ${surface} failure ("${reason}") so the readout is attributable`,
			);
		}
	}

	// The double-covered stand-down is a REVISION of the same gesture, never a
	// second `recordExecution` — otherwise the count inflates and stops meaning
	// "how many times did this surface run".
	const audio = read("src/features/editor/player/native-audio-driver.ts");
	assert.ok(
		!audio.includes('recordExecution("timeline.audio", "degraded"'),
		"the double-covered stand-down must revise, not record again",
	);
	assert.ok(
		audio.includes('reviseExecution("timeline.audio", "degraded", "double-covered-clip")'),
		"and it must still report `degraded` (Lock 7), not a silent TS takeover",
	);
});

// ─── 5d. the preview-transport record, exercised for real ──────────────────

test("notePreviewTransport records the gesture's decision, per kind", async () => {
	await withProofOnAsync(async () => {
		notePreviewTransport("seek", true, Promise.resolve({ playhead_ms: 0 }));
		notePreviewTransport("step", true, Promise.resolve({ playhead_ms: 0 }));

		// `step` ran last, and the record is last-writer-wins per surface, so the
		// surviving reason must be the STEP one — which is what proves the `kind`
		// parameter is actually threaded through rather than hardcoded.
		const rec = getExecutionProofSnapshot().surfaces["preview.transport"];
		assert.equal(rec?.path, "native");
		assert.equal(rec?.reason, "step-native");
		assert.equal(rec?.count, 2, "two gestures are two invocations");

		await flush();
		const after = getExecutionProofSnapshot().surfaces["preview.transport"];
		assert.equal(after?.path, "native", "a confirmed dispatch stays native");
		assert.equal(after?.reason, "step-native");
		assert.equal(after?.count, 2, "confirmation must not inflate the count");
	});
});

test("notePreviewTransport corrects a dispatch that came back empty", async () => {
	// The D9 defect at this surface: the driver being installed is a DECISION,
	// and the IPC round-trip can still resolve `null` (invoke unavailable). The
	// readout must not keep claiming `native` for a seek Rust never saw.
	await withProofOnAsync(async () => {
		notePreviewTransport("seek", true, Promise.resolve(null));

		assert.equal(
			getExecutionProofSnapshot().surfaces["preview.transport"]?.path,
			"native",
			"the attempt is recorded immediately — a never-settling dispatch must " +
				"still read as an attempt, not as `unreached`",
		);

		await flush();

		const rec = getExecutionProofSnapshot().surfaces["preview.transport"];
		assert.equal(rec?.path, "typescript", "an unconfirmed gesture is not `native`");
		assert.equal(rec?.reason, "native-seek-not-confirmed");
		assert.equal(rec?.count, 1, "the correction is the SAME invocation, not a second one");
	});
});

test("notePreviewTransport corrects a dispatch that rejected", async () => {
	// Today's caller never rejects, but this module accepts an arbitrary promise,
	// so a rejection must be handled rather than escaping as an unhandled
	// rejection from a diagnostic that is meant to be inert.
	await withProofOnAsync(async () => {
		notePreviewTransport("step", true, Promise.reject(new Error("invalid command")));

		await flush();

		const rec = getExecutionProofSnapshot().surfaces["preview.transport"];
		assert.equal(rec?.path, "typescript");
		assert.equal(rec?.reason, "native-step-dispatch-failed", "a rejection is named distinctly");
		assert.equal(rec?.count, 1);
	});
});

test("notePreviewTransport does not revise when the web path drove the gesture", async () => {
	// With the driver uninstalled there is no promise to correct: `nativeDriving`
	// false means the local transport ran, and a stray revision would overwrite a
	// truthful `typescript` verdict with a native failure reason.
	await withProofOnAsync(async () => {
		notePreviewTransport("seek", false, Promise.resolve(null));

		assert.equal(
			getExecutionProofSnapshot().surfaces["preview.transport"]?.reason,
			"seek-local-fallback",
		);

		await flush();

		const rec = getExecutionProofSnapshot().surfaces["preview.transport"];
		assert.equal(rec?.path, "typescript", "the local fallback verdict stands");
		assert.equal(rec?.reason, "seek-local-fallback", "and is not rewritten by a native reason");
	});
});

// ─── 6. the readout must not misreport an empty table as a pass ────────────

test("the readout reports OFF distinctly, and never as a pass", () => {
	const snap: ExecutionProofSnapshot = {
		enabled: false,
		inShell: true,
		surfaces: {},
		unreached: [...EXECUTION_SURFACES],
	};

	for (const line of proofLines(snap)) {
		// The decisive property: with recording off, every surface reads
		// "proof off" — never "typescript", which would look like a correct
		// fallback and hide an inactive native path.
		assert.ok(
			line.endsWith("proof off"),
			`with the proof off, "${line}" must not read as a verdict`,
		);
		assert.ok(
			!line.includes("typescript"),
			"an unrecorded surface must never be reported as the TS path",
		);
	}
});

test("proofTone distinguishes native, ts, mixed and off", () => {
	const base = { inShell: true, unreached: [] as ExecutionSurface[] };
	const rec = (path: "native" | "typescript") => ({
		path,
		reason: "r",
		count: 1,
		at: 0,
	});

	assert.equal(
		proofTone({ ...base, enabled: false, surfaces: {} }),
		"off",
		"disabled is 'off' regardless of records",
	);
	assert.equal(
		proofTone({
			...base,
			enabled: true,
			surfaces: { "live.playhead": rec("native") },
		}),
		"native",
	);
	assert.equal(
		proofTone({
			...base,
			enabled: true,
			surfaces: { "live.playhead": rec("typescript") },
		}),
		"ts",
	);
	assert.equal(
		proofTone({
			...base,
			enabled: true,
			surfaces: { "live.playhead": rec("native"), "preview.transport": rec("typescript") },
		}),
		"mixed",
		"a partially-native record must not claim full native execution",
	);
});

test("the readout shows the whole reason, including which source was skipped", () => {
	// The false-green fix is only worth anything if it reaches the screen. The
	// classifier is asserted above; this asserts the two hops after it — the
	// formatter and the popover markup — so "the monitor is black because of
	// blob:…" is actually attributable by the person looking at it.
	const raster: ExecutionSurface = "player.preview-raster";
	const snap: ExecutionProofSnapshot = {
		enabled: true,
		inShell: true,
		surfaces: {
			[raster]: {
				path: "degraded",
				reason: "media-source-unresolvable: blob:http://localhost/abc",
				count: 3,
				at: 0,
			},
		},
		unreached: EXECUTION_SURFACES.filter((s) => s !== raster),
	};

	const line = proofLines(snap).find((l) => l.startsWith("player.preview-raster"));
	assert.ok(line, "the raster surface must get a line");
	assert.ok(
		line.includes("degraded"),
		`the line must report the outcome, got: ${line}`,
	);
	assert.ok(
		line.includes("blob:http://localhost/abc"),
		`the line must name the source that was skipped, got: ${line}`,
	);

	// A deliberate stand-down must never paint the summary dot green — that is
	// the exact confusion (black monitor, green readout) this work removes.
	assert.equal(proofTone(snap), "mixed", "degraded is never a green dot");
});

test("the monitor strip has no preview switches (always-on, no readout)", () => {
	// Native preview is always on — no toggle, no Exec readout in the strip.
	const strip = read("src/features/editor/scene/preview-transport.tsx");
	assert.ok(
		!strip.includes("<NativePreviewToggle"),
		"no Native toggle in the monitor strip",
	);
	assert.ok(
		!strip.includes("<NativeExecutionReadout"),
		"no Exec readout in the monitor strip",
	);
	assert.ok(
		!strip.includes("native-preview-toggle"),
		"no toggle import in the monitor strip",
	);
	assert.ok(
		!strip.includes("native-execution-readout"),
		"no readout import in the monitor strip",
	);
});

test("the proof helpers live in the player module (no scene readout)", () => {
	const src = read("src/features/editor/player/native-execution-proof.ts");
	assert.ok(src.includes("export function proofTone"), "proofTone lives in player");
	assert.ok(src.includes("export function proofLines"), "proofLines lives in player");
});
