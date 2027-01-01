import test from "node:test";
import assert from "node:assert/strict";
import { createEmptyProject } from "../src/features/editor/engine/engine-core/factories";
import { ADOPTED_TRANSITIONS } from "../src/features/editor/data/adopted-transitions/catalog";
import type { AdoptionContext } from "../src/features/editor/menu-adoption/plan";
import { attributeCommands } from "../src/features/editor/menu-adoption/actions";
import { transitionCommand } from "../src/features/editor/menu-adoption/edit-commands";
import {
  applyPreviewQualityCap,
  resetPreviewQualityForTests,
  setPlaybackResolution,
} from "../src/features/editor/player/preview-quality";

function fullClip(ref: any) {
  return {
    ...ref,
    display: { from: ref.from, to: ref.to },
    trim: ref.trim ?? { from: 0, to: ref.to - ref.from },
    transform: ref.transform ?? { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
    details: ref.details ?? {},
    appliedEffects: ref.appliedEffects ?? [],
    effectIds: ref.effectIds ?? [],
    keyframeIds: ref.keyframeIds ?? [],
  } as any;
}
function ctx(overrides: Partial<AdoptionContext> = {}): AdoptionContext {
  const base: AdoptionContext = {
    playheadMs: 1000, markIn: null, markOut: null, selectedIds: [],
    clips: {}, tracks: [], hasClipboard: false, hasMarkers: false,
    canvas: { width: 1920, height: 1080 }, fps: 30,
    snapEnabled: true, guidesSnap: false, workspaceId: "edit", savedWorkspaces: [],
  };
  const merged = { ...base, ...overrides };
  if (!merged.project) merged.project = createEmptyProject({
    clips: Object.fromEntries(Object.values(merged.clips).map((c) => [c.id, fullClip(c)])),
    tracks: Object.fromEntries(merged.tracks.map((x) => [x.id, { ...x, muted: false, hidden: false, clipIds: [] } as any])),
  });
  return merged;
}
test("playback resolution is a literal fraction of the sequence frame", () => {
  resetPreviewQualityForTests();
  // 4K sequence at Full: delivery passes through untouched.
  assert.deepEqual(applyPreviewQualityCap(3840, 2160, "full", 3840), { width: 3840, height: 2160 });
  setPlaybackResolution("half");
  assert.deepEqual(applyPreviewQualityCap(3840, 2160, "full", 3840), { width: 1920, height: 1080 });
  setPlaybackResolution("quarter");
  assert.deepEqual(applyPreviewQualityCap(3840, 2160, "full", 3840), { width: 960, height: 540 });
  // Same fraction on a 720p sequence caps at 1/4 of 1280, not a fixed mode size.
  assert.deepEqual(applyPreviewQualityCap(1280, 720, "full", 1280), { width: 320, height: 180 });
  resetPreviewQualityForTests();
});

test("snap store and guide snap state are real", async () => {
  const snap = await import("../src/features/editor/menu-adoption/timeline-snap");
  const original = snap.getTimelineSnap();
  let ticks = 0;
  const unsub = snap.subscribeTimelineSnap(() => { ticks += 1; });
  snap.setTimelineSnap(false);
  assert.equal(snap.getTimelineSnap(), false);
  assert.equal(ticks, 1);
  snap.setTimelineSnap(true);
  unsub();
  snap.setTimelineSnap(original);

  const { applyPresentation } = await import("../src/features/editor/engine/engine-core/presentation");
  const project = ctx().project!;
  const next = applyPresentation(project, { type: "SET_GUIDES", payload: { snapToGuides: true } } as any);
  assert.equal((next.ui as any).guides.snapToGuides, true);
});

test("workspace snapshots round-trip with validation", async () => {
  const ws = await import("../src/features/editor/menu-adoption/workspace-storage");
  const store: Record<string, string> = {};
  (globalThis as any).localStorage = {
    getItem: (k: string) => store[k] ?? null,
    setItem: (k: string, v: string) => { store[k] = v; },
  };
  ws.saveWorkspace("Test", "edit", { timeline: true, preview: false });
  assert.deepEqual(ws.listWorkspaces().map((w) => w.name), ["Test"]);
  assert.equal(ws.getWorkspace("Test")?.panelVisibility.timeline, true);
  assert.equal(ws.getWorkspace("Test")?.panelVisibility.preview, false);
  ws.deleteWorkspace("Test");
  assert.deepEqual(ws.listWorkspaces(), []);
});

test("EDL and FCPXML exporters emit deterministic, populated documents", async () => {
  const { buildEdl, buildFcpXml } = await import("../src/features/editor/menu-adoption/interchange");
  const project = ctx({
    clips: { c1: { id: "c1", type: "video", trackId: "v1", name: "A", from: 0, to: 1000, trim: { from: 0, to: 1000 } } },
    tracks: [{ id: "v1", name: "V1", type: "video", group: "video", order: 0 }],
  }).project!;
  const edl = buildEdl(project);
  const xml = buildFcpXml(project);
  assert.match(edl, /TITLE: Octavius Studio/);
  assert.match(edl, /00:00:01:00/);
  assert.match(edl, /A/);
  assert.match(xml, /<fcpxml version="1.8">/);
  assert.match(xml, /clipitem-0/);
  assert.match(xml, /name="A"/);
  assert.equal(buildEdl(project), edl);
});

test("project panel filter/sort/metadata helpers are real", async () => {
  const model = await import("../src/features/editor/panels/project-panel-menu-model");
  const assets = [
    { fileName: "b.mp4", type: "video", duration: 10, fileSize: 200, width: 1920, height: 1080, fps: 30 },
    { fileName: "a.mp3", type: "audio", duration: 5, fileSize: 100 },
  ];
  assert.deepEqual(assets.filter((a) => model.matchesQuery(a, "A.MP")), [assets[1]]);
  assert.deepEqual(model.sortAssets(assets, { field: "name", desc: false }).map((a) => a.fileName), ["a.mp3", "b.mp4"]);
  assert.deepEqual(model.sortAssets(assets, { field: "duration", desc: true }).map((a) => a.fileName), ["b.mp4", "a.mp3"]);
  const fields = { duration: true, dimensions: false, fps: false, size: false };
  assert.equal(model.formatMeta(assets[0], fields, (n) => `${n}B`), "0:10");
  assert.equal(model.formatMeta(assets[0], { ...fields, size: true }, (n) => `${n}B`), "0:10 · 200B");
  assert.equal(model.formatMeta(assets[1], fields, (n) => `${n}B`), "0:05");
});


test("attributes use canonical label/volume commands, never details.label", () => {
  const c = ctx({ selectedIds: ["c1", "c2"] });
  c.clips.c1 = { id: "c1", type: "video", trackId: "v1", name: "A", from: 0, to: 1000, trim: { from: 0, to: 1000 }, details: { width: 3840, height: 2160, volume: 120 } };
  c.clips.c2 = { id: "c2", type: "audio", trackId: "a1", name: "B", from: 200, to: 800, trim: { from: 0, to: 600 }, details: { volume: 100 } };
  const cmds = attributeCommands(c, { transform: { x: 10, opacity: 0.5, rotate: 45 }, label: "red", details: { volume: 150 }, appliedEffects: [{}] }, {
    transform: true, opacity: true, label: true, volume: true, effects: true,
  }, false) as any[];
  assert.equal(cmds.length, 1);
  assert.equal(cmds[0].type, "APPLY_CLIP_ATTRIBUTES");
  assert.deepEqual(cmds[0].payload.clipIds, c.selectedIds);
  assert.equal(cmds[0].payload.source.transform.rotate, 45);
  const removed = attributeCommands(c, {}, {
    transform: true, opacity: true, label: true, volume: true, effects: true,
  }, true);
  assert.equal(removed[0].type, "APPLY_CLIP_ATTRIBUTES");
  assert.equal(removed[0].payload.remove, true);
});
