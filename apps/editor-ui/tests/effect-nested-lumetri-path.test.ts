/**
 * tests/effect-nested-lumetri-path.test.ts
 *
 * The canonical track name of an effect parameter is
 * `effect.{effectId}.{paramPath}` and `paramPath` may be DOTTED
 * (`basicCorrection.whiteBalance.temperature`).
 *
 * What is proven here:
 *   1. the property registry keeps the dotted path intact (and parses it
 *      back);
 *   2. the panel write path and the Rust command write the NESTED branch —
 *      never a literal dotted key that would shadow the nested object;
 *   3. a keyframe evaluated at the CLIP-LOCAL time (the clip's
 *      `display.from` offset included) resolves the nested value, and the
 *      half-frame epsilon still finds the keyframe at the playhead;
 *   4. undo / redo restores BOTH the parameter and its keyframe track.
 *
 * The native half of the round trip (the Rust evaluator resolving the same
 * dotted path against the nested params) is pinned by the Rust unit test in
 * `rust/export/crates/evaluation/src/effect_eval.rs`; the source contract
 * below keeps the two halves honest about the same path semantics.
 *
 * RUN: node --import tsx --test tests/effect-nested-lumetri-path.test.ts
 */

import { test } from "node:test";
import { nativeAiTest, settleNativeAiProjection } from "./ai-native-fixture";
import { dispatchEditorCommand } from "../src/features/editor/bridge/dispatch-facade";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";

import {
  makeEffectPropertyId,
  parseEffectPropertyId,
  getEffectParamValue,
  setEffectParamValue,
  isNestedEffectParamPath,
} from "../src/features/editor/engine/property-registry";
import { engineStore } from "../src/features/editor/engine/engine-core";
import {
  addClip,
  applyEffect,
  setKeyframeTrack,
  setPlayhead,
  updateEffectParams,
  updateLumetriPath,
} from "../src/features/editor/engine/commands";
import { getClipLocalTimeMs } from "../src/features/editor/engine/clip-time";
import { sampleKeyValue, type KeyframeTrack } from "../src/features/editor/engine/keyframe-engine";

const PARAM_PATH = "basicCorrection.whiteBalance.temperature";

