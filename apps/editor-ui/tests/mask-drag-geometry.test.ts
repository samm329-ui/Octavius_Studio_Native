import test from "node:test";
import assert from "node:assert/strict";
import { maskDragRectangle, translateMaskPoints } from "../src/features/editor/player/mask-drag-geometry";

test("reverse rectangle drags retain the pointer-down anchor", () => {
  const anchor = { x: 100, y: 100 };
  assert.deepEqual(maskDragRectangle(anchor, { x: 80, y: 90 }),
    { x: 80, y: 90, w: 20, h: 10 });
  assert.deepEqual(maskDragRectangle(anchor, { x: 60, y: 70 }),
    { x: 60, y: 70, w: 40, h: 30 });
});

test("rectangle drags can cross the anchor on either axis", () => {
  const anchor = { x: 100, y: 100 };
  assert.deepEqual(maskDragRectangle(anchor, { x: 130, y: 80 }),
    { x: 100, y: 80, w: 30, h: 20 });
  assert.deepEqual(maskDragRectangle(anchor, { x: 90, y: 120 }),
    { x: 90, y: 100, w: 10, h: 20 });
});

test("moving a custom mask preserves its Bezier curve and point identity", () => {
  const points = [{ id: "a", x: 10, y: 20, handleOut: { x: 30, y: 25 } },
    { id: "b", x: 50, y: 40, handleIn: { x: 42, y: 35 } }];
  assert.deepEqual(translateMaskPoints(points, -3, 7), [
    { id: "a", x: 7, y: 27, handleOut: { x: 27, y: 32 } },
    { id: "b", x: 47, y: 47, handleIn: { x: 39, y: 42 } },
  ]);
  assert.deepEqual(points[0].handleOut, { x: 30, y: 25 });
});
