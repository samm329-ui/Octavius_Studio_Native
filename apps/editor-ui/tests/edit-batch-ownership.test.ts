import { test } from "node:test";
import assert from "node:assert/strict";
import {
  createNativeContentRouter, NativeBatchNotCommitted,
  type NativeInvoke, type TransactionReceipt,
} from "../src/features/editor/bridge/native-content-driver";
import { setProjectName } from "../src/features/editor/engine/commands";

const base = { epoch: "epoch-a", revision: 7 };
const result = { epoch: "epoch-a", revision: 8 };
const id = "00000000-0000-4000-8000-000000000001";
const commands = [setProjectName("edited")];
function receipt(outcome: TransactionReceipt["outcome"]): TransactionReceipt {
  return { transaction: id, commandTag: "EDIT_GESTURE_BATCH",
    payloadDigest: 1, base, result: outcome === "committed" ? result : base, outcome };
}

for (const outcome of ["committed", "noOp", { rejected: { reason: "unsupported" } }] as const) {
  test("batch delivers one receipt: " + JSON.stringify(outcome), async () => {
    const r = receipt(outcome);
    let deliveries = 0;
    let seenReceipt: TransactionReceipt | undefined;
    const invoke: NativeInvoke = <T>(name: string, args?: Record<string, unknown>): Promise<T> => {
      assert.equal(name, "octavius_dispatch_batch_fenced");
      assert.deepEqual(args?.expectedFence, base);
      assert.equal(args?.transactionId, id);
      assert.deepEqual(args?.commands, commands);
      return Promise.resolve({ applied: outcome === "committed", fence: r.result, receipt: r } as T) as Promise<T>;
    };
    const router = createNativeContentRouter(invoke);
    const applied = await router.batchCommands!(commands, {
      transactionId: id, expectedFence: base,
      onReceipt: seen => { deliveries++; seenReceipt = seen; },
    });
    assert.equal(applied, outcome === "committed");
    assert.equal(deliveries, 1);
    assert.deepEqual(seenReceipt, r);
  });
}

test("lost reply uses bound status and never redelivers on callback error", async () => {
  const calls: string[] = [];
  const r = receipt("committed");
  let deliveries = 0;
  const invoke: NativeInvoke = <T>(name: string, args?: Record<string, unknown>): Promise<T> => {
    calls.push(name);
    if (name === "octavius_dispatch_batch_fenced") return Promise.reject<T>(new Error("timeout"));
    assert.equal(name, "octavius_transaction_status");
    assert.deepEqual(args, { transactionId: id, expectedFence: base, commands });
    return Promise.resolve({ found: r } as T) as Promise<T>;
  };
  const router = createNativeContentRouter(invoke);
  assert.equal(await router.batchCommands!(commands, {
    transactionId: id, expectedFence: base,
    onReceipt: () => { deliveries++; throw new Error("consumer failed"); },
  }), true);
  assert.equal(deliveries, 1);
  assert.deepEqual(calls, ["octavius_dispatch_batch_fenced", "octavius_transaction_status"]);
});

test("structured stale rejection has no callback", async () => {
  let deliveries = 0;
  const invoke: NativeInvoke = <T>(_name: string) =>
    Promise.reject({ code: "stateDiverged", message: "stale", retryable: true }) as Promise<T>;
  const router = createNativeContentRouter(invoke);
  await assert.rejects(router.batchCommands!(commands, {
    transactionId: id, expectedFence: base, onReceipt: () => { deliveries++; },
  }), NativeBatchNotCommitted);
  assert.equal(deliveries, 0);
});

test("unknown lookup never resubmits", async () => {
  const calls: string[] = [];
  let deliveries = 0;
  const invoke: NativeInvoke = <T>(name: string): Promise<T> => {
    calls.push(name);
    return name === "octavius_dispatch_batch_fenced"
      ? Promise.reject<T>(new Error("timeout")) : Promise.resolve("unknown" as T) as Promise<T>;
  };
  const router = createNativeContentRouter(invoke);
  await assert.rejects(router.batchCommands!(commands, {
    transactionId: id, expectedFence: base, onReceipt: () => { deliveries++; },
  }));
  assert.equal(deliveries, 0);
  assert.deepEqual(calls, ["octavius_dispatch_batch_fenced", "octavius_transaction_status"]);
});
