import assert from "node:assert/strict";
import { test } from "node:test";
import { createTextSliderSessions } from "../src/features/editor/bridge/text-slider-session";
import type { EditorCommand } from "../src/features/editor/engine/engine-core";

const command = (size: number): EditorCommand => ({
  type: "EDIT_TEXT", payload: { clipId: "c", edit: { kind: "properties", patch: { fontSize: size }, target: null } },
});
const turn = () => new Promise<void>(resolve => setImmediate(resolve));

test("an untouched slider does not allocate a native scope", async () => {
  let begins = 0;
  const session = createTextSliderSessions({
    begin: async () => { begins++; return "scope"; }, send: async () => true,
    finish: async () => null, reconcile: () => {}, tick: () => {}, active: () => {},
    report: error => { throw error; },
  });
  session.begin();
  await session.finish();
  assert.equal(begins, 0);
});

test("slider keeps one request in flight and sends the latest pending value", async () => {
  const sent: number[] = [];
  const closes: boolean[] = [];
  let release!: (value: boolean) => void;
  const session = createTextSliderSessions({
    begin: async () => "scope", finish: async (_, commit) => { closes.push(commit); return null; },
    send: async commands => {
      const c = commands[0];
      assert.equal(c.type, "EDIT_TEXT");
      sent.push((c as any).payload.edit.patch.fontSize);
      if (sent.length === 1) return new Promise(resolve => { release = resolve; });
      return true;
    },
    reconcile: () => {}, tick: () => {}, active: () => {}, report: error => { throw error; },
  });
  session.begin();
  const first = session.offer([command(10)])!;
  await turn();
  const middle = session.offer([command(20)])!;
  const last = session.offer([command(30)])!;
  assert.equal(await middle, false);
  const closed = session.finish();
  release(true);
  assert.equal(await first, true);
  assert.equal(await last, true);
  await closed;
  assert.deepEqual(sent, [10, 30]);
  assert.deepEqual(closes, [true]);
});

test("cancel drops pending values and requests scoped rollback after the in-flight edit", async () => {
  const closes: boolean[] = [];
  let release!: (value: boolean) => void;
  let sends = 0;
  const session = createTextSliderSessions({
    begin: async () => "scope", finish: async (_, commit) => { closes.push(commit); return null; },
    send: async () => { sends++; return new Promise(resolve => { release = resolve; }); },
    reconcile: () => {}, tick: () => {}, active: () => {}, report: error => { throw error; },
  });
  session.begin();
  const first = session.offer([command(10)])!;
  await turn();
  const pending = session.offer([command(20)])!;
  const closed = session.finish(true);
  assert.equal(await pending, false);
  release(true);
  await first;
  await closed;
  assert.equal(sends, 1);
  assert.deepEqual(closes, [false]);
});

test("failed native edits close the scope without committing", async () => {
  const closes: boolean[] = [];
  const errors: unknown[] = [];
  const session = createTextSliderSessions({
    begin: async () => "scope", send: async () => false,
    finish: async (_, commit) => { closes.push(commit); return null; },
    reconcile: () => {}, tick: () => {}, active: () => {}, report: error => { errors.push(error); },
  });
  session.begin();
  assert.equal(await session.offer([command(10)]), false);
  await session.finish();
  assert.deepEqual(closes, [false]);
  assert.equal(errors.length, 1);
});

test("repeated accepted slider values do not generate a native no-op", async () => {
  let sends = 0;
  const session = createTextSliderSessions({
    begin: async () => "scope", send: async () => { sends++; return true; },
    finish: async (_, commit) => { assert.equal(commit, true); return null; },
    reconcile: () => {}, tick: () => {}, active: () => {}, report: error => { throw error; },
  });
  session.begin();
  assert.equal(await session.offer([command(10)]), true);
  assert.equal(await session.offer([command(10)]), true);
  await session.finish();
  assert.equal(sends, 1);
});
