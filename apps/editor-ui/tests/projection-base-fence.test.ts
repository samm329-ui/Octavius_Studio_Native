import assert from "node:assert/strict";
import { test } from "node:test";
import { matchesProjectionBase } from "../src/features/editor/bridge/native-projection-commit";

test("a gesture requires its original native revision", () => {
  const fence = { epoch: "project-a", revision: 12 };
  assert.equal(matchesProjectionBase(12, fence), true);
  assert.equal(matchesProjectionBase(11, fence), false);
  assert.equal(matchesProjectionBase(null, fence), false);
  assert.equal(matchesProjectionBase(12, null), false);
});
