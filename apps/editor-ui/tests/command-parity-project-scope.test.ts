import assert from "node:assert/strict";
import { test } from "node:test";
import { createTrack } from "../src/features/editor/engine/engine-core";
import type { Clip, Transition } from "../src/features/editor/engine/engine-core";
import {
  applyTransition,
  addClip,
  addMarker,
  addTrack,
  clearAll,
  removeTrack,
  setKeyframeTrack,
} from "../src/features/editor/engine/commands";
import { withNativeTestStore } from "./native-store-probe-fixture";
import type { KeyframeTrack } from "../src/features/editor/engine/keyframe-engine";

/**
 * F6 — whole-project command parity (TypeScript side).
 *
 * The Rust reducer treats whole-project commands as *cascading*: when a clip
 * dies, everything that referenced it dies with it.
 *
 *   CLEAR_ALL   (reduce.rs:172-188) clears clips, tracks, sequences,
 *               transitions, keyframes_by_clip, timeline_markers and markers.
 *   REMOVE_TRACK(reduce.rs:34-48)  cascades keyframes AND transitions for the
 *               doomed clips.
 *
 * The TS reducer did neither, leaving dangling references after the command.
 * These tests assert the TS side agrees with the Rust contract. They fail
 * against the pre-F6 TS behavior.
 */

const KEYFRAME_TRACK: KeyframeTrack = {
  property: "opacity",
  keyframes: [{ id: "kf1", time: 100, value: 0.5, interpolation: "linear" }],
  defaultValue: 1,
};

type NativeStore = Parameters<Parameters<typeof withNativeTestStore>[0]>[0];
function nativeTest(name: string, run: (store: NativeStore) => Promise<void>) {
  return test(name, { skip: !process.env.OCTAVIUS_STORE_PROBE }, () => withNativeTestStore(run));
}
async function seeded(store: NativeStore) {
  const track = createTrack("video");
  await store.dispatch(addTrack(track));
  const clip: Clip = {
    id: "c1",
    type: "video",
    trackId: track.id,
    name: "Clip",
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
  await store.dispatch(addClip(clip, track.id));
  await store.dispatch(setKeyframeTrack(clip.id, "opacity", KEYFRAME_TRACK));
  return { clip, track };
}

nativeTest("F6: CLEAR_ALL drops keyframe tracks so no keyframe outlives its clip", async (store) => {
  const { clip } = await seeded(store);
  assert.ok((await store.project()).keyframesByClip[clip.id]);
  await store.dispatch(clearAll());
  assert.deepEqual((await store.project()).keyframesByClip, {});
});

nativeTest("F6: CLEAR_ALL drops the live timeline marker array", async (store) => {
  await store.dispatch(addMarker({ id: "m1", timeMs: 0, label: "Mark", color: "color1", type: "sequence" }));
  assert.equal((await store.project()).timelineMarkers.length, 1);
  await store.dispatch(clearAll());
  assert.deepEqual((await store.project()).timelineMarkers, []);
});

nativeTest("F6: REMOVE_TRACK drops keyframe tracks of the clips it deletes", async (store) => {
  const { clip, track } = await seeded(store);
  await store.dispatch(removeTrack(track.id));
  const after = await store.project();
  assert.equal(after.clips[clip.id], undefined);
  assert.equal(after.keyframesByClip[clip.id], undefined);
});

nativeTest("F6: REMOVE_TRACK drops transitions whose endpoints were deleted", async (store) => {
  const { clip, track } = await seeded(store);
  await store.dispatch(applyTransition(clip.id, null, "ocx-cross-dissolve", 250, {}, { placement: "OUT", transitionId: "t1" }));
  assert.ok((await store.project()).transitions.t1);
  await store.dispatch(removeTrack(track.id));
  assert.equal((await store.project()).transitions.t1, undefined);
});
