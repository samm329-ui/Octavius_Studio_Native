/**
 * tests/audio-effect-chain-guard.test.ts
 *
 * Export-safety backstops added after the 2026-11-13 audit found:
 *   - Audio Tools applied "peak-normalize" (unknown kind) into real projects.
 *   - APPLY_EFFECT accepted ANY kind, including analysis-only and
 *     clip-transform kinds that corrupt the native rack/export.
 *   - Existing projects load without quarantining unsupported effect kinds.
 *
 * RUN: node --import tsx --test tests/audio-effect-chain-guard.test.ts
 */

import { test } from "node:test";
import assert from "node:assert/strict";
import { EngineStore } from "../src/features/editor/engine/engine-core/store";
import { createEmptyProject } from "../src/features/editor/engine/engine-core/factories";
import type { Project, Clip } from "../src/features/editor/engine/engine-core/types";

function baseClip(id: string, effects: any[] = []): Clip {
	return {
		id,
		type: "audio",
		trackId: "track-1",
		name: id,
		display: { from: 0, to: 5000 },
		trim: { from: 0, to: 5000 },
		transform: {} as any,
		details: {},
		appliedEffects: effects,
		effectIds: effects.map((e) => e.id),
		keyframeIds: [],
	};
}

function projectWith(clips: Clip[]): Project {
	const p = createEmptyProject();
	for (const c of clips) p.clips[c.id] = c;
	return p;
}

const audioEffect = (id: string, kind: string, enabled = true, params: any = {}) => ({
	id,
	kind,
	params,
	enabled,
});

test("APPLY_EFFECT rejects an unknown kind and does not mutate the clip", () => {
	const p = projectWith([baseClip("a1")]);
	const store = new EngineStore(p);
	store.dispatch({
		type: "APPLY_EFFECT",
		payload: {
			clipId: "a1",
			effect: audioEffect("fx-bad", "peak-normalize"),
		},
	});
	assert.equal(store.getState().clips["a1"].appliedEffects.length, 0);
});

test("APPLY_EFFECT rejects non-chainable audio kinds (analysis + clip-transform)", () => {
	const p = projectWith([baseClip("a1")]);
	const store = new EngineStore(p);
	for (const kind of ["loudness-meter", "spectrum-analyzer", "time-stretch"]) {
		store.dispatch({
			type: "APPLY_EFFECT",
			payload: { clipId: "a1", effect: audioEffect(`fx-${kind}`, kind) },
		});
	}
	assert.equal(store.getState().clips["a1"].appliedEffects.length, 0);
});

test("APPLY_EFFECT rejects unregistered video kinds", () => {
	const p = projectWith([baseClip("a1")]);
	const store = new EngineStore(p);
	store.dispatch({
		type: "APPLY_EFFECT",
		payload: { clipId: "a1", effect: audioEffect("fx-v", "not-a-real-effect") },
	});
	assert.equal(store.getState().clips["a1"].appliedEffects.length, 0);
});

test("APPLY_EFFECT accepts a production chainable audio kind", () => {
	const p = projectWith([baseClip("a1")]);
	const store = new EngineStore(p);
	store.dispatch({
		type: "APPLY_EFFECT",
		payload: { clipId: "a1", effect: audioEffect("fx-ok", "compressor", true, { thresholdDb: -20 }) },
	});
	assert.equal(store.getState().clips["a1"].appliedEffects.length, 1);
	assert.equal(store.getState().clips["a1"].appliedEffects[0].kind, "compressor");
});

test("LOAD_PROJECT quarantines unsupported effect kinds but keeps them for recovery", () => {
	const clip = baseClip("a1", [
		audioEffect("fx-bad", "peak-normalize", true, { targetPeakDb: -1 }),
		audioEffect("fx-meter", "loudness-meter", true, {}),
		audioEffect("fx-good", "compressor", true, { thresholdDb: -18 }),
		audioEffect("fx-video", "gaussian-blur", true, {}),
		audioEffect("fx-unknown", "total-nonsense", true, {}),
	]);
	const p = projectWith([clip]);
	const store = new EngineStore(createEmptyProject());
	store.dispatch({ type: "LOAD_PROJECT", payload: { project: p } });
	const effects = store.getState().clips["a1"].appliedEffects;
	const byId = Object.fromEntries(effects.map((e) => [e.id, e])) as any;

	assert.equal(byId["fx-bad"].enabled, false, "unknown kind quarantined");
	assert.equal(byId["fx-bad"].params.targetPeakDb, -1, "params preserved for recovery");
	assert.equal(byId["fx-bad"].params.__quarantine, "unsupported-kind");

	assert.equal(byId["fx-meter"].enabled, false, "analysis kind quarantined");
	assert.equal(byId["fx-unknown"].enabled, false, "unrecognized kind quarantined");
	assert.equal(byId["fx-good"].enabled, true, "production chainable kind untouched");
	assert.equal(byId["fx-video"].enabled, true, "registered video kind untouched");
});

test("LOAD_PROJECT leaves an all-valid project unchanged", () => {
	const clip = baseClip("a1", [audioEffect("fx-ok", "normalize", true, { targetPeakDb: -1 })]);
	const p = projectWith([clip]);
	const store = new EngineStore(createEmptyProject());
	store.dispatch({ type: "LOAD_PROJECT", payload: { project: p } });
	const e = store.getState().clips["a1"].appliedEffects[0];
	assert.equal(e.enabled, true);
	assert.equal(e.params.__quarantine, undefined);
});

test("quick adjustment aliases survive hydration and subsequent effect edits", () => {
  const clip = baseClip("a1", [
    audioEffect("saturate_owned", "saturate", true, { saturation: 75 }),
    audioEffect("blur_owned", "blur", true, { radius: 12 }),
    audioEffect("brightness_owned", "brightness", true, { brightness: 150 }),
    audioEffect("disabled", "blur", false, { radius: 3 }),
    audioEffect("unknown", "unknown-kind", true, {}),
  ]);
  const store = new EngineStore(createEmptyProject());
  store.dispatch({ type: "LOAD_PROJECT", payload: { project: projectWith([clip]) } });
  const effects = store.getState().clips["a1"].appliedEffects;
  assert.deepEqual(effects.map((e) => [e.id, e.kind, e.enabled]), [
    ["saturate_owned", "saturate", true],
    ["blur_owned", "blur", true],
    ["brightness_owned", "brightness", true],
    ["disabled", "blur", false],
    ["unknown", "unknown-kind", false],
  ]);
  assert.equal(effects[0].params.saturation, 75);
  assert.equal(effects[1].params.radius, 12);
  assert.equal(effects[0].params.__quarantine, undefined);
  assert.equal(effects[1].params.__quarantine, undefined);
  store.dispatch({
    type: "APPLY_EFFECT",
    payload: { clipId: "a1", effect: audioEffect("new-blur", "blur", true, { radius: 5 }) },
  });
  assert.equal(store.getState().clips["a1"].appliedEffects.at(-1)?.id, "new-blur");
});
