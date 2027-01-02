/**
 * tests/transition-id-parity.test.ts
 *
 * THE TRANSITION ID MUST BE THE SAME IN BOTH STORES.
 *
 * THE REGRESSION
 * -------------
 * The TS reducer minted the transition id (`nanoid()`) and the Rust reducer
 * minted its own (`uuid::Uuid::new_v4()`) for the SAME logical transition.
 * Two ids, one transition.
 *
 * The consequence was not a cosmetic mismatch. A REMOVE_TRANSITION carries
 * the TS id, so the Rust reducer's `project.transitions.remove(&id)` found
 * nothing and returned false - "native declined REMOVE_TRANSITION". The
 * transition then SURVIVED in the native project, the native preview kept
 * rendering it, and the facade's decline reconcile re-hydrated the TS store
 * from Rust truth - so the deleted transition REAPPEARED in the UI.
 *
 * The fix puts the id on the wire: the command boundary mints it once and
 * both reducers adopt it.
 *
 * RUN: node --import tsx --test tests/transition-id-parity.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { withNativeTestStore } from "./native-store-probe-fixture";
import {
	addClip,
	applyTransition,
	removeTransition,
} from "../src/features/editor/engine/commands";

const makeVideoClip = (id: string, trackId: string, from: number, to: number) => ({
	id,
	type: "video" as const,
	trackId,
	name: "Clip",
	display: { from, to },
	trim: { from: 0, to: to - from },
	transform: {
		x: 0,
		y: 0,
		scaleX: 1,
		scaleY: 1,
		rotate: 0,
		opacity: 1,
		flipX: false,
		flipY: false,
		anchorX: 0.5,
		anchorY: 0.5,
	},
	details: {},
	appliedEffects: [],
	effectIds: [],
	keyframeIds: [],
});

const requiresNative = { skip: !process.env.OCTAVIUS_STORE_PROBE };

async function withTwoClips(
  run: (store: Parameters<Parameters<typeof withNativeTestStore>[0]>[0], outgoingId: string, incomingId: string) => Promise<void>,
) {
  await withNativeTestStore(async (store) => {
    const track = Object.values((await store.project()).tracks).find((t) => t.type === "video");
    assert.ok(track);
    await store.dispatch(addClip(makeVideoClip("out", track.id, 0, 2000), track.id));
    await store.dispatch(addClip(makeVideoClip("in", track.id, 2000, 4000), track.id));
    await run(store, "out", "in");
  });
}

test("the APPLY_TRANSITION command carries a transition id on the wire", () => {
  const command = applyTransition("out", "in", "ocx-cross-dissolve", 500);
  assert.equal(command.type, "APPLY_TRANSITION");
  const id = command.type === "APPLY_TRANSITION" ? command.payload.transitionId : undefined;
  assert.equal(typeof id, "string");
  assert.ok(id && id.length > 0);
});

test("the native reducer adopts the id from the command", requiresNative, async () => {
  await withTwoClips(async (store, outgoingId, incomingId) => {
    const command = applyTransition(outgoingId, incomingId, "ocx-cross-dissolve", 500);
    const id = command.type === "APPLY_TRANSITION" ? command.payload.transitionId : "";
    assert.ok(id);
    await store.dispatch(command);
    const stored = (await store.project()).transitions[id];
    assert.ok(stored, "native must store the wire id");
    assert.equal(stored.id, id);
  });
});

test("two transitions never share an id", () => {
  const first = applyTransition("out", "in", "ocx-cross-dissolve", 500);
  const second = applyTransition("out", "in", "ocx-cross-dissolve", 500);
  assert.notEqual(
    first.type === "APPLY_TRANSITION" ? first.payload.transitionId : "1",
    second.type === "APPLY_TRANSITION" ? second.payload.transitionId : "2",
  );
});

test("an explicit id is honoured", requiresNative, async () => {
  await withTwoClips(async (store, outgoingId, incomingId) => {
    const id = "explicit-transition-id";
    await store.dispatch(applyTransition(outgoingId, incomingId, "ocx-cross-dissolve", 500, {}, { transitionId: id }));
    assert.ok((await store.project()).transitions[id]);
  });
});

test("a transition can be removed by the id that was applied", requiresNative, async () => {
  await withTwoClips(async (store, outgoingId, incomingId) => {
    const command = applyTransition(outgoingId, incomingId, "ocx-cross-dissolve", 500);
    const id = command.type === "APPLY_TRANSITION" ? command.payload.transitionId : "";
    assert.ok(id);
    await store.dispatch(command);
    assert.ok((await store.project()).transitions[id]);
    await store.dispatch(removeTransition(id));
    assert.equal((await store.project()).transitions[id], undefined);
  });
});
