import { withNativeTestStore } from "./native-store-probe-fixture";
/**
 * transition-placement-contract.test.ts
 *
 * The transition PLACEMENT decides the interval the transition occupies:
 *
 *   IN      → [clip.display.from, clip.display.from + duration)   (head)
 *   OUT     → [clip.display.to − duration, clip.display.to)       (tail)
 *   BETWEEN → straddles the cut between the two clips
 *
 * Two defects this pins:
 *
 *   * the panel collapsed EVERY single-edge transition to OUT, so an IN was
 *     unreachable and the stored placement never recorded what the user
 *     asked for;
 *   * the panel's "Start" option produced a transition in the TAIL of the
 *     PREVIOUS clip, which matched neither the control's own label
 *     ("Fade-in at start of selected clip") nor the interval an IN
 *     placement is defined to occupy.
 *
 * The engine, the model and the native evaluator all support IN:
 *   `engine-core.ts::transitionIntervalMs`,
 *   `octavius-core/src/model.rs::transition_interval_ms`,
 *   `ner-evaluation/src/transition_eval.rs` (the IN/OUT edge branch).
 */

import { test, describe } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";

import {
	EngineStoreClass,
	createEmptyProject,
	transitionIntervalMs,
	type Clip,
	type Track,
	type Project,
} from "../src/features/editor/engine/engine-core";
import { addClip, applyTransition } from "../src/features/editor/engine/commands";

function makeTrack(id: string, order: number): Track {
	return {
		id,
		type: "video",
		group: "video",
		name: `V${order + 1}`,
		order,
		locked: false,
		muted: false,
		hidden: false,
		clipIds: [],
	} as unknown as Track;
}

function makeClip(
	over: Partial<Clip> & { id: string; trackId: string; display: { from: number; to: number } },
): Clip {
	return {
		type: "video",
		name: over.id,
		trim: { from: 0, to: over.display.to - over.display.from },
		transform: {
			x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
			flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
		},
		details: {},
		appliedEffects: [],
		effectIds: [],
		keyframeIds: [],
		sourceDuration: 60,
		...over,
	} as unknown as Clip;
}

function projectWith(tracks: Track[], clips: Clip[]): Project {
	const base = createEmptyProject();
	const proj: Project = {
		...base,
		tracks: {},
		clips: {},
		sequences: { ...base.sequences },
		timelineMarkers: [],
		keyframesByClip: {},
	};
	const seq = proj.sequences[proj.rootSequenceId];
	seq.trackIds = tracks.map((t) => t.id);
	seq.fps = 30;
	seq.duration = 120_000;
	for (const t of tracks) proj.tracks[t.id] = { ...t, clipIds: [] };
	for (const c of clips) {
		proj.clips[c.id] = c;
		const t = proj.tracks[c.trackId];
		if (t) t.clipIds.push(c.id);
	}
	return proj;
}

/** One video track with a single clip running 0..10 000 ms. */
function setup() {
	const track = makeTrack("v1", 0);
	const clip = makeClip({ id: "c1", trackId: "v1", display: { from: 0, to: 10_000 } });
	const store = new EngineStoreClass(projectWith([track], [clip]));
	return { store, clip: clip as Clip };
}

describe("the transition placement decides the interval", () => {
	test("IN occupies the HEAD of the clip", () => {
		const { clip } = setup();
		const interval = transitionIntervalMs("IN", "center", 1000, clip, null);
		assert.deepEqual(interval, { start: 0, end: 1000 });
	});

	test("OUT occupies the TAIL of the clip", () => {
		const { clip } = setup();
		const interval = transitionIntervalMs("OUT", "center", 1000, clip, null);
		assert.deepEqual(interval, { start: 9000, end: 10_000 });
	});

	test("BETWEEN straddles the cut", () => {
		const { clip } = setup();
		const interval = transitionIntervalMs("BETWEEN", "center", 1000, clip, null);
		assert.deepEqual(interval, { start: 9500, end: 10_500 });
	});
});

describe("the native reducer stores an explicit IN placement", () => {
  const requiresNative = { skip: !process.env.OCTAVIUS_STORE_PROBE };
  async function withClip(run: (store: Parameters<Parameters<typeof withNativeTestStore>[0]>[0]) => Promise<void>) {
    await withNativeTestStore(async (store) => {
      const track = Object.values((await store.project()).tracks).find((t) => t.type === "video");
      assert.ok(track);
      await store.dispatch(addClip(makeClip({ id: "c1", trackId: track.id, display: { from: 0, to: 10_000 } }), track.id));
      await run(store);
    });
  }
  test("an IN transition is stored with placement IN", requiresNative, async () => {
    await withClip(async (store) => {
      await store.dispatch(applyTransition("c1", null, "ocx-cross-dissolve", 1000, {}, { placement: "IN" }));
      const stored = Object.values((await store.project()).transitions);
      assert.equal(stored.length, 1);
      assert.equal(stored[0].placement, "IN");
      assert.equal(stored[0].incomingClipId, null);
    });
  });
  test("an IN and an OUT on the same clip do not collide", requiresNative, async () => {
    await withClip(async (store) => {
      await store.dispatch(applyTransition("c1", null, "ocx-cross-dissolve", 1000, {}, { placement: "IN" }));
      await store.dispatch(applyTransition("c1", null, "ocx-cross-dissolve", 1000, {}, { placement: "OUT" }));
      const stored = Object.values((await store.project()).transitions);
      assert.equal(stored.length, 2);
      assert.deepEqual(stored.map((t) => t.placement).sort(), ["IN", "OUT"]);
    });
  });
});

describe("the panel offers IN and does not rewrite it to OUT", () => {
	const source = readFileSync(
		join(process.cwd(), "src/features/editor/panels/transition-panel.tsx"),
		"utf8",
	);

	test("the effective placement distinguishes IN from OUT", () => {
		assert.match(
			source,
			/place === "start"\s*\?\s*"IN"/,
			'the panel must map the "Start" control to the IN placement',
		);
		assert.match(
			source,
			/incomingClipId\s*\?\s*"BETWEEN"/,
			"a junction transition is BETWEEN",
		);
	});

	test("the panel does not collapse every single-edge transition to OUT", () => {
		assert.doesNotMatch(
			source,
			/incomingClipId\s*\?\s*"BETWEEN"\s*:\s*"OUT"\s*;/,
			"the retired line collapsed every single-edge transition to OUT, making IN unreachable",
		);
	});
});
