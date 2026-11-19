/** VCS historical preview lifecycle: containment, isolation and exit. */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import {
  HISTORICAL_PREVIEW_AVAILABLE,
  exitHistoricalPreview,
  getHistoricalPreviewListenerCount,
  getHistoricalPreviewSnapshot,
  isHistoricalPreviewActive,
  subscribeHistoricalPreview,
  requestHistoricalPreview,
} from "../src/features/editor/history/historical-preview";
import {
  PreviewContextKind,
  evaluateFrame,
  setActiveBinding,
  type FrameIdentity,
} from "../src/features/editor/player/preview-context";
import type { HistoricalPreviewBinding } from "../src/features/editor/bridge/native-vcs-client";
import { isBlockedDuringPreview } from "../src/features/editor/preview-mode";
import { engineStore } from "../src/features/editor/engine/engine-core";

const ROOT = join(process.cwd(), "src", "features", "editor");

function binding(contextId: number): HistoricalPreviewBinding {
  return { version: 2, context_kind: 4, context_id: contextId, generation: 1, revision: 1, timebase_num: 30, timebase_den: 1 };
}

function histFrame(contextId: number, seq = 1): FrameIdentity {
  return { kind: PreviewContextKind.HistoricalVcs, context_id: contextId, generation: 1, revision: 1, sequence: seq, timestamp_us: 33333, frame_index: 1 };
}

async function enter() {
  return requestHistoricalPreview("version-04", {
    previewVersion: async () => ({ id: "historical" }),
    begin: async () => binding(77),
    frame: async () => ({ streamed: true }),
    end: async () => true,
    notify: () => {},
    currentPlayheadMs: () => 33.333,
    workingCommitId: () => "version-12",
  });
}

test("historical preview is enabled with the isolated renderer", () => {
  assert.equal(HISTORICAL_PREVIEW_AVAILABLE, true);
});

