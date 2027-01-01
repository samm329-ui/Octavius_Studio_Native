import assert from "node:assert/strict";
import { test } from "node:test";
import { comboFromKeyEvent } from "../src/features/editor/hooks/shortcut-bindings";
test("shortcut combos normalize redo bindings", () => {
  assert.equal(comboFromKeyEvent({ key: "Z", ctrlKey: true, metaKey: false, shiftKey: true, altKey: false }), "mod+shift+z");
  assert.equal(comboFromKeyEvent({ key: "z", ctrlKey: true, metaKey: false, shiftKey: false, altKey: false }), "mod+z");
  assert.equal(comboFromKeyEvent({ key: "y", ctrlKey: true, metaKey: false, shiftKey: false, altKey: false }), "mod+y");
});
