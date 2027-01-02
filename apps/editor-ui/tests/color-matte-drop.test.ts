import assert from "node:assert/strict";
import { test } from "node:test";

import { engineStore, createEmptyProject } from "../src/features/editor/engine/engine-core";
import { prepareMediaDrop } from "../src/features/editor/timeline/timeline-media-drop";
import { placeMediaDrop } from "../src/store/upload-store";
import { loadProjectFromStorage, PROJECT_STORAGE_KEY, saveProjectToStorage } from "../src/features/editor/layout/editor-storage";
import { createExportSnapshot } from "../src/features/editor/render/export/snapshot";
import { nativeAiTest, settleNativeAiProjection } from "./ai-native-fixture";
import type { Project } from "../src/features/editor/engine/engine-core";

function prepareMatteDrop(color: unknown, detailsColor?: unknown, project: Project = createEmptyProject()) {
  const track = Object.values(project.tracks).find((candidate) => candidate.type === "video")!;
  const lane = {
    dataset: { trackId: track.id },
    getBoundingClientRect: () => ({ top: 0, bottom: 100, left: 0, right: 1000 }),
    closest: (selector: string) => selector === "[data-track-id]" ? lane : null,
    getAttribute: () => null,
  } as any;
  const errors: string[] = [];
  const result = prepareMediaDrop({
    e: { clientX: 100, clientY: 100, target: lane, currentTarget: {
      getBoundingClientRect: () => ({ top: 0, bottom: 1000, left: 0, right: 1000 }),
      querySelector: () => null,
    } } as any,
    dragData: {
      kind: "media", type: "colormatte", id: "matte-asset", name: "Color Matte",
      src: "data:image/png;base64,AA==", duration: 5, width: 1920, height: 1080,
      ...(color !== undefined ? { color } : {}),
      ...(detailsColor !== undefined ? { details: { color: detailsColor } } : {}),
    },
    tracks: Object.values(project.tracks),
    displayTracks: Object.values(project.tracks),
    segmentHeights: {}, pixelsPerMs: 0.1,
    previewState: { active: false, collapsing: false },
    timelineContentRef: { current: { getBoundingClientRect: () => ({ left: 0 }) } } as any,
    dispatch: () => undefined,
    setDropError: (error) => { if (error) errors.push(error); },
    snapEnabled: false,
  });
  return { result, errors };
}

nativeAiTest("Color Matte color survives drag preparation, clip placement, save and reload", async () => {
  const { result, errors } = prepareMatteDrop("#3B82F6", undefined, engineStore.getState());
  assert.deepEqual(errors, []);
  assert.equal(result.mockUpload?.color, "#3B82F6");
  const placed = await placeMediaDrop({ upload: result.mockUpload!, targetTrackId: result.effectiveTargetTrackId! });
  assert.equal(placed.success, true, placed.error ?? "placement failed");
  await settleNativeAiProjection();
  const clip = Object.values(engineStore.getState().clips).find((candidate) => candidate.assetId === "matte-asset");
  assert.ok(clip);
  assert.equal(clip.details.color, "#3B82F6");

  const data = new Map<string, string>();
  const original = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: { getItem: (key: string) => data.get(key) ?? null, setItem: (key: string, value: string) => { data.set(key, value); } },
  });
  try {
    assert.deepEqual(saveProjectToStorage(engineStore.getState()), { ok: true });
    assert.equal(JSON.parse(data.get(PROJECT_STORAGE_KEY)!).clips[clip.id].details.color, "#3B82F6");
    const reopened = loadProjectFromStorage();
    assert.equal(reopened.clips[clip.id].details.color, "#3B82F6");
    assert.equal(createExportSnapshot(reopened).clips.find((candidate) => candidate.id === clip.id)?.details.color, "#3B82F6");
  } finally {
    if (original) Object.defineProperty(globalThis, "localStorage", original);
    else delete (globalThis as { localStorage?: Storage }).localStorage;
  }
});

test("Color Matte accepts nested color and rejects missing or malformed colors", () => {
  assert.equal(prepareMatteDrop(undefined, "#3B82F680").result.mockUpload?.color, "#3B82F680");
  for (const invalid of [undefined, "#12", "red", "#GG82F6"]) {
    const { result, errors } = prepareMatteDrop(invalid);
    assert.equal(result.mockUpload, null);
    assert.match(errors[0] ?? "", /valid #RRGGBB/);
  }
});