test("entering preview uses the isolated context, never live hydration", async () => {
  setActiveBinding({ version: 2, context_kind: 1, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
  const result = await enter();
  assert.equal(result.kind, "previewing");
  assert.equal(isHistoricalPreviewActive(), true);
  const view = getHistoricalPreviewSnapshot();
  assert.equal(view?.contextId, 77);
  assert.equal(view?.workingCommitId, "version-12");
  assert.equal(evaluateFrame(histFrame(77)), true);
  await exitHistoricalPreview({ end: async () => true, notify: () => {} });
  assert.equal(isHistoricalPreviewActive(), false);
  assert.equal(getHistoricalPreviewSnapshot(), null);
});

test("exit rejects late historical frames and restores live authority", async () => {
  setActiveBinding({ version: 2, context_kind: 1, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
  await enter();
  assert.equal(evaluateFrame(histFrame(77)), true);
  await exitHistoricalPreview({ end: async () => true, notify: () => {} });
  assert.equal(evaluateFrame(histFrame(77, 2)), false);
  assert.equal(evaluateFrame({ kind: PreviewContextKind.Live, context_id: 1, generation: 5, revision: 9, sequence: 1, timestamp_us: 0, frame_index: 0 }), true);
});

test("edits are blocked while historical preview is active", async () => {
  setActiveBinding({ version: 2, context_kind: 1, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
  await enter();
  let localCalls = 0;
  const dispatch = createEditorDispatcher(() => { localCalls++; }, {
    isShell: () => true,
    isAuthority: () => true,
    router: { dispatch: async () => true },
    reportError: () => {},
  });
  const outcome = await dispatch({ type: "ADD_TRACK", payload: {} } as never);
  assert.equal(outcome, false);
  assert.equal(localCalls, 0);
  await exitHistoricalPreview({ end: async () => true, notify: () => {} });
});

test("all mutation families are blocked during preview", async () => {
  setActiveBinding({ version: 2, context_kind: 1, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
  await enter();
  for (const type of ["ADD_TRACK", "UNDO", "REDO", "LOAD_PROJECT", "UPDATE_EFFECT"]) {
    assert.equal(isBlockedDuringPreview(type), true, `${type} must be blocked`);
  }
  assert.equal(isBlockedDuringPreview("SET_PLAYHEAD"), true);
  const tracksBefore = Object.keys(engineStore.getState().tracks).length;
  engineStore.dispatch({ type: "ADD_TRACK", payload: {} } as never);
  assert.equal(Object.keys(engineStore.getState().tracks).length, tracksBefore);
  await exitHistoricalPreview({ end: async () => true, notify: () => {} });
  assert.equal(isBlockedDuringPreview("ADD_TRACK"), false);
});

test("undo/redo/resetHistory are guarded at the store boundary", async () => {
  setActiveBinding({ version: 2, context_kind: 1, context_id: 1, generation: 5, revision: 9, timebase_num: 30, timebase_den: 1 });
  const store = engineStore as unknown as { past: unknown[]; future: unknown[] };
  const savedPast = store.past;
  const savedFuture = store.future;
  store.past = [{ kind: "snapshot", before: {}, command: { type: "ADD_TRACK" } }];
  store.future = [{ type: "ADD_TRACK" }];
  await enter();
  engineStore.undo();
  engineStore.redo();
  engineStore.resetHistory();
  assert.equal(store.past.length, 1);
  assert.equal(store.future.length, 1);
  await exitHistoricalPreview({ end: async () => true, notify: () => {} });
  store.past = savedPast;
  store.future = savedFuture;
});

test("repeated enter/exit leaves no active state or leaked listeners", async () => {
  const unsubscribe = subscribeHistoricalPreview(() => {});
  const baseline = getHistoricalPreviewListenerCount();
  for (let i = 0; i < 3; i++) {
    await enter();
    assert.equal(isHistoricalPreviewActive(), true);
    await exitHistoricalPreview({ end: async () => true, notify: () => {} });
    assert.equal(getHistoricalPreviewSnapshot(), null);
    assert.equal(getHistoricalPreviewListenerCount(), baseline);
  }
  unsubscribe();
  assert.equal(getHistoricalPreviewListenerCount(), baseline - 1);
});

test("handlePreview no longer hydrates the live store", () => {
  const src = readFileSync(join(ROOT, "history", "history-workspace-modal.tsx"), "utf8");
  const start = src.indexOf("const handlePreview");
  const end = src.indexOf("// Create Milestone action", start);
  const block = src.slice(start, end);
  assert.match(block, /requestHistoricalPreview/);
  assert.doesNotMatch(block, /hydrateFromNativeProject/);
  assert.doesNotMatch(block, /LOAD_PROJECT|resetHistory|syncStoreTruthToNativeClock|markNativeAudioStale/);
});

test("undo/redo and native router are guarded at their own boundaries", () => {
  const history = readFileSync(join(ROOT, "bridge", "native-history-actions.ts"), "utf8");
  assert.match(history, /isPreviewModeActive\(\)/);
  const driver = readFileSync(join(ROOT, "bridge", "native-content-driver.ts"), "utf8");
  assert.match(driver, /isBlockedDuringPreview/);
  const store = readFileSync(join(ROOT, "engine", "engine-core", "store.ts"), "utf8");
  assert.match(store, /isBlockedDuringPreview/);
});

test("every VCS mutation exits preview before hydrating live state", () => {
  for (const file of ["history-workspace-modal.tsx", "combine-dialog.tsx", "history-graph-tab.tsx"]) {
    const src = readFileSync(join(ROOT, "history", file), "utf8");
    assert.match(src, /isHistoricalPreviewActive\(\)/, `${file} must check preview`);
    assert.match(src, /exitHistoricalPreview\(\)/, `${file} must exit preview`);
  }
});

test("restores, rollback and switch branch keep their authoritative workflow", () => {
  const src = readFileSync(join(ROOT, "history", "history-workspace-modal.tsx"), "utf8");
  for (const name of ["handleRestore", "handleRollback", "handleSwitchBranch"]) {
    const start = src.indexOf(`const ${name}`);
    assert.ok(start >= 0, `${name} missing`);
    const block = src.slice(start, src.indexOf("\n  };", start));
    assert.match(block, /hydrateFromNativeProject/, `${name} must still hydrate`);
  }
});
