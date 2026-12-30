import type { EditorCommand } from "../engine/engine-core";
import { nativeContentRouter, type RevisionFence } from "./native-content-driver";
import { nativeProjectionTransactions, type ProjectionTransaction } from "./native-projection-transactions";

/** A gesture may commit only against the revision on which its draft began. */
export function matchesProjectionBase(baseRevision: number | null, fence: RevisionFence | null): fence is RevisionFence {
  return baseRevision !== null && fence !== null && fence.revision === baseRevision;
}

/** Submit the exact draft under one native receipt and history boundary. */
export async function commitProjectionBatch(
  transaction: ProjectionTransaction, commands: readonly EditorCommand[],
): Promise<boolean> {
  if (!commands.length || !nativeProjectionTransactions.isLatest(transaction)) return false;
  const fence = await nativeContentRouter.getProjectFence?.() ?? null;
  if (!matchesProjectionBase(transaction.baseRevision, fence) ||
      !nativeProjectionTransactions.isLatest(transaction)) return false;
  const id = nativeProjectionTransactions.prepareCommit(transaction);
  if (!id) return false;
  const applied = await nativeContentRouter.batchCommands?.(commands, {
    transactionId: id,
    expectedFence: fence,
    onReceipt: (receipt) => nativeProjectionTransactions.recordReceipt(
      transaction, receipt.transaction, receipt.result?.revision ?? 0, receipt.outcome === "committed",
    ),
  });
  return applied === true;
}
