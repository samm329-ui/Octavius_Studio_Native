/**
 * tests/null-envelope-contract.test.ts
 *
 * Regression for QUAL-05 / F10: a null or malformed project envelope from the
 * native side must fail closed (offShell / null), never throw a TypeError.
 *
 * The driver previously checked only the *pending* invoke result:
 *   const envPending = invokeNative<ProjectEnvelope>("octavius_project_envelope");
 *   if (!envPending) return ...;
 *   const env = await envPending;      // env can be null here
 *   confirmedFence = env.fence;        // TypeError
 */

import { test } from "node:test";
import assert from "node:assert/strict";

import {
	createNativeContentRouter,
	reconcileReceipt,
	replaceEntityIdsEverywhere,
} from "../src/features/editor/bridge/native-content-driver";
import { createTrack } from "../src/features/editor/engine/engine-core";
import { setProjectName } from "../src/features/editor/engine/commands";
import { nativeAiTest, seedNativeAiProject } from "./ai-native-fixture";

const nullEnvelopeInvoke = <T>(cmd: string): Promise<T> => {
	if (cmd === "octavius_project_envelope") {
		return Promise.resolve(null as unknown as T);
	}
	return Promise.reject(new Error(`unexpected command ${cmd}`));
};

test("dispatchFenced fails closed on a null envelope instead of throwing", async () => {
	const router = createNativeContentRouter(nullEnvelopeInvoke);
	const outcome = await router.dispatchFenced!(setProjectName("A"));
	assert.equal(outcome.status, "offShell");
});

test("batchCommands fails closed on a null envelope instead of throwing", async () => {
	const router = createNativeContentRouter(nullEnvelopeInvoke);
	const result = await router.batchCommands!([setProjectName("A")]);
	assert.equal(result, null);
});

nativeAiTest("G1: split receipt maps temporary references to committed native clips", async (store) => {
  const track = createTrack("video", { name: "V1", order: 0 });
  const clip = {
    id: "c1", trackId: track.id, type: "video", name: "Clip 1",
    display: { from: 0, to: 2000 }, trim: { from: 0, to: 2000 },
    details: {}, appliedEffects: [], effectIds: [], keyframeIds: [],
    transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
  };
  await seedNativeAiProject({ tracks: { [track.id]: track }, clips: { c1: clip } } as never);
  const router = createNativeContentRouter(store.invoke);
  const outcome = await router.dispatchFenced!({
    type: "SPLIT_CLIP",
    payload: { clipId: "c1", splitTimeMs: 1000, temporaryIds: { left: "tmp-l", right: "tmp-r" } },
  });
  assert.equal(outcome.status, "applied");
  if (outcome.status !== "applied") return;
  const mappings = outcome.receipt.idMappings!;
  assert.equal(mappings.length, 2);
  const native = await store.project();
  const left = mappings.find(m => m.temporaryId === "tmp-l")!.authoritativeId;
  const right = mappings.find(m => m.temporaryId === "tmp-r")!.authoritativeId;
  assert.equal(native.clips[left].display.to, 1000);
  assert.equal(native.clips[right].display.from, 1000);
  const provisional = replaceEntityIdsEverywhere(
    { ...native, ui: { ...native.ui, selection: [left, right] } } as unknown as Record<string, unknown>,
    new Map([[left, "tmp-l"], [right, "tmp-r"]]),
  );
  const reconciled = reconcileReceipt(outcome.receipt, provisional);
  const clips = reconciled.clips as Record<string, { id: string }>;
  const tracks = reconciled.tracks as Record<string, { clipIds: string[] }>;
  const ui = reconciled.ui as { selection: string[] };
  assert.equal(clips["tmp-l"], undefined);
  assert.equal(clips[left].id, left);
  assert.equal(clips[right].id, right);
  assert.deepEqual(tracks[track.id].clipIds, [left, right]);
  assert.deepEqual(ui.selection, [left, right]);
});
