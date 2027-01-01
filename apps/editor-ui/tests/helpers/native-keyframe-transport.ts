import { createEmptyProject } from "../../src/features/editor/engine/engine-core";
import { nativeContentRouter } from "../../src/features/editor/bridge/native-content-driver";

export function installKeyframeTransport(applied = true) {
  const previous = Object.getOwnPropertyDescriptor(globalThis, "window");
  const project = createEmptyProject();
  let fence = { epoch: "test-epoch", revision: 1 };
  const commands: Array<Record<string, unknown>> = [];
  Object.defineProperty(globalThis, "window", { configurable: true, value: {
    __TAURI_INTERNALS__: { transformCallback: () => 1, unregisterCallback: () => {}, invoke: async (name: string, args?: Record<string, unknown>) => {
      if (name === "octavius_project_envelope") return { project, fence };
      if (name === "octavius_store_fence") return fence;
      if (name === "octavius_dispatch_fenced") {
        const command = args!.command as Record<string, unknown>;
        commands.push(command);
        const base = fence;
        if (applied) fence = { ...fence, revision: fence.revision + 1 };
        return { applied, fence, receipt: {
          transaction: args!.transactionId, base, result: fence,
          commandTag: command.type, outcome: applied ? "committed" : "noOp",
        } };
      }
      throw new Error("Unexpected native command " + name);
    } },
  } });
  nativeContentRouter.resetForProjectSwitch?.();
  return { commands, restore() {
    nativeContentRouter.resetForProjectSwitch?.();
    if (previous) Object.defineProperty(globalThis, "window", previous);
    else Reflect.deleteProperty(globalThis, "window");
  } };
}
