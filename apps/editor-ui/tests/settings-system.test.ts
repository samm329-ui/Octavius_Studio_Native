import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import {
  ASPECT_PRESETS,
  DEFAULT_SEQUENCE_SETTINGS,
  FRAME_RATE_PRESETS,
  MAX_CANVAS_SIDE,
  RESOLUTION_PRESETS,
  aspectLabel,
  canonicalRational,
  dimensionsForAspect,
  formatFrameRate,
  orientationLabel,
  rationalFromFpsInput,
  validateSequenceSettings,
  type SequenceSettingsValues,
} from "../src/features/editor/settings/sequence-settings-model";
import {
  DEFAULT_APP_PREFERENCES,
  parseAppPreferences,
} from "../src/features/editor/settings/app-preferences";
import { createEmptyProject } from "../src/features/editor/engine/engine-core";
import { setCanvas, setFps, setProjectName, setSequenceSettings } from "../src/features/editor/engine/commands";
import { formatTimecode } from "../src/lib/format/time";
import {
  selectCanvasSize,
  selectPixelAspect,
  selectTimebase,
} from "../src/features/editor/engine/selectors";

const ROOT = resolve(process.cwd(), "../..");
const values = (over: Partial<SequenceSettingsValues> = {}): SequenceSettingsValues => ({
  ...DEFAULT_SEQUENCE_SETTINGS,
  ...over,
});

test("sequence defaults are the canonical portrait 1080x1920 @ 30 with square pixels", () => {
  assert.deepEqual(DEFAULT_SEQUENCE_SETTINGS, {
    width: 1080,
    height: 1920,
    fps: { num: 30, den: 1 },
    pixelAspect: { num: 1, den: 1 },
  });
  const p = createEmptyProject();
  assert.deepEqual(selectCanvasSize(p), { width: 1080, height: 1920 });
  assert.deepEqual(selectTimebase(p), { num: 30, den: 1 });
  assert.deepEqual(selectPixelAspect(p), { num: 1, den: 1 });
});

test("new projects keep the portrait default in TS and Rust", () => {
  const rust = readFileSync(
    resolve(ROOT, "rust/engine/crates/octavius-core/src/model.rs"),
    "utf8",
  );
  const fn = rust.slice(
    rust.indexOf("pub fn create_empty_project(name: &str)"),
    rust.indexOf("pub fn create_empty_project_without_lanes"),
  );
  assert.match(fn, /width:\s*1080/);
  assert.match(fn, /height:\s*1920/);
  assert.match(fn, /fps:\s*30\.0/);
});

test("all resolution presets are valid and distinct", () => {
  assert.equal(RESOLUTION_PRESETS.length, 5);
  const keys = new Set(RESOLUTION_PRESETS.map((p) => `${p.width}x${p.height}`));
  assert.equal(keys.size, 5);
  for (const preset of RESOLUTION_PRESETS) {
    assert.deepEqual(
      validateSequenceSettings(values({ width: preset.width, height: preset.height })),
      [],
    );
  }
});

test("standard frame rates keep exact rationals", () => {
  assert.equal(FRAME_RATE_PRESETS.length, 8);
  const expected: Record<string, [number, number]> = {
    "23.976": [24000, 1001],
    "24": [24, 1],
    "25": [25, 1],
    "29.97": [30000, 1001],
    "30": [30, 1],
    "50": [50, 1],
    "59.94": [60000, 1001],
    "60": [60, 1],
  };
  for (const [label, [num, den]] of Object.entries(expected)) {
    const preset = FRAME_RATE_PRESETS.find((p) => p.label === `${label} fps`);
    assert.ok(preset, `missing preset ${label}`);
    assert.equal(preset!.fps.num, num, label);
    assert.equal(preset!.fps.den, den, label);
    assert.equal(formatFrameRate(preset!.fps), label);
  }
  assert.notEqual(formatFrameRate({ num: 24000, den: 1001 }), "24");
  assert.notEqual(formatFrameRate({ num: 30000, den: 1001 }), "30");
});

test("custom frame rate input is parsed without rounding presets", () => {
  assert.deepEqual(rationalFromFpsInput("23.976"), { num: 24_000, den: 1_001 });
  assert.deepEqual(rationalFromFpsInput("29.97"), { num: 30_000, den: 1_001 });
  assert.deepEqual(rationalFromFpsInput("24000/1001"), { num: 24_000, den: 1_001 });
  assert.deepEqual(rationalFromFpsInput("25"), { num: 25, den: 1 });
  assert.deepEqual(rationalFromFpsInput("47.5"), { num: 95, den: 2 });
});

test("invalid custom frame rates are rejected, not clamped", () => {
  for (const input of ["", "0", "-5", "abc", "Infinity", "1001", "1/0", "NaN"]) {
    assert.equal(rationalFromFpsInput(input), null, input);
  }
});