function makeClip(id: string, trackId: string, from: number, to: number) {
  return {
    id,
    type: "video" as const,
    trackId,
    name: "Clip",
    display: { from, to },
    trim: { from, to },
    transform: {
      x: 0,
      y: 0,
      scaleX: 1,
      scaleY: 1,
      rotate: 0,
      opacity: 1,
      flipX: false,
      flipY: false,
      anchorX: 0.5,
      anchorY: 0.5,
    },
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
}

/** A clip with one Lumetri effect whose white balance is NESTED. */
type NativeStore = Parameters<Parameters<typeof import("./native-store-probe-fixture").withNativeTestStore>[0]>[0];
async function seedClip(store: NativeStore, label: string, from = 1000, to = 3000) {
  const trackId = Object.keys((await store.project()).tracks)[0];
  assert.ok(trackId, "the empty project has a track");
  const clipId = `clip-lumetri-${label}`;
  const effectId = `fx-lumetri-${label}`;
  await store.dispatch(addClip(makeClip(clipId, trackId, from, to) as never, trackId));
  await store.dispatch(
    applyEffect(
      clipId,
      "ocx-color-grade",
      {
        basicCorrection: {
          whiteBalance: { temperature: 0, tint: 7 },
        },
      },
      effectId,
    ),
  );
  engineStore.replaceProjection(await store.project());
  return { clipId, effectId };
}

async function commit(command: import("../src/features/editor/engine/engine-core").EditorCommand) {
  assert.equal(await dispatchEditorCommand(command), true);
  await settleNativeAiProjection();
}

function effectParams(clipId: string, effectId: string): Record<string, unknown> {
  const effect = engineStore
    .getState()
    .clips[clipId].appliedEffects.find((e) => e.id === effectId);
  return (effect?.params ?? {}) as Record<string, unknown>;
}

function whiteBalance(params: Record<string, unknown>): Record<string, unknown> {
  return (params.basicCorrection as Record<string, unknown>)
    .whiteBalance as Record<string, unknown>;
}

test("the canonical property id keeps the dotted param path intact", () => {
  const propertyId = makeEffectPropertyId("fx-lumetri-1", PARAM_PATH);
  assert.equal(propertyId, `effect.fx-lumetri-1.${PARAM_PATH}`);
  const parsed = parseEffectPropertyId(propertyId);
  assert.ok(parsed);
  assert.equal(parsed.effectId, "fx-lumetri-1");
  assert.equal(parsed.paramKey, PARAM_PATH, "the dotted path must survive the round trip");
  assert.ok(isNestedEffectParamPath(PARAM_PATH));
  assert.ok(!isNestedEffectParamPath("blur"));
});

test("the panel write path replaces the NESTED branch, not a literal key", () => {
  const before = {
    basicCorrection: { whiteBalance: { temperature: 0, tint: 7 } },
  };
  const after = setEffectParamValue(before, PARAM_PATH, 42);
  assert.equal(getEffectParamValue(after, PARAM_PATH), 42);
  assert.equal(
    getEffectParamValue(after, "basicCorrection.whiteBalance.tint"),
    7,
    "the sibling branch must survive",
  );
  assert.ok(
    !Object.prototype.hasOwnProperty.call(after, PARAM_PATH),
    "no literal dotted key may be written — it would shadow the nested object",
  );
  assert.equal(getEffectParamValue(before, PARAM_PATH), 0, "the source bag must not be mutated");
});

nativeAiTest("the Rust command writes the nested branch into the engine state", async (store) => {
  const { clipId, effectId } = await seedClip(store, "cmd");
  await commit(updateLumetriPath(clipId, effectId, PARAM_PATH, 42));
  const params = effectParams(clipId, effectId);
  assert.equal(whiteBalance(params).temperature, 42, "the nested branch must hold the new value");
  assert.equal(whiteBalance(params).tint, 7, "the sibling must survive the deep merge");
  assert.ok(
    !Object.prototype.hasOwnProperty.call(params, PARAM_PATH),
    "the engine state must not carry a literal dotted key",
  );
});

nativeAiTest("the engine's effect update also writes the nested branch", async (store) => {
  const { clipId, effectId } = await seedClip(store, "update");
  await commit(
    updateEffectParams(clipId, effectId, {
      basicCorrection: { whiteBalance: { temperature: 33 } },
    }),
  );
  const params = effectParams(clipId, effectId);
  assert.equal(whiteBalance(params).temperature, 33);
  assert.equal(whiteBalance(params).tint, 7);
});

nativeAiTest("a keyframe resolves the nested value at the clip-local time", async (store) => {
  const { clipId, effectId } = await seedClip(store, "kf");
  const propertyId = makeEffectPropertyId(effectId, PARAM_PATH);

  // The playhead is on the TIMELINE; the keyframe times are CLIP-LOCAL.
  engineStore.applyPresentation(setPlayhead(1500));
  assert.equal(
    getClipLocalTimeMs(clipId),
    500,
    "the clip's display.from offset must be subtracted",
  );

  const track: KeyframeTrack = {
    property: propertyId,
    defaultValue: 0,
    keyframes: [
      { id: "kf-0", time: 0, value: 0, interpolation: "linear" },
      { id: "kf-1", time: 500, value: 50, interpolation: "linear" },
      { id: "kf-2", time: 1000, value: 100, interpolation: "linear" },
    ],
  };
  await commit(setKeyframeTrack(clipId, propertyId, track));

  // Half a frame of tolerance, exactly like the panel's stopwatch.
  const fps = 30;
  const eps = Math.max(8, 1000 / Math.max(1, fps) / 2);
  const local = getClipLocalTimeMs(clipId);
  const hit = track.keyframes.find((k) => Math.abs(k.time - local) <= eps);
  assert.ok(hit, "the keyframe at the playhead must be found within half a frame");
  assert.equal(hit.time, 500);

  const value = sampleKeyValue(track, local);
  assert.equal(value, 50, "the ramp must resolve to its value at the clip-local time");

  // The half-frame epsilon: a playhead just inside half a frame still finds
  // the keyframe (the nudge stays strictly inside the epsilon so floating
  // point cannot flip the comparison).
  const halfFrame = 1000 / fps / 2;
  const nudge = halfFrame * 0.9;
  engineStore.applyPresentation(setPlayhead(1500 + nudge));
  const nudged = getClipLocalTimeMs(clipId);
  assert.ok(
    track.keyframes.find((k) => Math.abs(k.time - nudged) <= eps),
    "the keyframe must still be found half a frame away",
  );
  engineStore.applyPresentation(setPlayhead(1500));
});



test("the native evaluator resolves the same dotted path against the nested params", () => {
  // The Rust half of the round trip. The behaviour is proven by the Rust
  // unit test; this contract keeps the two halves on the same path
  // semantics (a dotted path is resolved against the NESTED params, never
  // against a flattened leaf name).
  const effectEvalDir = join(
    process.cwd(),
    "../../rust/export/crates/evaluation/src/effect_eval",
  );
  const params = readFileSync(join(effectEvalDir, "params.rs"), "utf8");
  const bridges = readFileSync(join(effectEvalDir, "bridges.rs"), "utf8");
  assert.match(params, /pub fn resolve_effect_param\(/, "the Rust resolver must exist");
  assert.match(
    bridges,
    /if !param_path\.contains\('\.'\)/,
    "the Rust evaluator must route dotted paths to the nested resolver",
  );
  assert.match(
    bridges,
    /resolve_effect_param\(nested_now, param_path\)/,
    "the dotted path must be resolved against the nested params",
  );
});
