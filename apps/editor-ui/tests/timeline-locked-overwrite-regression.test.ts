import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { createEmptyProject, EngineStoreClass, type Clip, type Track } from "../src/features/editor/engine/engine-core";
import { moveClip } from "../src/features/editor/engine/commands";
import { planOverwriteCommands } from "../src/features/editor/timeline/timeline-overwrite";

function track(id: string, locked: boolean, clipIds: string[]): Track {
  return { id, name: id, type: "video", group: "video", order: 0, locked, muted: false, hidden: false, clipIds } as Track;
}

function clip(id: string, trackId: string, from: number, to: number, linkGroupId?: string): Clip {
  return {
    id, trackId, type: "video", name: id, display: { from, to }, trim: { from: 0, to: to - from },
    details: {}, transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
      flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
    appliedEffects: [], effectIds: [], keyframeIds: [], linkGroupId,
  } as Clip;
}

function project(locked: boolean, offset = 0) {
  const clips = {
    base: clip("base", "v1", 0, 4000, "linked"),
    companion: clip("companion", "a1", offset, 4000 + offset, "linked"),
    mover: clip("mover", "v1", 5000, 6000),
  };
  return { ...createEmptyProject(), clips, tracks: {
    v1: track("v1", false, ["base", "mover"]), a1: track("a1", locked, ["companion"]),
  } };
}

for (const offset of [0, 0.1, 100]) {
  test(`overwrite rejects a locked linked companion at offset ${offset}`, () => {
    const store = new EngineStoreClass(project(true, offset));
    const before = store.captureForBatch();
    store.beginBatch();
    store.dispatch(moveClip("mover", 1000, "v1"));
    assert.throws(() => store.dispatch({ type: "RESOLVE_OVERWRITE", payload: { clipIds: ["mover"] } }), /locked track/);
    store.cancelBatch(before);
    assert.deepEqual(store.getState().clips, before.clips);
    assert.deepEqual(store.getState().tracks, before.tracks);
  });
}

test("unlocked linked overwrite still splits both matching companions", () => {
  const p = project(false);
  const store = new EngineStoreClass(p);
  store.dispatch(moveClip("mover", 1000, "v1"));
  assert.doesNotThrow(() => planOverwriteCommands(store.getState(), ["mover"]));
  store.dispatch({ type: "RESOLVE_OVERWRITE", payload: { clipIds: ["mover"] } });
  const pieces = Object.values(store.getState().clips).filter(c => c.display.from === 2000);
  assert.equal(pieces.length, 2);
  assert.ok(pieces[0].linkGroupId && pieces[0].linkGroupId === pieces[1].linkGroupId);
});

test("linked overwrite uses the native sub-millisecond boundary rule", () => {
  const store = new EngineStoreClass(project(false, 0.1));
  store.dispatch(moveClip("mover", 1000, "v1"));
  store.dispatch({ type: "RESOLVE_OVERWRITE", payload: { clipIds: ["mover"] } });
  const clips = Object.values(store.getState().clips);
  assert.equal(clips.filter(c => c.display.from === 2000).length, 2);
  assert.equal(store.getState().clips.companion.display.to, 1000);
});

test("linked overwrite excludes companions at the epsilon boundary", () => {
  const store = new EngineStoreClass(project(false, 0.5));
  store.dispatch(moveClip("mover", 1000, "v1"));
  store.dispatch({ type: "RESOLVE_OVERWRITE", payload: { clipIds: ["mover"] } });
  assert.deepEqual(store.getState().clips.companion.display, { from: 0.5, to: 4000.5 });
});

const boundaryFixtures = JSON.parse(readFileSync(new URL(
  "../../../rust/engine/crates/octavius-core/tests/fixtures/timeline-linked-boundaries.json", import.meta.url,
), "utf8")) as Array<{ name: string; startOffset: number; endOffset: number; sameGroup: boolean; matches: boolean }>;

for (const fixture of boundaryFixtures) {
  test(`shared linked boundary fixture: ${fixture.name}`, () => {
    const p = project(false, fixture.startOffset);
    p.clips.companion.display = { from: fixture.startOffset, to: 4000 + fixture.endOffset };
    if (!fixture.sameGroup) p.clips.companion.linkGroupId = "unrelated";
    const store = new EngineStoreClass(p);
    store.dispatch(moveClip("mover", 1000, "v1"));
    store.dispatch({ type: "RESOLVE_OVERWRITE", payload: { clipIds: ["mover"] } });
    assert.equal(store.getState().clips.companion.display.to, fixture.matches ? 1000 : 4000 + fixture.endOffset);
  });
}