test("invalid dimensions and pixel aspects return actionable errors", () => {
  assert.match(validateSequenceSettings(values({ width: 0 }))[0], /Width/);
  assert.match(validateSequenceSettings(values({ height: -1 }))[0], /Height/);
  assert.match(validateSequenceSettings(values({ width: MAX_CANVAS_SIDE + 1 }))[0], /side/);
  assert.match(
    validateSequenceSettings(values({ width: 8_000, height: 8_000 }))[0],
    /area/,
  );
  assert.match(
    validateSequenceSettings(values({ pixelAspect: { num: 0, den: 1 } }))[0],
    /Pixel aspect/,
  );
  assert.match(
    validateSequenceSettings(values({ pixelAspect: { num: 1, den: -1 } }))[0],
    /Pixel aspect/,
  );
  assert.match(
    validateSequenceSettings(values({ pixelAspect: { num: 2_000, den: 1 } }))[0],
    /Pixel aspect/,
  );
  assert.match(
    validateSequenceSettings(values({ fps: { num: 24, den: 0 } }))[0],
    /Frame rate/,
  );
});

test("aspect and orientation presets resolve to one width/height pair", () => {
  for (const aspect of ASPECT_PRESETS) {
    const dims = dimensionsForAspect(1920, aspect);
    assert.equal(dims.width, 1920);
    assert.equal(aspectLabel(dims.width, dims.height), aspect.label);
  }
  assert.equal(orientationLabel(1920, 1080), "Landscape");
  assert.equal(orientationLabel(1080, 1920), "Portrait");
  assert.equal(orientationLabel(1080, 1080), "Square");
});

test("rational normalization removes common factors", () => {
  assert.deepEqual(canonicalRational(48, 2), { num: 24, den: 1 });
  assert.deepEqual(canonicalRational(30000, 1001), { num: 30000, den: 1001 });
});

test("missing or malformed canvas keeps the portrait fallback", () => {
  const p = createEmptyProject();
  const broken = {
    ...p,
    sequences: {
      ...p.sequences,
      [p.rootSequenceId]: { ...p.sequences[p.rootSequenceId], canvas: { width: 0, height: 0 } },
    },
  };
  assert.deepEqual(selectCanvasSize(broken), { width: 1080, height: 1920 });
});

test("preferences use safe defaults and reject unknown versions", () => {
  assert.deepEqual(parseAppPreferences(null).timeline, DEFAULT_APP_PREFERENCES.timeline);
  assert.deepEqual(parseAppPreferences({ version: 999, junk: 1 }).timeline, { snapByDefault: true });
  assert.equal(parseAppPreferences({ version: 999, junk: 1 }).junk, 1, "unknown fields preserved");
});

test("preferences v1 snap flag migrates into v2", () => {
  const migrated = parseAppPreferences({ version: 1, snapByDefault: false });
  assert.equal(migrated.version, 2);
  assert.equal(migrated.timeline.snapByDefault, false);
  assert.deepEqual((migrated.legacy as { snapByDefault: boolean }).snapByDefault, false);
});

test("invalid stored preference values fall back individually", () => {
  const parsed = parseAppPreferences({
    version: 2,
    timeline: { snapByDefault: "yes" },
  });
  assert.equal(parsed.timeline.snapByDefault, true);
  assert.equal(parsed.rendering.profile, "rgba8_fast");
});

test("rendering profile preferences are typed and fail safe", () => {
  assert.equal(parseAppPreferences(null).rendering.profile, "rgba8_fast");
  assert.equal(
    parseAppPreferences({ version: 2, rendering: { profile: "rgba16_float_quality" } }).rendering.profile,
    "rgba16_float_quality",
  );
  assert.equal(
    parseAppPreferences({ version: 2, rendering: { profile: "magic" } }).rendering.profile,
    "rgba8_fast",
  );
});

test("export snapshot snaps fps-only NTSC rates to exact rationals (D7)", async () => {
  const { createExportSnapshot } = await import("../src/features/editor/render/export/snapshot");
  const project = createEmptyProject();
  const seq = project.sequences[project.rootSequenceId];
  seq.fps = 23.976;
  delete seq.timebase;
  const snap = createExportSnapshot(project);
  assert.equal(snap.fpsNum, 24_000);
  assert.equal(snap.fpsDen, 1_001);
});

test("D9: export snapshot carries canonical pixel aspect; absent/invalid stays absent", async () => {
  const { createExportSnapshot } = await import("../src/features/editor/render/export/snapshot");
  const project = createEmptyProject();
  const seq = project.sequences[project.rootSequenceId];
  // Factory seeds explicit square; the snapshot carries it canonicalized.
  assert.deepEqual(createExportSnapshot(project).pixelAspect, { num: 1, den: 1 });
  seq.pixelAspect = undefined;
  assert.equal(createExportSnapshot(project).pixelAspect, undefined);
  seq.pixelAspect = { num: 16, den: 18 };
  assert.deepEqual(createExportSnapshot(project).pixelAspect, { num: 8, den: 9 });
  seq.pixelAspect = { num: 0, den: 9 };
  assert.equal(createExportSnapshot(project).pixelAspect, undefined);
});
