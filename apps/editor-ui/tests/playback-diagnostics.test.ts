/** Playback diagnostics must reflect presentation, not merely arrival. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import {
	getPlaybackDiagnostics,
	noteDetached,
	noteFrozen,
	noteFrameAdmitted,
	noteFrameRejectedStale,
	noteHistoricalMode,
	notePausedStill,
	notePresented,
	notePublished,
	noteReceived,
	noteRenderCompleted,
	noteRenderRequested,
	noteUploaded,
} from "../src/features/editor/player/playback-diagnostics";
import {
	PreviewContextKind,
	noteFramePresented,
	setActiveBinding,
	setHistoricalPreviewContext,
} from "../src/features/editor/player/preview-context";
import {
	analysisFrameIsCurrent,
	analysisLagFrames,
	type DecodedPreviewFrame,
} from "../src/features/editor/preview-readback/preview-readback";

function analysisFrame(generation: number, revision: number, sequence: number): DecodedPreviewFrame {
	return {
		sequence,
		timestamp_us: 0,
		generation,
		revision,
		context_id: 1,
		context_kind: PreviewContextKind.Live,
		width: 2,
		height: 2,
		data: new Uint8ClampedArray(16) as Uint8ClampedArray<ArrayBuffer>,
	};
}

test("every diagnostics hook is wired to a production lifecycle point", () => {
	const root = join(process.cwd(), "src", "features", "editor");
	const sources = [
		join(root, "player", "native-preview-scrub.ts"),
		join(root, "player", "native-preview.ts"),
		join(root, "player", "webgpu-preview-canvas.tsx"),
		join(root, "player", "webgpu-preview-state.ts"),
		join(root, "history", "historical-preview.ts"),
	]
		.map((path) => readFileSync(path, "utf8"))
		.join("\n");
	for (const hook of [
		"noteRenderRequested()",
		"noteRenderCompleted()",
		"notePublished()",
		"notePausedStill()",
		"noteFailed(",
		"noteDetached()",
		"noteFrozen()",
		"noteHistoricalMode(",
	]) {
		assert.ok(sources.includes(hook), `${hook} must have a production caller`);
	}
});

test("rendered but never published is not a presentation", () => {
	noteRenderRequested();
	noteRenderCompleted();
	const d = getPlaybackDiagnostics();
	assert.equal(d.renderCompleted, 1);
	assert.equal(d.published, 0);
	assert.equal(d.presented, 0);
	assert.notEqual(d.health, "live");
});

test("published but rejected frame is counted as dropped, not presented", () => {
	notePublished();
	noteReceived();
	noteFrameRejectedStale();
	const d = getPlaybackDiagnostics();
	assert.equal(d.rejectedStale, 1);
	assert.equal(d.dropped, 1);
	assert.equal(d.presented, 0);
});

test("uploaded and presented frames advance only the presentation counters", () => {
	noteFrameAdmitted();
	noteUploaded();
	notePresented();
	const d = getPlaybackDiagnostics();
	assert.ok(d.uploaded >= 1);
	assert.ok(d.presented >= 1);
	assert.equal(d.health, "live");
	assert.ok(d.lastPresentedAt > 0);
});

test("frozen monitor with an old frame is never reported live", () => {
	notePresented();
	noteFrozen();
	assert.equal(getPlaybackDiagnostics().health, "frozen");
	assert.ok(getPlaybackDiagnostics().presented >= 1);
});

test("detach, paused still and historical modes are distinguishable", () => {
	noteDetached();
	assert.equal(getPlaybackDiagnostics().health, "detached");
	notePausedStill();
	assert.equal(getPlaybackDiagnostics().health, "paused-still");
	noteHistoricalMode(true);
	assert.equal(getPlaybackDiagnostics().mode, "historical");
	assert.equal(getPlaybackDiagnostics().health, "historical");
	noteHistoricalMode(false);
	assert.equal(getPlaybackDiagnostics().mode, "live");
});

test("analysis rejects stale generation and reports readback lag", () => {
	setActiveBinding({ version: 2, context_kind: PreviewContextKind.Live, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
	noteFramePresented({ kind: PreviewContextKind.Live, context_id: 1, generation: 5, revision: 9, sequence: 12, timestamp_us: 0, frame_index: 12 });
	assert.equal(analysisFrameIsCurrent(analysisFrame(5, 9, 10)), true);
	assert.equal(analysisLagFrames(analysisFrame(5, 9, 10)), 2);
	assert.equal(analysisFrameIsCurrent(analysisFrame(4, 9, 13)), false);
	assert.equal(analysisFrameIsCurrent(analysisFrame(5, 8, 13)), false);
	const otherContext = { ...analysisFrame(5, 9, 13), context_id: 77, context_kind: PreviewContextKind.HistoricalVcs };
	assert.equal(analysisFrameIsCurrent(otherContext), false);
	setHistoricalPreviewContext(77);
	assert.equal(analysisFrameIsCurrent(analysisFrame(5, 9, 13)), false);
	setActiveBinding({ version: 2, context_kind: PreviewContextKind.Live, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
});
