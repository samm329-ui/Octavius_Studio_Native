import test from "node:test";
import assert from "node:assert/strict";
import { splitKeyframeTracks } from "../src/features/editor/engine/engine-core/split-keyframes";
import { computeSourceTimeAtFrame, sampleKeyframeTrack, type KeyframeTrack } from "../src/features/editor/engine/keyframe-engine";

test("split cubic keyframes retain the sampled curve on both sides", () => {
  for (const interpolation of ["bezier", "ease-in", "ease-out", "ease-in-out"] as const) {
    const track: KeyframeTrack = {
      property: "opacity", defaultValue: 0,
      keyframes: [
        { id: "a", time: 0, value: 0.1, interpolation, outHandle: [0.18, 0.1] },
        { id: "b", time: 1000, value: 0.9, interpolation: "linear", inHandle: [0.71, 0.9] },
      ],
    };
    for (const cut of [125, 500, 875]) {
      const result = splitKeyframeTracks({ opacity: track }, cut, 1000);
      assert.ok(result);
      for (let t = 0; t <= 1000; t += 10) {
        const actual = t <= cut
          ? sampleKeyframeTrack(result.left.opacity, t)
          : sampleKeyframeTrack(result.right.opacity, t - cut);
        assert.ok(Math.abs(actual - sampleKeyframeTrack(track, t)) < 0.000002,
          `${interpolation} cut ${cut} at ${t}`);
      }
    }
  }
});

test("split cubic speed retains integrated source time", () => {
  for (const interpolation of ["bezier", "ease-in-out", "preset"] as const) {
    const track: KeyframeTrack = {
      property: "timeRemap", defaultValue: 100,
      keyframes: [
        { id: "a", time: 0, value: 25, interpolation, outHandle: [0.18, 0.1], presetRef: { id: "ease" } },
        { id: "b", time: 1000, value: 175, interpolation: "linear", inHandle: [0.71, 0.9] },
      ],
    };
    for (const cut of [125, 500, 875]) {
      const result = splitKeyframeTracks({ timeRemap: track }, cut, 1000);
      assert.ok(result && result.sourceDelta !== undefined);
      for (let t = 0; t <= 1000; t += 10) {
        const actual = t <= cut ? computeSourceTimeAtFrame(result.left.timeRemap, t)
          : result.sourceDelta + computeSourceTimeAtFrame(result.right.timeRemap, t-cut);
        assert.ok(Math.abs(actual-computeSourceTimeAtFrame(track, t)) < 0.00001,
          `${interpolation} cut ${cut} at ${t}`);
      }
    }
  }
});
