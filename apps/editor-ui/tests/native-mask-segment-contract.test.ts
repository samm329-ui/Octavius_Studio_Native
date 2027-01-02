/**
 * tests/native-mask-segment-contract.test.ts
 *
 * Source-level wiring contract for `octavius_mask_segment_frame`. The React
 * control invokes native through the global `invokeNative`, so the command
 * cannot be injected; this test pins the quoted literal and the wire shape
 * (canvas-normalized point prompts) in the real component source, with
 * comments stripped so prose cannot stand in for a call site.
 *
 * RUN: node --import tsx --test tests/native-mask-segment-contract.test.ts
 */

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const CONTROLS = join(
	HERE,
	"../src/features/editor/control-item/common/mask-intelligent-controls.tsx",
);

function code(path: string): string {
	return readFileSync(path, "utf8")
		.replace(/\/\*[\s\S]*?\*\//g, " ")
		.replace(/(^|[^:])\/\/.*$/gm, "$1 ");
}

test("intelligent mask controls invoke native segmentation with normalized point prompts", () => {
	const src = code(CONTROLS);
	assert.ok(
		src.includes('"octavius_mask_segment_frame"'),
		"the control must invoke the exact native segmentation command",
	);
	assert.match(
		src,
		/"octavius_mask_segment_frame",\s*\{\s*clipId,\s*maskId:\s*mask\.id,\s*timeMs:\s*playheadTime,\s*prompts:\s*\(mask\.promptPoints\s*\?\?\s*\[\]\)\.map\(\(p\)\s*=>\s*\(\{\s*type:\s*"point",\s*position:\s*\[p\.x\s*\/\s*cw,\s*p\.y\s*\/\s*ch\],\s*polarity:\s*p\.positive\s*\?\s*"positive"\s*:\s*"negative",\s*\}\)\)/,
		"prompts must be canvas-normalized point coordinates carrying polarity",
	);
	assert.ok(
		src.includes("const cw = canvasWidth || 1920") &&
			src.includes("const ch = canvasHeight || 1080"),
		"prompt positions must be divided by the real canvas dimensions",
	);
	assert.ok(
		src.indexOf("const handleGenerateMatte = useCallback") <
			src.indexOf('"octavius_mask_segment_frame"'),
		"segmentation must run from the generate-matte gesture",
	);
	assert.ok(
		src.includes("res?.contourPoints") && src.includes("res.backendId"),
		"the native contour and backend identity must feed the mask and status line",
	);
});
