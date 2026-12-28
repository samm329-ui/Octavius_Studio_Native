import { test } from "node:test";
import assert from "node:assert/strict";
import { DEFAULT_GUIDE_STATE } from "../src/features/editor/scene/guides/guide-constants";
import { deriveGuideGeometry } from "../src/features/editor/scene/guides/use-guide-geometry";
import { buildNativeOverlay } from "../src/features/editor/scene/guides/native-overlay-geometry";

const canvas = { width: 1920, height: 1080 };

test("thirds use project coordinates and screen-scaled strokes", () => {
  const guides = structuredClone(DEFAULT_GUIDE_STATE);
  guides.composition.enabled = true;
  guides.composition.type = "thirds";
  const geometry = deriveGuideGeometry(canvas, guides);
  const full = buildNativeOverlay(canvas, "none", guides, geometry, 1)!;
  const half = buildNativeOverlay(canvas, "none", guides, geometry, 0.5)!;
  assert.equal(full.shapes.length, 4);
  assert.deepEqual(full.shapes[0], { kind: "line", points: [640, 0, 640, 1080],
    width: 1, color: [1, 1, 1, 0.85 * 0.55] });
  assert.equal(half.shapes[0].kind === "line" && half.shapes[0].width, 2);
  assert.deepEqual(half.shapes[0].kind === "line" && half.shapes[0].points, [640, 0, 640, 1080]);
});

test("aspect masks and safe zones share the editor active frame", () => {
  const guides = structuredClone(DEFAULT_GUIDE_STATE);
  guides.aspectRatio = { enabled: true, preset: "1:1", ratio: 1, customRatio: null, maskOpacity: 0.4, borderEnabled: true };
  guides.safeZone.enabled = true;
  guides.safeZone.presetId = "generic";
  const geometry = deriveGuideGeometry(canvas, guides)!;
  assert.deepEqual(geometry.activeFrame, { x: 420, y: 0, width: 1080, height: 1080 });
  const overlay = buildNativeOverlay(canvas, "none", guides, geometry, 1)!;
  assert.deepEqual(overlay.shapes[0], { kind: "rect", rect: [0, 0, 420, 1080], color: [0, 0, 0, 0.4] });
  assert.ok(overlay.shapes.some(s => s.kind === "line" && s.dash));
  guides.visible = false;
  assert.equal(buildNativeOverlay(canvas, "none", guides, deriveGuideGeometry(canvas, guides), 1), null);
});

test("grid density stays bounded at high zoom", () => {
  const overlay = buildNativeOverlay(canvas, "grid", null, null, 100)!;
  assert.ok(overlay.shapes.length < 256);
  assert.equal(buildNativeOverlay(canvas, "grid", null, null, 0), null);
});
