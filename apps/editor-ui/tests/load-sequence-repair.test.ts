/**
 * tests/load-sequence-repair.test.ts
 *
 * Batch 4 (D6 + D10): the load-normalization policy table, TS half.
 * Canvas fallback 1080×1920 as a pair; fps↔timebase counterpart repair;
 * both-invalid and contradictory pairs rejected by name; every repair
 * ledgered. The Rust mirror is pinned in octavius-format tests.
 *
 * RUN: node --import tsx --test tests/load-sequence-repair.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import { createEmptyProject } from "../src/features/editor/engine/engine-core";
import {
	formatLoadRepairs,
	normalizeSequenceSettingsOnLoad,
} from "../src/features/editor/settings/load-sequence-repair";
import {
	selectCanvasSize,
	selectFps,
	selectTimebase,
} from "../src/features/editor/engine/selectors";

type AnyProject = Record<string, any>;

function withRootSeq(patch: Record<string, unknown>): AnyProject {
	const p = createEmptyProject() as unknown as AnyProject;
	const root = p.sequences[p.rootSequenceId];
	p.sequences[p.rootSequenceId] = { ...root, ...patch };
	return p;
}

function normalized(patch: Record<string, unknown>) {
	const result = normalizeSequenceSettingsOnLoad(withRootSeq(patch) as never);
	assert.ok("project" in result, `expected repair, got ${JSON.stringify(result)}`);
	return result;
}

function rootOf(project: unknown): AnyProject {
	const p = project as AnyProject;
	return p.sequences[p.rootSequenceId];
}

test("D6/D10: a fully valid project is preserved untouched (identity + no ledger)", () => {
	const p = withRootSeq({
		canvas: { width: 1920, height: 1080 },
		fps: 24000 / 1001,
		timebase: { num: 24000, den: 1001 },
		pixelAspect: { num: 8, den: 9 },
	});
	const result = normalizeSequenceSettingsOnLoad(p as never);
	assert.ok("project" in result);
	assert.equal(result.project, p as never, "valid landscape project must not be rewritten");
	assert.deepEqual(result.repairs, []);
});

test("D10: fps valid + timebase invalid (den 0) derives the timebase from fps", () => {
	const result = normalized({ fps: 30000 / 1001, timebase: { num: 30000, den: 0 } });
	assert.deepEqual(rootOf(result.project).timebase, { num: 30000, den: 1001 });
	assert.equal(result.repairs.length, 1);
	assert.equal(result.repairs[0].field, "timebase");
	assert.match(result.repairs[0].original, /"den":0/);
	assert.equal(result.repairs[0].repaired, "30000/1001");
});

test("D10: fps valid + timebase missing derives the preset rational (23.976)", () => {
	const p = withRootSeq({ fps: 23.976 });
	delete rootOf(p).timebase;
	const result = normalizeSequenceSettingsOnLoad(p as never);
	assert.ok("project" in result);
	assert.deepEqual(rootOf(result.project).timebase, { num: 24000, den: 1001 });
	assert.match(result.repairs[0].reason, /missing/);
});

test("D10: timebase valid + fps invalid (0) derives fps from the timebase", () => {
	const result = normalized({ fps: 0, timebase: { num: 24000, den: 1001 } });
	assert.equal(rootOf(result.project).fps, 24000 / 1001);
	assert.equal(result.repairs[0].field, "fps");
	assert.equal(result.repairs[0].original, "0");
});

test("D10: timebase valid + fps missing derives fps; fps string is invalid, not parsed", () => {
	const p = withRootSeq({ timebase: { num: 30, den: 1 } });
	delete rootOf(p).fps;
	const missing = normalizeSequenceSettingsOnLoad(p as never);
	assert.ok("project" in missing);
	assert.equal(rootOf(missing.project).fps, 30);

	const fromString = normalized({ fps: "30", timebase: { num: 24, den: 1 } });
	assert.equal(rootOf(fromString.project).fps, 24);
});

test("D10: both fps and timebase invalid rejects the load by name (no silent 30/1)", () => {
	for (const patch of [
		{ fps: 0, timebase: { num: 30, den: 0 } },
		{ fps: Number.NaN, timebase: undefined },
		{ fps: -24, timebase: { num: 0, den: 1 } },
		{ fps: 2000, timebase: { num: 2000, den: 1 } },
	]) {
		const p = withRootSeq(patch);
		if (patch.timebase === undefined) delete rootOf(p).timebase;
		const result = normalizeSequenceSettingsOnLoad(p as never);
		assert.ok("error" in result, `expected rejection for ${JSON.stringify(patch)}`);
		assert.match(result.error, /both fps/);
		assert.match(result.error, /no silent default/);
	}
});

test("D10: fps and timebase both valid but contradictory rejects — never guesses", () => {
	const result = normalizeSequenceSettingsOnLoad(
		withRootSeq({ fps: 30, timebase: { num: 24, den: 1 } }) as never,
	);
	assert.ok("error" in result);
	assert.match(result.error, /contradicts/);
	assert.match(result.error, /refusing to guess/);
});

test("D10: non-canonical timebase (48/2) canonicalizes to 24/1 with a ledger entry", () => {
	const result = normalized({ fps: 24, timebase: { num: 48, den: 2 } });
	assert.deepEqual(rootOf(result.project).timebase, { num: 24, den: 1 });
	assert.equal(result.repairs.length, 1);
	assert.match(result.repairs[0].reason, /canonicalized/);
});

test("D6: missing canvas falls back to canonical portrait 1080×1920 as a pair", () => {
	const p = withRootSeq({});
	delete rootOf(p).canvas;
	const result = normalizeSequenceSettingsOnLoad(p as never);
	assert.ok("project" in result);
	assert.deepEqual(rootOf(result.project).canvas, { width: 1080, height: 1920 });
	assert.equal(result.repairs[0].field, "canvas");
	assert.equal(result.repairs[0].original, "missing");
	assert.equal(result.repairs[0].repaired, "1080×1920");
});

test("D6: partial/invalid canvas sides replace the WHOLE pair, never one side", () => {
	for (const canvas of [
		{ width: 1920 },
		{ width: 0, height: 1080 },
		{ width: 1920, height: 0 },
		{ width: 20000, height: 100 },
		{ width: 16384, height: 16384 },
		{ width: 1920.5, height: 1080 },
		{ width: "1920", height: 1080 },
	]) {
		const result = normalized({ canvas });
		assert.deepEqual(
			rootOf(result.project).canvas,
			{ width: 1080, height: 1920 },
			`canvas ${JSON.stringify(canvas)} must fall back as a pair`,
		);
	}
});

test("D6: a valid custom landscape canvas is never rewritten to portrait", () => {
	const result = normalized({ canvas: { width: 2560, height: 1440 } });
	assert.deepEqual(rootOf(result.project).canvas, { width: 2560, height: 1440 });
	assert.equal(result.repairs.length, 0);
});

test("D10: invalid pixel aspect repairs to square; absent stays absent; valid canonicalizes", () => {
	const invalid = normalized({ pixelAspect: { num: 8, den: 0 } });
	assert.deepEqual(rootOf(invalid.project).pixelAspect, { num: 1, den: 1 });
	assert.equal(invalid.repairs.at(-1)?.field, "pixelAspect");

	const p = withRootSeq({});
	delete rootOf(p).pixelAspect;
	const absent = normalizeSequenceSettingsOnLoad(p as never);
	assert.ok("project" in absent);
	assert.equal(rootOf(absent.project).pixelAspect, undefined);
	assert.equal(absent.repairs.length, 0);

	const canonical = normalized({ pixelAspect: { num: 16, den: 18 } });
	assert.deepEqual(rootOf(canonical.project).pixelAspect, { num: 8, den: 9 });
});

test("D10: non-object sequence entries reject by name; repairs cover every sequence", () => {
	const p = createEmptyProject() as unknown as AnyProject;
	p.sequences[p.rootSequenceId] = "not-a-sequence";
	const bad = normalizeSequenceSettingsOnLoad(p as never);
	assert.ok("error" in bad);
	assert.match(bad.error, /not an object/);

	const multi = createEmptyProject() as unknown as AnyProject;
	multi.sequences["seq-2"] = {
		...multi.sequences[multi.rootSequenceId],
		id: "seq-2",
		canvas: { width: 0, height: 0 },
	};
	const result = normalizeSequenceSettingsOnLoad(multi as never);
	assert.ok("project" in result);
	assert.deepEqual(result.project.sequences["seq-2"].canvas, { width: 1080, height: 1920 });
	assert.ok(result.repairs.some((r) => r.sequenceId === "seq-2" && r.field === "canvas"));
});

test("D6: selectors share the fallback table (canvas pair, fps derivation, canonical timebase)", () => {
	const oversized = withRootSeq({ canvas: { width: 20000, height: 100 } }) as never;
	assert.deepEqual(selectCanvasSize(oversized), { width: 1080, height: 1920 });

	const deriveFps = withRootSeq({ fps: 0, timebase: { num: 24, den: 1 } }) as never;
	assert.equal(selectFps(deriveFps), 24);

	const fpsOnly = createEmptyProject() as unknown as AnyProject;
	fpsOnly.sequences[fpsOnly.rootSequenceId].fps = 23.976;
	delete fpsOnly.sequences[fpsOnly.rootSequenceId].timebase;
	assert.deepEqual(selectTimebase(fpsOnly as never), { num: 24000, den: 1001 });

	const nonCanonical = withRootSeq({ fps: 24, timebase: { num: 48, den: 2 } }) as never;
	assert.deepEqual(selectTimebase(nonCanonical), { num: 24, den: 1 });
});

test("D10: the repair ledger renders as an observable load notice", () => {
	const result = normalized({ canvas: { width: 0, height: 0 }, fps: 0, timebase: { num: 24, den: 1 } });
	const notice = formatLoadRepairs(result.repairs);
	assert.match(notice, /canvas: \{"width":0,"height":0\} → 1080×1920/);
	assert.match(notice, /fps: 0 → 24/);
});
