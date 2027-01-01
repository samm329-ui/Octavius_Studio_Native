import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";

const SRC = join(import.meta.dirname, "../src/features/editor");
const read = (p: string) => readFileSync(join(SRC, p), "utf8");
import { createEmptyProject } from "../src/features/editor/engine/engine-core/factories";
import { ADOPTED_TRANSITIONS } from "../src/features/editor/data/adopted-transitions/catalog";
import {
  addTextClipCommands,
  attributeCommands,
  extractCommands,
  goToGapCommand,
  markCommands,
  markerDraft,
  scaleCommand,
} from "../src/features/editor/menu-adoption/actions";
import {
  buildAdoptionSections,
  gapRegions,
  mergeAdoptedMenus,
  type AdoptionContext,
  type AdoptedMenuItem,
} from "../src/features/editor/menu-adoption/plan";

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
    playheadMs: 500,
    markIn: null,
    markOut: null,
    selectedIds: ["c1"],
    clips: {
      c1: { id: "c1", type: "video", trackId: "v1", name: "A", from: 0, to: 1000, trim: { from: 0, to: 1000 }, details: { width: 3840, height: 2160, volume: 120 } },
      c2: { id: "c2", type: "audio", trackId: "a1", name: "B", from: 200, to: 800, trim: { from: 0, to: 600 }, details: { volume: 100 } },
      c3: { id: "c3", type: "video", trackId: "v1", name: "C", from: 1400, to: 2000, trim: { from: 0, to: 600 } },
    },
    tracks: [
      { id: "v1", name: "V1", type: "video", group: "video", order: 0 },
      { id: "a1", name: "A1", type: "audio", group: "audio", order: 1 },
    ],
    hasClipboard: false,
    hasMarkers: false,
    canvas: { width: 1920, height: 1080 },
    fps: 30,
    snapEnabled: true,
    guidesSnap: false,
    workspaceId: "edit",
    savedWorkspaces: [],
  };
  const merged = { ...base, ...overrides };
  if (!merged.project) {
    merged.project = createEmptyProject({
      clips: Object.fromEntries(Object.values(merged.clips).map((c) => [c.id, fullClip(c)])),
      tracks: Object.fromEntries(merged.tracks.map((t) => [t.id, { ...t, muted: false, hidden: false, clipIds: Object.values(merged.clips).filter((c) => c.trackId === t.id).map((c) => c.id) } as any])),
    });
  }
  return merged;
}

test("adoption catalogue covers every menu and every disabled row has a reason", () => {
  const sections = buildAdoptionSections(ctx());
  const menus = new Set(sections.map((s) => s.menu));
  for (const name of ["File", "Edit", "Clip", "Sequence", "Markers", "Graphics & Titles", "View", "Help"]) {
    assert.ok(menus.has(name), `missing adopted rows for ${name}`);
  }
  const walk = (items: AdoptedMenuItem[]) => {
    for (const item of items) {
      if (item.disabled) assert.ok(item.tooltip && item.tooltip.length > 10, `no reason for ${item.label}`);
      if (item.submenu) walk(item.submenu);
    }
  };
  for (const s of sections) walk(s.items);
});

test("merge replaces dead New submenu and keeps deterministic order", () => {
  const base: Record<string, any[]> = {
    File: [
      { label: "New", submenu: [{ label: "Project…", disabled: true }] },
      { label: "Save As…" },
    ],
  };
  const sections = buildAdoptionSections(ctx());
  const convert = (item: AdoptedMenuItem) => ({ ...item, onClick: () => {} });
  const merged = mergeAdoptedMenus(base, sections, convert);
  assert.equal(merged.File.filter((r) => r.label === "New").length, 1);
  const submenu = merged.File.find((r) => r.label === "New").submenu;
  assert.deepEqual(submenu.map((r: any) => r.label), ["Project…"]);
  assert.equal(merged.File.filter((r) => r.label === "Save As…").length, 1);
  const repeated = mergeAdoptedMenus(base, sections, convert);
  assert.deepEqual(repeated.File.map((r) => r.label), merged.File.map((r) => r.label));
  assert.equal(base.File.length, 2, "merge must not mutate its input");
});

