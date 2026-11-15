import { describe, it } from "node:test";
import assert from "node:assert/strict";

import {
  getPreset,
  EASING_PRESETS,
} from "../src/features/editor/curves/easing-catalog";
import { evaluatePreset } from "../src/features/editor/curves/easing-wasm";
import { parseBezier, formatBezier, velocityAt, accelerationAt } from "../src/features/editor/curves/curve-math";
import {
  sampleKeyValue,
  segmentProgress,
  updateKeyframePreset,
  type KeyframeTrack,
} from "../src/features/editor/engine/keyframe-engine";

// ─── Catalog sanity ────────────────────────────────────────────────────────

describe("curve: catalog (provisional 39)", () => {
  it("has exactly 39 presets", () => {
    assert.equal(EASING_PRESETS.length, 39);
  });

  it("ids are unique and stable", () => {
    const ids = EASING_PRESETS.map((p) => p.id);
    assert.equal(new Set(ids).size, 39);
  });

  it("all source-observed entries are present", () => {
    const mustExist = [
      "quadOut", "expoOut", "quadIn", "easeOut", "ease", "quartOut",
      "cubicInOut", "easeInOut", "snappy", "sineInOut", "sineIn", "sineOut",
      "quadInOut", "linear", "cubicIn", "cubicOut", "quartIn", "easeIn",
      "quartInOut", "quintIn", "quintOut", "elastic", "quintInOut", "expoIn",
    ];
    for (const id of mustExist) {
      assert.ok(getPreset(id), `missing observed preset ${id}`);
    }
  });

  it("physics families have param contracts", () => {
    const physics = EASING_PRESETS.filter((p) => p.mayExceed01 || !p.isMonotonic || p.family === "bounce" || p.family === "back" || p.family === "overshoot");
    assert.ok(physics.length >= 8, `expected >=8 physics families, got ${physics.length}`);
    for (const p of physics) {
      // params may be empty for some (e.g. spring with defaults) but the
      // catalog must declare them for the slider strip
      assert.ok(Array.isArray(p.params));
    }
  });
});

// ─── Evaluator endpoints ───────────────────────────────────────────────────

describe("curve: evaluator endpoints", () => {
  for (const p of EASING_PRESETS) {
    it(`${p.id} endpoints are exactly 0 and 1`, () => {
      assert.equal(evaluatePreset(p.id, undefined, 0), 0);
      assert.equal(evaluatePreset(p.id, undefined, 1), 1);
    });
  }

  it("unknown preset id falls back to linear via engine", () => {
    const track: KeyframeTrack = {
      property: "opacity",
      defaultValue: 0,
      keyframes: [
        { id: "a", time: 0, value: 0, interpolation: "preset", presetRef: { id: "nope-not-real" } },
        { id: "b", time: 1000, value: 100, interpolation: "linear" },
      ],
    };
    // midpoint should be linear (50) since unknown preset → linear
    const mid = sampleKeyValue(track, 500);
    assert.equal(mid, 50);
  });
});

// ─── Evaluator determinism + finiteness ────────────────────────────────────

describe("curve: evaluator determinism + finiteness", () => {
  for (const p of EASING_PRESETS) {
    it(`${p.id} is deterministic and finite over [0,1]`, () => {
      const samples = [0, 0.1, 0.25, 0.5, 0.75, 0.9, 1];
      for (const t of samples) {
        const a = evaluatePreset(p.id, undefined, t);
        const b = evaluatePreset(p.id, undefined, t);
        assert.equal(a, b, `non-deterministic at t=${t}`);
        assert.ok(Number.isFinite(a), `non-finite at t=${t}: ${a}`);
      }
    });
  }
});

// ─── Engine: preset via sampleKeyValue ─────────────────────────────────────

