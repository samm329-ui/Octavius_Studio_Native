import { test } from "node:test";
import assert from "node:assert/strict";
import { computeSourceTimeAtFrame, type KeyframeTrack } from "../src/features/editor/engine/keyframe-engine";

for (const [interpolation, expected] of [
  ["ease-in", 57.2490324206],
  ["ease-out", 183.2490324205],
  ["ease-in-out", 85.625],
] as const) {
  test(`partial ${interpolation} speed uses the authored segment`, () => {
    const track: KeyframeTrack = {
      property: "timeRemap", defaultValue: 100,
      keyframes: [
        { id: "a", time: 0, value: 0, interpolation },
        { id: "b", time: 1000, value: 100, interpolation: "linear" },
      ],
    };
    const actual = computeSourceTimeAtFrame(track, 500, 4096);
    assert.ok(Math.abs(actual - expected) < 0.002, `got ${actual}, expected ${expected}`);
  });
}

test("custom bezier integrates the original segment coordinates", () => {
  const track: KeyframeTrack = {
    property: "timeRemap", defaultValue: 100,
    keyframes: [
      { id: "a", time: 0, value: 0, interpolation: "bezier", outHandle: [1 / 3, 0] },
      { id: "b", time: 1000, value: 100, interpolation: "linear", inHandle: [2 / 3, 0] },
    ],
  };
  assert.ok(Math.abs(computeSourceTimeAtFrame(track, 500, 256) - 15.625) < 0.002);
  assert.ok(Math.abs(computeSourceTimeAtFrame(track, 1000, 1024) - 250) < 0.002);
});
