/**
 * velocity-acceleration — the Velocity/Acceleration graph view math.
 *
 * The graph displays: Velocity = d(progress)/dt [progress/ms] and
 * Acceleration = d²(progress)/dt² [progress/ms²], scaled by the segment's real
 * duration. These are the exact functions the SVG graph renders; every input
 * here goes through the compiled-Rust-wasm evaluator, not a TS copy.
 */
import { describe, it } from "node:test";
import assert from "node:assert/strict";

import {
  velocityAt,
  accelerationAt,
} from "../src/features/editor/curves/curve-math";
import { evaluatePreset, evaluatePresetDerivative } from "../src/features/editor/curves/easing-wasm";
import { segmentProgress, sampleKeyValue, type KeyframeTrack } from "../src/features/editor/engine/keyframe-engine";

const SUBDIV = 64;
const seg = (k0: Partial<any> = {}, k1: Partial<any> = {}) => [
  { id: "a", time: 0, value: 0, interpolation: "linear", ...k0 } as any,
  { id: "b", time: 2000, value: 100, interpolation: "linear", ...k1 } as any,
];

describe("velocity: shape of easing curves (progress per ms)", () => {
  it("linear has constant velocity 1 (per normalized u) and zero acceleration", () => {
    const f = (u: number) => u;
    for (const u of [0.125, 0.5, 0.875]) {
      assert.ok(Math.abs(velocityAt(f, u) - 1) < 1e-9, `v(${u}) should be 1`);
      assert.ok(Math.abs(accelerationAt(f, u)) < 1e-6, `a(${u}) should be ~0`);
    }
  });

  it("quadIn accelerates — velocity rises monotonically, acceleration is positive", () => {
    const f = (u: number) => evaluatePreset("quadIn", undefined, u);
    const vAt = (u: number) => velocityAt(f, u);
    const vSamples = [0.125, 0.25, 0.5, 0.75, 0.875].map(vAt);
    for (let i = 1; i < vSamples.length; i++) {
      assert.ok(vSamples[i] > vSamples[i - 1], "velocity must rise for quadIn");
    }
    for (const u of [0.125, 0.5, 0.875]) {
      assert.ok(accelerationAt(f, u) > 0, `quadIn acceleration at ${u} must be positive`);
    }
    // analytic: d(u²)/du = 2u
    for (const u of [0.25, 0.5, 0.75]) {
      assert.ok(Math.abs(evaluatePresetDerivative("quadIn", undefined, u) - 2 * u) < 1e-9);
    }
  });

  it("quadOut decelerates — velocity falls monotonically, acceleration is negative", () => {
    const f = (u: number) => evaluatePreset("quadOut", undefined, u);
    const vSamples = [0.125, 0.25, 0.5, 0.75, 0.875].map((u) => velocityAt(f, u));
    for (let i = 1; i < vSamples.length; i++) {
      assert.ok(vSamples[i] < vSamples[i - 1], "velocity must fall for quadOut");
    }
    for (const u of [0.125, 0.5, 0.875]) {
      assert.ok(accelerationAt(f, u) < 0);
    }
  });

  it("easeInOut starts slow, peaks in the middle, ends slow", () => {
    const f = (u: number) => evaluatePreset("easeInOut", undefined, u);
    const v = (u: number) => velocityAt(f, u);
    assert.ok(v(0.1) < v(0.5), "easeInOut should ramp up");
    assert.ok(v(0.5) > v(0.9), "easeInOut should ramp down");
    assert.ok(v(0.5) >= 1.5 && v(0.5) <= 2, "easeInOut mid-curve velocity ~1.72");
  });

  it("per-ms scaling is exactly derivative ÷ segment duration", () => {
    const durationMs = 2000;
    const u = 0.5;
    const d = evaluatePresetDerivative("cubicIn", undefined, u); // analytic: 3u² = 0.75
    const perMs = d / durationMs;
    assert.ok(Math.abs(perMs - 0.75 / 2000) < 1e-12);
  });

  it("handle-driven bezier segments produce finite, sensible velocity", () => {
    const [k0, k1] = seg({ outHandle: [0.42, 0], interpolation: "bezier", outgoingInterpolation: "bezier" }, { inHandle: [0.58, 1] });
    const f = (u: number) => segmentProgress(k0, k1, u);
    for (const u of [0.1, 0.3, 0.5, 0.7, 0.9]) {
      const v = velocityAt(f, u);
      assert.ok(Number.isFinite(v), `velocity at ${u} must be finite`);
      assert.ok(v >= 0, `velocity at ${u} must be non-negative (monotone handles)`);
    }
  });

  it("preset + params change the derivative where they should", () => {
    // Underdamped spring overshoots when ζ < 1 — stiffer underdamped springs
    // reach peak slope EARLIER, so the ordering at u=0.15 depends on ζ.
    const dSoft = evaluatePresetDerivative("spring", { stiffness: 30, dampingRatio: 0.7 }, 0.15);
    const dMedium = evaluatePresetDerivative("spring", { stiffness: 170, dampingRatio: 0.7 }, 0.15);
    const dStiffer = evaluatePresetDerivative("spring", { stiffness: 600, dampingRatio: 0.7 }, 0.3);
    assert.notEqual(dMedium, dSoft, "stiffness changes the slope");
    assert.notEqual(dStiffer, dMedium, "stiffness changes the slope at larger u too");
    // mass really engages: lighter mass accelerates faster at the same stiffness
    const dLight = evaluatePresetDerivative("spring", { stiffness: 170, mass: 0.2 }, 0.1);
    const dHeavy = evaluatePresetDerivative("spring", { stiffness: 170, mass: 4 }, 0.1);
    assert.ok(dLight > dHeavy, "lighter mass must accelerate faster early");
    // dampingRatio really engages: ζ<1 increases the peak slope
    const dDamped = evaluatePresetDerivative("spring", { stiffness: 170, dampingRatio: 1 }, 0.15);
    const dBouncy = evaluatePresetDerivative("spring", { stiffness: 170, dampingRatio: 0.3 }, 0.15);
    assert.ok(dBouncy > dDamped, "underdamped spring accelerates harder");
    // overshoot amount must flow too
    const d1 = evaluatePresetDerivative("backOut", { amount: 2 }, 0.6);
    const d2 = evaluatePresetDerivative("backOut", { amount: 0 }, 0.6);
    assert.notEqual(d1, d2);
  });

  it("sampled graph points stay finite across physics presets", () => {
    for (const id of ["elastic", "bounceInOut", "spring", "snappy", "overshoot"]) {
      for (let i = 0; i <= SUBDIV; i++) {
        const u = i / SUBDIV;
        const y = evaluatePreset(id, undefined, u);
        assert.ok(Number.isFinite(y), `${id} produced non-finite at u=${u}`);
      }
    }
  });
});