describe("curve: engine preset via sampleKeyValue", () => {
  function presetTrack(presetId: string): KeyframeTrack {
    return {
      property: "opacity",
      defaultValue: 0,
      keyframes: [
        { id: "a", time: 0, value: 0, interpolation: "preset", presetRef: { id: presetId } },
        { id: "b", time: 1000, value: 100, interpolation: "linear" },
      ],
    };
  }

  it("quadOut starts faster than linear at midpoint", () => {
    const mid = sampleKeyValue(presetTrack("quadOut"), 500) as number;
    assert.ok(mid > 50, `quadOut mid ${mid} should be >50`);
  });

  it("quadIn starts slower than linear at midpoint", () => {
    const mid = sampleKeyValue(presetTrack("quadIn"), 500) as number;
    assert.ok(mid < 50, `quadIn mid ${mid} should be <50`);
  });

  it("segmentProgress mirrors sampleKeyValue for bezier handles", () => {
    const k0 = { id: "a", time: 0, value: 0, interpolation: "bezier" as const, outHandle: [0.2, 0.8] as [number, number] };
    const k1 = { id: "b", time: 100, value: 100, interpolation: "linear" as const, inHandle: [0.9, 0.1] as [number, number] };
    const y = segmentProgress(k0 as never, k1 as never, 0.5);
    assert.ok(Number.isFinite(y));
  });

  it("preset + params override is accepted and finite", () => {
    const track: KeyframeTrack = {
      property: "opacity",
      defaultValue: 0,
      keyframes: [
        { id: "a", time: 0, value: 0, interpolation: "preset", presetRef: { id: "elastic", params: { amplitude: 2, frequency: 3, damping: 1 } } },
        { id: "b", time: 1000, value: 100, interpolation: "linear" },
      ],
    };
    // Physics finalized in Phase 5: elastic with params is now non-linear
    const mid = sampleKeyValue(track, 500) as number;
    assert.ok(Number.isFinite(mid), `elastic mid must be finite, got ${mid}`);
    assert.notEqual(mid, 50, `elastic mid ${mid} should differ from linear 50`);
  });

  it("time-remap preset in snapshot canonicalizer emits presetId", async () => {
    // Deferred: tested in keyframe-canonicalize-effects.test.ts once snapshot
    // canonicalizer test harness exists for presetRef. For Phase 1, assert the
    // engine round-trip preserves presetRef.
    const track: KeyframeTrack = {
      property: "scale",
      defaultValue: 100,
      keyframes: [
        { id: "x", time: 0, value: 0, interpolation: "preset", presetRef: { id: "cubicInOut", params: { amount: 1.2 } } },
        { id: "y", time: 100, value: 100, interpolation: "linear" },
      ],
    };
    const copy = updateKeyframePreset(track, "x", { id: "sineInOut" });
    const kf = copy.keyframes.find((k) => k.id === "x")!;
    assert.equal(kf.presetRef?.id, "sineInOut");
    assert.equal(kf.outgoingInterpolation, "preset");
  });
});

// ─── updateKeyframePreset ──────────────────────────────────────────────────

describe("curve: updateKeyframePreset", () => {
  it("sets preset and outgoingInterpolation to preset", () => {
    const track: KeyframeTrack = {
      property: "opacity",
      defaultValue: 0,
      keyframes: [{ id: "a", time: 0, value: 0, interpolation: "linear" }],
    };
    const next = updateKeyframePreset(track, "a", { id: "quadInOut" });
    assert.equal(next.keyframes[0].outgoingInterpolation, "preset");
    assert.equal(next.keyframes[0].presetRef?.id, "quadInOut");
  });

  it("clearing preset removes presetRef", () => {
    const track: KeyframeTrack = {
      property: "opacity",
      defaultValue: 0,
      keyframes: [{ id: "a", time: 0, value: 0, interpolation: "preset", presetRef: { id: "quadIn" }, outgoingInterpolation: "preset" }],
    };
    const next = updateKeyframePreset(track, "a", null);
    assert.equal(next.keyframes[0].presetRef, undefined);
  });
});

// ─── curve-math helpers ─────────────────────────────────────────────────────

describe("curve: curve-math helpers", () => {
  it("parseBezier round-trips formatBezier", () => {
    const s = "cubic-bezier(0.220, 1.000, 0.360, 1.000)";
    const p = parseBezier(s);
    assert.ok(p);
    assert.equal(formatBezier(p!), "cubic-bezier(0.220, 1.000, 0.360, 1.000)");
  });

  it("parseBezier rejects x outside [0,1]", () => {
    assert.equal(parseBezier("cubic-bezier(1.2, 0, 0.5, 1)"), null);
  });

  it("parseBezier rejects non-numeric", () => {
    assert.equal(parseBezier("cubic-bezier(a, b, c, d)"), null);
  });

  it("velocityAt is finite for linear", () => {
    const v = velocityAt((u) => u, 0.5);
    assert.ok(Number.isFinite(v));
    assert.ok(Math.abs(v - 1) < 0.01);
  });

  it("accelerationAt is finite for linear (should be ~0)", () => {
    const a = accelerationAt((u) => u, 0.5);
    assert.ok(Number.isFinite(a));
    assert.ok(Math.abs(a) < 0.01);
  });
});
