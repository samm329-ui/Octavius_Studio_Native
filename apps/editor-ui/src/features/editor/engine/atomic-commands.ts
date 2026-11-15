/**
 * engine/atomic-commands.ts — apply a sequence of engine commands atomically.
 *
 * Local leg: ONE engineStore batch (one undo entry).
 * Native leg: the SAME commands replayed in order inside ONE native batch
 * (rollback-on-decline — identical semantics to timeline paste).
 *
 * Module-level so any workspace can reuse it without importing range-ops.
 */

import { engineStore, type EditorCommand } from "./engine-core";
import { nativeContentRouter } from "../bridge/native-content-driver";

export function applyAtomicCommands(commands: EditorCommand[], label: string): void {
  if (commands.length === 0) return;
  engineStore.beginBatch();
  for (const cmd of commands) engineStore.dispatch(cmd);
  engineStore.endBatch(label);
  void (async () => {
    try {
      await nativeContentRouter.batchBegin();
      for (const cmd of commands) {
        const applied = await nativeContentRouter.dispatch(cmd);
        if (applied === false) {
          throw new Error(
            `native declined ${(cmd as { type?: unknown }).type ?? "command"}`,
          );
        }
      }
      await nativeContentRouter.batchEnd();
    } catch (err) {
      console.error("[atomic-commands] native mirror failed", err);
      try {
        await nativeContentRouter.batchCancel(true);
      } catch {
        /* best effort */
      }
    }
  })();
}
