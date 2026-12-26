/**
 * tests/effect-param-coalescer.test.ts
 *
 * The effect slider must not dispatch a state command per mouse move.
 *
 * What is proven here:
 *   1. several control changes in one frame COALESCE, keyed by
 *      (clipId, effectId, paramKey) — two controls moved in the same frame
 *      never overwrite each other, and the same control keeps only its
 *      NEWEST value;
 *   2. the final pending value is flushed SYNCHRONOUSLY on commit, BEFORE
 *      the gesture batch closes;
 *   3. unmount cancels the scheduled animation frame WITHOUT losing the
 *      committed final value, and no stale callback dispatches afterwards;
 *   4. pointer-up / commit / unmount produce NO duplicate flush and NO
 *      duplicate history entry — one drag is exactly ONE undo entry, on the
 *      real engine store and the real effect-drag batch.
 *
 * RUN: node --import tsx --test tests/effect-param-coalescer.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";

import {
  EffectParamCoalescer,
  EffectParamGesture,
  effectParamUpdateKey,
  type EffectParamUpdate,
} from "../src/features/editor/engine/effect-param-coalescer";
import {
  beginEffectDrag,
  endEffectDrag,
} from "../src/features/editor/player/effect-drag";
import { engineStore } from "../src/features/editor/engine/engine-core";
import { addClip, applyEffect, updateEffectParams } from "../src/features/editor/engine/commands";

/** A controllable animation frame. */
function frameHarness() {
  let nextHandle = 1;
  const callbacks = new Map<number, () => void>();
  return {
    schedule(callback: () => void): number {
      const handle = nextHandle;
      nextHandle += 1;
      callbacks.set(handle, callback);
      return handle;
    },
    cancel(handle: number): void {
      callbacks.delete(handle);
    },
    /** Run every scheduled callback (one animation frame). */
    fire(): void {
      const pending = [...callbacks.values()];
      callbacks.clear();
      for (const cb of pending) cb();
    },
    get scheduled(): number {
      return callbacks.size;
    },
  };
}

function update(paramKey: string, value: unknown): EffectParamUpdate {
  return { clipId: "clip-1", effectId: "fx-1", paramKey, value };
}

test("the pending collection is keyed by clip, effect and param", () => {
  // Two controls of the SAME effect, and the same control of ANOTHER effect,
  // must never share a pending slot.
  const a = effectParamUpdateKey({ clipId: "c", effectId: "e", paramKey: "p" });
  const b = effectParamUpdateKey({ clipId: "c", effectId: "e", paramKey: "q" });
  const c = effectParamUpdateKey({ clipId: "c", effectId: "e2", paramKey: "p" });
  const d = effectParamUpdateKey({ clipId: "c2", effectId: "e", paramKey: "p" });
  assert.notEqual(a, b);
  assert.notEqual(a, c);
  assert.notEqual(a, d);
  assert.equal(a, effectParamUpdateKey({ clipId: "c", effectId: "e", paramKey: "p" }));
});

test("several control changes in one frame coalesce by key", () => {
  const frames = frameHarness();
  const emitted: EffectParamUpdate[] = [];
  const coalescer = new EffectParamCoalescer({
    onUpdate: (updates) => emitted.push(...updates),
    schedule: frames.schedule,
    cancel: frames.cancel,
  });

  coalescer.queue(update("blur", 1));
  coalescer.queue(update("blur", 2)); // same control: newest wins
  coalescer.queue(update("amount", 9)); // other control: coexists

  assert.equal(coalescer.pendingCount, 2, "two distinct controls are pending");
  assert.equal(frames.scheduled, 1, "at most ONE frame callback may be outstanding");

  frames.fire();

  assert.equal(emitted.length, 2, "one update per control, not per event");
  const byKey = new Map(emitted.map((u) => [u.paramKey, u.value]));
  assert.equal(byKey.get("blur"), 2, "the newest value of a control wins");
  assert.equal(byKey.get("amount"), 9, "the other control was not overwritten");
  assert.equal(coalescer.pendingCount, 0);
});

test("the final pending value flushes before the gesture closes", () => {
  const frames = frameHarness();
  const order: string[] = [];
  const emitted: EffectParamUpdate[] = [];
  const gesture = new EffectParamGesture({
    onUpdate: (updates) => {
      order.push("flush");
      emitted.push(...updates);
    },
    beginGesture: () => order.push("begin"),
    endGesture: () => order.push("end"),
    schedule: frames.schedule,
    cancel: frames.cancel,
  });

  gesture.begin();
  gesture.change(update("blur", 10));
  gesture.change(update("blur", 42));
  assert.equal(emitted.length, 0, "nothing is dispatched before the frame runs");

  gesture.commit("blur");

  assert.deepEqual(order, ["begin", "flush", "end"], "the flush precedes the gesture close");
  assert.equal(emitted.length, 1);
  assert.equal(emitted[0].value, 42, "the released value is the one that lands");

  // The frame that was still scheduled must not dispatch a second time.
  frames.fire();
  assert.equal(emitted.length, 1, "a scheduled frame after the commit must not re-dispatch");
});

