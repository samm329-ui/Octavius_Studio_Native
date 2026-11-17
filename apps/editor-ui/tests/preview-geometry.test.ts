/**
 * tests/preview-geometry.test.ts
 *
 * Contract test for the unified preview geometry model — the same formulas
 * as the Rust implementation (preview_presenter/geometry.rs), pinned against
 * the same cases so the DOM canvas and the native swapchain cannot drift.
 *
 * RUN: node --import tsx --test tests/preview-geometry.test.ts
 */

import assert from "node:assert/strict";
import test, { describe } from "node:test";

import {
	computeDestination,
	DEFAULT_DISPLAY_SETTINGS,
	displayModeZoom,
	sequenceNormalizedToSurface,
	squarePixels,
	surfaceToSequenceNormalized,
	type DisplaySettings,
} from "../src/features/editor/player/preview-geometry";

const RESOLUTIONS: Array<[string, number, number]> = [
	["1080x1920 portrait", 1080, 1920],
	["1080x1080 square", 1080, 1080],
	["1920x1080 landscape", 1920, 1080],
	["3840x2160 4k", 3840, 2160],
	["2560x1080 ultrawide", 2560, 1080],
	["1600x900 custom non-standard", 1600, 900],
	["1366x768 odd laptop", 1366, 768],
];

const VIEWPORTS: Array<[number, number]> = [
	[1200, 750],
	[1920, 1080],
	[725, 449], // measured Program Monitor viewport at 125% DPR
	[3840, 2160],
];

function settings(mode: DisplaySettings["mode"]): DisplaySettings {
	return { ...DEFAULT_DISPLAY_SETTINGS, mode };
}

describe("Display modes — resolution matrix", () => {
	test("fit scales to the min axis and centers (no 1x cap)", () => {
		for (const [name, sw, sh] of RESOLUTIONS) {
			for (const [vw, vh] of VIEWPORTS) {
				const seq = squarePixels(settings("fit"), sw, sh);
				const t = computeDestination(vw, vh, seq);
				const expect = Math.min(vw / sw, vh / sh);
				assert.equal(t.scale, expect, `${name} in ${vw}x${vh}`);
				// Aspect preserved (never stretched).
				const aspect = t.destination.width / t.destination.height;
				assert.ok(Math.abs(aspect - sw / sh) < 1e-6, `${name} aspect drift`);
				// Centered.
				assert.equal(t.destination.x, (vw - t.destination.width) / 2);
				assert.equal(t.destination.y, (vh - t.destination.height) / 2);
				// Fully inside.
				assert.ok(t.destination.x >= -1e-9);
				assert.ok(t.destination.y >= -1e-9);
				assert.ok(t.destination.x + t.destination.width <= vw + 1e-9);
				assert.ok(t.destination.y + t.destination.height <= vh + 1e-9);
			}
		}
	});

	test("fit upscales a small sequence past 1x by design", () => {
		const t = computeDestination(
			2560,
			1440,
			squarePixels(settings("fit"), 320, 240),
		);
		assert.ok(t.scale > 1, "fit must upscale to cover: " + t.scale);
		assert.ok(Math.abs(t.destination.height - 1440) < 1e-9);
	});

	test("fill scales to the max axis and covers (crop, never stretch)", () => {
		for (const [name, sw, sh] of RESOLUTIONS) {
			for (const [vw, vh] of VIEWPORTS) {
				const seq = squarePixels(settings("fill"), sw, sh);
				const t = computeDestination(vw, vh, seq);
				assert.equal(t.scale, Math.max(vw / sw, vh / sh), `${name}`);
				assert.ok(t.destination.width >= vw - 1e-9, `${name} width`);
				assert.ok(t.destination.height >= vh - 1e-9, `${name} height`);
			}
		}
	});

	test("actual pixels is 1 sequence pixel per physical pixel", () => {
		const t = computeDestination(1200, 750, squarePixels(settings("actual"), 1920, 1080));
		assert.equal(t.scale, 1);
		assert.equal(t.destination.width, 1920);
		assert.equal(t.destination.height, 1080);
		assert.equal(t.destination.x, (1200 - 1920) / 2);
	});

	test("custom zoom is honored and pan shifts the destination", () => {
		const seq = squarePixels(
			{ mode: "custom", customScale: 2.5, panX: 120, panY: -45 },
			1920,
			1080,
		);
		const t = computeDestination(2000, 1200, seq);
		assert.equal(t.scale, 2.5);
		assert.equal(t.destination.width, 4800);
		assert.equal(t.destination.x, (2000 - 4800) / 2 + 120);
		assert.equal(t.destination.y, (1200 - 2700) / 2 - 45);
	});

	test("non-square PAR widens the composition before fitting", () => {
		// 720x576 anamorphic 16:11 → display 1048x576.
		const par = 16 / 11;
		const t = computeDestination(1000, 576, {
			settings: settings("fit"),
			sequenceWidth: 720,
			sequenceHeight: 576,
			pixelAspectNum: 16,
			pixelAspectDen: 11,
		});
		assert.ok(Math.abs(t.scale - 1000 / (720 * par)) < 1e-9);
		assert.ok(Math.abs(t.destination.width - 1000) < 1e-6);
	});

	test("surface↔sequence round trips through the transform", () => {
		for (const [name, sw, sh] of RESOLUTIONS) {
			const t = computeDestination(1920, 1080, squarePixels(settings("fit"), sw, sh));
			for (const nx of [0, 0.25, 0.5, 0.75, 1]) {
				for (const ny of [0, 0.5, 1]) {
					const p = sequenceNormalizedToSurface(t, nx, ny);
					const back = surfaceToSequenceNormalized(t, p.x, p.y);
					assert.ok(back !== null, `${name} point must map back`);
					assert.ok(Math.abs(back.x - nx) < 1e-9);
					assert.ok(Math.abs(back.y - ny) < 1e-9);
				}
			}
			assert.equal(surfaceToSequenceNormalized(t, -100, -100), null);
		}
	});
});

describe("displayModeZoom (DOM twin)", () => {
	test("fit upscales and matches the destination scale ratio", () => {
		const zoom = displayModeZoom("fit", 1920, 1080, 1920, 1080, 1);
		assert.equal(zoom, 1);
		const zoom2 = displayModeZoom("fit", 725, 449, 1920, 1080, 1);
		assert.equal(zoom2, Math.min(725 / 1920, 449 / 1080));
	});

	test("fill covers", () => {
		const zoom = displayModeZoom("fill", 725, 449, 1920, 1080, 1);
		assert.equal(zoom, Math.max(725 / 1920, 449 / 1080));
	});

	test("actual maps sequence px to physical px via dpr", () => {
		assert.equal(displayModeZoom("actual", 725, 449, 1920, 1080, 1.25), 1.25);
		assert.equal(displayModeZoom("actual", 725, 449, 1920, 1080, 2), 2);
	});

	test("fit and actual differ for small canvases — the mode matters", () => {
		// 640x360 canvas in a 1920x1080 viewport: fit scales to the bound axis
		// (3x), actual maps 1:1 physical (2x at dpr=2) — the modes are not aliases.
		assert.equal(displayModeZoom("actual", 1920, 1080, 640, 360, 2), 2);
		assert.equal(displayModeZoom("fit", 1920, 1080, 640, 360, 2), 3);
	});
});
