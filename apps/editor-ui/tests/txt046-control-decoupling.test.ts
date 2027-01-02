/**
 * TXT-046 — control write decoupling (red-first).
 * Format Bold/Italic toggles must write ONLY the changed property;
 * weight-face regular pick must not clear italic; the Elegant
 * preset's apply must match its italic preview.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { diffStyleToggleWrites } from "../src/features/editor/panels/components/format-section";

const read = (rel: string) =>
	readFileSync(new URL(`../src/features/editor/panels/components/${rel}`, import.meta.url), "utf8");

test("toggle diff: bold-only change writes fontWeight only", () => {
	assert.deepEqual(
		diffStyleToggleWrites({ bold: false, italic: true }, ["bold", "italic"]),
		{ fontWeight: "700" },
	);
});

test("toggle diff: italic-off writes fontStyle only, preserves bold", () => {
	assert.deepEqual(
		diffStyleToggleWrites({ bold: true, italic: true }, ["bold"]),
		{ fontStyle: "normal" },
	);
});

test("toggle diff: no change writes nothing; both-on writes both", () => {
	assert.deepEqual(diffStyleToggleWrites({ bold: false, italic: false }, []), {});
	assert.deepEqual(
		diffStyleToggleWrites({ bold: false, italic: false }, ["bold", "italic"]),
		{ fontWeight: "700", fontStyle: "italic" },
	);
	assert.deepEqual(
		diffStyleToggleWrites({ bold: true, italic: true }, []),
		{ fontWeight: "400", fontStyle: "normal" },
	);
});

test("weight-face regular pick does not write fontStyle", () => {
	const src = read("text-section.tsx");
	// The regular face entry onClick must not contain a fontStyle write.
	const regularBlock = src.slice(src.indexOf("const regularEntry"), src.indexOf("const italicEntry"));
	assert.ok(regularBlock.length > 0, "regularEntry block found");
	assert.ok(!regularBlock.includes('onPropertyChange("fontStyle"'), "regular face pick must not clear italic");
});

test("Elegant preview and active state include italic, and the preset uses the native command", () => {
  const src = read("text-section.tsx");
  const entry = src.match(/label: "Elegant"[^\n]*/)?.[0];
  assert.ok(entry);
  assert.ok(entry.includes('fontStyle: "italic"'));
  assert.ok(entry.includes('d.fontStyle === "italic"'));
  assert.ok(src.includes('onPropertyChange("quickStyle", preset.label.toLowerCase()'));
});
