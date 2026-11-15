/**
 * tests/audio-workspace-wiring.test.ts
 *
 * Wiring contracts the Audio Workspace depends on:
 *   - the shared "available effects" helper never surfaces un-appliable kinds
 *   - defaultAudioParams covers every control with a well-typed default
 *   - the local EngineStore recent-history preview reflects real dispatches
 *
 * RUN: node --import tsx --test tests/audio-workspace-wiring.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import {
  AUDIO_EFFECTS,
  AUDIO_EFFECT_REMOVED_KINDS,
  defaultAudioParams,
  getAvailableChainableAudioEffects,
  isAudioEffectChainable,
} from "../src/features/editor/data/audio-effects";
import { EngineStore } from "../src/features/editor/engine/engine-core/store";
import { createEmptyProject } from "../src/features/editor/engine/engine-core/factories";
import type { Project, Clip } from "../src/features/editor/engine/engine-core/types";

test("available-effects helper exposes only production, chainable, non-removed kinds", () => {
  const available = getAvailableChainableAudioEffects();
  assert.ok(available.length > 0, "library must not be empty");
  for (const def of available) {
    assert.equal(def.status, "production", `${def.kind} must be production`);
    assert.ok(!def.clipTransform, `${def.kind} must not be a clip transform`);
    assert.ok(isAudioEffectChainable(def.kind), `${def.kind} must be chainable`);
    assert.ok(!AUDIO_EFFECT_REMOVED_KINDS.has(def.kind), `${def.kind} must not be removed`);
  }
  // Analysis tools and the clip transform can never leak in.
  const kinds = new Set(available.map((d) => d.kind));
  for (const banned of ["loudness-meter", "spectrum-analyzer", "time-stretch"]) {
    assert.ok(!kinds.has(banned), `${banned} must not be offered`);
  }
  assert.ok(AUDIO_EFFECTS.length > available.length, "full registry is larger than the offered set");
});

test("defaultAudioParams covers every control with the def default", () => {
  for (const def of AUDIO_EFFECTS) {
    const params = defaultAudioParams(def);
    assert.equal(
      Object.keys(params).length,
      def.controls.length,
      `${def.kind}: param count must match control count`,
    );
    for (const ctrl of def.controls) {
      assert.equal(params[ctrl.key], ctrl.default, `${def.kind}.${ctrl.key}`);
    }
  }
});

function baseClip(id: string): Clip {
  return {
    id,
    type: "audio",
    trackId: "track-1",
    name: id,
    display: { from: 0, to: 5000 },
    trim: { from: 0, to: 5000 },
    transform: {} as any,
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
}

test("getRecentHistory previews real dispatches, newest first", () => {
  const p: Project = createEmptyProject();
  p.clips["a1"] = baseClip("a1");
  const store = new EngineStore(p);
  assert.deepEqual(store.getRecentHistory(5), []);

  store.dispatch({
    type: "APPLY_EFFECT",
    payload: {
      clipId: "a1",
      effect: { id: "fx-1", kind: "compressor", params: { thresholdDb: -18 }, enabled: true },
    },
  });
  const history = store.getRecentHistory(5);
  assert.equal(history.length, 1);
  assert.equal(history[0].commandType, "APPLY_EFFECT");
  assert.equal(history[0].detail, "compressor");
});
