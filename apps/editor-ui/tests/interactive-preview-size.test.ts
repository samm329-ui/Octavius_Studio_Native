import assert from "node:assert/strict";
import test from "node:test";
import { interactivePreviewSize } from "../src/features/editor/scene/interactive-preview-size";

test("interactive preview fits the readback budget without enlarging normal inputs", () => {
  assert.deepEqual(interactivePreviewSize(1920, 1080), [960, 540]);
  assert.deepEqual(interactivePreviewSize(1080, 1920), [304, 540]);
  assert.deepEqual(interactivePreviewSize(640, 360), [640, 360]);
  assert.deepEqual(interactivePreviewSize(NaN, 0), [16, 16]);
});
