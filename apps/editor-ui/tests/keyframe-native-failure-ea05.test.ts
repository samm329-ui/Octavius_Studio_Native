import assert from "node:assert/strict";
import { test } from "node:test";
import * as React from "react";
import { renderToString } from "react-dom/server";
import { getKeyframesDirect, useKeyframeStore } from "../src/features/editor/store/use-keyframe-store";
import { drainPendingNativeDispatches } from "../src/features/editor/bridge/dispatch-facade";
import { installKeyframeTransport } from "./helpers/native-keyframe-transport";

test("a native decline never creates a local keyframe", async () => {
  const transport = installKeyframeTransport(false);
  const originalError = console.error;
  console.error = () => {};
  let ops!: ReturnType<typeof useKeyframeStore>;
  function Probe() { ops = useKeyframeStore(); return null; }
  try {
    renderToString(React.createElement(Probe));
    ops.addKeyframe("missing", "opacity", 100, 0.5);
    assert.equal(await drainPendingNativeDispatches(), false);
    assert.equal(getKeyframesDirect().missing, undefined);
    assert.equal(transport.commands.length, 1);
  } finally {
    console.error = originalError;
    transport.restore();
  }
});
