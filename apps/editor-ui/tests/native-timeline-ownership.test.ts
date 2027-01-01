import assert from "node:assert/strict";
import { test } from "node:test";
import { createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import { EngineStoreClass, createEmptyProject, type EditorCommand } from "../src/features/editor/engine/engine-core";

const commands: EditorCommand[] = [
  { type: "SOURCE_INSERT", payload: { clips: [], atMs: 0 } },
  { type: "SOURCE_OVERWRITE", payload: { clips: [] } },
  { type: "RIPPLE_DELETE", payload: { regions: [{ from: 10, to: 20 }], scope: { mode: "all-unlocked" }, preserveLinkedSync: true } },
  { type: "CLOSE_GAPS" },
  { type: "ADD_EDIT_ALL", payload: { timeMs: 100 } },
  { type: "SPLIT_CLIP", payload: { clipId: "c", splitTimeMs: 100 } },
  { type: "TRIM_CLIP_EDGE", payload: { clipId: "c", edge: "left", newTrim: { from: 10, to: 100 }, ripple: false } },
  { type: "RESOLVE_OVERWRITE", payload: { clipIds: ["c"] } },
  { type: "SET_CLIP_SPEED", payload: { clipIds: ["c"], speed: 200 } },
  { type: "MAKE_SUBCLIP", payload: { clipId: "c", fromMs: 10, toMs: 20, name: "Part" } },
  { type: "EXTRACT_AUDIO", payload: { clipId: "c" } },
  { type: "PASTE_INSERT", payload: { playheadMs: 100 } },
];

test("content intents go directly to the native router without local execution", async () => {
  const sent: EditorCommand[] = [];
  const dispatch = createEditorDispatcher(() => { throw new Error("local content execution"); }, {
    isShell: () => true, isAuthority: () => true,
    router: { dispatch: async command => { sent.push(command); return true; } },
    reportError: error => { throw error; },
  });
  for (const command of commands) assert.equal(await dispatch(command), true);
  assert.deepEqual(sent, commands);
});

test("gesture feedback is discarded without changing the native projection", () => {
  const p = createEmptyProject();
  const trackId = Object.keys(p.tracks)[0];
  p.clips.c = {
    id: "c", type: "video", trackId, name: "c", display: { from: 0, to: 1000 },
    trim: { from: 0, to: 1000 }, details: {}, transform: {} as never,
    appliedEffects: [], effectIds: [], keyframeIds: [],
  };
  const store = new EngineStoreClass(p);
  store.preview({ type: "MOVE_CLIP", payload: { clipId: "c", newStart: 500 } });
  assert.equal(store.getState().clips.c.display.from, 500);
  assert.equal(p.clips.c.display.from, 0);
  store.clearPreview();
  assert.equal(store.getState().clips.c.display.from, 0);
});

test("ripple preview requests native planning and projects its maps for display", async () => {
  const { getRipplePreview } = await import("../src/features/editor/timeline/ripple-preview");
  const prior = Object.getOwnPropertyDescriptor(globalThis, "window");
  const calls: unknown[] = [];
  Object.defineProperty(globalThis, "window", { configurable: true, value: {
    __TAURI_INTERNALS__: { invoke: async (command: string, args: unknown) => {
      calls.push([command, args]);
      return {
        fence: { epoch: "e", revision: 2 }, regions: [{ from: 10, to: 20 }],
        scope: { explicitTrackIds: [], implicitLinkedTrackIds: [], blockedTrackIds: [], effectiveTrackIds: [], warnings: [] },
        deletes: [], updates: {}, creates: [], splitNewIdsByOriginal: {}, moves: { c: 30 },
        blocked: [], warnings: [], summary: { removedMs: 10 }, valid: true, validationErrors: [],
      };
    } },
  } });
  try {
    const plan = await getRipplePreview([{ from: 10, to: 20 }]);
    assert.deepEqual(calls, [["octavius_ripple_preview", {
      regions: [{ from: 10, to: 20 }], scope: { mode: "all-unlocked" }, preserveLinkedSync: true,
    }]]);
    assert.equal(plan?.moves.get("c"), 30);
    assert.equal(plan?.fence.revision, 2);
  } finally {
    if (prior) Object.defineProperty(globalThis, "window", prior);
    else Reflect.deleteProperty(globalThis, "window");
  }
});
