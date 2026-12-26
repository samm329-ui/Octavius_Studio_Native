/**
 * Text subsystem UI contract.
 *
 * These are source-contract tests because the package's test runner is Node,
 * not a browser. They pin the structural regressions found in the Text
 * panels: native selects bypassing Radix, three copies of the color popover,
 * and a Glass "blur" control that advertised a native capability the caption
 * renderer does not have.
 */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const read = (relative: string): string => readFileSync(resolve(here, "..", relative), "utf8");

const PANEL = "src/features/editor/panels/components";

test("Text panel selects use the shared Radix StudioSelect", () => {
	for (const file of [
		`${PANEL}/background-section/part_02.tsx`,
		`${PANEL}/layout-section.tsx`,
		`${PANEL}/colors-section.tsx`,
	]) {
		const source = read(file);
		assert.doesNotMatch(source, /<select\b/, `${file} must not use a native select`);
		assert.match(source, /StudioSelect/, `${file} must use StudioSelect`);
		assert.match(source, /ariaLabel=/, `${file} must give each select an accessible name`);
	}
});

test("Background, Text, and Effects share one color implementation", () => {
	for (const file of [
		`${PANEL}/background-section/part_01.tsx`,
		`${PANEL}/effects-section/part_01.tsx`,
	]) {
		const source = read(file);
		assert.match(source, /from "@\/components\/ui\/studio-color"/);
		assert.doesNotMatch(source, /const ColorChip\b/, `${file} still defines its own ColorChip`);
		assert.doesNotMatch(source, /const HexInput\b/, `${file} still defines its own HexInput`);
		assert.doesNotMatch(source, /bg-blue-600/, `${file} still carries the legacy blue accent`);
	}

	const shared = read("src/components/ui/studio-color.tsx");
	assert.match(shared, /export const ColorChip/);
	assert.match(shared, /export const HexInput/);
	assert.match(shared, /aria-label=/, "shared color controls need accessible names");
});

test("Glass does not advertise unsupported native backdrop blur", () => {
	const capability = read("src/features/editor/panels/text-effect-capabilities.ts");
	assert.match(capability, /TEXT_BACKDROP_BLUR_SUPPORTED = false/);
	assert.match(capability, /Backdrop blur is not available in the native renderer/);

	const background = read(`${PANEL}/background-section/part_02.tsx`);
	assert.doesNotMatch(background, /onPropertyChange\("boxBlur"/);
	assert.match(background, /TEXT_GLASS_CAPABILITY_NOTE/);

	const shared = read("src/features/editor/render/shared/caption-box-style.ts");
	assert.doesNotMatch(shared, /backdropFilter/);

	const player = read("src/features/editor/player/styles/part_01.ts");
	assert.doesNotMatch(player, /backdropFilter/);
});
