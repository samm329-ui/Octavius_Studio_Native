/**
 * tests/native-preview-shared-contract.test.ts
 *
 * Verifies that the legacy WebView2 SharedBuffer / WebGL2 consumer has been fully retired
 * in favor of direct native WGPU GPU texture presentation.
 */

import assert from "node:assert/strict";
import { test } from "node:test";
import fs from "node:fs";
import path from "node:path";

test("legacy native-preview-shared module is completely removed", () => {
	const legacyPath = path.resolve(__dirname, "../src/features/editor/player/native-preview-shared.ts");
	assert.strictEqual(fs.existsSync(legacyPath), false, "native-preview-shared.ts must not exist");
});

test("native preview surface does not mount any WebGL SharedBuffer canvas", () => {
	const surfaceSrc = fs.readFileSync(
		path.resolve(__dirname, "../src/features/editor/scene/native-preview-surface.tsx"),
		"utf8",
	);
	assert.ok(
		!surfaceSrc.toLowerCase().includes("webgl"),
		"surface must not reference WebGL",
	);
	// WebGL2 is the sanctioned fallback backend and lives in the renderers
	// module; the canvas must not smuggle in its own WebGL1-style path.
	const canvasSrc = fs.readFileSync(
		path.resolve(__dirname, "../src/features/editor/player/webgpu-preview-canvas.tsx"),
		"utf8",
	);
	assert.ok(
		!canvasSrc.includes("getContext(\"webgl\"") &&
			!canvasSrc.includes("getContext('webgl'") &&
			!canvasSrc.includes("#version"),
		"canvas must not embed a WebGL1 path or raw shaders",
	);
	assert.ok(
		!fs.existsSync(
			path.resolve(__dirname, "../src/features/editor/player/native-preview-overlay.tsx"),
		),
		"the native overlay module must not exist",
	);
});
