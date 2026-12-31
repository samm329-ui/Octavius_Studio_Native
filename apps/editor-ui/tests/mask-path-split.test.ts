import test from "node:test";
import assert from "node:assert/strict";
import { insertMaskPoint } from "../src/features/editor/player/mask-path-split";

type P = { x: number; y: number; handleIn?: P; handleOut?: P };
function cubic(a: P, b: P, t: number): P {
  const u = 1 - t, c = a.handleOut ?? a, d = b.handleIn ?? b;
  return { x: u ** 3 * a.x + 3 * u * u * t * c.x + 3 * u * t * t * d.x + t ** 3 * b.x,
    y: u ** 3 * a.y + 3 * u * u * t * c.y + 3 * u * t * t * d.y + t ** 3 * b.y };
}

test("splitting a Bezier segment preserves its curve", () => {
  const points: P[] = [{ x: 0, y: 0, handleOut: { x: 25, y: 70 } },
    { x: 100, y: 0, handleIn: { x: 75, y: 70 } }, { x: 50, y: -100 }];
  const middle = cubic(points[0], points[1], 0.5);
  const result = insertMaskPoint(points, middle, "new", 1)!;
  assert.equal(result.length, 4);
  assert.equal(result[1].id, "new");
  for (const t of [0, 0.2, 0.5, 0.8, 1]) {
    const expected = cubic(points[0], points[1], t);
    const actual = t <= 0.5 ? cubic(result[0], result[1], t * 2) : cubic(result[1], result[2], (t - 0.5) * 2);
    assert.ok(Math.hypot(expected.x - actual.x, expected.y - actual.y) < 0.01);
  }
  assert.equal(points[0].handleOut?.x, 25);
});

test("inserts on closing edge and rejects distant or existing anchors", () => {
  const points = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 }];
  const result = insertMaskPoint(points, { x: 50, y: 50 }, "new", 1)!;
  assert.equal(result[3].id, "new");
  assert.equal(insertMaskPoint(points, { x: 500, y: 500 }, "new", 1), null);
  assert.equal(insertMaskPoint(points, points[0], "new", 1), null);
});
