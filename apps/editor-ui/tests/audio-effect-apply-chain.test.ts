/**
 * Full-chain regression test for the standalone-audio effect apply path.
 * Simulates the exact runtime sequence:
 *   selection = [audioClipId] → pickApplyTargetClip → APPLY_EFFECT
 *   → store inspection → Effect Control panel read logic.
 * Run with: node --import tsx --test tests/audio-effect-apply-chain.test.ts
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { engineStore } from "../src/features/editor/engine/engine-core";
import { addClip } from "../src/features/editor/engine/commands";
import { pickApplyTargetClip } from "../src/features/editor/utils/effect-apply-target";
import { selectActiveClip, selectSelection } from "../src/features/editor/engine/selectors";

const trackId = Object.keys(engineStore.getState().tracks)[0];

const baseClip = (id: string, type: "video" | "audio") => ({
  id,
  type,
  trackId,
  name: id,
  display: { from: 0, to: 5000 },
  trim: { from: 0, to: 5000 },
  transform: {
    x: 0, y: 0, scaleX: 1, scaleY: 1,
    rotate: 0, opacity: 1, flipX: false, flipY: false,
    anchorX: 0.5, anchorY: 0.5,
  },
  details: { src: `blob:${id}`, volume: 100 },
  appliedEffects: [],
  effectIds: [],
  keyframeIds: [],
});

function setupPair(tag: string) {
  const vId = `chain_v_${tag}_${Date.now()}`;
  const aId = `chain_a_${tag}_${Date.now()}`;
  engineStore.dispatch(addClip(baseClip(vId, "video") as any, trackId));
  engineStore.dispatch(addClip(baseClip(aId, "audio") as any, trackId));
  return { vId, aId };
}

test("standalone audio selection: apply targets the audio clip, store records it, panel read finds it", () => {
  const { aId } = setupPair("solo");

  // 1. Select ONLY the standalone audio clip.
  engineStore.dispatch({ type: "SET_SELECTION", payload: { clipIds: [aId] } });

  let state = engineStore.getState();
  const selection = selectSelection(state);
  assert.deepEqual([...selection], [aId], "selection is the audio clip");

  // 2. Route exactly like AudioSubTab does.
  const target = pickApplyTargetClip({
    selectionIds: selection,
    allClips: state.clips as any,
    interactionClip: null,
    preferredType: "audio",
  });
  assert.equal(target, aId, "pickApplyTargetClip returns the audio clip id");

  // 3. Apply.
  engineStore.dispatch({
    type: "APPLY_EFFECT",
    payload: {
      clipId: target!,
      effect: { id: "compressor_test1", kind: "compressor", params: { threshold: -24 }, enabled: true },
    },
  });

  // 4. Store inspection: the effect is ON the audio clip.
  state = engineStore.getState();
  const audioClip: any = state.clips[aId];
  assert.ok(
    audioClip.appliedEffects.some((e: any) => e.id === "compressor_test1" && e.kind === "compressor"),
    "audio clip appliedEffects contains the effect"
  );
  assert.deepEqual(audioClip.appliedEffects[0].params, { threshold: -24 });

  // 5. Effect Control panel read logic (mirrors effect-controls-panel.tsx).
  const activeClip = selectActiveClip(state);
  assert.equal(activeClip?.id, aId, "panel resolves the audio clip as active");
  const applied: any[] =
    (activeClip as any)?.appliedEffects ?? (activeClip as any)?.details?.appliedEffects ?? [];
  assert.equal(applied.length, 1, "panel reads exactly one applied effect");
  assert.equal(applied[0].kind, "compressor");
});

test("linked [video, audio] selection: apply still targets audio, video clip stays clean", () => {
  const { vId, aId } = setupPair("linked");

  engineStore.dispatch({ type: "SET_SELECTION", payload: { clipIds: [vId, aId] } });
  const state = engineStore.getState();

  const target = pickApplyTargetClip({
    selectionIds: selectSelection(state),
    allClips: state.clips as any,
    interactionClip: null,
    preferredType: "audio",
  });
  assert.equal(target, aId, "audio preferred over first-selected video");

  engineStore.dispatch({
    type: "APPLY_EFFECT",
    payload: {
      clipId: target!,
      effect: { id: "eq_test1", kind: "parametric-eq", params: {}, enabled: true },
    },
  });

  const after = engineStore.getState();
  assert.equal((after.clips[vId] as any).appliedEffects.length, 0, "video clip untouched");
  assert.equal((after.clips[aId] as any).appliedEffects.length, 1, "audio clip carries the effect");
});

test("UPDATE_EFFECT on the audio clip mutates the same params the compiler reads", () => {
  const { aId } = setupPair("param");
  engineStore.dispatch({ type: "SET_SELECTION", payload: { clipIds: [aId] } });
  engineStore.dispatch({
    type: "APPLY_EFFECT",
    payload: {
      clipId: aId,
      effect: { id: "gain_test1", kind: "amplify-gain", params: { gainDb: 0 }, enabled: true },
    },
  });
  engineStore.dispatch({
    type: "UPDATE_EFFECT",
    payload: { clipId: aId, effectId: "gain_test1", params: { gain: 6 } },
  });
  const clip: any = engineStore.getState().clips[aId];
  assert.equal(clip.appliedEffects[0].params.gain, 6, "slider-driven UPDATE_EFFECT lands in params");
});
