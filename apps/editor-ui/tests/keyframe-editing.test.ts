/**
 * Keyframe editing-UX engine tests — spec §28 (copy/paste), §29 (snapping),
 * §Phase 7 (editable bezier handles).
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  copyKeyframes,
  snapKeyframeTime,
  updateKeyframeHandle,
  sampleKeyValue,
  type KeyframeTrack,
  type Keyframe,
} from "../src/features/editor/engine/keyframe-engine";

let n = 0;
function kf(time: number, value: number | string | boolean, extra: Partial<Keyframe> = {}): Keyframe {
  return { id: `kf-${++n}`, time, value, interpolation: "linear", ...extra };
}
function track(keyframes: Keyframe[], defaultValue = 0): KeyframeTrack {
  return { property: "test", keyframes, defaultValue };
}

// ─── Copy ────────────────────────────────────────────────────────────────────

test("copyKeyframes preserves relative time, values, interpolation and handles", () => {
  const t = track([
    { ...kf(1000, 10), outHandle: [0.4, 0.2], outgoingInterpolation: "bezier" as const },
    kf(2500, 20),
    kf(4000, 30),
  ]);
  const copied = copyKeyframes(t, [t.keyframes[1].id, t.keyframes[2].id])!;
  assert.equal(copied.length, 2);
  assert.deepEqual(copied.map((c) => c.relTime), [0, 1500]);
  assert.deepEqual(copied.map((c) => c.value), [20, 30]);

  const withHandles = copyKeyframes(t, [t.keyframes[0].id])!;
  assert.equal(withHandles[0].relTime, 0);
  assert.deepEqual(withHandles[0].outHandle, [0.4, 0.2]);
  assert.equal(withHandles[0].outgoingInterpolation, "bezier");
});

test("copyKeyframes returns null when no ids match", () => {
  const t = track([kf(0, 1)]);
  assert.equal(copyKeyframes(t, ["missing"]), null);
});

// ─── Paste ───────────────────────────────────────────────────────────────────

test("snap prefers nearby candidates over frame grid", () => {
  const snapped = snapKeyframeTime(1040, { fps: 30, candidates: [1000, 2000], toleranceMs: 100 });
  assert.equal(snapped, 1000);
});

test("snap falls back to frame grid when no candidate is close", () => {
  // At 30fps a frame is ~33.33ms.
  const snapped = snapKeyframeTime(1050, { fps: 30, candidates: [1000], toleranceMs: 25 });
  // 1050/33.33 → nearest frame boundary
  assert.ok(Math.abs(snapped - Math.round(1050 / (1000 / 30)) * (1000 / 30)) < 1e-6);
});

test("snap without candidates or fps returns input unchanged", () => {
  assert.equal(snapKeyframeTime(1234, {}), 1234);
});

// ─── Handle editing ──────────────────────────────────────────────────────────

test("updateKeyframeHandle(out) writes outHandle and promotes segment to bezier", () => {
  const t = track([kf(0, 0), kf(1000, 100)]);
  const out = updateKeyframeHandle(t, t.keyframes[0].id, "out", 0.6, 0.8);
  const edited = out.keyframes[0];
  assert.deepEqual(edited.outHandle, [0.6, 0.8]);
  assert.equal(edited.outgoingInterpolation, "bezier");
  // Legacy field untouched — old data keeps its meaning until touched.
  assert.equal(edited.interpolation, "linear");
});

test("updateKeyframeHandle(in) writes inHandle on the SEGMENT-END keyframe", () => {
  const t = track([kf(0, 0), kf(1000, 100)]);
  const out = updateKeyframeHandle(t, t.keyframes[1].id, "in", 0.35, 0.9);
  assert.deepEqual(out.keyframes[1].inHandle, [0.35, 0.9]);
  assert.equal(out.keyframes[1].incomingInterpolation, "bezier");
});

test("handle x is clamped to [0,1]", () => {
  const t = track([kf(0, 0), kf(1000, 100)]);
  const out = updateKeyframeHandle(t, t.keyframes[0].id, "out", -3, 0);
  assert.deepEqual(out.keyframes[0].outHandle, [0, 0]);
});

test("evaluator consumes written handles (per-segment bezier takes effect)", () => {
  let t = track([kf(0, 0), kf(1000, 100)]);
  // Linear midpoint:
  assert.equal(sampleKeyValue(t, 500), 50);
  // Shape an ease-out style curve: fast-start out handle + late in handle.
  t = updateKeyframeHandle(t, t.keyframes[0].id, "out", 0.3, 0.95);
  t = updateKeyframeHandle(t, t.keyframes[1].id, "in", 0.6, 1.0);
  const fastStart = sampleKeyValue(t as KeyframeTrack, 250) as number;
  assert.ok(fastStart > 50, `ease-out handles should exceed linear at 25%, got ${fastStart}`);
});
