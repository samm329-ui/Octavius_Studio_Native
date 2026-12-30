import { test } from "node:test";
import assert from "node:assert/strict";
import { createEmptyProject, type Clip, type Track } from "../src/features/editor/engine/engine-core";
import { reducer } from "../src/features/editor/engine/engine-core/reducer";

test("split retains outer fades and rejects cuts inside a fade", () => {
  const base = createEmptyProject();
  const clip = {
    id: "a", trackId: "t", type: "audio", name: "a",
    display: { from: 0, to: 1000 }, trim: { from: 0, to: 1000 },
    details: { fadeInMs: 100, fadeOutMs: 120 }, appliedEffects: [], effectIds: [],
  } as unknown as Clip;
  const track = { id: "t", type: "audio", group: "audio", clipIds: ["a"], locked: false } as unknown as Track;
  const project = { ...base, clips: { a: clip }, tracks: { t: track } };
  for (const splitTimeMs of [50, 950]) {
    assert.equal(reducer(project, { type: "SPLIT_CLIP", payload: { clipId: "a", splitTimeMs } }), project);
  }
  const result = reducer(project, { type: "SPLIT_CLIP", payload: { clipId: "a", splitTimeMs: 500 } });
  const [left, right] = result.ui.selection.map(id => result.clips[id]);
  assert.deepEqual(left.details, { fadeInMs: 100, fadeOutMs: 0 });
  assert.deepEqual(right.details, { fadeInMs: 0, fadeOutMs: 120 });
});

test("split preserves linear speed and opacity and rejects unsupported curves", () => {
  const base = createEmptyProject();
  const clip = {
    id: "a", trackId: "t", type: "video", name: "a",
    display: { from: 0, to: 1000 }, trim: { from: 0, to: 500 },
    details: {}, appliedEffects: [], effectIds: [],
  } as unknown as Clip;
  const track = { id: "t", type: "video", group: "video", clipIds: ["a"], locked: false } as unknown as Track;
  const keys = (a: number, b: number) => [
    { id: "k0", time: 0, value: a, interpolation: "linear" as const },
    { id: "k1", time: 1000, value: b, interpolation: "linear" as const },
  ];
  const project = {
    ...base, clips: { a: clip }, tracks: { t: track },
    keyframesByClip: { a: {
      timeRemap: { property: "timeRemap", defaultValue: 100, keyframes: keys(0, 100) },
      opacity: { property: "opacity", defaultValue: 1, keyframes: keys(0, 1) },
    } },
  };
  const result = reducer(project, { type: "SPLIT_CLIP", payload: { clipId: "a", splitTimeMs: 500 } });
  const [left, right] = result.ui.selection;
  assert.equal(result.clips[left].trim.to, 125);
  assert.equal(result.clips[right].trim.from, 125);
  assert.equal(result.keyframesByClip[left].opacity.keyframes.at(-1)?.value, 0.5);
  assert.equal(result.keyframesByClip[right].opacity.keyframes[0].value, 0.5);
  assert.equal(result.keyframesByClip[right].timeRemap.keyframes[0].value, 50);
  const unsupported = structuredClone(project);
  unsupported.keyframesByClip.a.opacity.keyframes[0].interpolation = "bezier" as "linear";
  assert.equal(reducer(unsupported, { type: "SPLIT_CLIP", payload: { clipId: "a", splitTimeMs: 500 } }), unsupported);
});
