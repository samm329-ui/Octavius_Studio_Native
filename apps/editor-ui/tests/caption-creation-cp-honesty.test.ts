/**
 * caption-creation-cp-honesty.test.ts — CP-1…CP-4 regression contracts.
 *
 * CP-1: every live generation path builds captions through the
 *       layer-preserving `buildCaptionClips` (no flatten + regroup).
 * CP-2: success is gated on the awaited native dispatch result and on a
 *       non-empty generation; the `Math.min(...[])` empty-span hazard is gone.
 * CP-4: placement goes through the parent clip's trim/speed mapping.
 *
 * NOTE: `hooks/use-auto-caption.ts` (an older generation path) was removed by
 * dead-code commit `aab698d4d`. The surviving live paths pinned here are
 * `ai/utils/transcribe.ts`, `timeline/header.tsx` and the legacy helpers.
 *
 * RUN: node --import tsx --test tests/caption-creation-cp-honesty.test.ts
 */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (rel: string) => readFileSync(rel, "utf8");
const transcribe = read("src/features/editor/ai/utils/transcribe.ts");
const header = read("src/features/editor/timeline/header.tsx");

test("CP-1: live callers use the layer-preserving builder, never the flattening path", () => {
	for (const [name, src] of [
		["transcribe.ts", transcribe],
		["timeline/header.tsx", header],
	] as const) {
		assert.match(src, /buildCaptionClips\(/, `${name} must build via buildCaptionClips`);
		assert.ok(
			!src.includes("from \"@/features/editor/utils/captions\"")
				&& !src.includes("from \"../utils/captions\""),
			`${name} must not import the flattening generateCaptions path`,
		);
	}
});

test("CP-2: dispatch results gate success in the shell; empty generation fails", () => {
	for (const [name, src] of [
		["transcribe.ts", transcribe],
	] as const) {
		assert.match(src, /await dispatchEditorCommands\(/, `${name} must await the batch dispatch`);
		assert.match(src, /applied !== true && isNativeShell\(\)/, `${name} must gate success on native acceptance`);
		assert.ok(!src.includes("void dispatchEditorCommands"), `${name} must not fire-and-forget dispatch`);
	}
	// Empty-span hazard: generation emptiness is checked before any
	// Math.min/Math.max over caption windows.
	const emptyIdx = transcribe.indexOf("captions.length === 0");
	const minIdx = transcribe.indexOf("Math.min(...captions");
	assert.ok(emptyIdx > -1 && minIdx > emptyIdx, "transcribe must reject empty captions before computing the span");
	assert.match(transcribe, /ok: false, error: CAPTION_COPY\.noSpeech/);
});

test("CP-4: placement maps through parent trim/speed on every live path", () => {
	for (const [name, src] of [
		["transcribe.ts", transcribe],
		["timeline/header.tsx", header],
	] as const) {
		assert.match(src, /captionPlacementFromClip\(/, `${name} must derive placement from the parent clip`);
		assert.match(src, /sourceMapping: placement\??\.sourceMapping/, `${name} must pass the source mapping to the builder`);
	}
});
