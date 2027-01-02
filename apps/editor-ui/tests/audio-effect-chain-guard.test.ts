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
import { nativeAiTest } from "./ai-native-fixture";
import { createNativeContentRouter } from "../src/features/editor/bridge/native-content-driver";
import { addClip } from "../src/features/editor/engine/commands";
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

type NativeStore = Parameters<Parameters<typeof import("./native-store-probe-fixture").withNativeTestStore>[0]>[0];
async function seedAudio(store: NativeStore) {
  const track = Object.values((await store.project()).tracks).find(t => t.type === "audio")!;
  const clip = { ...baseClip("a1"), trackId: track.id,
    transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 } };
  await store.dispatch(addClip(clip, track.id));
}
async function apply(store: NativeStore, kind: string) {
  return store.tryDispatch({ type: "APPLY_EFFECT", payload: { clipId: "a1", effect: audioEffect(`fx-${kind}`, kind) } });
}

nativeAiTest("APPLY_EFFECT rejects an unknown kind and does not mutate the clip", async (store) => {
  await seedAudio(store);
  assert.equal(await apply(store, "peak-normalize"), false);
  assert.equal((await store.project()).clips.a1.appliedEffects.length, 0);
});
nativeAiTest("APPLY_EFFECT rejects non-chainable audio kinds (analysis + clip-transform)", async (store) => {
  await seedAudio(store);
  for (const kind of ["loudness-meter", "spectrum-analyzer", "time-stretch"]) assert.equal(await apply(store, kind), false);
  assert.equal((await store.project()).clips.a1.appliedEffects.length, 0);
});
nativeAiTest("APPLY_EFFECT rejects unregistered video kinds", async (store) => {
  await seedAudio(store);
  assert.equal(await apply(store, "not-a-real-effect"), false);
  assert.equal((await store.project()).clips.a1.appliedEffects.length, 0);
});
nativeAiTest("APPLY_EFFECT accepts a production chainable audio kind", async (store) => {
  await seedAudio(store);
  assert.equal(await apply(store, "compressor"), true);
  assert.equal((await store.project()).clips.a1.appliedEffects[0].kind, "compressor");
});

nativeAiTest("native hydration quarantines unsupported effect kinds but keeps them for recovery", async (store) => {
	await seedAudio(store);
	const effects = [
		audioEffect("fx-bad", "peak-normalize", true, { targetPeakDb: -1 }),
		audioEffect("fx-meter", "loudness-meter", true, {}),
		audioEffect("fx-good", "compressor", true, { thresholdDb: -18 }),
		audioEffect("fx-video", "gaussian-blur", true, {}),
		audioEffect("fx-unknown", "total-nonsense", true, {}),
	];
	const p = await store.project();
	p.clips.a1.appliedEffects = effects;
	const loaded = await store.invoke<{ project: Project }>("octavius_project_hydrate", { project: p });
	const byId = Object.fromEntries(loaded.project.clips.a1.appliedEffects.map((e) => [e.id, e])) as any;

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
	store.replaceProjection(p);
	const e = store.getState().clips["a1"].appliedEffects[0];
	assert.equal(e.enabled, true);
	assert.equal(e.params.__quarantine, undefined);
});

nativeAiTest("quick adjustment aliases survive native hydration and subsequent effect edits", async (store) => {
  await seedAudio(store);
  const effectsToLoad = [
    audioEffect("saturate_owned", "saturate", true, { saturation: 75 }),
    audioEffect("blur_owned", "blur", true, { radius: 12 }),
    audioEffect("brightness_owned", "brightness", true, { brightness: 150 }),
    audioEffect("disabled", "blur", false, { radius: 3 }),
    audioEffect("unknown", "unknown-kind", true, {}),
  ];
  const p = await store.project();
  p.clips.a1.appliedEffects = effectsToLoad;
  const loaded = await store.invoke<{ project: Project }>("octavius_project_hydrate", { project: p });
  const effects = loaded.project.clips.a1.appliedEffects;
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
  const router = createNativeContentRouter(store.invoke);
  assert.equal(await router.batchCommands!([{
    type: "APPLY_EFFECT",
    payload: { clipId: "a1", effect: audioEffect("new-blur", "blur", true, { radius: 5 }) },
  }], { transactionId: crypto.randomUUID() }), true);
  assert.equal((await store.project()).clips["a1"].appliedEffects.at(-1)?.id, "new-blur");
});
