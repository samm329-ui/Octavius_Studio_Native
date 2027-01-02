/**
 * PRA-05: timeline drop placement correctness.
 *
 * Contract: source range (trim) and timeline insertion position are
 * independent axes. Scroll/zoom change only the px→ms conversion of the
 * drop point; they must never change the intended source range. Empty and
 * newly-created tracks must honor the drop position (regression: gap-fit
 * fell through to 0 on empty tracks, so a drop at +400px landed at the
 * origin — the runtime-reproduced half of the §9.8 anomaly).
 *
 * Run with: node --import tsx --test tests/timeline-drop-placement.test.ts
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import {
	engineStore,
	createEmptyProject,
	type UploadedFile,
} from "../src/features/editor/engine/engine-core";
import { nativeAiTest, settleNativeAiProjection } from "./ai-native-fixture";
import { drainPendingNativeDispatches } from "../src/features/editor/bridge/dispatch-facade";
import { addClip } from "../src/features/editor/engine/commands";
import { addFileToTimeline, resolveGapFitStartMs } from "../src/store/upload-store";
import { prepareMediaDrop } from "../src/features/editor/timeline/timeline-media-drop";

type NativeStore = Parameters<Parameters<typeof import("./native-store-probe-fixture").withNativeTestStore>[0]>[0];
async function resetProject(store: NativeStore): Promise<string> {
  const project = await store.project();
  engineStore.replaceProjection(project);
  return Object.values(project.tracks).find((track) => track.type === "video")!.id;
}

async function place(uploaded: UploadedFile, trackId?: string, time?: number, range?: { sourceInMs: number; sourceOutMs: number }, mode: "gapFit" | "exact" = "gapFit") {
  const result = await addFileToTimeline(uploaded, trackId, time, range, mode);
  assert.equal(await drainPendingNativeDispatches(), true, "native placement confirmed");
  await settleNativeAiProjection();
  return result;
}

async function seedClip(store: NativeStore, id: string, trackId: string, from: number, to: number) {
  await store.dispatch(addClip(makeClip(id, trackId, from, to), trackId));
  engineStore.replaceProjection(await store.project());
}

function makeClip(id: string, trackId: string, from: number, to: number) {
	return {
		id, type: "video" as const, trackId, name: "Existing", assetId: "existing",
		display: { from, to }, trim: { from: 0, to: to - from },
		transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
		details: { src: "asset://localhost/existing.mp4", width: 1920, height: 1080, name: "Existing" },
		appliedEffects: [], effectIds: [], keyframeIds: [],
	} as any;
}

const upload = (id: string): UploadedFile => ({
	id, fileName: "source.mov", filePath: "source.mov", fileSize: 1024,
	contentType: "video/mp4", type: "video", objectUrl: "asset://localhost/source.mov",
	status: "completed", progress: 100, createdAt: Date.now(), duration: 10,
	width: 1920, height: 1080, fps: 30,
});

const placedByAsset = (assetId: string) =>
	Object.values(engineStore.getState().clips).find((clip) => clip.assetId === assetId);

nativeAiTest("gapFit on an empty target track honors the drop position and preserves trim", async (store) => {
	const trackId = await resetProject(store);
	const result = await place(
		upload("pra05-empty-target"),
		trackId,
		4000,
		{ sourceInMs: 2000, sourceOutMs: 8000 },
		"gapFit",
	);
	assert.equal(result.success, true, result.error ?? "placement failed");
	const placed = placedByAsset("pra05-empty-target");
	assert.ok(placed);
	assert.equal(placed.display.from, 4000, "drop position must be honored on an empty track");
	assert.equal(placed.display.to, 10000);
	assert.deepEqual(placed.trim, { from: 2000, to: 8000 }, "source range must be preserved verbatim");
	assert.equal((placed as any).insertionIn, 2000);
	assert.equal((placed as any).insertionOut, 8000);
});

nativeAiTest("gapFit without a target track honors the drop position on an empty lane", async (store) => {
	await resetProject(store);
	const result = await place(
		upload("pra05-empty-best"),
		undefined,
		4000,
		{ sourceInMs: 2000, sourceOutMs: 8000 },
		"gapFit",
	);
	assert.equal(result.success, true, result.error ?? "placement failed");
	const placed = placedByAsset("pra05-empty-best");
	assert.ok(placed);
	assert.equal(placed.display.from, 4000);
	assert.deepEqual(placed.trim, { from: 2000, to: 8000 });
});

nativeAiTest("gapFit into a fitting gap between clips lands at the drop time", async (store) => {
	const trackId = await resetProject(store);
	await seedClip(store, "pre", trackId, 0, 1000);
	await seedClip(store, "post", trackId, 20000, 25000);
	const result = await place(
		upload("pra05-gap"),
		trackId,
		6000,
		{ sourceInMs: 0, sourceOutMs: 6000 },
		"gapFit",
	);
	assert.equal(result.success, true, result.error ?? "placement failed");
	const placed = placedByAsset("pra05-gap");
	assert.ok(placed);
	assert.equal(placed.display.from, 6000);
});

nativeAiTest("gapFit with no fitting gap appends after the last clip (unchanged semantics)", async (store) => {
	const trackId = await resetProject(store);
	await seedClip(store, "existing", trackId, 0, 5000);
	const result = await place(upload("pra05-append"), trackId, 2000, undefined, "gapFit");
	assert.equal(result.success, true, result.error ?? "placement failed");
	assert.equal(placedByAsset("pra05-append")?.display.from, 5000);
});

nativeAiTest("gapFit without a drop time appends to the lane end (+ button path)", async (store) => {
	const trackId = await resetProject(store);
	await seedClip(store, "existing", trackId, 0, 5000);
	const result = await place(upload("pra05-append2"), trackId, undefined, undefined, "gapFit");
	assert.equal(result.success, true, result.error ?? "placement failed");
	assert.equal(placedByAsset("pra05-append2")?.display.from, 5000);
});

test("resolveGapFitStartMs pure contract: empty, before-first, after-last, overlap, poisoned", () => {
	const clips = [
		{ display: { from: 10000, to: 15000 } },
		{ display: { from: 0, to: 5000 } },
	];
	assert.equal(resolveGapFitStartMs([], 4000, 6000), 4000, "empty track honors drop");
	assert.equal(resolveGapFitStartMs([], undefined, 6000), 0, "empty + no drop appends at 0");
	assert.equal(resolveGapFitStartMs(clips, 6000, 3000), 6000, "fits in the gap");
	assert.equal(resolveGapFitStartMs(clips, 16000, 3000), 16000, "after last honors drop");
	assert.equal(resolveGapFitStartMs(clips, 4000, 3000), 15000, "overlap appends after last");
	assert.equal(resolveGapFitStartMs(clips, undefined, 3000), 15000, "no drop appends");
	const poisoned = [{ display: { from: Number.NaN, to: Number.NaN } }];
	assert.equal(resolveGapFitStartMs(poisoned as any, 7000, 1000), 7000, "non-finite clips ignored like append path");
});

nativeAiTest("save/reload and undo preserve the placed source range and position", async (store) => {
	const trackId = await resetProject(store);
	const result = await place(
		upload("pra05-persist"),
		trackId,
		4000,
		{ sourceInMs: 2000, sourceOutMs: 8000 },
		"gapFit",
	);
	assert.equal(result.success, true, result.error ?? "placement failed");
	const before = placedByAsset("pra05-persist")!;
	assert.ok(before);
  const snapshot = JSON.parse(JSON.stringify(await store.project()));
  const reloaded = Object.values(snapshot.clips).find((c: any) => c.assetId === "pra05-persist") as any;
  assert.ok(reloaded);
  assert.deepEqual(reloaded.display, before.display);
  assert.deepEqual(reloaded.trim, before.trim);
  assert.equal(await store.invoke<boolean>("octavius_undo"), true);
  assert.equal(Object.values((await store.project()).clips).find(c => c.assetId === "pra05-persist"), undefined);
  assert.equal(await store.invoke<boolean>("octavius_redo"), true);
  const redone = Object.values((await store.project()).clips).find(c => c.assetId === "pra05-persist");
  assert.ok(redone);
  assert.deepEqual(redone.display, before.display);
  assert.deepEqual(redone.trim, before.trim);
});

test("prepareMediaDrop converts scroll+zoom to drop time without touching the source range", () => {
	const state = createEmptyProject();
	const trackId = Object.values(state.tracks).find(t => t.type === "video")!.id;
	const TL_LEFT = 573;
	const SCROLL_PX = 4000;
	const fakeLane = {
		dataset: { trackId },
		getBoundingClientRect: () => ({ top: 0, left: TL_LEFT, width: 100000, height: 600 }),
		closest: (sel: string) =>
			sel === "[data-track-id]" ? fakeLane : sel === "[data-timeline]" ? fakeLane : null,
		getAttribute: () => null,
	} as any;
	const fakeTimeline = {
		querySelector: () => null,
		getBoundingClientRect: () => ({ top: 0, left: TL_LEFT - SCROLL_PX, width: 100000, height: 600 }),
	} as any;
	const contentRef = {
		current: {
			getBoundingClientRect: () => ({
				left: TL_LEFT - SCROLL_PX, right: 0, top: 0, bottom: 600, width: 100000, height: 600, x: TL_LEFT - SCROLL_PX, y: 0,
				toJSON: () => ({}),
			}),
		},
	} as any;
	const dragData = {
		kind: "media", type: "video", id: "u1", name: "clip.mp4",
		src: "http://asset.localhost/media/clip.mp4", nativePath: "/media/clip.mp4",
		duration: 663, sourceInMs: 60000, sourceOutMs: 90000,
	};
	const run = (clientX: number, pixelsPerMs: number) =>
		prepareMediaDrop({
			e: { clientX, clientY: 200, target: fakeLane, currentTarget: fakeTimeline } as any,
			dragData,
			tracks: Object.values(state.tracks) as any,
			displayTracks: Object.values(state.tracks) as any,
			segmentHeights: {},
			pixelsPerMs,
			previewState: { active: false, collapsing: false },
			timelineContentRef: contentRef,
			dispatch: () => undefined,
			setDropError: () => undefined,
			snapEnabled: false,
		});
	// 120px into the viewport, scrolled 4000px: dropX = 4120px.
	const atZoom1 = run(TL_LEFT + 120, 0.1);
	assert.equal(atZoom1.dropTimeMs, 41200, "scroll offset must be included (4120px @ 0.1px/ms)");
	assert.deepEqual(atZoom1.sourceRange, { sourceInMs: 60000, sourceOutMs: 90000 });
	const atZoomOut = run(TL_LEFT + 120, 0.01);
	assert.equal(atZoomOut.dropTimeMs, 412000, "zoom scales ms/px, range unchanged");
	assert.deepEqual(atZoomOut.sourceRange, { sourceInMs: 60000, sourceOutMs: 90000 });
	const unscrolled = run(TL_LEFT + 120, 0.1);
	assert.equal(unscrolled.dropTimeMs, 41200);
});
