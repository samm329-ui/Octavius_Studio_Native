import test from "node:test";
import { withNativeTestStore } from "./native-store-probe-fixture";
import { engineStore, type EditorCommand, type Project } from "../src/features/editor/engine/engine-core";
import { nativeContentRouter } from "../src/features/editor/bridge/native-content-driver";
import { nativeProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";
import { drainPendingNativeDispatches } from "../src/features/editor/bridge/dispatch-facade";
import { endAgentTask, getActiveAgentTask } from "../src/features/editor/ai/runtime/agent-tasks";

type Store = Parameters<Parameters<typeof withNativeTestStore>[0]>[0];
let active: Store | null = null;

/** Serial test host using the production router and the real Rust Store. */
export function nativeAiTest(name: string, run: (store: Store) => Promise<void>) {
  return test(name, { skip: !process.env.OCTAVIUS_STORE_PROBE }, async () => {
    await withNativeTestStore(async (store) => {
      const previousWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
      const previousProject = engineStore.getState();
      const internals = {
        invoke: async <T>(command: string, args?: unknown): Promise<T> => {
          if (command === "octavius_store_fence") {
            const envelope = await store.invoke<{ fence: T }>("octavius_project_envelope");
            return envelope.fence;
          }
          if (command === "octavius_get_project") {
            const envelope = await store.invoke<{ project: T }>("octavius_project_envelope");
            return envelope.project;
          }
          return store.invoke<T>(command, args as Record<string, unknown> | undefined);
        },
        transformCallback: () => 1,
        unregisterCallback: () => {},
      };
      Object.defineProperty(globalThis, "window", {
        configurable: true, value: { __TAURI_INTERNALS__: internals, dispatchEvent: () => true },
      });
      active = store;
      nativeContentRouter.resetForProjectSwitch?.();
      nativeProjectionTransactions.reset();
      try {
        engineStore.replaceProjection(await store.project());
        await run(store);
        await settleNativeAiProjection();
      } finally {
        await drainPendingNativeDispatches();
        if (getActiveAgentTask()) endAgentTask("completed");
        await nativeContentRouter.enqueuePersistence(async () => undefined);
        nativeContentRouter.resetForProjectSwitch?.();
        nativeProjectionTransactions.reset();
        engineStore.replaceProjection(previousProject);
        active = null;
        if (previousWindow) Object.defineProperty(globalThis, "window", previousWindow);
        else Reflect.deleteProperty(globalThis, "window");
      }
    });
  });
}

export async function settleNativeAiProjection() {
  if (!(await drainPendingNativeDispatches())) throw new Error("Native dispatch did not commit");
  if (nativeProjectionTransactions.getStatus().status === "pending") {
    if (!(await nativeProjectionTransactions.waitForReconciled())) throw new Error("Native projection did not reconcile");
  }
}

/** Seed actual native state with commands, preserving fixture IDs. */
export async function seedNativeAiProject(partial: Partial<Project>) {
  if (!active) throw new Error("Native AI test host is required");
  const store = active;
  const send = (type: string, payload: object) =>
    store.dispatch({ type, payload } as unknown as EditorCommand);
  if (partial.tracks) {
    const initial = await store.project();
    for (const track of Object.values(initial.tracks)) await send("REMOVE_TRACK", { trackId: track.id });
    for (const track of Object.values(partial.tracks)) await send("ADD_TRACK", { track });
  }
  for (const clip of Object.values(partial.clips ?? {})) {
    await send("ADD_CLIP", { clip, trackId: clip.trackId });
  }
  for (const marker of partial.timelineMarkers ?? []) await send("ADD_MARKER", { marker });
  engineStore.replaceProjection(await store.project());
  if (partial.ui?.playheadTime != null) {
    engineStore.applyPresentation({ type: "SET_PLAYHEAD", payload: { timeMs: partial.ui.playheadTime } });
  }
}
