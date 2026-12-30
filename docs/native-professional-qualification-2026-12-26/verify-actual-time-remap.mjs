// Run from apps/editor-ui with node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-actual-time-remap.mjs
import { computeSourceTimeAtFrame } from "../../apps/editor-ui/src/features/editor/engine/keyframe-engine/index.ts";
import assert from "node:assert/strict";
const track = {
  property: "timeRemap", defaultValue: 100,
  keyframes: [
    {id:"a", time:0, value:0, interpolation:"ease-in-out"},
    {id:"b", time:1000, value:100, interpolation:"linear"},
  ],
};
const at500 = computeSourceTimeAtFrame(track, 500, 16);
const at1000 = computeSourceTimeAtFrame(track, 1000, 16);
console.log({ actualTypeScriptAt500: at500, actualTypeScriptAt1000: at1000, independentReferenceAt500: 85.625 });
// This assertion records the current defect, not the desired acceptance result.
assert.ok(Math.abs(at500 - 250) < 1e-8);
assert.ok(Math.abs(at1000 - 500) < 1e-8);
