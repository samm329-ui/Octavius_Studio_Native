import assert from "node:assert/strict";
import { test } from "node:test";
import { ProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";

const turn = () => new Promise<void>(resolve => setImmediate(resolve));

test("a project switch keeps editing blocked until hydration or a successful refresh", async () => {
  const coordinator = new ProjectionTransactions<string>({
    generation: () => 1, switching: () => false,
    read: async () => "incoming", apply: () => {}, report: () => {},
  });
  coordinator.beginProjectSwitch();
  assert.equal(coordinator.isEditingBlocked(), true);
  assert.equal(coordinator.getStatus().status, "failed");
  coordinator.retry();
  assert.equal(await coordinator.waitForReconciled(), true);
  assert.equal(coordinator.isEditingBlocked(), false);
  coordinator.beginProjectSwitch();
  coordinator.reset();
  assert.equal(coordinator.isEditingBlocked(), false, "successful hydration clears the lock");
});

test("a committed revision remains blocked until a projection-only retry reaches it", async () => {
  let revision = 4;
  let reads = 0;
  const applied: number[] = [];
  const coordinator = new ProjectionTransactions<{ epoch: string; revision: number }>({
    generation: () => 0, switching: () => false,
    read: async () => { reads++; return { epoch: "a", revision }; },
    fence: value => value,
    apply: value => { applied.push(value.revision); },
    report: () => {},
  });
  coordinator.request(0, { epoch: "a", revision: 5 });
  assert.equal(coordinator.getStatus().status, "pending");
  assert.equal(await coordinator.waitForReconciled(), false);
  assert.equal(coordinator.getStatus().status, "failed");
  assert.equal(coordinator.isEditingBlocked(), true);
  revision = 5;
  coordinator.retry();
  assert.equal(coordinator.isEditingBlocked(), true, "retry keeps editing locked");
  assert.equal(await coordinator.waitForReconciled(), true);
  assert.equal(coordinator.isEditingBlocked(), false);
  assert.deepEqual(applied, [5]);
  assert.equal(reads, 2);
});

test("a project switch discards a pending projection and its revision requirement", async () => {
  let generation = 0;
  let finish!: (value: { epoch: string; revision: number }) => void;
  const read = new Promise<{ epoch: string; revision: number }>(resolve => { finish = resolve; });
  const applied: number[] = [];
  const coordinator = new ProjectionTransactions({
    generation: () => generation, switching: () => false, read: () => read,
    fence: value => value, apply: value => { applied.push(value.revision); }, report: () => {},
  });
  coordinator.request(0, { epoch: "old", revision: 20 });
  const waiting = coordinator.waitForReconciled();
  generation++;
  coordinator.reset();
  finish({ epoch: "old", revision: 20 });
  await turn();
  assert.equal(await waiting, false);
  assert.deepEqual(applied, []);
  assert.equal(coordinator.getStatus().status, "idle");
});

test("a stalled projection reports failure without applying or resubmitting an edit", async () => {
  let applied = false;
  const coordinator = new ProjectionTransactions<string>({
    generation: () => 0, switching: () => false, readTimeoutMs: 5,
    read: () => new Promise(() => {}), apply: () => { applied = true; }, report: () => {},
  });
  coordinator.request();
  assert.equal(await coordinator.waitForReconciled(), false);
  assert.equal(coordinator.getStatus().status, "failed");
  assert.equal(coordinator.isEditingBlocked(), true);
  assert.equal(applied, false);
});
