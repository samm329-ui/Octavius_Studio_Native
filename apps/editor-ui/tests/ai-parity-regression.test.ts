import { test } from "node:test";
import assert from "node:assert/strict";

import { parseSlashCommand } from "../src/features/editor/ai/slash-commands";
import { executeEditorTool as executeNativeTool, getEditorTool } from "../src/features/editor/ai/tools/run-tool";
import { buildEditorTools } from "../src/features/editor/ai/tools/registry";
import { CAPABILITIES } from "../src/features/editor/ai/capability-map";
import { engineStore } from "../src/features/editor/engine";
import { nativeAiTest, seedNativeAiProject, settleNativeAiProjection } from "./ai-native-fixture";

async function setEngineState(partial: Record<string, unknown> = {}) {
  await seedNativeAiProject(partial as never);
}
async function defaultProjectTracks() {
  await setEngineState({
    tracks: {
      v1: { id: "v1", type: "video", group: "video", name: "V1", order: 0, clipIds: [] },
      a1: { id: "a1", type: "audio", group: "audio", name: "A1", order: 1, clipIds: [] },
    },
  });
}
async function executeEditorTool(name: string, args: Record<string, unknown>) {
  const result = await executeNativeTool(name, args);
  await settleNativeAiProjection();
  return result;
}

function newTracksOnly() {
  const state = engineStore.getState();
  return Object.values(state.tracks).filter((t: any) => t.id !== "v1" && t.id !== "a1") as any[];
}

// ── THE duplicate-track bug class ─────────────────────────────────────────────

nativeAiTest("REGRESSION: /track audio via slash path creates A2 (not V1)", async () => {
  await defaultProjectTracks();
  const cmd = parseSlashCommand("/track audio");
  assert.equal(cmd?.kind, "tool");
  if (cmd?.kind !== "tool") return;
  assert.equal(cmd.name, "add_track");
  assert.equal(cmd.args.type, "audio");
  const res = await executeEditorTool(cmd.name, cmd.args);
  assert.equal(res.ok, true, JSON.stringify(res));
  const t = newTracksOnly()[0];
  assert.equal(t.name, "A2");
  assert.equal(t.type, "audio");
  assert.equal(t.group, "audio");
  assert.equal(t.order, 2); // after A1's order 1, per-group
});

nativeAiTest("REGRESSION: /track video via slash path creates V2 (not another V1)", async () => {
  await defaultProjectTracks();
  const cmd = parseSlashCommand("/track video");
  if (cmd?.kind !== "tool") return;
  const res = await executeEditorTool(cmd.name, cmd.args);
  assert.equal(res.ok, true);
  const t = newTracksOnly()[0];
  assert.equal(t.name, "V2");
  assert.equal(t.type, "video");
  assert.equal(t.group, "video");
});

nativeAiTest("REGRESSION: bare /track defaults to video V2", async () => {
  await defaultProjectTracks();
  const cmd = parseSlashCommand("/track");
  if (cmd?.kind !== "tool") return;
  const res = await executeEditorTool(cmd.name, cmd.args);
  assert.equal(res.ok, true);
  assert.equal(newTracksOnly()[0].name, "V2");
});

nativeAiTest("REGRESSION: add_track chat path V1 -> V2 with correct per-group order", async () => {
  await defaultProjectTracks();
  const res = await executeEditorTool("add_track", { type: "video" });
  assert.equal(res.ok, true);
  const t = newTracksOnly()[0];
  assert.equal(t.name, "V2");
  assert.equal(t.order, 1); // max order in VIDEO group (V1=0) + 1
});

nativeAiTest("REGRESSION: add_track with explicit custom name still gets a free order", async () => {
  await defaultProjectTracks();
  const res = await executeEditorTool("add_track", { type: "video", name: "Interviews" });
  assert.equal(res.ok, true);
  const t = newTracksOnly()[0];
  assert.equal(t.name, "Interviews");
  assert.equal(t.order, 1); // NOT 0 — no collision with V1
});

nativeAiTest("REGRESSION: second add_track never duplicates a name (V2 then V3)", async () => {
  await defaultProjectTracks();
  await executeEditorTool("add_track", { type: "video" });
  await executeEditorTool("add_track", { type: "video" });
  const names = newTracksOnly().map((t) => t.name).sort();
  assert.deepEqual(names, ["V2", "V3"]);
});

nativeAiTest("REGRESSION: add_track with unknown type is rejected, not silently defaulted", async () => {
  await defaultProjectTracks();
  const res = await executeEditorTool("add_track", { type: "submarine" });
  assert.equal(res.ok, false);
  assert.match(String((res.result as any)?.error ?? res.error ?? ""), /type/i);
  assert.equal(newTracksOnly().length, 0);
});

// ── insert_track / renumber ───────────────────────────────────────────────────

