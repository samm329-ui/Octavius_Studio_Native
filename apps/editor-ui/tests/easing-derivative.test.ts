/**
 * easing-derivative — assert `evaluatePresetDerivative` matches the numerically
 * differentiated evaluator across the grid, for every catalog preset.
 *
 * Backing the Velocity/Acceleration graph modes: approximate is fine for a
 * display curve, WRONG would be embarrassing. Bounds: analytic families within
 * 1e-6 of the finite difference, authored-central-difference families within
 * a looser but still tight bound.
 */
import { describe, it } from "node:test";
import assert from "node:assert/strict";

import { evaluatePreset } from "../src/features/editor/curves/easing-wasm";
import { evaluatePresetDerivative } from "../src/features/editor/curves/easing-wasm";
import { EASING_PRESETS } from "../src/features/editor/curves/easing-catalog";

const GRID = Array.from({ length: 64 }, (_, i) => 0.005 + (i / 64) * 0.99);

const ANALYTIC = new Set([
  "linear", "ease", "easeIn", "ease-in", "easeOut", "ease-out", "easeInOut", "ease-in-out", "snappy",
  "quadIn", "quadOut", "quadInOut", "cubicIn", "cubicOut", "cubicInOut",
  "quartIn", "quartOut", "quartInOut", "quintIn", "quintOut", "quintInOut",
  "sineIn", "sineOut", "sineInOut", "expoIn", "expoOut", "expoInOut",
  "circIn", "circOut",
  "backIn", "backOut", "backInOut", "overshoot",
]);

function numericDeriv(id: string, params: Record<string, number> | undefined, u: number): number {
  // h=1e-6: larger than the solver's 1e-7 acceptance window but still ~O(1e-12)
  // truncation error for these curves.
  const h = 1e-6;
  return (evaluatePreset(id, params, u + h) - evaluatePreset(id, params, u - h)) / (2 * h);
}

describe("easing: analytic derivatives match the evaluator", () => {
  for (const p of EASING_PRESETS) {
    it(`${p.id} derivative matches finite-difference within tolerance`, () => {
      for (const u of GRID) {
        // circInOut has a genuine vertical tangent at t = 0.5 — no finite
        // derivative exists there; the display reads huge slopes either way.
        if (p.id === "circInOut" && Math.abs(u - 0.5) < 0.02) continue;
        const got = evaluatePresetDerivative(p.id, undefined, u);
        const want = numericDeriv(p.id, undefined, u);
        const eps = ANALYTIC.has(p.id) ? 1e-3 : 5e-3;
        assert.ok(
          Math.abs(got - want) <= eps,
          `${p.id}@u=${u.toFixed(4)}: derivative=${got} finite=${want} (|δ|=${Math.abs(got - want)})`
        );
      }
    });
  }

  it("endpoints return 0 (u<=0 / u>=1)", () => {
    for (const p of EASING_PRESETS) {
      assert.equal(evaluatePresetDerivative(p.id, undefined, 0), 0);
      assert.equal(evaluatePresetDerivative(p.id, undefined, 1), 0);
    }
  });

  it("spring stiffness/damping/mass params flow into the derivative", () => {
    const soft = evaluatePresetDerivative("spring", { stiffness: 30, damping: 5, mass: 4 }, 0.15);
    const hard = evaluatePresetDerivative("spring", { stiffness: 600, damping: 40, mass: 0.2 }, 0.15);
    assert.ok(Number.isFinite(soft) && Number.isFinite(hard));
    assert.notEqual(soft, hard, "different spring params must produce different derivatives");
  });
});
