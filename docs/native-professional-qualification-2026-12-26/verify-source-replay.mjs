// Run from apps/editor-ui with node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-source-replay.mjs
import { replayRecordedBatch } from "../../apps/editor-ui/src/features/editor/engine/audio-range-replay.ts";
import assert from "node:assert/strict";
const calls = [];
await replayRecordedBatch([{type:"ADD_CLIP",payload:{}}], new Map(), {
  fetchNativeClips: async () => ({}),
  beginBatch: async () => { calls.push("begin"); return null; },
  dispatchNative: async () => { calls.push("unsent"); return null; },
  endBatch: async () => { calls.push("end"); return null; },
  cancelBatch: async () => { calls.push("cancel"); return null; },
});
assert.deepEqual(calls, ["begin","unsent","end"]);
console.log("Replay resolved normally after an unsent native command", calls);
