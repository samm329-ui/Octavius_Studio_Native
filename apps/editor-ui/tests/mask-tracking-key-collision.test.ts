import test from "node:test";
import assert from "node:assert/strict";
import { mergeMaskTrackingKeys } from "../src/features/editor/control-item/common/merge-mask-tracking-keys";

test("manual corrections survive a near-coincident tracking key", () => {
  const manual = { time: 10, source: "manual", value: 2 };
  const tracking = { time: 10 - 0.5e-6, source: "tracking", value: 1 };
  assert.deepEqual(mergeMaskTrackingKeys([manual, tracking]), [manual]);
  assert.deepEqual(mergeMaskTrackingKeys([tracking, manual]), [manual]);
});

test("separate tracking keys remain ordered", () => {
  const a = { time: 0, source: "tracking" };
  const b = { time: 1, source: "tracking" };
  assert.deepEqual(mergeMaskTrackingKeys([b, a]), [a, b]);
});
