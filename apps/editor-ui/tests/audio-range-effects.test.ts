/**
 * tests/audio-range-effects.test.ts
 *
 * Range-effect attachment contracts:
 *   - parse/serialize roundtrip preserves attachments verbatim
 *   - malformed entries are dropped (inverted window, missing kind/id)
 *   - windows clamp to the clip's visible duration
 *   - clip-local ↔ timeline conversions roundtrip
 *   - setClipRangeEffects replaces (never merges) via UPDATE_CLIP and the
 *     persisted details JSON survives a save/reopen simulation
 *
 * RUN: node --import tsx --test tests/audio-range-effects.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import {
  parseRangeEffects,
  getClipRangeEffects,
  clampRangeToClip,
  timelineToRange,
  rangeToTimeline,
  setClipRangeEffects,
  type RangeEffectAttachment,
} from "../src/features/editor/engine/range-effects";
import { nativeAiTest, seedNativeAiProject, settleNativeAiProjection } from "./ai-native-fixture";
import { dispatchEditorCommand } from "../src/features/editor/bridge/dispatch-facade";
import { createTrack, engineStore, type EditorCommand } from "../src/features/editor/engine/engine-core";
import type { Clip } from "../src/features/editor/engine/engine-core/types";

function baseClip(id: string, from = 1000, to = 6000): Clip {
  return {
    id,
    type: "audio",
    trackId: "track-1",
    name: id,
    display: { from, to },
    trim: { from: 0, to: 5000 },
    transform: {
      x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
      flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
    },
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
}

const attachment = {
  id: "rf-1",
  kind: "compressor",
  params: { thresholdDb: -18, ratio: 3 },
  enabled: true,
  startMs: 500,
  endMs: 2500,
};

test("parse: roundtrip preserves attachments verbatim", () => {
  const parsed = parseRangeEffects([attachment]);
  assert.equal(parsed.length, 1);
  assert.deepEqual(parsed[0], attachment);
});

test("parse: malformed entries are dropped", () => {
  const parsed = parseRangeEffects([
    { ...attachment, id: "" },                       // no id
    { ...attachment, kind: "" },                     // no kind
    { ...attachment, startMs: 900, endMs: 100 },     // inverted window
    { ...attachment, startMs: NaN },                 // non-finite
    "garbage",
    null,
    { ...attachment, params: { ok: 1, bad: { no: true } } }, // nested params filtered
  ]);
  assert.equal(parsed.length, 1);
  assert.deepEqual(parsed[0].params, { ok: 1 });
});

test("clamp: window is clamped to the clip's visible duration", () => {
  const clip = baseClip("c", 0, 1000);
  const clamped = clampRangeToClip({ ...attachment, startMs: -50, endMs: 5000 }, clip);
  assert.equal(clamped.startMs, 0);
  assert.equal(clamped.endMs, 1000);
});

test("timelineToRange/rangeToTimeline roundtrip", () => {
  const clip = baseClip("c", 1000, 6000);
  const range = timelineToRange(1500, 3000, clip);
  assert.equal(range.startMs, 500);
  assert.equal(range.endMs, 2000);
  const back = rangeToTimeline({ ...attachment, ...range }, clip);
  assert.equal(back.from, 1500);
  assert.equal(back.to, 3000);
});

async function seedRangeClip() {
  const track = createTrack("audio");
  await seedNativeAiProject({ tracks: { [track.id]: track }, clips: { a1: { ...baseClip("a1"), trackId: track.id } } });
}
async function replaceRanges(effects: RangeEffectAttachment[]) {
  const commands: EditorCommand[] = [];
  setClipRangeEffects(command => commands.push(command), engineStore.getState().clips.a1, effects);
  for (const command of commands) assert.equal(await dispatchEditorCommand(command), true);
  await settleNativeAiProjection();
}

nativeAiTest("setClipRangeEffects: full replacement, never merged", async (store) => {
  await seedRangeClip();
  await replaceRanges([attachment]);
  assert.deepEqual(getClipRangeEffects((await store.project()).clips.a1), [attachment]);
  await replaceRanges([]);
  assert.deepEqual(getClipRangeEffects((await store.project()).clips.a1), []);
});

nativeAiTest("setClipRangeEffects: serialization survives a save/reopen simulation", async (store) => {
  await seedRangeClip();
  await replaceRanges([{ ...attachment, spectralLowHz: 2000, spectralHighHz: 8000 }]);
  const revived = JSON.parse(JSON.stringify(await store.project()));
  const effects = getClipRangeEffects(revived.clips.a1);
  assert.equal(effects.length, 1);
  assert.equal(effects[0].spectralLowHz, 2000);
  assert.equal(effects[0].spectralHighHz, 8000);
  assert.equal(effects[0].kind, "compressor");
});
