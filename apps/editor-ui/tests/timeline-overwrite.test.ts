/**
 * timeline-overwrite.test.ts
 *
 * A clip drag no longer collides with a wall mid-flight (that clamp pinned the
 * clip to its origin on a full track, which is exactly the "drag does nothing"
 * defect). The drop resolves the overlap instead. These tests pin the policy:
 * head/tail trims, full cover, inside split, linked-companion parity, and the
 * no-overlap no-op.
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
import { moveClip } from "../src/features/editor/engine/commands";

function makeTrack(id: string, group: "video" | "audio", order: number): Track {
	return {
		id,
		type: group,
		group,
		name: `${group === "video" ? "V" : "A"}${order + 1}`,
		order,
		locked: false,
		muted: false,
		hidden: false,
		clipIds: [],
	} as unknown as Track;
}

function makeClip(params: {
	id: string;
	trackId: string;
	from: number;
	to: number;
	trimFrom?: number;
	linkGroupId?: string;
}): Clip {
	const duration = params.to - params.from;
	return {
		id: params.id,
		trackId: params.trackId,
		type: "video",
		name: params.id,
		display: { from: params.from, to: params.to },
		trim: { from: params.trimFrom ?? 0, to: (params.trimFrom ?? 0) + duration },
		transform: {
			x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
			flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
		},
		details: {},
		appliedEffects: [],
		effectIds: [],
		label: undefined,
		linkGroupId: params.linkGroupId,
	} as unknown as Clip;
}

function makeProject(clips: Clip[], tracks: Track[]): Project {
	const base = createEmptyProject();
	const trackMap: Record<string, Track> = {};
	for (const track of tracks) trackMap[track.id] = { ...track, clipIds: clips.filter((c) => c.trackId === track.id).map((c) => c.id) };
	const clipMap: Record<string, Clip> = {};
	for (const clip of clips) clipMap[clip.id] = clip;
	return { ...base, tracks: trackMap, clips: clipMap };
}

function apply(project: Project, commands: ReturnType<typeof planOverwriteCommands>): Project {
	const store = new EngineStoreClass(project);
	for (const command of commands) store.dispatch(command);
	return store.getState();
}

const V1 = makeTrack("v1", "video", 0);
const A1 = makeTrack("a1", "audio", 1);

describe("planOverwriteCommands", () => {
	test("preserves ordered source windows for reversed, double-speed clips", () => {
		const neighbor = makeClip({ id: "n", trackId: V1.id, from: 0, to: 1000, trimFrom: 100 });
		neighbor.trim = { from: 100, to: 2100 };
		neighbor.details = { reverse: true, timeRemap: 200, playbackRate: 1 };
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 200, to: 400 });
		const project = makeProject([neighbor, moving], [V1]);
		const next = apply(project, planOverwriteCommands(project, ["moving"]));
		assert.deepEqual(next.clips.n.trim, { from: 1700, to: 2100 });
		const tail = Object.values(next.clips).find((clip) => clip.id !== "moving" && clip.display.from === 400);
		assert.deepEqual(tail?.trim, { from: 100, to: 1300 });
	});

	test("rejects partial overwrite of an animated speed curve", () => {
		const neighbor = makeClip({ id: "n", trackId: V1.id, from: 0, to: 1000 });
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 200, to: 400 });
		const project = makeProject([neighbor, moving], [V1]);
		project.keyframesByClip = { n: { timeRemap: { keyframes: [{ time: 0, value: 100 }, { time: 1000, value: 200 }] } } } as unknown as Project["keyframesByClip"];
		assert.throws(() => planOverwriteCommands(project, ["moving"]), /animated speed/);
	});
	test("no overlap produces no commands", () => {
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 0, to: 1000 });
		const neighbor = makeClip({ id: "n", trackId: V1.id, from: 2000, to: 3000 });
		const commands = planOverwriteCommands(makeProject([moving, neighbor], [V1]), ["moving"]);
		assert.deepEqual(commands, []);
	});

	test("overlapping the neighbour's head shortens its start (display + trim)", () => {
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 900, to: 2000 });
		const neighbor = makeClip({ id: "n", trackId: V1.id, from: 1000, to: 3000, trimFrom: 500 });
		const next = apply(makeProject([moving, neighbor], [V1]), planOverwriteCommands(makeProject([moving, neighbor], [V1]), ["moving"]));
		assert.equal(next.clips.n.display.from, 2000);
		assert.equal(next.clips.n.display.to, 3000);
		assert.equal(next.clips.n.trim.from, 1500);
		assert.equal(next.clips.n.trim.to, 2500);
	});

	test("overlapping the neighbour's tail shortens its end", () => {
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 1500, to: 4000 });
		const neighbor = makeClip({ id: "n", trackId: V1.id, from: 0, to: 2000 });
		const next = apply(makeProject([moving, neighbor], [V1]), planOverwriteCommands(makeProject([moving, neighbor], [V1]), ["moving"]));
		assert.equal(next.clips.n.display.from, 0);
		assert.equal(next.clips.n.display.to, 1500);
		assert.equal(next.clips.n.trim.to, 1500);
	});

	test("a fully covered neighbour is deleted", () => {
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 0, to: 5000 });
		const neighbor = makeClip({ id: "n", trackId: V1.id, from: 1000, to: 2000 });
		const next = apply(makeProject([moving, neighbor], [V1]), planOverwriteCommands(makeProject([moving, neighbor], [V1]), ["moving"]));
		assert.equal(next.clips.n, undefined);
		assert.ok(next.clips.moving);
	});

	test("dropping inside a longer neighbour splits it into head and tail", () => {
		const neighbor = makeClip({ id: "n", trackId: V1.id, from: 0, to: 4000, trimFrom: 100 });
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 1000, to: 2000 });
		const next = apply(makeProject([neighbor, moving], [V1]), planOverwriteCommands(makeProject([neighbor, moving], [V1]), ["moving"]));

		const pieces = Object.values(next.clips).filter((c) => c.trackId === V1.id && c.id !== "moving");
		assert.equal(pieces.length, 2);
		const head = pieces.find((c) => c.display.from === 0);
		const tail = pieces.find((c) => c.display.from === 2000);
		assert.ok(head && tail);
		assert.equal(head.display.to, 1000);
		assert.equal(head.trim.from, 100);
		assert.equal(head.trim.to, 1100);
		assert.equal(tail.display.to, 4000);
		assert.equal(tail.trim.from, 2100);
		assert.equal(tail.trim.to, 4100);
		assert.equal(tail.linkGroupId, undefined, "carved tail must not claim the neighbour's companions");
	});

	test("linked audio companions are trimmed in tandem", () => {
		const group = "link-1";
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 900, to: 2000 });
		const videoNeighbor = makeClip({ id: "vn", trackId: V1.id, from: 1000, to: 3000, linkGroupId: group });
		const audioNeighbor = makeClip({ id: "an", trackId: A1.id, from: 1000, to: 3000, trimFrom: 20, linkGroupId: group });
		const project = makeProject([moving, videoNeighbor, audioNeighbor], [V1, A1]);
		const next = apply(project, planOverwriteCommands(project, ["moving"]));
		assert.equal(next.clips.vn.display.from, 2000);
		assert.equal(next.clips.an.display.from, 2000);
		assert.equal(next.clips.an.trim.from, 1020);
	});

	test("moved link-group members are never treated as neighbours", () => {
		const group = "link-2";
		const moving = makeClip({ id: "moving", trackId: V1.id, from: 1000, to: 2000, linkGroupId: group });
		const companion = makeClip({ id: "audio", trackId: V1.id, from: 1000, to: 2000, linkGroupId: group });
		const commands = planOverwriteCommands(makeProject([moving, companion], [V1]), ["moving", "audio"]);
		assert.deepEqual(commands, []);
	});
});

// The clip-drag session hands `engineStore.dispatch` to `moveLinkedClips` as a
// bare callback (not wrapped), so dispatch must survive being detached from its
// instance. A prototype method reference lost `this` there, threw inside the
// history bookkeeping and left the audio half of a linked drag where it was.
describe("dispatch as a detached callback", () => {
	test("still mutates the store it belongs to", () => {
		const group = "link-3";
		const video = makeClip({ id: "v", trackId: V1.id, from: 0, to: 1000, linkGroupId: group });
		const audio = makeClip({ id: "a", trackId: A1.id, from: 0, to: 1000, linkGroupId: group });
		const store = new EngineStoreClass(makeProject([video, audio], [V1, A1]));

		const { dispatch } = store;
		assert.doesNotThrow(() => dispatch(moveClip("a", 4000)));
		assert.equal(store.getState().clips.a.display.from, 4000);
	});
});

test("overwrite preserves linear boundary values and outer fades", () => {
  const neighbor = makeClip({ id: "n", trackId: V1.id, from: 0, to: 1000 });
  neighbor.details = { fadeInMs: 100, fadeOutMs: 120 };
  const moving = makeClip({ id: "moving", trackId: V1.id, from: 250, to: 650 });
  const project = makeProject([neighbor, moving], [V1]);
  project.keyframesByClip = { n: { opacity: { property: "opacity", defaultValue: 0, keyframes: [
    { id: "k0", time: 0, value: 0, interpolation: "linear" },
    { id: "k1", time: 1000, value: 1, interpolation: "linear" },
  ] } } } as unknown as Project["keyframesByClip"];
  const next = apply(project, planOverwriteCommands(project, ["moving"]));
  const tail = Object.values(next.clips).find(c => c.id !== "moving" && c.id !== "n")!;
  assert.deepEqual(next.clips.n.details, { fadeInMs: 100, fadeOutMs: 0 });
  assert.deepEqual(tail.details, { fadeInMs: 0, fadeOutMs: 120 });
  assert.equal(next.keyframesByClip.n.opacity.keyframes.at(-1)?.value, 0.25);
  assert.equal(next.keyframesByClip[tail.id].opacity.keyframes[0].value, 0.65);
});

test("overwrite inside a fade is rejected before commands are returned", () => {
  const neighbor = makeClip({ id: "n", trackId: V1.id, from: 0, to: 1000 });
  neighbor.details = { fadeInMs: 300 };
  const moving = makeClip({ id: "moving", trackId: V1.id, from: 100, to: 650 });
  const project = makeProject([neighbor, moving], [V1]);
  assert.throws(() => planOverwriteCommands(project, ["moving"]), /inside a fade/);
});