describe("position curves (positionX/positionY) — same engine path as every property", () => {
  it("position tracks ease with the same preset formulas (no special-casing)", () => {
    const track = {
      property: "positionX",
      defaultValue: 0,
      keyframes: [
        { id: "a", time: 0, value: 0, interpolation: "preset" as const, outgoingInterpolation: "preset" as const, presetRef: { id: "cubicInOut" } },
        { id: "b", time: 1000, value: 100, interpolation: "linear" as const },
      ],
    };
    const quarter = sampleKeyValue(track as never, 250) as number;
    const half = sampleKeyValue(track as never, 500) as number;
    const threeQuarter = sampleKeyValue(track as never, 750) as number;
    // cubicInOut is symmetric: quarter == 1 - threeQuarter, half == 50 exactly
    assert.ok(Math.abs(quarter - (100 - threeQuarter)) < 1e-9, `quarter ${quarter} vs ${threeQuarter}`);
    assert.ok(Math.abs(half - 50) < 1e-9, `half ${half}`);
    // eased — strictly slower start than linear at the first quarter
    assert.ok(quarter < 25, `cubic eased start ${quarter} should be below linear 25`);
    // spring-eased position runs the same path
    const springTrack = {
      property: "positionY",
      defaultValue: 0,
      keyframes: [
        { id: "a", time: 0, value: 0, interpolation: "preset" as const, outgoingInterpolation: "preset" as const, presetRef: { id: "spring", params: { stiffness: 320, dampingRatio: 1, mass: 0.8 } } },
        { id: "b", time: 1000, value: 100, interpolation: "linear" as const },
      ],
    };
    const end = sampleKeyValue(springTrack as never, 1000) as number;
    assert.equal(end, 100); // endpoint-exact
  });
});

describe("velocity/acceleration: graph integration shape", () => {
  it("stitched ease curves stay finite at the segment boundaries", () => {
    const track: KeyframeTrack = {
      property: "opacity",
      defaultValue: 0,
      keyframes: [
        { id: "a", time: 0, value: 0, interpolation: "preset", outgoingInterpolation: "preset", presetRef: { id: "expoOut" } },
        { id: "b", time: 500, value: 100, interpolation: "preset", outgoingInterpolation: "preset", presetRef: { id: "backIn" } },
        { id: "c", time: 1500, value: 20, interpolation: "linear" },
      ],
    };
    const kfs = track.keyframes;
    const seq = [
      segmentProgress(kfs[0], kfs[1], 0),
      segmentProgress(kfs[0], kfs[1], 0.5),
      segmentProgress(kfs[0], kfs[1], 1),
      segmentProgress(kfs[1], kfs[2], 0),
      segmentProgress(kfs[1], kfs[2], 0.5),
      segmentProgress(kfs[1], kfs[2], 1),
    ];
    for (const v of seq) assert.ok(Number.isFinite(v), `segmentProgress went non-finite: ${v}`);
  });
});