test("Mark Clip / Mark Selection use exact clip bounds", () => {
  assert.deepEqual(markCommands(ctx(), "clip").map((x: any) => x.type), ["SET_MARK_IN", "SET_MARK_OUT"]);
  const marks = markCommands(ctx(), "clip") as any[];
  assert.deepEqual([marks[0].payload.timeMs, marks[1].payload.timeMs], [0, 1000]);
  const sel = markCommands(ctx({ selectedIds: ["c2", "c3"] }), "selection") as any[];
  assert.deepEqual([sel[0].payload.timeMs, sel[1].payload.timeMs], [200, 2000]);
});

test("Lift row is removed: no keyframe-safe range edit exists yet", () => {
  const labels: string[] = [];
  const walk = (items: AdoptedMenuItem[]) => {
    for (const item of items) { labels.push(item.label); if (item.submenu) walk(item.submenu); }
  };
  for (const s of buildAdoptionSections(ctx())) walk(s.items);
  assert.ok(!labels.includes("Lift"), labels.join(" | "));
});

test("Extract delegates to the ripple planner exactly once", () => {
  const c = ctx({ markIn: 300, markOut: 900 });
  const extract = extractCommands(c) as any[];
  assert.equal(extract.length, 1);
  assert.equal(extract[0].type, "RIPPLE_DELETE");
  assert.deepEqual(extract[0].payload.regions, [{ from: 300, to: 900 }]);
});

test("gap navigation remains lane-local", () => {
  const c = ctx();
  assert.deepEqual(gapRegions(c), [{ from: 1000, to: 1400, trackId: "v1" }]);
  assert.equal((goToGapCommand(c, "next") as any).payload.timeMs, 1000);
  assert.equal(goToGapCommand(ctx({ playheadMs: 3000 }), "next"), null);
});

test("Scale, Fit and Fill dispatch native geometry commands", () => {
  const c = ctx();
  for (const mode of ["scale", "fit", "fill"] as const) {
    assert.deepEqual(scaleCommand(c, c.clips.c1, mode), {
      type: "FIT_CLIP_TO_CANVAS", payload: { clipId: c.clips.c1.id, mode },
    });
  }
});

test("range and chapter markers carry explicit timing", () => {
  const range = markerDraft(ctx({ markIn: 100, markOut: 400 }), "range", "m1", "Range")!;
  assert.deepEqual([range.timeMs, range.endTimeMs], [100, 400]);
  assert.equal(range.type, "sequence");
  const chapter = markerDraft(ctx({ playheadMs: 900 }), "chapter", "m2", "Chapter")!;
  assert.equal(chapter.timeMs, 900);
  assert.equal(chapter.type, "chapter");
});

test("Text / Caption command creation is ordered track-then-clip", () => {
  const empty = ctx({ tracks: [] });
  const created = addTextClipCommands(empty, "text", "new-text") as any[];
  assert.deepEqual(created.map((x) => x.type), ["ADD_TRACK", "ADD_CLIP"]);
  const existing = addTextClipCommands(ctx({ tracks: [{ id: "s1", name: "S1", type: "caption", group: "subtitle", order: 1 }] }), "caption", "new-cap") as any[];
  assert.deepEqual(existing.map((x) => x.type), ["ADD_CLIP"]);
  assert.equal(existing[0].payload.clip.type, "caption");
});

