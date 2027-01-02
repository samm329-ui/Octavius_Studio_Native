import assert from "node:assert/strict";
import test from "node:test";
import { withNativeTestStore } from "./native-store-probe-fixture";
import { engineStore, type EditorCommand } from "../src/features/editor/engine/engine-core";
import { buildEditorTools } from "../src/features/editor/ai/tools/registry";
import { executeEditorTool } from "../src/features/editor/ai/tools/run-tool";
import { nativeProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";
import { nativeContentRouter } from "../src/features/editor/bridge/native-content-driver";

// The host substitutes JSON-lines IPC for Tauri. Commands, receipts and project
// envelopes come from the production Rust Store and production TS router.
async function withNativeAiEditor(run: (store: {
  project: () => Promise<ReturnType<typeof engineStore.getState>>;
  dispatch: (command: EditorCommand) => Promise<void>;
}) => Promise<void>) {
  await withNativeTestStore(async (store) => {
    const previousWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
    const previousProject = engineStore.getState();
    const internals = {
      invoke: async <T>(command: string, args?: unknown): Promise<T> => {
        if (command === "octavius_store_fence") {
          const envelope = await store.invoke<{ fence: T }>("octavius_project_envelope");
          return envelope.fence;
        }
        return store.invoke<T>(command, args as Record<string, unknown> | undefined);
      },
      transformCallback: () => 1,
      unregisterCallback: () => {},
    };
    Object.defineProperty(globalThis, "window", {
      configurable: true, value: { __TAURI_INTERNALS__: internals },
    });
    try {
      nativeContentRouter.resetForProjectSwitch?.();
      nativeProjectionTransactions.reset();
      engineStore.replaceProjection(await store.project());
      await run(store);
      await nativeProjectionTransactions.waitForReconciled();
    } finally {
      nativeContentRouter.resetForProjectSwitch?.();
      nativeProjectionTransactions.reset();
      engineStore.replaceProjection(previousProject);
      if (previousWindow) Object.defineProperty(globalThis, "window", previousWindow);
      else Reflect.deleteProperty(globalThis, "window");
    }
  });
}

const enabled = Boolean(process.env.OCTAVIUS_STORE_PROBE);

test("AI audio effect edits are confirmed by the native Store", { skip: !enabled }, async () => {
  await withNativeAiEditor(async (store) => {
    const initial = await store.project();
    const track = Object.values(initial.tracks).find(t => t.type === "audio");
    assert.ok(track);
    const clip = {
      id: "ai-audio", name: "Voice", type: "audio", trackId: track.id,
      display: { from: 0, to: 5000 }, trim: { from: 0, to: 5000 },
      details: {}, appliedEffects: [], effectIds: [], keyframeIds: [],
    };
    await store.dispatch({ type: "ADD_CLIP", payload: { clip, trackId: track.id } } as unknown as EditorCommand);
    engineStore.replaceProjection(await store.project());
    const tools = buildEditorTools() as Record<string, any>;
    const applied = await tools.apply_audio_effect.execute({ clipId: clip.id, kind: "compressor" }, {});
    assert.equal(applied.ok, true, JSON.stringify(applied));
    assert.equal(applied.verified, true);
    const native = await store.project();
    assert.ok(native.clips[clip.id].appliedEffects.some(e => e.id === applied.effectId));
    assert.equal(await nativeProjectionTransactions.waitForReconciled(), true);
    assert.ok(engineStore.getState().clips[clip.id].appliedEffects.some(e => e.id === applied.effectId));
    const updated = await tools.update_audio_effect.execute({
      clipId: clip.id, effectId: applied.effectId, params: { ratio: 6 },
    }, {});
    assert.equal(updated.ok, true, JSON.stringify(updated));
    assert.equal(await nativeProjectionTransactions.waitForReconciled(), true);
    assert.equal((await store.project()).clips[clip.id].appliedEffects.find(e => e.id === applied.effectId)?.params.ratio, 6);
    const removed = await tools.remove_audio_effect.execute({ clipId: clip.id, effectId: applied.effectId }, {});
    assert.equal(removed.ok, true, JSON.stringify(removed));
    assert.equal((await store.project()).clips[clip.id].appliedEffects.length, 0);
  });
});

test("slash and chat track creation use the native committed projection", { skip: !enabled }, async () => {
  await withNativeAiEditor(async (store) => {
    const result = await executeEditorTool("add_track", { type: "video" });
    assert.equal(result.ok, true, JSON.stringify(result));
    assert.equal(await nativeProjectionTransactions.waitForReconciled(), true);
    const native = Object.values((await store.project()).tracks).filter(t => t.type === "video");
    assert.equal(native.length, 2);
    assert.deepEqual(native.map(t => t.name).sort(), ["V1", "V2"]);
    assert.deepEqual(Object.keys(engineStore.getState().tracks).sort(), Object.keys((await store.project()).tracks).sort());
  });
});