test("unmount cancels the animation frame without losing the committed value", () => {
  const frames = frameHarness();
  const emitted: EffectParamUpdate[] = [];
  const gesture = new EffectParamGesture({
    onUpdate: (updates) => emitted.push(...updates),
    beginGesture: () => {},
    endGesture: () => {},
    schedule: frames.schedule,
    cancel: frames.cancel,
  });

  gesture.begin();
  gesture.change(update("blur", 7));
  assert.equal(frames.scheduled, 1);

  const flushed = gesture.dispose("interrupted effect parameter gesture");

  assert.equal(flushed, 1, "the last committed value is flushed on unmount");
  assert.equal(emitted.length, 1);
  assert.equal(emitted[0].value, 7, "the value the user dragged to is not lost");
  assert.equal(frames.scheduled, 0, "the scheduled frame was cancelled");

  // Even if the cancelled callback were to run, it must not dispatch.
  frames.fire();
  assert.equal(emitted.length, 1, "no stale dispatch after the gesture ended");
});

test("keyboard changes open a gesture and repeated boundaries close it once", () => {
  const frames = frameHarness();
  const order: string[] = [];
  const gesture = new EffectParamGesture({
    onUpdate: () => order.push("flush"),
    beginGesture: () => order.push("begin"),
    endGesture: () => order.push("end"),
    schedule: frames.schedule,
    cancel: frames.cancel,
  });
  gesture.change(update("blur", 3));
  gesture.begin();
  gesture.commit("keyboard");
  gesture.commit("duplicate");
  gesture.dispose();
  assert.deepEqual(order, ["begin", "flush", "end"]);
});

test("one drag is one undo entry: pointer-up, commit and unmount add no duplicates", () => {
  const trackId = Object.keys(engineStore.getState().tracks)[0];
  assert.ok(trackId, "the empty project has a track");
  const clipId = "clip-coalesce-" + Date.now();
  const effectId = "fx-coalesce-" + Date.now();

  engineStore.dispatch(
    addClip(
      {
        id: clipId,
        type: "video",
        trackId,
        name: "Clip",
        display: { from: 0, to: 4000 },
        trim: { from: 0, to: 4000 },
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
      } as never,
      trackId,
    ),
  );
  engineStore.dispatch(applyEffect(clipId, "brightness", { brightness: 0 }, effectId));
  // Forget the setup entries: only the drag may be recorded.
  engineStore.resetHistory();

  const frames = frameHarness();
  const gesture = new EffectParamGesture({
    onUpdate: (updates) => {
      // One state command per flushed batch, exactly like the panel.
      const params: Record<string, unknown> = {};
      for (const u of updates) params[u.paramKey] = u.value;
      engineStore.dispatch(updateEffectParams(clipId, effectId, params));
    },
    beginGesture: () => beginEffectDrag(),
    endGesture: (label) => endEffectDrag(label),
    schedule: frames.schedule,
    cancel: frames.cancel,
  });

  // A drag: pointer-down, five moves, pointer-up.
  gesture.begin();
  for (const value of [1, 2, 3, 4, 5]) gesture.change(update("brightness", value));
  frames.fire();
  gesture.commit("brightness");

  const state = engineStore.getState();
  const effect = state.clips[clipId].appliedEffects.find((e) => e.id === effectId);
  assert.equal(effect?.params.brightness, 5, "the released value is applied");

  // The teardown that follows a commit must not add a second entry.
  gesture.dispose("interrupted effect parameter gesture");

  assert.equal(engineStore.canUndo, true, "the drag is undoable");
  engineStore.undo();
  const afterUndo = engineStore
    .getState()
    .clips[clipId].appliedEffects.find((e) => e.id === effectId);
  assert.equal(
    afterUndo?.params.brightness,
    0,
    "ONE undo reverts the whole drag (the drag is one history entry)",
  );

  // A second undo must not exist for the same drag.
  engineStore.undo();
  const afterSecondUndo = engineStore
    .getState()
    .clips[clipId].appliedEffects.find((e) => e.id === effectId);
  assert.equal(
    afterSecondUndo?.params.brightness,
    0,
    "the drag produced exactly ONE history entry — no duplicate from commit/unmount",
  );

  engineStore.resetHistory();
});

test("the effect panel routes slider changes through the coalescer", () => {
  // The generic effect-parameter slider used to dispatch on every Radix
  // onValueChange. The panel must now queue the value and flush it on commit.
  const source = readFileSync(
    join(
      process.cwd(),
      "src/features/editor/panels/effect-controls-panel.tsx",
    ),
    "utf8",
  );
  assert.match(source, /gesture\.change\(\{/, "the slider must queue through the coalescer");
  assert.match(source, /gesture\.commit\(label\)/, "the commit must flush and close the batch");
  assert.match(
    source,
    /owned\?\.dispose\(/,
    "unmount must flush, cancel the frame and close the gesture",
  );
  assert.doesNotMatch(
    source,
    /handleParamChange\(ctrl\.key, v\)/,
    "the slider must not dispatch per mouse move any more",
  );
});