test("every enabled leaf row has a real action case", () => {
  const hookSrc = read("menu-adoption/useMenuAdoptions.tsx");
  const sections = buildAdoptionSections(ctx());
  const missing: string[] = [];
  for (const section of sections) {
    const walk = (items: AdoptedMenuItem[]) => {
      for (const item of items) {
        if (item.submenu) walk(item.submenu);
        else if (!item.disabled && !item.separator
          && !item.id.startsWith("workspace.load:")
          && !item.id.startsWith("workspace.delete:")
          && !hookSrc.includes(`case "${item.id}"`)) missing.push(item.id);
      }
    };
    walk(section.items);
  }
  assert.deepEqual(missing, [], `rows with no action: ${missing.join(", ")}`);
});

test("merging the real base menu leaves no duplicate labels", async () => {
  const { getMenuItems } = await import("../src/features/editor/menu-bar");
  const base = getMenuItems();
  const merged = mergeAdoptedMenus(base, buildAdoptionSections(ctx()), (item) => ({ ...item, onClick: () => {} }));
  for (const [menu, rows] of Object.entries(merged)) {
    const labels = rows.filter((r) => !r.separator).map((r) => r.label);
    assert.equal(new Set(labels).size, labels.length, `duplicate rows in ${menu}: ${labels.join(" | ")}`);
  }
  const clipLabels = merged.Clip.map((r) => r.label);
  assert.ok(clipLabels.indexOf("Speed/Duration…") < clipLabels.indexOf("Time Interpolation"));
  assert.equal(clipLabels.indexOf("Add Track…"), -1, "Add Tracks lives only in the Sequence menu");
  assert.equal(clipLabels.indexOf("Nest…"), -1, "Nest has no implementation and no menu row");
  const seqLabels = merged.Sequence.map((r) => r.label);
  assert.equal(seqLabels[0], "Sequence Settings…");
  assert.ok(seqLabels.indexOf("Sequence Settings…") < seqLabels.indexOf("Add Edit"));
});

test("merged real menu has no dead or duplicate rows", async () => {
  const { getMenuItems } = await import("../src/features/editor/menu-bar");
  const merged = mergeAdoptedMenus(getMenuItems(), buildAdoptionSections(ctx()), (item) => ({ ...item, onClick: () => {} }));
  const labelsOf = (rows: any[]): string[] =>
    rows.flatMap((r) => [r.label, ...(r.submenu ? labelsOf(r.submenu) : [])]).filter(Boolean);
  const dead = [
    "Open Production…", "Open Team Project…", "Open Recent", "No recent files",
    "Close", "Close Project", "Close All Projects", "Save as Template…", "Revert",
    "Link Media", "Make Offline", "Import Recent File", "Sequence…", "Captions", "EDL", "OMF", "AAF",
    "Final Cut Pro XML", "Production Settings", "Project Manager", "Exit",
    "Lift", "Remove Edit", "Remove All Edits", "Save All",
    "Rectangle", "Ellipse", "Legacy Titler", "Track Matte Key", "Essential Graphics",
    "Workspace", "Effects", "Assembly", "Learning",
    "Find Next", "Delete Selected Marker", "Nest…",
  ];
  for (const [menu, rows] of Object.entries(merged)) {
    const labels = labelsOf(rows);
    for (const d of dead) assert.ok(!labels.includes(d), `${menu} still has dead row ${d}`);
  }
  const count = (menu: string, label: string) => labelsOf(merged[menu]).filter((l) => l === label).length;
  assert.equal(count("File", "Project Settings…"), 1);
  assert.equal(count("File", "Project Settings"), 0);
  assert.equal(count("File", "Sequence Settings…"), 0);
  assert.equal(count("Sequence", "Sequence Settings…"), 1);
  // Workspaces are not provided: no saved-workspace rows in the Window menu.
  assert.equal(count("Window", "Reset to Saved Layout"), 0);
  assert.equal(count("Window", "Save Workspace…"), 0);
  assert.equal(count("Window", "Load Workspace"), 0);
  assert.equal(count("Window", "Delete Workspace"), 0);
});

