import type { EditorCommand } from "../engine/engine-core";
import { nativeContentRouter } from "./native-content-driver";
import { nativeProjectionTransactions, type ProjectionTransaction } from "./native-projection-transactions";

/** Submit the exact draft under one native receipt and history boundary. */
export async function commitProjectionBatch(
  transaction: ProjectionTransaction, commands: readonly EditorCommand[],
): Promise<boolean> {
  const id = nativeProjectionTransactions.prepareCommit(transaction);
  if (!id || commands.length === 0) return false;
  const applied = await nativeContentRouter.batchCommands?.(commands, {
    transactionId: id,
    onReceipt: (receipt) => nativeProjectionTransactions.recordReceipt(
      transaction, receipt.transaction, receipt.result?.revision ?? 0, receipt.outcome === "committed",
    ),
  });
  return applied === true;
}
