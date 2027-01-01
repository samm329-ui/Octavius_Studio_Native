import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const app = read("../../desktop/src-tauri/src/app.rs");

test("scope analysis is wired to the registered native command", () => {
  const source = read("../src/features/editor/panels/video-scopes/compute-scopes.ts");
  assert.ok(source.includes('"octavius_compute_scopes"'));
  assert.ok(app.includes("octavius_compute_scopes,"));
  assert.match(source, /res\.rgbParade/);
});

test("native mask input and pointer events share the registered surface", () => {
  const source = read("../src/features/editor/player/native-mask-interaction.tsx");
  const native = read("../../desktop/src-tauri/src/preview_surface/interaction.rs");
  assert.ok(source.includes('"octavius_preview_surface_mask_input"'));
  assert.ok(app.includes("octavius_preview_surface_mask_input,"));
  assert.ok(source.includes('"octavius://preview-mask-pointer"'));
  assert.ok(native.includes('"octavius://preview-mask-pointer"'));
});

test("source frame receipt and presentation acknowledgements carry frame identity", () => {
  const source = read("../src/features/editor/player/webgpu-preview-canvas.tsx");
  for (const command of ["octavius_source_ack", "octavius_source_fetched", "octavius_preview_ack", "octavius_preview_fetched"]) {
    assert.ok(source.includes('"' + command + '"'));
    assert.ok(app.includes(command + ","));
  }
  assert.match(source, /contextId: frame\.identity\.context_id/);
  assert.match(source, /sequence: frame\.identity\.sequence/);
});
