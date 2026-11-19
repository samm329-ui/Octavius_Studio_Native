/**
 * Regression tests for the ORPV v2 frame-admission gate.
 *
 * The invariant: a frame is painted only when it belongs to the currently
 * authorized preview context and is still valid — never merely because it
 * arrived.
 */
import assert from "node:assert/strict";
import { test } from "node:test";
import {
	clearPreviewAuthority,
	PreviewContextKind,
	evaluateFrame,
	exitHistoricalPreviewContext,
	noteFramePresented,
	setActiveBinding,
	setHistoricalPreviewContext,
	type FrameIdentity,
	type PreviewStreamBinding,
} from "../src/features/editor/player/preview-context";
import {
	getWebGPUPreviewSnapshot,
	noteFramePresented as notePresentation,
} from "../src/features/editor/player/webgpu-preview-state";

function liveBinding(overrides: Partial<PreviewStreamBinding> = {}): PreviewStreamBinding {
	return {
		version: 2,
		context_kind: PreviewContextKind.Live,
		context_id: 1,
		generation: 12,
		revision: 40,
		timebase_num: 30000,
		timebase_den: 1001,
		...overrides,
	};
}

function frame(overrides: Partial<FrameIdentity> = {}): FrameIdentity {
	return {
		kind: PreviewContextKind.Live,
		context_id: 1,
		generation: 12,
		revision: 40,
		sequence: 1,
		timestamp_us: 33_366,
		frame_index: 1,
		...overrides,
	};
}

test("unknown ORPV version fails closed at the authority boundary", () => {
	setActiveBinding(liveBinding({ version: 3 }));
	assert.equal(evaluateFrame(frame()), false);
	setActiveBinding(liveBinding({ context_kind: 99 }));
	assert.equal(evaluateFrame(frame()), false);
});

test("live frame arriving during historical preview is rejected", () => {
	setHistoricalPreviewContext(77);
	assert.equal(evaluateFrame(frame()), false);
	assert.equal(
		evaluateFrame(frame({ kind: PreviewContextKind.HistoricalVcs, context_id: 77, generation: 1, revision: 4 })),
		true,
	);
});

test("historical frame arriving during live editing is rejected", () => {
	setActiveBinding(liveBinding());
	assert.equal(
		evaluateFrame(frame({ kind: PreviewContextKind.HistoricalVcs, context_id: 77, generation: 1, revision: 4 })),
		false,
	);
	assert.equal(evaluateFrame(frame()), true);
});

test("a late frame from an older generation is rejected", () => {
	setActiveBinding(liveBinding({ generation: 12 }));
	const accepted = frame({ generation: 13, sequence: 1 });
	assert.equal(evaluateFrame(accepted), true);
	noteFramePresented(accepted);
	assert.equal(evaluateFrame(frame({ generation: 12, sequence: 2 })), false);
});

test("duplicate and older sequences are rejected in every context", () => {
	setActiveBinding(liveBinding());
	const first = frame({ sequence: 5 });
	assert.equal(evaluateFrame(first), true);
	noteFramePresented(first);
	assert.equal(evaluateFrame(frame({ sequence: 5 })), false);
	assert.equal(evaluateFrame(frame({ sequence: 4 })), false);
	assert.equal(evaluateFrame(frame({ sequence: 6 })), true);
});

test("a new generation is accepted without resetting the context sequence", () => {
	setActiveBinding(liveBinding({ generation: 12 }));
	const old = frame({ generation: 12, sequence: 1 });
	assert.equal(evaluateFrame(old), true);
	noteFramePresented(old);
	const next = frame({ generation: 13, sequence: 2 });
	assert.equal(evaluateFrame(next), true);
	noteFramePresented(next);
	assert.equal(evaluateFrame(frame({ generation: 13, sequence: 1 })), false);
});

test("revision changes obey generation and sequence ordering", () => {
	setActiveBinding(liveBinding({ revision: 40 }));
	const newerRevision = frame({ revision: 41, sequence: 1 });
	assert.equal(evaluateFrame(newerRevision), true);
	noteFramePresented(newerRevision);
	// A later sequence from an older content era is still stale.
	assert.equal(evaluateFrame(frame({ revision: 40, sequence: 2 })), false);
});

test("exiting historical preview restores live authority without stale frames", () => {
	setActiveBinding(liveBinding());
	setHistoricalPreviewContext(77);
	// A historical frame presented inside its own context.
	const hist = frame({ kind: PreviewContextKind.HistoricalVcs, context_id: 77, generation: 1, revision: 4, sequence: 1 });
	assert.equal(evaluateFrame(hist), true);
	exitHistoricalPreviewContext();
	assert.equal(evaluateFrame(hist), false);
	assert.equal(evaluateFrame(frame({ sequence: 1 })), true);
});

test("paused stills from the live attachment are admitted (audit D1)", () => {
	setActiveBinding(liveBinding());
	const still = frame({ kind: PreviewContextKind.PausedStill, sequence: 1 });
	assert.equal(evaluateFrame(still), true);
	const cached = frame({ kind: PreviewContextKind.CachedPreview, sequence: 2 });
	assert.equal(evaluateFrame(cached), true);
	// A HistoricalVcs frame from a different session is still excluded.
	assert.equal(
		evaluateFrame(frame({ kind: PreviewContextKind.HistoricalVcs, context_id: 77, generation: 1, revision: 4, sequence: 1 })),
		false,
	);
});

test("exiting historical preview rejects queued pre-history live frames (audit D3)", () => {
	setActiveBinding(liveBinding());
	const first = frame({ sequence: 1 });
	assert.equal(evaluateFrame(first), true);
	noteFramePresented(first);
	setHistoricalPreviewContext(77);
	exitHistoricalPreviewContext();
	assert.equal(evaluateFrame(frame({ sequence: 1 })), false);
	assert.equal(evaluateFrame(frame({ sequence: 2 })), true);
});

test("detach invalidates authority and a fresh attach starts a new context", () => {
	setActiveBinding(liveBinding({ context_id: 10 }));
	assert.equal(evaluateFrame(frame({ context_id: 10 })), true);
	clearPreviewAuthority();
	assert.equal(evaluateFrame(frame({ context_id: 10, sequence: 2 })), false);
	// Reattachment receives a fresh context id from Rust; the old one stays dead.
	setActiveBinding(liveBinding({ context_id: 11 }));
	assert.equal(evaluateFrame(frame({ context_id: 10, sequence: 3 })), false);
	assert.equal(evaluateFrame(frame({ context_id: 11 })), true);
});

test("liveness expires after a window with no successful presentation", async () => {
	notePresentation();
	assert.equal(getWebGPUPreviewSnapshot().status, "live");
	await new Promise((resolve) => setTimeout(resolve, 1600));
	assert.equal(getWebGPUPreviewSnapshot().status, "waiting");
});
