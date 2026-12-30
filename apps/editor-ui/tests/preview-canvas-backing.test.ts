/**
 * Program Monitor backing-store geometry.
 *
 * The monitor is zoomed with a CSS transform, so its canvas is painted at
 * `visible size * devicePixelRatio`, not at its untransformed CSS layout box.
 * Sizing the backing store from clientWidth threw away zoomed detail and made
 * the browser upscale the canvas. These tests pin the transformed sizing.
 *
 * RUN: node --import tsx --test tests/preview-canvas-backing.test.ts
 */

import assert from "node:assert/strict";
import test, { describe } from "node:test";

import {
	MAX_CANVAS_BACKING_EDGE,
	canvasBackingSize,
	computeBlitUniforms,
} from "../src/features/editor/player/preview-blit-renderers";

describe("Program Monitor canvas backing size", () => {
	test("uses the post-transform size and DPR", () => {
		// 1920x1080 laid out at fit (zoom 0.4) on a 1.5x display.
		assert.deepEqual(canvasBackingSize(768, 432, 1.5), {
			width: 1152,
			height: 648,
		});
	});

	test("zooming in raises backing resolution instead of reusing the layout box", () => {
		// A 1280x720 layout box zoomed to 1.5x is 1920x1080 on screen. At a
		// 1.5x device ratio the new backing is 2880x1620. The old clientWidth
		// path stayed at 1920x1080 and then let CSS upscale that canvas.
		assert.deepEqual(canvasBackingSize(1920, 1080, 1.5), {
			width: 2880,
			height: 1620,
		});
	});

	test("caps on the longest edge without changing aspect ratio", () => {
		const portrait = canvasBackingSize(1080, 1920, 2);
		assert.equal(Math.max(portrait.width, portrait.height), MAX_CANVAS_BACKING_EDGE);
		assert.ok(Math.abs(portrait.width / portrait.height - 1080 / 1920) < 0.001);
	});

	test("never returns a zero-sized backing store", () => {
		assert.deepEqual(canvasBackingSize(0, 0, 2), { width: 1, height: 1 });
	});
});

describe("blit viewport authority", () => {
	test("destination math uses the backing store, not the untransformed layout box", () => {
		const canvas = {
			width: 3840,
			height: 2160,
			clientWidth: 1280,
			clientHeight: 720,
		} as HTMLCanvasElement;
		const uv = computeBlitUniforms(canvas, {
			mode: "fit",
			customScale: 1,
			sequenceWidth: 1920,
			sequenceHeight: 1080,
		});
		// A 1920x1080 fit into 3840x2160 fills the backing rectangle exactly.
		assert.deepEqual(Array.from(uv), [1, 1, 0, 0]);
	});
});
