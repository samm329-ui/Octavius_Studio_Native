/**
 * tests/transition-visual-target-guard.test.ts
 *
 * PREVIEW_FIX Phase 6 — video transitions attach to visual clips only.
 * A selected audio clip must never capture a video transition, even when the
 * playhead sits over a video clip. Guard lives at three layers (panels pick
 * a visual target; TS + Rust reducers reject the rest; eval skips malformed
 * stored transitions) — this file pins the TS layers.
 *
 * Also pins PREVIEW_FIX 4.1 finiteControlValue + 4.2 adjustment fallback
 * identity (brightness/contrast/saturation fall back to 100, never 0).
 *
 * RUN: node --import tsx --test tests/transition-visual-target-guard.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
  isVisualTransitionTarget,
  resolveVisualTransitionTarget,
  type Clip,
} from "../src/features/editor/engine/engine-core";
import { addClip, applyTransition, updateTransition } from "../src/features/editor/engine/commands";
import { withNativeTestStore } from "./native-store-probe-fixture";
import {
  ADJUSTMENT_DEFS,
  isAdjustmentKey,
} from "../src/features/editor/engine/adjustment-effects";
import { finiteControlValue } from "../src/features/editor/panels/components/finite-control";

function visualClip(id: string, trackId: string, type: Clip["type"] = "video"): Clip {
  return {
    id,
    type,
    trackId,
    name: id,
    display: { from: 0, to: 2000 },
    trim: { from: 0, to: 4000 },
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

const requiresNative = { skip: !process.env.OCTAVIUS_STORE_PROBE };

async function withTransitionClips(
  run: (store: Parameters<Parameters<typeof withNativeTestStore>[0]>[0], video: string, audio: string) => Promise<void>,
) {
  await withNativeTestStore(async (store) => {
    const project = await store.project();
    const videoTrack = Object.values(project.tracks).find((t) => t.type === "video");
    const audioTrack = Object.values(project.tracks).find((t) => t.type === "audio");
    assert.ok(videoTrack);
    assert.ok(audioTrack);
    await store.dispatch(addClip(visualClip("v-1", videoTrack.id, "video"), videoTrack.id));
    await store.dispatch(addClip(visualClip("a-1", audioTrack.id, "audio"), audioTrack.id));
    await run(store, "v-1", "a-1");
  });
}

async function addOutTransition(
  store: Parameters<Parameters<typeof withNativeTestStore>[0]>[0], video: string,
) {
  await store.dispatch(applyTransition(video, null, "wipe", 500, {}, { placement: "OUT" }));
  const transitions = Object.values((await store.project()).transitions);
  assert.equal(transitions.length, 1);
  return transitions[0].id;
}

// ---------------------------------------------------------------------------
// Target classification
// ---------------------------------------------------------------------------

test("only video/image clips are visual transition targets", () => {
  for (const type of ["video", "image"] as const) {
    assert.equal(isVisualTransitionTarget({ type }), true, type);
  }
  for (const type of ["audio", "text", "caption", "transition", "shape", "overlay", "colormatte", "adjustment", "motion-graphic"] as const) {
    assert.equal(isVisualTransitionTarget({ type }), false, type);
  }
  assert.equal(isVisualTransitionTarget(null), false);
  assert.equal(isVisualTransitionTarget(undefined), false);
});

test("target resolution prefers a visual selection over the playhead clip", () => {
  const audio = { type: "audio" } as Clip;
  const video = { type: "video" } as Clip;
  // Selected audio + playhead video → the VIDEO clip wins.
  assert.equal(resolveVisualTransitionTarget(audio, video), video);
  // Selected video wins even when the playhead is elsewhere.
  assert.equal(resolveVisualTransitionTarget(video, audio), video);
  // No visual clip anywhere → null (caller shows "Select a video clip").
  assert.equal(resolveVisualTransitionTarget(audio, audio), null);
  assert.equal(resolveVisualTransitionTarget(null, null), null);
});

// ---------------------------------------------------------------------------
// Native reducer guard

test("APPLY_TRANSITION on an audio clip is rejected", requiresNative, async () => {
  await withTransitionClips(async (store, _video, audio) => {
    assert.equal(await store.tryDispatch(applyTransition(audio, null, "wipe", 500, {}, { placement: "OUT" })), false);
    assert.deepEqual(Object.keys((await store.project()).transitions), []);
  });
});

test("APPLY_TRANSITION on a video clip is stored", requiresNative, async () => {
  await withTransitionClips(async (store, video) => {
    const id = await addOutTransition(store, video);
    assert.equal((await store.project()).transitions[id].outgoingClipId, video);
  });
});

test("UPDATE_TRANSITION with durationMs 0 is rejected, never stored", requiresNative, async () => {
  await withTransitionClips(async (store, video) => {
    const id = await addOutTransition(store, video);
    await store.tryDispatch(updateTransition(id, { durationMs: 0 }));
    assert.equal((await store.project()).transitions[id].durationMs, 500);
  });
});

test("UPDATE_TRANSITION with sub-millisecond dust is rejected like zero", requiresNative, async () => {
  await withTransitionClips(async (store, video) => {
    const id = await addOutTransition(store, video);
    await store.tryDispatch(updateTransition(id, { durationMs: 0.004 }));
    assert.equal((await store.project()).transitions[id].durationMs, 500);
  });
});

test("UPDATE_TRANSITION clamps an over-long duration and flags the warning", requiresNative, async () => {
  await withTransitionClips(async (store, video) => {
    const id = await addOutTransition(store, video);
    await store.dispatch(updateTransition(id, { durationMs: 5000 }));
    const transition = (await store.project()).transitions[id];
    assert.equal(transition.durationMs, 2000);
    assert.equal(transition.handles.warning, true);
  });
});

test("UPDATE_TRANSITION without a duration change passes through", requiresNative, async () => {
  await withTransitionClips(async (store, video) => {
    const id = await addOutTransition(store, video);
    await store.dispatch(updateTransition(id, { easing: "linear" }));
    const transition = (await store.project()).transitions[id];
    assert.equal(transition.easing, "linear");
    assert.equal(transition.durationMs, 500);
  });
});

// ---------------------------------------------------------------------------
// Finite numerics (Phase 4)
// ---------------------------------------------------------------------------

test("finiteControlValue never returns NaN", () => {
  assert.equal(finiteControlValue({ raw: NaN, defaultValue: 100, min: 0, max: 200 }), 100);
  assert.equal(finiteControlValue({ raw: Infinity, defaultValue: 100 }), 100);
  assert.equal(finiteControlValue({ raw: undefined, defaultValue: undefined, min: 5 }), 5);
  assert.equal(finiteControlValue({ raw: undefined }), 0);
  assert.equal(finiteControlValue({ raw: 250, min: 0, max: 200 }), 200);
  assert.equal(finiteControlValue({ raw: -5, min: 0, max: 200 }), 0);
  assert.equal(finiteControlValue({ raw: 42, min: 0, max: 200 }), 42);
});

test("quick-adjustment fallback is the identity default, never 0", () => {
  // PREVIEW_FIX 4.2: a non-finite brightness value must resolve to 100
  // (identity), not 0 (crushed black). The handler guards the key first.
  for (const key of ["brightness", "contrast", "saturation"]) {
    assert.ok(isAdjustmentKey(key));
    assert.equal(ADJUSTMENT_DEFS[key].defaultValue, 100, key);
  }
  assert.equal(ADJUSTMENT_DEFS["blur"].defaultValue, 0);
  assert.equal(isAdjustmentKey("not-a-key"), false);
});
