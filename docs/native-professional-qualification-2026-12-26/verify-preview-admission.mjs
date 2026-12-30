import assert from "node:assert/strict";
import { setActiveBinding, evaluateFrame, noteFramePresented, fenceObsoleteGeneration,
  getObservedPreviewIdentity, clearPreviewAuthority, setHistoricalPreviewContext,
  exitHistoricalPreviewContext } from "../../apps/editor-ui/src/features/editor/player/preview-context.ts";

const binding = { version:2, context_kind:1, context_id:23, generation:7, revision:42,
  timebase_num:1, timebase_den:30 };
const frame = { kind:2, context_id:23, generation:7, revision:42, sequence:99,
  timestamp_us:-123456, frame_index:1234 };
setActiveBinding(binding);
assert.equal(evaluateFrame(frame), true);
noteFramePresented(frame);
assert.equal(evaluateFrame(frame), false);
for (const delta of [{context_id:24}, {kind:4}, {revision:41,sequence:100},
  {generation:6,sequence:100}, {sequence:98}]) {
  assert.equal(evaluateFrame({...frame,...delta}), false, JSON.stringify(delta));
}
fenceObsoleteGeneration();
assert.equal(evaluateFrame({...frame,sequence:100}), false);
const next = {...frame,generation:8,revision:43,sequence:101};
assert.equal(evaluateFrame(next), true);
noteFramePresented(next);
assert.equal(evaluateFrame({...next,sequence:102}), true);
assert.deepEqual(getObservedPreviewIdentity(), {contextId:23,kind:1,generation:8,revision:43,sequence:101});

setActiveBinding({...binding,context_kind:5,context_id:55,generation:1,revision:1},"source");
const source = {...frame,kind:5,context_id:55,generation:1,revision:1,sequence:1};
assert.equal(evaluateFrame(source,"source"), true);
assert.equal(evaluateFrame(source,"program"), false);
assert.equal(evaluateFrame(next,"source"), false);
noteFramePresented(source,"source");
setHistoricalPreviewContext(88);
const historic = {...frame,kind:4,context_id:88,generation:1,revision:1,sequence:1};
assert.equal(evaluateFrame(historic), true);
assert.equal(evaluateFrame(next), false);
noteFramePresented(historic);
exitHistoricalPreviewContext();
assert.equal(evaluateFrame({...next,sequence:100}), false);
assert.equal(evaluateFrame({...next,sequence:102}), true);
clearPreviewAuthority();
assert.equal(evaluateFrame({...next,sequence:103}), false);
console.log("Preview admission: identity, ordering, fence, monitor isolation and historical restoration passed");
