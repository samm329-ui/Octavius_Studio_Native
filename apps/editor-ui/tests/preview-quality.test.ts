/**
 * tests/preview-quality.test.ts
 *
 * Contract test for the adaptive preview-resolution policy. The policy caps
 * the DELIVERED transport frame only; sequence dimensions, the timeline
 * frame rate and export quality are out of scope by construction.
 *
 * RUN: node --import tsx --test tests/preview-quality.test.ts
 */

import assert from "node:assert/strict";
import test, { describe } from "node:test";

import {
	applyPreviewQualityCap,
	DEFAULT_PREVIEW_QUALITY,
	getPreviewQuality,
	PREVIEW_QUALITY_CAPS,
	PREVIEW_QUALITY_MODES,
	resetPreviewQualityForTests,
	setPreviewQuality,
	subscribePreviewQuality,
	type PreviewQualityMode,
} from "../src/features/editor/player/preview-quality";

describe("applyPreviewQualityCap", () => {
	test("modes cap the longest edge, preserving aspect ratio", () => {
		// A 720p sequence zoomed in hard demands more than Full HD of
		// transport pixels — every mode caps that demand.
		const demand = { width: 3072, height: 1728 };
		for (const [mode, cap] of Object.entries(PREVIEW_QUALITY_CAPS) as Array<
			[PreviewQualityMode, number | null]
		>) {
			const out = applyPreviewQualityCap(demand.width, demand.height, mode);
			const long = Math.max(out.width, out.height);
			if (cap === null) {
				assert.equal(long, 3072, "full mode must not downscale");
			} else {
				assert.equal(long, cap, `${mode} must cap to ${cap}`);
				assert.ok(
					Math.abs(out.width / out.height - demand.width / demand.height) < 0.01,
					`${mode} must preserve aspect ratio`,
				);
			}
		}
	});

	test("sizes at or below the cap pass through unchanged", () => {
		const out = applyPreviewQualityCap(1280, 720, "balanced");
		assert.deepEqual(out, { width: 1280, height: 720 });
		const tiny = applyPreviewQualityCap(320, 180, "performance");
		assert.deepEqual(tiny, { width: 320, height: 180 });
	});

	test("portrait and square aspects cap on the vertical/long edge", () => {
		const portrait = applyPreviewQualityCap(1728, 3072, "quality");
		assert.equal(portrait.height, 1920);
		assert.ok(Math.abs(portrait.width / portrait.height - 1728 / 3072) < 0.01);

		const square = applyPreviewQualityCap(2048, 2048, "balanced");
		assert.deepEqual(square, { width: 1280, height: 1280 });
	});

	test("4K demand lands exactly on each cap", () => {
		assert.equal(Math.max(...Object.values(applyPreviewQualityCap(3840, 2160, "performance"))), 960);
		assert.equal(Math.max(...Object.values(applyPreviewQualityCap(3840, 2160, "balanced"))), 1280);
		assert.equal(Math.max(...Object.values(applyPreviewQualityCap(3840, 2160, "quality"))), 1920);
		assert.deepEqual(applyPreviewQualityCap(3840, 2160, "full"), { width: 3840, height: 2160 });
	});

	test("degenerate inputs never yield zero-sized transports", () => {
		for (const mode of PREVIEW_QUALITY_MODES.map((m) => m.id)) {
			const out = applyPreviewQualityCap(0, 0, mode);
			assert.ok(out.width >= 1 && out.height >= 1);
		}
	});
});

describe("preview quality state", () => {
	test("defaults to balanced and round-trips through the store", () => {
		resetPreviewQualityForTests();
		assert.equal(getPreviewQuality(), DEFAULT_PREVIEW_QUALITY);
		assert.equal(DEFAULT_PREVIEW_QUALITY, "balanced");

		setPreviewQuality("performance");
		assert.equal(getPreviewQuality(), "performance");
		setPreviewQuality("full");
		assert.equal(getPreviewQuality(), "full");
		resetPreviewQualityForTests();
	});

	test("subscribers are notified on change and unsubscribed cleanly", () => {
		resetPreviewQualityForTests();
		let calls = 0;
		const off = subscribePreviewQuality(() => {
			calls += 1;
		});
		setPreviewQuality("quality");
		assert.equal(calls, 1);
		// Same-value sets must not notify.
		setPreviewQuality("quality");
		assert.equal(calls, 1);
		off();
		setPreviewQuality("balanced");
		assert.equal(calls, 1);
		resetPreviewQualityForTests();
	});
});
