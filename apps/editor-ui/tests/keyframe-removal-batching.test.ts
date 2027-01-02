import assert from "node:assert/strict";
import { test } from "node:test";
import { createEmptyProject, createTrack, engineStore } from "../src/features/editor/engine/engine-core";
import type { Clip } from "../src/features/editor/engine/engine-core";
import { removeEffectParamTracks, enableKeyframeProperty } from "../src/features/editor/store/use-keyframe-store";
import { nativeAiTest, seedNativeAiProject, settleNativeAiProjection } from "./ai-native-fixture";

/**
 * K4: removing all keyframe tracks of one effect must be ONE atomic command
 * (REMOVE_KEYFRAME_TRACKS), not one undo entry per property.
 */

function clip(id: string, trackId: string): Clip {
	return {
		id,
		type: "video",
		trackId,
		name: id,
		display: { from: 0, to: 1000 },
		trim: { from: 0, to: 1000 },
		transform: {
			x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
			flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
		},
		details: {},
		appliedEffects: [],
		effectIds: [],
		keyframeIds: [],
	};
}

nativeAiTest("K4: an effect's N keyframe tracks are removed with one history entry", async (store) => {
	const track = createTrack("video");
	const c = clip("c1", track.id);
	await seedNativeAiProject({ tracks: { [track.id]: track }, clips: { [c.id]: c } } as never);
	for (const property of ["effect.fx.a", "effect.fx.b", "opacity"]) {
		await store.dispatch({ type: "EDIT_KEYFRAME", payload: {
			clipId: c.id, property, timeMs: 100, patch: { value: 1, interpolation: "linear" }, defaultValue: 0,
		} });
	}
	engineStore.replaceProjection(await store.project());
	const { hydrateFromProject } = await import("../src/features/editor/store/use-keyframe-store");
	hydrateFromProject(engineStore.getState().keyframesByClip);
	removeEffectParamTracks(c.id, "fx");
	await settleNativeAiProjection();
	const after = await store.project();
	assert.equal(after.keyframesByClip[c.id]?.["effect.fx.a"], undefined);
	assert.equal(after.keyframesByClip[c.id]?.["effect.fx.b"], undefined);
	assert.ok(after.keyframesByClip[c.id]?.opacity);
	assert.equal(await store.invoke("octavius_undo"), true);
	const restored = await store.project();
	assert.ok(restored.keyframesByClip[c.id]?.["effect.fx.a"]);
	assert.ok(restored.keyframesByClip[c.id]?.["effect.fx.b"]);
});

test("K5: enabling a property does not persist an empty keyframe track", () => {
	const original = engineStore.getState();
	try {
		const p = createEmptyProject();
		const track = createTrack("video");
		p.tracks[track.id] = track;
		p.sequences[p.rootSequenceId].trackIds.push(track.id);
		const c = clip("k5", track.id);
		p.clips[c.id] = c;
		track.clipIds.push(c.id);
		engineStore.replaceProjection(p);

		enableKeyframeProperty(c.id, "opacity");

		assert.equal(
			engineStore.getState().keyframesByClip[c.id]?.opacity,
			undefined,
			"an empty track is UI state and must not reach the project",
		);
	} finally {
		engineStore.replaceProjection(original);
	}
});
