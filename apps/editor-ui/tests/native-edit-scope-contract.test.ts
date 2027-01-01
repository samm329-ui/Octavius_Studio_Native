import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const app = read("../../desktop/src-tauri/src/app.rs");
const driver = read("../src/features/editor/bridge/native-content-driver.ts");
const captions = read("../src/features/editor/captions/caption-timeline.ts");
test("native edit scope and caption commands are registered and routed", () => {
  for (const command of ["octavius_edit_scope_begin", "octavius_edit_scope_finish"]) {
    assert.ok(app.includes(command + ","));
    assert.ok(driver.includes('"' + command + '"'));
  }
  assert.ok(app.includes("octavius_caption_plan,"));
  assert.ok(captions.includes('"octavius_caption_plan"'));
});
