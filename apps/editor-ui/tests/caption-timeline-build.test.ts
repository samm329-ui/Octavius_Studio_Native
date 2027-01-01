import { test } from "node:test";
import assert from "node:assert/strict";
import { buildCaptionClips, captionPlacementFromClip } from "../src/features/editor/captions/caption-timeline";

test("caption placement validates persisted speed", () => {
  assert.throws(() => captionPlacementFromClip({
    display: {from: 0, to: 1000}, trim: {from: 0, to: 1000}, details: {playbackRate: NaN}
  }), /playbackRate/i);
});

test("native planner receives the source layers and returns its result", async () => {
  const previous = Object.getOwnPropertyDescriptor(globalThis, "window");
  const args = {layers: [{startMs: 0, endMs: 200, words: [{text: "hi", startMs: 0, endMs: 200}]}],
    wordsPerLine: 3, timelineOffsetMs: 1000};
  let call: unknown[] = [];
  const result = [{id: "native", from: 1000, to: 1200, text: "hi", words: []}];
  Object.defineProperty(globalThis, "window", {configurable: true, value: {
    __TAURI_INTERNALS__: {invoke: async (...args: unknown[]) => { call = args; return result; }}
  }});
  try {
    assert.deepEqual(await buildCaptionClips(args), result);
    assert.deepEqual(call, ["octavius_caption_plan", {request: args}]);
    await assert.rejects(buildCaptionClips({...args, timelineOffsetMs: NaN}), /offset/i);
  } finally {
    if (previous) Object.defineProperty(globalThis, "window", previous);
    else Reflect.deleteProperty(globalThis, "window");
  }
});
