import assert from "node:assert/strict";
import { test } from "node:test";
import { NATIVE_DRAG_SEEK_INTERVAL_MS, shouldIssueTimelineSeek } from "../src/features/editor/timeline/use-timeline-seek-throttle";

test("native drag issues the first seek and limits intermediate seeks", () => {
  assert.equal(shouldIssueTimelineSeek(null, 0, true), true);
  assert.equal(shouldIssueTimelineSeek(100, 100 + NATIVE_DRAG_SEEK_INTERVAL_MS - 1, true), false);
  assert.equal(shouldIssueTimelineSeek(100, 100 + NATIVE_DRAG_SEEK_INTERVAL_MS, true), true);
});

test("browser drag retains its animation-frame cadence", () => {
  assert.equal(shouldIssueTimelineSeek(100, 101, false), true);
});
