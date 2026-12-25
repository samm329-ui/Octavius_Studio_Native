import test from "node:test";
import assert from "node:assert/strict";
import {
	analyzeRgbaRegionTs,
	captureMdsVisualState,
	fnv1aHex,
} from "../src/features/editor/bridge/mds-visual";

function solidRgba(width: number, height: number, rgba: [number, number, number, number]): Uint8Array {
	const out = new Uint8Array(width * height * 4);
	for (let i = 0; i < width * height; i += 1) {
		out[i * 4] = rgba[0];
		out[i * 4 + 1] = rgba[1];
		out[i * 4 + 2] = rgba[2];
		out[i * 4 + 3] = rgba[3];
	}
	return out;
}

test("fnv1aHex is deterministic and format-prefixed", () => {
	assert.equal(fnv1aHex(""), "fnv1a:811c9dc5");
	assert.equal(fnv1aHex("a"), fnv1aHex("a"));
	assert.notEqual(fnv1aHex("abc"), fnv1aHex("abd"));
	assert.match(fnv1aHex("Bold Pop"), /^fnv1a:[0-9a-f]{8}$/);
});

test("analyzeRgbaRegionTs measures opaque region correctly", () => {
	const rgba = solidRgba(16, 8, [200, 100, 50, 255]);
	const evidence = analyzeRgbaRegionTs(rgba, 16, 8, { x: 0, y: 0, width: 16, height: 8 }, "frame-1");
	assert.ok(evidence);
	assert.equal(evidence!.frame_id, "frame-1");
	assert.equal(evidence!.frame_width, 16);
	assert.equal(evidence!.frame_height, 8);
	assert.equal(evidence!.sampled_pixels, 128);
	assert.equal(evidence!.total_pixels_in_region, 128);
	assert.deepEqual(evidence!.mean_rgba, [200, 100, 50, 255]);
	assert.equal(evidence!.min_alpha, 255);
	assert.equal(evidence!.max_alpha, 255);
	assert.equal(evidence!.opaque_ratio, 1);
	assert.equal(evidence!.semi_transparent_ratio, 0);
	assert.equal(evidence!.non_transparent_ratio, 1);
	assert.equal(evidence!.background_detected, true);
	assert.equal(evidence!.sampling_stride, 1);
});

test("analyzeRgbaRegionTs treats transparent pixels as no background", () => {
	const rgba = solidRgba(8, 8, [0, 0, 0, 0]);
	const evidence = analyzeRgbaRegionTs(rgba, 8, 8, { x: 0, y: 0, width: 8, height: 8 });
	assert.ok(evidence);
	assert.equal(evidence!.min_alpha, 0);
	assert.equal(evidence!.max_alpha, 0);
	assert.equal(evidence!.non_transparent_ratio, 0);
	assert.equal(evidence!.background_detected, false);
	assert.equal(evidence!.opaque_ratio, 0);
});

test("analyzeRgbaRegionTs distinguishes semi-transparent and opaque pixels", () => {
	const width = 4;
	const height = 1;
	const rgba = new Uint8Array([
		255, 0, 0, 0,      // transparent
		255, 0, 0, 128,    // semi-transparent
		0, 255, 0, 248,    // opaque threshold
		0, 0, 255, 255,    // opaque
	]);
	const evidence = analyzeRgbaRegionTs(rgba, width, height, { x: 0, y: 0, width: 4, height: 1 });
	assert.ok(evidence);
	assert.equal(evidence!.sampled_pixels, 4);
	assert.equal(evidence!.min_alpha, 0);
	assert.equal(evidence!.max_alpha, 255);
	assert.equal(evidence!.non_transparent_ratio, 0.75);
	assert.equal(evidence!.semi_transparent_ratio, 0.25);
	assert.equal(evidence!.opaque_ratio, 0.5);
});

test("analyzeRgbaRegionTs clamps regions to frame bounds and rejects invalid input", () => {
	const rgba = solidRgba(4, 4, [10, 20, 30, 255]);
	const clamped = analyzeRgbaRegionTs(rgba, 4, 4, { x: -5, y: -5, width: 100, height: 100 });
	assert.ok(clamped);
	assert.deepEqual(clamped!.region, { x: 0, y: 0, width: 4, height: 4 });
	assert.equal(clamped!.sampled_pixels, 16);

	assert.equal(analyzeRgbaRegionTs(rgba, 0, 4, { x: 0, y: 0, width: 1, height: 1 }), null);
	assert.equal(analyzeRgbaRegionTs(new Uint8Array(4), 4, 4, { x: 0, y: 0, width: 4, height: 4 }), null);
	assert.equal(analyzeRgbaRegionTs(rgba, 4, 4, { x: 10, y: 10, width: 2, height: 2 }), null);
	assert.equal(analyzeRgbaRegionTs(rgba, 4, 4, { x: 0, y: 0, width: 0, height: 0 }), null);
});

test("analyzeRgbaRegionTs subsamples large regions under the sample cap", () => {
	const rgba = solidRgba(512, 512, [5, 6, 7, 255]);
	const evidence = analyzeRgbaRegionTs(
		rgba,
		512,
		512,
		{ x: 0, y: 0, width: 512, height: 512 },
		undefined,
		65_536,
	);
	assert.ok(evidence);
	assert.equal(evidence!.total_pixels_in_region, 512 * 512);
	assert.ok(evidence!.sampling_stride >= 2);
	assert.ok(evidence!.sampled_pixels <= 65_536);
	assert.ok(evidence!.sampled_pixels > 0);
	assert.deepEqual(evidence!.mean_rgba, [5, 6, 7, 255]);
});

test("captureMdsVisualState returns null without a DOM element", () => {
	const record = captureMdsVisualState(null, { objectId: "preset-card:x:canvas" });
	assert.equal(record, null);
});
