// Run from apps/editor-ui with node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-overwrite-reverse.mjs
import assert from "node:assert/strict";
import { planOverwriteCommands } from "../../apps/editor-ui/src/features/editor/timeline/timeline-overwrite.ts";

const state = {
  tracks: { v: { id: "v", locked: false } },
  clips: {
    reverse: { id: "reverse", trackId: "v", display: { from: 0, to: 1000 }, trim: { from: 100, to: 1100 }, details: { reverse: true, speed: 1 } },
    moved: { id: "moved", trackId: "v", display: { from: 200, to: 400 }, trim: { from: 0, to: 200 }, details: {} },
  },
  keyframesByClip: {},
};
const commands = planOverwriteCommands(state, ["moved"]);
const head = commands.find(c => c.type === "UPDATE_CLIP" && c.payload.clipId === "reverse" && c.payload.trim);
const tail = commands.find(c => c.type === "ADD_CLIP");
assert.ok(head && tail, "planner must emit head and tail");
const actual = {headTrim: head.payload.trim, tailTrim: tail.payload.clip.trim};
const expected = {headTrim: {from: 900, to: 1100}, tailTrim: {from: 100, to: 700}};
console.log(JSON.stringify({actual, expected}, null, 2));
assert.deepEqual(actual, {headTrim: {from: 1100, to: 900}, tailTrim: {from: 700, to: 1100}});
assert.notDeepEqual(actual, expected);
