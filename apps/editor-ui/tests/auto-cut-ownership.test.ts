import test from "node:test";
import assert from "node:assert/strict";
import type { Clip, Track } from "../src/features/editor/engine/engine-core";
import { speechWindowsForClip, speechPeaksForClip } from "../src/features/editor/engine/silence-native";
import { planAutoCutSilence } from "../src/features/editor/engine/silence-apply";
import type { CutPlan } from "../src/features/editor/engine/silence-types";

const clip = {
  id: "a", assetId: "media", trackId: "t", type: "audio",
  display: { from: 5000, to: 6000 }, trim: { from: 1000, to: 3000 },
  details: { playbackRate: 2 },
} as unknown as Clip;
const windows = {
  energyDb: [-10, -20, -30, -40], windowTimeMs: [0, 1000, 2000, 3000],
  windowMs: 1000, totalDurationMs: 4000,
};
const plan = {
  regions: [{ id: "gap", startMs: 200, endMs: 400, action: "remove", excluded: false }],
} as CutPlan;
const track = { id: "t", locked: false } as Track;

test("silence analysis follows trim, speed and reverse in display-local time", () => {
  assert.deepEqual(speechWindowsForClip(windows, clip).energyDb, [-20, -30]);
  const reverse = { ...clip, details: { playbackRate: 2, reverse: true } };
  assert.deepEqual(speechWindowsForClip(windows, reverse).windowTimeMs, [0, 500]);
  assert.deepEqual(speechWindowsForClip(windows, reverse).energyDb, [-30, -20]);
  assert.deepEqual([...speechPeaksForClip(new Float32Array([1, 2, 3, 4]), 4000, reverse)], [3, 2]);
  assert.throws(() => speechWindowsForClip(windows, clip, true), /animated speed/);
});

test("auto cut uses one scoped ripple and rejects unrelated overlaps", () => {
  const state = { clips: { a: clip }, tracks: { t: track } };
  const commands = planAutoCutSilence(clip, plan, state);
  assert.deepEqual(commands, [{
    type: "RIPPLE_DELETE",
    payload: { regions: [{ from: 5200, to: 5400 }],
      scope: { mode: "selected-tracks", trackIds: ["t"] }, preserveLinkedSync: false },
  }]);
  const other = { ...clip, id: "other", display: { from: 5300, to: 5500 } };
  assert.throws(() => planAutoCutSilence(clip, plan, { ...state, clips: { a: clip, other } }), /overlaps/);
  assert.throws(() => planAutoCutSilence(clip, plan, { ...state, tracks: { t: { ...track, locked: true } } }), /locked/);
});
