/**
 * tests/native-keyframe-mask-contract.test.ts
 *
 * Per-key / per-mask native mirror contract (plan V2 Phase 5: panel rows
 * commit per-key commands, not whole-track rewrites).
 *
 * THE CONTRACT:
 *   - the content router exposes keyframeAdd/Update/Remove/Move issuing the
 *     literals `octavius_keyframe_add/update/remove/move` with camelCase args
 *     (clipId/property/timeMs/value/interpolation/keyframeId);
 *   - the router exposes maskAdd/Update/Remove issuing
 *     `octavius_mask_add/update/remove` (clipId/maskId/mask/effectId);
 *   - use-keyframe-store per-op functions mirror natively: add/remove/move/
 *     value/interp via per-key legs; handle/preset (no per-key native op)
 *     via whole-track SET_KEYFRAME_TRACK through octavius_dispatch;
 *   - off-shell every leg resolves null and issues nothing.
 *
 * TDD: written BEFORE the legs exist. Failures prove the gap.
 *
 * RUN: node --import tsx --test tests/native-keyframe-mask-contract.test.ts
 */

import { test } from "node:test";
import { nativeAiTest, seedNativeAiProject } from "./ai-native-fixture";
import { createTrack } from "../src/features/editor/engine/engine-core";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import {
	createNativeContentRouter,
	type NativeInvoke,
} from "../src/features/editor/bridge/native-content-driver";

const HERE = dirname(fileURLToPath(import.meta.url));
const KF_STORE_SRC = join(HERE, "../src/features/editor/store/use-keyframe-store.ts");

interface Call {
	command: string;
	args: Record<string, unknown> | undefined;
}

function recordingInvoke(calls: Call[]): NativeInvoke {
	return <T>(command: string, args?: Record<string, unknown>) => {
		calls.push({ command, args });
		return Promise.resolve(true as unknown as T);
	};
}

test("keyframeAdd issues the literal with camelCase args", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));

	await router.keyframeAdd({
		clipId: "c1",
		property: "opacity",
		timeMs: 500,
		value: 0.5,
		interpolation: "linear",
		keyframeId: "k1",
	});

	assert.deepEqual(calls, [
		{
			command: "octavius_keyframe_add",
			args: {
				clipId: "c1",
				property: "opacity",
				timeMs: 500,
				value: 0.5,
				interpolation: "linear",
				keyframeId: "k1",
			},
		},
	]);
});

test("keyframeUpdate/Remove/Move issue their literals", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));

	await router.keyframeUpdate({ clipId: "c1", property: "opacity", keyframeId: "k1", value: 1 });
	await router.keyframeRemove({ clipId: "c1", property: "opacity", keyframeId: "k1" });
	await router.keyframeMove({ clipId: "c1", property: "opacity", keyframeId: "k1", timeMs: 750 });

	assert.deepEqual(
		calls.map((c) => c.command),
		["octavius_keyframe_update", "octavius_keyframe_remove", "octavius_keyframe_move"],
	);
	assert.deepEqual(calls[2].args, {
		clipId: "c1",
		property: "opacity",
		keyframeId: "k1",
		timeMs: 750,
	});
});

test("maskAdd/Update/Remove issue their literals", async () => {
	const calls: Call[] = [];
	const router = createNativeContentRouter(recordingInvoke(calls));
	const mask = { id: "m1", type: "oval" };

	await router.maskAdd({ clipId: "c1", mask });
	await router.maskUpdate({ clipId: "c1", maskId: "m1", mask });
	await router.maskRemove({ clipId: "c1", maskId: "m1" });

	assert.deepEqual(
		calls.map((c) => c.command),
		["octavius_mask_add", "octavius_mask_update", "octavius_mask_remove"],
	);
	assert.deepEqual(calls[0].args, { clipId: "c1", mask, effectId: null });
});

test("off-shell every per-key/per-mask leg resolves null", async () => {
	const router = createNativeContentRouter(() => null);
	assert.equal(
		await router.keyframeAdd({ clipId: "c", property: "p", timeMs: 0, value: 0 }),
		null,
	);
	assert.equal(await router.maskRemove({ clipId: "c", maskId: "m" }), null);
});

test("keyframe controls use the unified native edit command", () => {
  const src = readFileSync(KF_STORE_SRC, "utf8");
  assert.match(src, /type: "EDIT_KEYFRAME"/);
  for (const name of ["addKeyframe", "moveKeyframe", "updateKeyframeValue", "updateInterpolation", "updateHandle", "updatePreset"]) {
    const start = src.indexOf("const " + name + " = useCallback");
    assert.ok(start >= 0, name);
    const body = src.slice(start, src.indexOf("}, []);", start));
    assert.match(body, /editKeyframe\(/, name);
  }
  assert.match(src, /type: "KEYFRAME_REMOVE"/);
});

nativeAiTest("native keyframe edits preserve one undo step per operation", async (store) => {
  const track = createTrack("video");
  const clip = { id: "c1", type: "video", trackId: track.id, name: "Clip",
    display: { from: 0, to: 2000 }, trim: { from: 0, to: 2000 },
    transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
    details: {}, appliedEffects: [], effectIds: [], keyframeIds: [] } as const;
  await seedNativeAiProject({ tracks: { [track.id]: track }, clips: { c1: clip } } as never);
  await store.dispatch({ type: "EDIT_KEYFRAME", payload: { clipId: "c1", property: "opacity", timeMs: 100, patch: { value: 0.5, interpolation: "linear" }, defaultValue: 1 } });
  const first = (await store.project()).keyframesByClip.c1.opacity.keyframes[0];
  await store.dispatch({ type: "EDIT_KEYFRAME", payload: { clipId: "c1", property: "opacity", keyframeId: first.id, timeMs: 500, patch: { value: 0.8 } } });
  const moved = (await store.project()).keyframesByClip.c1.opacity.keyframes[0];
  assert.equal(moved.time, 500);
  assert.equal(moved.value, 0.8);
  await store.dispatch({ type: "KEYFRAME_REMOVE", payload: { clipId: "c1", property: "opacity", keyframeId: first.id } });
  assert.ok(!((await store.project()).keyframesByClip.c1?.opacity?.keyframes.length));
  assert.equal(await store.invoke("octavius_undo"), true);
  assert.equal((await store.project()).keyframesByClip.c1.opacity.keyframes[0].id, first.id);
});
