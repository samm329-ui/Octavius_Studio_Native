/**
 * tests/split-time-parity.test.ts
 *
 * Split partition invariants, separate from reverse-seek semantics.
 * A split must partition the source range exactly: the pieces' trims are
 * contiguous and their total duration equals the original.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import type { Clip } from "../src/features/editor/engine/engine-core";
import { addClip, splitClip } from "../src/features/editor/engine/commands";
import { withNativeTestStore } from "./native-store-probe-fixture";

const TRANSFORM = {
  x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
  flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
};

function makeClip(id: string, trackId: string, reverse: boolean): Clip {
  return {
    id,
    trackId,
    type: "video",
    name: id,
    display: { from: 0, to: 4000 },
    trim: { from: 0, to: 4000 },
    details: { opacity: 100, ...(reverse ? { reverse: true } : {}) },
    transform: TRANSFORM,
    sourceDuration: 10,
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
}

async function splitAndCheck(reverse: boolean) {
  await withNativeTestStore(async (store) => {
    const track = Object.values((await store.project()).tracks).find((t) => t.type === "video");
    assert.ok(track, "empty project must have a video track");
    await store.dispatch(addClip(makeClip("c1", track.id, reverse), track.id));
    await store.dispatch(splitClip("c1", 1500));

    const pieces = Object.values((await store.project()).clips).sort((a, b) => a.display.from - b.display.from);
    assert.equal(pieces.length, 2, "split must produce two pieces");
    const [first, second] = pieces;

    // Partition invariant: total source duration is preserved.
    const total = pieces.reduce((sum, c) => sum + (c.trim.to - c.trim.from), 0);
    assert.ok(Math.abs(total - 4000) < 1e-6, `trims must partition the source, got ${total}`);

    // The pieces meet at exactly one boundary with no gap or overlap.
    const meets =
      Math.abs(first.trim.to - second.trim.from) < 1e-6 ||
      Math.abs(first.trim.from - second.trim.to) < 1e-6;
    assert.ok(meets, `pieces must meet at the boundary: ${JSON.stringify([first.trim, second.trim])}`);

    if (!reverse) {
      assert.equal(first.trim.from, 0);
      assert.equal(second.trim.to, 4000);
    } else {
      // Reverse playback consumes the source from its end: the earlier
      // displayed piece owns the tail of the source range.
      assert.equal(first.trim.to, 4000, "reverse: first displayed piece owns the source end");
      assert.equal(second.trim.from, 0, "reverse: last displayed piece owns the source start");
    }
  });
}

const requiresNative = { skip: !process.env.OCTAVIUS_STORE_PROBE };
test("split partitions the source range - forward", requiresNative, () => splitAndCheck(false));
test("split partitions the source range - reverse", requiresNative, () => splitAndCheck(true));