test("production call paths are wired, not just unit-tested", () => {
  const menuBar = read("menu-bar.tsx");
  assert.match(menuBar, /useMenuAdoptions\(/);
  assert.match(menuBar, /mergeAdoptedMenus\(baseMenuItems, sections, toView\)/);
  assert.match(menuBar, /\{dialogs\}/);
  assert.match(menuBar, /onAddTrack: onCreateTrack/);

  const manager = read("timeline/timeline-context-menu-manager.tsx");
  const clipMenu = read("timeline/clip-context-menu.tsx");
  assert.match(manager, /useClipAdoptionActions\(/);
  assert.match(manager, /adopted=\{adopted\}/);
  assert.match(clipMenu, /adopted\?:/);
  assert.match(clipMenu, /orDisabled\("Fill Frame"/);

  const projectPanel = read("panels/project-panel.tsx");
  assert.match(projectPanel, /setPanelMenu\(/);
  assert.match(projectPanel, /sortAssets\(/);
  assert.match(projectPanel, /New Search Bin/);

  const wrapper = read("layout/resizable-panel-wrapper.tsx");
  assert.match(wrapper, /onContextMenu=/);
  assert.match(wrapper, /Child context menus still handle their own/);

  const shortcuts = read("layout/keyboard-shortcuts-dialog.tsx");
  assert.match(shortcuts, /Export…/);
  assert.match(shortcuts, /Import…/);

  const timelineSrc = read("timeline/timeline.tsx");
  assert.match(timelineSrc, /useTimelineSnap\(\)/);
  const interactions = read("scene/interactions.tsx");
  assert.match(interactions, /snappable=\{shiftHeld \|\| snapToGuides\}/);
});

test("D3 routing: adopted Sequence Settings and Preferences reach canonical dialogs", () => {
  const hookSrc = read("menu-adoption/useMenuAdoptions.tsx");
  assert.match(hookSrc, /case "sequence\.settings":\s*\n\s*options\.onSequenceSettings\?\.\(\);/);
  assert.match(hookSrc, /case "edit\.preferences":\s*\n\s*options\.onPreferences\?\.\(\);/);
  assert.doesNotMatch(hookSrc, /kind: "settings"/);
  assert.doesNotMatch(hookSrc, /kind: "preferences"/);
  assert.doesNotMatch(hookSrc, /file\.projectSettings/);

  const sections = buildAdoptionSections(ctx());
  const ids = sections.flatMap((s) => s.items.map((i) => i.id));
  assert.ok(!ids.includes("file.projectSettings"), "legacy adopted Project Settings row must be gone");
  assert.ok(ids.includes("sequence.settings"));
  assert.ok(ids.includes("edit.preferences"));

  const menuBar = read("menu-bar.tsx");
  assert.match(menuBar, /onSequenceSettings: openSequenceSettings/);
  assert.match(menuBar, /onPreferences: openPreferences/);
});

test("NAV-01 routing: Save a Copy uses the copy operation, Save As keeps the save operation", () => {
  const hookSrc = read("menu-adoption/useMenuAdoptions.tsx");
  assert.match(hookSrc, /case "file\.saveCopy":[\s\S]*?beginProjectIo\("saveCopy"\)/);
  assert.match(hookSrc, /case "file\.saveCopy":[\s\S]*?saveCopyProject\(begun\.token\)/);
  const navbar = read("navbar.tsx");
  assert.match(navbar, /handleSaveAs[\s\S]*?beginProjectIo\("save"\)[\s\S]*?saveProject\(begun\.token\)/);
});

test("D3 routing: merged File menu has exactly one Project Settings entry (canonical)", async () => {
  const { getMenuItems } = await import("../src/features/editor/menu-bar");
  const merged = mergeAdoptedMenus(getMenuItems(), buildAdoptionSections(ctx()), (item) => ({ ...item, onClick: () => {} }));
  const projectSettings = merged.File.filter((r) => (r.label ?? "").startsWith("Project Settings"));
  assert.equal(projectSettings.length, 1);
  assert.equal(projectSettings[0].label, "Project Settings…");
});
