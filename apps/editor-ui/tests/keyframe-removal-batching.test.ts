import assert from "node:assert/strict";
import { test } from "node:test";
import { createEmptyProject, createTrack, engineStore } from "../src/features/editor/engine/engine-core";
import type { Clip } from "../src/features/editor/engine/engine-core";
import { removeEffectParamTracks, enableKeyframeProperty } from "../src/features/editor/store/use-keyframe-store";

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

test("K4: an effect's N keyframe tracks are removed with one history entry", () => {
	const original = engineStore.getState();
	try {
		const p = createEmptyProject();
		const track = createTrack("video");
		p.tracks[track.id] = track;
		p.sequences[p.rootSequenceId].trackIds.push(track.id);
		const c = clip("c1", track.id);
		p.clips[c.id] = c;
		track.clipIds.push(c.id);
		p.keyframesByClip = {
			[c.id]: {
				"effect.fx.a": { property: "effect.fx.a", keyframes: [], defaultValue: 0 },
				"effect.fx.b": { property: "effect.fx.b", keyframes: [], defaultValue: 0 },
				opacity: { property: "opacity", keyframes: [], defaultValue: 1 },
			},
		} as unknown as typeof p.keyframesByClip;
		engineStore.replaceProjection(p);

		const historyBefore = (engineStore as unknown as { past: unknown[] }).past.length;
		removeEffectParamTracks(c.id, "fx");

		const after = engineStore.getState();
		assert.equal(
			(engineStore as unknown as { past: unknown[] }).past.length,
			historyBefore + 1,
			"two removed tracks must cost exactly one undo entry",
		);
		assert.equal(after.keyframesByClip[c.id]?.["effect.fx.a"], undefined);
		assert.equal(after.keyframesByClip[c.id]?.["effect.fx.b"], undefined);
		assert.ok(after.keyframesByClip[c.id]?.opacity, "unrelated tracks survive");
	} finally {
		engineStore.replaceProjection(original);
	}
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
