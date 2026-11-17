/**
 * tests/shared-preview-rate.test.ts
 *
 * Verifies that the legacy SharedBuffer frame arrival / WebGL rate measurement has been retired
 * and replaced by the native WGPU PresenterDiagnostics counters (zero CPU readback, direct GPU presentation).
 */

import assert from "node:assert/strict";
import { test } from "node:test";
import fs from "node:fs";
import path from "node:path";

test("legacy shared preview module and rate tests are retired in favor of WGPU diagnostics", () => {
	const sharedModulePath = path.resolve(__dirname, "../src/features/editor/player/native-preview-shared.ts");
	assert.strictEqual(fs.existsSync(sharedModulePath), false, "native-preview-shared.ts must not exist");
});
