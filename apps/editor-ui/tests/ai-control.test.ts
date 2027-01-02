/**
 * Tests for Phase 2: control tools (selection/playhead/undo/redo/track/link) and the
 * descriptive approval generator. Run with: node --import tsx --test tests/ai-control.test.ts
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { engineStore, type Clip } from "../src/features/editor/engine/engine-core";
import { buildEditorTools } from "../src/features/editor/ai/tools/registry";
import { describePendingAction } from "../src/features/editor/ai/tools/approval-describe";
import { nativeAiTest, seedNativeAiProject, settleNativeAiProjection } from "./ai-native-fixture";

function setEngineState(partial: Record<string, unknown>) {
  (engineStore as unknown as { state: Record<string, unknown> }).state = {
    clips: {},
    uploads: [],
    folders: [],
    tracks: {},
    sequences: {},
    transitions: {},
    timelineMarkers: [],
    keyframesByClip: {},
    ui: { selection: [], playheadTime: 0 },
    ...partial,
  };
}

function clip(id: string, name: string, trackId: string, from: number, to: number): Clip {
  return {
    id,
    name,
    type: "video",
    trackId,
    display: { from, to },
    trim: { from: 0, to: to - from },
    transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  } as Clip;
}

const tools = buildEditorTools();

const testExecOptions = {
  toolCallId: "test-call",
  messages: [],
  context: undefined,
};

async function executeTool<T = Record<string, unknown>>(
  tool: { execute?: (input: any, options: any) => Promise<unknown> } | undefined,
  input: Record<string, unknown> = {},
): Promise<T> {
  if (!tool || typeof tool.execute !== "function") {
    throw new Error("Tool has no execute function");
  }
  const result = (await tool.execute(input, testExecOptions)) as T;
  await settleNativeAiProjection();
  return result;
}

test("select_clip resolves and sets selection", async () => {
  setEngineState({ clips: { c1: clip("c1", "Interview", "tV1", 0, 10000) } });
  const r = await executeTool<{ ok: boolean }>(tools.select_clip, { clipId: "c1" });
  assert.equal(r.ok, true);
  assert.equal(engineStore.getState().ui?.selection?.[0], "c1");
});

test("set_playhead moves the playhead and verifies", async () => {
  setEngineState({});
  const r = await executeTool<{ ok: boolean }>(tools.set_playhead, { timeMs: 5000 });
  assert.equal(r.ok, true);
  assert.equal(engineStore.getState().ui?.playheadTime, 5000);
});

nativeAiTest("duplicate_clip creates a new clip", async () => {
  await seedNativeAiProject({
    clips: { c1: clip("c1", "Interview", "tV1", 0, 10000) },
    tracks: { tV1: { id: "tV1", type: "video", group: "video", name: "V1", order: 0, clipIds: ["c1"] } as never },
    rootSequenceId: "seq1",
    sequences: { seq1: { id: "seq1", name: "Main", duration: 10000, fps: 30, canvas: { width: 1920, height: 1080 }, trackIds: ["tV1"] } as never },
  });
  const r = await executeTool<{ ok: boolean; newClipId?: string }>(tools.duplicate_clip, { clipId: "c1" });
  assert.equal(r.ok, true);
  assert.ok(r.newClipId && r.newClipId !== "c1");
  assert.ok(engineStore.getState().clips[r.newClipId as string]);
});

nativeAiTest("clear_markers removes all markers", async () => {
  await seedNativeAiProject({
    timelineMarkers: [
      { id: "m1", timeMs: 1000, label: "", color: "color1", type: "sequence" },
      { id: "m2", timeMs: 2000, label: "", color: "color2", type: "sequence" },
    ],
  });
  const r = await executeTool<{ ok: boolean; removed?: number }>(tools.clear_markers, {});
  assert.equal(r.ok, true);
  assert.equal(r.removed, 2);
  assert.equal((engineStore.getState().timelineMarkers ?? []).length, 0);
});

test("describePendingAction says what will happen (resolved name)", () => {
  setEngineState({ clips: { c1: clip("c1", "Interview", "tV1", 0, 10000) } });
  assert.equal(describePendingAction("delete_clip", { clipId: "c1" }), 'Delete "Interview" from the timeline?');
});

test("describePendingAction resolves collection refs", () => {
  setEngineState({
    clips: { c1: clip("c1", "Interview", "tV1", 0, 10000), c2: clip("c2", "Broll", "tV1", 10000, 20000) },
    ui: { selection: [], playheadTime: 5000 },
  });
  const d = describePendingAction("delete_clip", { clipId: "all clips after the playhead" });
  assert.ok(d && d.startsWith("Delete 1 clips"));
});

test("describePendingAction falls back to null for unknown tools", () => {
  assert.equal(describePendingAction("some_future_tool", {}), null);
});

test("describePendingAction for add_marker includes time", () => {
  assert.equal(describePendingAction("add_marker", { timeMs: 32000 }), "Add a marker at 32000ms?");
});