nativeAiTest("insert_track below V1 lands adjacent and renumbers auto names", async () => {
  await defaultProjectTracks();
  const res = await executeEditorTool("insert_track", { trackId: "v1", position: "below", type: "video" });
  assert.equal(res.ok, true, JSON.stringify(res));
  const t = newTracksOnly()[0];
  assert.equal(t.order, 1); // between V1(0) and nothing else
});

nativeAiTest("insert_track preserves custom-named tracks", async () => {
  await defaultProjectTracks();
  await executeEditorTool("add_track", { type: "video", name: "Interviews" });
  const res = await executeEditorTool("insert_track", { trackId: "v1", position: "below", type: "video" });
  assert.equal(res.ok, true);
  const names = newTracksOnly().map((t) => t.name);
  assert.ok(names.includes("Interviews"), "custom name must survive renumbering");
});

// ── schema enforcement on the slash path ──────────────────────────────────────

nativeAiTest("schema enforcement: invalid enum arg is rejected before execute", async () => {
  await defaultProjectTracks();
  const res = await executeEditorTool("add_track", { type: 12345 });
  assert.equal(res.ok, false);
  assert.match(String(res.error ?? ""), /Invalid arguments/i);
  assert.equal(newTracksOnly().length, 0);
});

test("schema enforcement: required args must be present (trim_clip with no times)", async () => {
  const res = await executeEditorTool("trim_clip", {});
  assert.equal(res.ok, false);
  assert.match(String(res.error ?? ""), /Invalid arguments/i);
});

// ── volume / opacity unit normalization ───────────────────────────────────────

