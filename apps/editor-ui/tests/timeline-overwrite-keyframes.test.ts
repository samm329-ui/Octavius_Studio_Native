/**
 * A-01 regression: the TS preview path of drag-overwrite must partition the
 * authoritative keyframesByClip bag exactly like native `RESOLVE_OVERWRITE`.
 */
import { test, describe } from "node:test";
import assert from "node:assert/strict";
import {
	EngineStoreClass,
	createEmptyProject,
	type Clip,
	type Project,
	type Track,
} from "../src/features/editor/engine/engine-core";
import { planOverwriteCommands } from "../src/features/editor/timeline/timeline-overwrite";
import { sampleKeyValue } from "../src/features/editor/engine/keyframe-engine";
import { splitAnimationRejection } from "../src/features/editor/engine/split-guard";

type K = { id: string; time: number; value: number; interpolation: string };
const kf = (id: string, time: number, value: number): K => ({
	id,
	time,
	value,
	interpolation: "linear",
});

function clip(id: string, from: number, to: number): Clip {
	return {
		id,
		trackId: "v1",
		type: "video",
		name: id,
		display: { from, to },
		trim: { from: 0, to: to - from },
		transform: {
			x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
			flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
		},
		details: {},
		appliedEffects: [],
		effectIds: [],
		linkGroupId: undefined,
		keyframeIds: [],
	} as unknown as Clip;
}

function project(clips: Clip[], bag?: Record<string, unknown>): Project {
	const base = createEmptyProject();
	return {
		...base,
		tracks: {
			v1: {
				id: "v1", type: "video", group: "video", name: "V1", order: 0,
				locked: false, muted: false, hidden: false,
				clipIds: clips.map((c) => c.id),
			} as unknown as Track,
		},
		clips: Object.fromEntries(clips.map((c) => [c.id, c])),
		keyframesByClip: bag ? { base: bag } : {},
	} as Project;
}

function times(bag: unknown): Array<[string, number]> {
	const tracks = (bag ?? {}) as Record<string, { keyframes: K[] }>;
	return Object.values(tracks).flatMap((t) => t.keyframes.map((k) => [k.id, k.time] as [string, number]));
}

function assertSampleClose(actual: unknown, expected: unknown) {
	assert.equal(typeof actual, "number");
	assert.equal(typeof expected, "number");
	assert.ok(Math.abs((actual as number) - (expected as number)) < 1e-9);
}

function resolve(p: Project, movedId = "mover"): Project {
	const store = new EngineStoreClass(p);
	for (const command of planOverwriteCommands(p, [movedId])) store.dispatch(command);
	return store.getState();
}

const bag = {
	opacity: {
		property: "opacity",
		defaultValue: 0,
		keyframes: [kf("k1", 500, 0), kf("k2", 1000, 25), kf("k3", 2000, 50), kf("k4", 2500, 75), kf("k5", 3500, 100)],
	},
};

describe("overwrite keyframe preservation (TS preview)", () => {
	test("inside split gives the generated tail its own rebased bag", () => {
		const p = project([clip("base", 1000, 5000), clip("mover", 2000, 3000)], bag);
		const next = resolve(p);
		assert.deepEqual(times(next.keyframesByClip.base), [["k1", 500], ["k2", 1000]]);
		const tail = Object.values(next.clips).find((c) => c.display.from === 3000 && c.id !== "mover");
		assert.ok(tail, "carved tail must exist");
		assert.deepEqual(times(next.keyframesByClip[tail.id]), [["k3", 0], ["k4", 500], ["k5", 1500]]);
		assert.deepEqual(tail.keyframeIds, ["k3", "k4", "k5"]);
	});

	test("head and tail trims retain authored keys and preserve the boundary interpolation", () => {
		const headP = project([clip("base", 1000, 5000), clip("mover", 1000, 2500)], bag);
		const head = resolve(headP).keyframesByClip.base.opacity;
		assert.deepEqual(times({ opacity: head }).filter(([id]) => /^k[0-9]+$/.test(id)), [["k3", 500], ["k4", 1000], ["k5", 2000]]);
		assert.equal(head.keyframes[0].time, 0);
		assert.equal(head.keyframes[0].value, 37.5);
		for (const time of [0, 0.01, 250, 500, 1250, 2000]) {
			assertSampleClose(sampleKeyValue(head, time), sampleKeyValue(headP.keyframesByClip.base.opacity, time + 1500));
		}

		const tailP = project([clip("base", 1000, 5000), clip("mover", 2500, 5000)], bag);
		const tail = resolve(tailP).keyframesByClip.base.opacity;
		assert.deepEqual(times({ opacity: tail }).filter(([id]) => /^k[0-9]+$/.test(id)), [["k1", 500], ["k2", 1000]]);
		assert.equal(tail.keyframes.at(-1)?.time, 1500);
		assert.equal(tail.keyframes.at(-1)?.value, 37.5);
		for (const time of [0, 500, 1000, 1250, 1499.99, 1500]) {
			assertSampleClose(sampleKeyValue(tail, time), sampleKeyValue(tailP.keyframesByClip.base.opacity, time));
		}
	});

	test("malformed authored track rejects the gesture without partial state", () => {
		const p = project(
			[clip("base", 1000, 5000), clip("mover", 2000, 3000)],
			{ opacity: { property: "opacity", keyframes: "bad" } },
		);
		const before = structuredClone(p);
		assert.throws(() => planOverwriteCommands(p, ["mover"]), /Unsupported or malformed animated curve; overwrite rejected/);
		assert.deepEqual(p, before);
	});

	test("interactive split explains an unsupported color curve before dispatch", () => {
		const p = project([clip("base", 1000, 5000)], {
			tint: { property: "tint", valueTypeName: "color", defaultValue: 0, keyframes: [
				{ id: "a", time: 0, value: "#000000", interpolation: "linear" },
				{ id: "b", time: 4000, value: "#ffffff", interpolation: "linear" },
			] },
		});
		const before = structuredClone(p);
		assert.match(splitAnimationRejection(p, "base", 3000) ?? "", /base.*tint.*Adjust or remove/);
		assert.equal(splitAnimationRejection(p, "base", 1000), null);
		assert.deepEqual(p, before);
	});
});
