import assert from "node:assert/strict";
import { test } from "node:test";
import {
  createNativeContentRouter,
  type NativeInvoke,
  type RevisionFence,
} from "../src/features/editor/bridge/native-content-driver";
import type { EditorCommand } from "../src/features/editor/engine/engine-core";

const base: RevisionFence = { epoch: "epoch-a", revision: 4 };
const next: RevisionFence = { epoch: "epoch-a", revision: 5 };
const command = { type: "SET_PROJECT_NAME", payload: { name: "New" } } as unknown as EditorCommand;

test("a mismatched receipt cannot confirm an edit or trigger a second dispatch", async () => {
  const calls: string[] = [];
  let reads = 0;
  const invoke: NativeInvoke = async <T>(name: string, args?: Record<string, unknown>) => {
    calls.push(name);
    if (name === "octavius_project_envelope") {
      reads++;
      return { fence: reads === 1 ? base : next, project: {} } as T;
    }
    if (name === "octavius_dispatch_fenced") {
      return {
        applied: true, fence: next,
        receipt: { transaction: "another-request", commandTag: command.type,
          base, result: next, outcome: "committed" },
      } as T;
    }
    if (name === "octavius_transaction_status") {
      assert.equal(args?.transactionId, "original-request");
      return "unknown" as T;
    }
    throw new Error("Unexpected command " + name);
  };
  let resyncs = 0;
  const router = createNativeContentRouter(invoke);
  const outcome = await router.dispatchFenced!(command, {
    transactionId: "original-request", onResync: () => { resyncs++; },
  });
  assert.equal(outcome.status, "unknown");
  assert.equal(resyncs, 1);
  assert.equal(calls.filter(c => c === "octavius_dispatch_fenced").length, 1);
});

test("status recovery rejects a receipt from a different base or command", async () => {
  const invoke: NativeInvoke = async <T>(name: string) => {
    if (name === "octavius_project_envelope") return { fence: base, project: {} } as T;
    if (name === "octavius_dispatch_fenced") throw new Error("transport timeout");
    if (name === "octavius_transaction_status") {
      return { found: { transaction: "original-request", commandTag: "DELETE_CLIP",
        base, result: next, outcome: "committed" } } as T;
    }
    throw new Error("Unexpected command " + name);
  };
  const router = createNativeContentRouter(invoke);
  const outcome = await router.dispatchFenced!(command, { transactionId: "original-request" });
  assert.equal(outcome.status, "unknown");
});

test("a batch cannot acknowledge a committed receipt with a declined response", async () => {
  const invoke: NativeInvoke = async <T>(name: string, args?: Record<string, unknown>) => {
    if (name === "octavius_project_envelope") return { fence: base, project: {} } as T;
    if (name === "octavius_dispatch_batch_fenced") {
      return { applied: false, fence: next, receipt: {
        transaction: args?.transactionId, commandTag: "EDIT_GESTURE_BATCH",
        base, result: next, outcome: "committed",
      } } as T;
    }
    throw new Error("Unexpected command " + name);
  };
  const router = createNativeContentRouter(invoke);
  await assert.rejects(router.batchCommands!([command]), /Unmatched batch receipt/);
});