function clipWithTransform(id: string) {
  return {
    id,
    type: "video",
    trackId: "v1",
    name: id,
    display: { from: 0, to: 5000 },
    trim: { from: 0, to: 5000 },
    transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
}

nativeAiTest("volume 1.5 (0-2 convention) clamps to the engine max of 100 percent", async () => {
  await defaultProjectTracks();
  await setEngineState({ clips: { c1: clipWithTransform("c1") } });
  const res = await executeEditorTool("update_clip_properties", { clipId: "c1", volume: 1.5 });
  assert.equal(res.ok, true, JSON.stringify(res));
  const stored = engineStore.getState().clips.c1.details.volume;
  assert.equal(stored, 100);
  assert.equal((res.result as any).changes.volumePercent, 100);
});

nativeAiTest("volume above 2 is rejected by schema (matches UI slider max)", async () => {
  await defaultProjectTracks();
  await setEngineState({ clips: { c1: clipWithTransform("c1") } });
  const res = await executeEditorTool("update_clip_properties", { clipId: "c1", volume: 3 });
  assert.equal(res.ok, false);
});

nativeAiTest("volume speaks ONLY 0-2 (percent values like 50 are rejected)", async () => {
  await defaultProjectTracks();
  await setEngineState({ clips: { c1: clipWithTransform("c1") } });
  const res = await executeEditorTool("update_clip_properties", { clipId: "c1", volume: 50 });
  assert.equal(res.ok, false);
});

nativeAiTest("opacity 50 (percent convention) is stored as 0.5 (engine 0-1)", async () => {
  await defaultProjectTracks();
  await setEngineState({ clips: { c1: clipWithTransform("c1") } });
  const res = await executeEditorTool("update_clip_properties", { clipId: "c1", opacity: 50 });
  assert.equal(res.ok, true);
  assert.equal(engineStore.getState().clips.c1.transform.opacity, 0.5);
});

nativeAiTest("opacity 0.5 (0-1 convention) is stored as 0.5", async () => {
  await defaultProjectTracks();
  await setEngineState({ clips: { c1: clipWithTransform("c1") } });
  const res = await executeEditorTool("update_clip_properties", { clipId: "c1", opacity: 0.5 });
  assert.equal(res.ok, true);
  assert.equal(engineStore.getState().clips.c1.transform.opacity, 0.5);
});

// ── merge validation ──────────────────────────────────────────────────────────

nativeAiTest("merge_clips rejects non-adjacent clips", async () => {
  await defaultProjectTracks();
  const a = clipWithTransform("a"); a.display = { from: 0, to: 1000 };
  const b = clipWithTransform("b"); b.display = { from: 3000, to: 4000 };
  await setEngineState({ clips: { a, b } });
  const res = await executeEditorTool("merge_clips", { clipIds: ["a", "b"] });
  assert.equal(res.ok, false);
  assert.match(String((res.result as any)?.error ?? ""), /adjacent/i);
});

nativeAiTest("merge_clips rejects different tracks", async () => {
  await defaultProjectTracks();
  const a = clipWithTransform("a"); a.display = { from: 0, to: 1000 }; a.trackId = "v1";
  const b = clipWithTransform("b"); b.display = { from: 1000, to: 2000 }; b.trackId = "a1";
  await setEngineState({ clips: { a, b } });
  const res = await executeEditorTool("merge_clips", { clipIds: ["a", "b"] });
  assert.equal(res.ok, false);
  assert.match(String((res.result as any)?.error ?? ""), /same track/i);
});

// ── markers ───────────────────────────────────────────────────────────────────

nativeAiTest("update_marker changes time and label", async () => {
  await defaultProjectTracks();
  await setEngineState({ timelineMarkers: [{ id: "m1", timeMs: 1000, label: "old", color: "color1", type: "sequence" }] });
  const res = await executeEditorTool("update_marker", { markerId: "m1", timeMs: 2500, label: "beat" });
  assert.equal(res.ok, true, JSON.stringify(res));
  const m = engineStore.getState().timelineMarkers[0];
  assert.equal(m.timeMs, 2500);
  assert.equal(m.label, "beat");
});

nativeAiTest("goto_next_marker / goto_previous_marker move the playhead", async () => {
  await defaultProjectTracks();
  await setEngineState({
    clips: { c1: { ...clipWithTransform("c1"), display: { from: 0, to: 6000 }, trim: { from: 0, to: 6000 } } },
    timelineMarkers: [
      { id: "m1", timeMs: 1000, label: "a", color: "color1", type: "sequence" },
      { id: "m2", timeMs: 5000, label: "b", color: "color1", type: "sequence" },
    ],
    ui: { selection: [], playheadTime: 2000 },
  });
  const next = await executeEditorTool("goto_next_marker", {});
  assert.equal(next.ok, true, JSON.stringify({ next, ui: engineStore.getState().ui.playheadTime, markers: engineStore.getState().timelineMarkers }));
  assert.equal(engineStore.getState().ui.playheadTime, 5000);
  const prev = await executeEditorTool("goto_previous_marker", {});
  assert.equal(prev.ok, true);
  assert.equal(engineStore.getState().ui.playheadTime, 1000);
});

// ── keyframes ─────────────────────────────────────────────────────────────────

nativeAiTest("set_keyframe writes a keyframe track and verifies", async () => {
  await defaultProjectTracks();
  await setEngineState({ clips: { c1: clipWithTransform("c1") } });
  const res = await executeEditorTool("set_keyframe", { clipId: "c1", property: "scale", value: 130, timeMs: 1000, interpolation: "linear" });
  assert.equal(res.ok, true, JSON.stringify(res));
  const track = engineStore.getState().keyframesByClip.c1.scale;
  assert.ok(track);
  assert.equal(track.keyframes[0].time, 1000);
  assert.equal(track.keyframes[0].value, 130);
});

nativeAiTest("set_keyframe at the playhead defaults to clip-local time", async () => {
  await defaultProjectTracks();
  await setEngineState({
    clips: { c1: { ...clipWithTransform("c1"), display: { from: 2000, to: 7000 } } },
    ui: { selection: [], playheadTime: 3500 },
  });
  const res = await executeEditorTool("set_keyframe", { clipId: "c1", property: "opacity", value: 0.5 });
  assert.equal(res.ok, true);
  assert.equal(engineStore.getState().keyframesByClip.c1.opacity.keyframes[0].time, 1500);
});

// ── teaching tool ─────────────────────────────────────────────────────────────

test("explain_editor returns grounded answers for known topics", async () => {
  const res = await executeEditorTool("explain_editor", { topic: "keyframes" });
  assert.equal(res.ok, true);
  const r = (res.result as any);
  assert.equal(r.found, true);
  assert.ok(r.topics[0].what.length > 20);
  assert.ok(r.topics[0].agentCommands.includes("set_keyframe"));
});

test("explain_editor handles unknown topics gracefully", async () => {
  const res = await executeEditorTool("explain_editor", { topic: "quantum chromodynamics" });
  assert.equal(res.ok, true);
  assert.equal((res.result as any).found, false);
});

// ── capability map <-> tool registry drift guard (CI gate) ────────────────────

test("CI DRIFT GUARD: every non-ui-only capability has a tool", () => {
  const tools = Object.keys(buildEditorTools());
  const missing = CAPABILITIES
    .filter((c) => c.status !== "ui-only")
    .filter((c) => !tools.includes(c.id))
    .map((c) => c.id);
  assert.deepEqual(missing, [], `Capabilities without tools: ${missing.join(", ")}`);
});

test("CI DRIFT GUARD: every tool is declared in the capability map", () => {
  const tools = Object.keys(buildEditorTools());
  const declared = new Set(CAPABILITIES.map((c) => c.id));
  const undeclared = tools.filter((t) => !declared.has(t));
  assert.deepEqual(undeclared, [], `Tools missing from capability map: ${undeclared.join(", ")}`);
});

test("every tool has an inputSchema the shared executor can validate", () => {
  const tools = buildEditorTools() as Record<string, any>;
  for (const [name, tool] of Object.entries(tools)) {
    assert.ok(tool.inputSchema, `${name} has no inputSchema`);
    assert.equal(typeof tool.inputSchema.validate, "function", `${name} inputSchema.validate is not a function`);
    assert.equal(typeof (tool as any).execute, "function", `${name} has no execute`);
  }
});
