import assert from "node:assert/strict";
import { test } from "node:test";
import * as React from "react";
import { renderToString } from "react-dom/server";
import { useKeyframeStore } from "../src/features/editor/store/use-keyframe-store";
import { drainPendingNativeDispatches } from "../src/features/editor/bridge/dispatch-facade";
import { installKeyframeTransport } from "./helpers/native-keyframe-transport";

test("keyframe controls send one native semantic command per edit", async () => {
  const transport = installKeyframeTransport();
  let ops!: ReturnType<typeof useKeyframeStore>;
  function Probe() { ops = useKeyframeStore(); return null; }
  try {
    renderToString(React.createElement(Probe));
    ops.addKeyframe("clip", "opacity", 100, 0.5);
    await drainPendingNativeDispatches();
    ops.moveKeyframe("clip", "opacity", "key", 200);
    await drainPendingNativeDispatches();
    ops.updateHandle("clip", "opacity", "key", "out", 0.3, 0.2);
    await drainPendingNativeDispatches();
    ops.removeKeyframe("clip", "opacity", "key");
    await drainPendingNativeDispatches();
    assert.deepEqual(transport.commands.map(c => c.type), [
      "EDIT_KEYFRAME", "EDIT_KEYFRAME", "EDIT_KEYFRAME", "KEYFRAME_REMOVE",
    ]);
    assert.deepEqual((transport.commands[2].payload as { patch: unknown }).patch, { outHandle: [0.3, 0.2] });
  } finally { transport.restore(); }
});
