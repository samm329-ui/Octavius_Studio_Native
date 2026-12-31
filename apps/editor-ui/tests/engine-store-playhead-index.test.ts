import assert from "node:assert/strict";
import { test } from "node:test";
import { EngineStoreClass } from "../src/features/editor/engine/engine-core";

test("playhead notifications skip structural listeners and preserve subscription order", () => {
  const store = new EngineStoreClass();
  const calls: string[] = [];
  store.subscribe(() => calls.push("structural"), { skipPlayhead: true });
  store.subscribe(() => calls.push("first"));
  store.subscribe(() => calls.push("second"));
  store.dispatch({ type: "SET_PLAYHEAD", payload: { timeMs: 100 } });
  assert.deepEqual(calls, ["first", "second"]);
});

test("duplicate subscriptions preserve skip policy until the last unsubscribe", () => {
  const store = new EngineStoreClass();
  let calls = 0;
  const listener = () => { calls++; };
  const first = store.subscribe(listener);
  const second = store.subscribe(listener, { skipPlayhead: true });
  first();
  store.dispatch({ type: "SET_PLAYHEAD", payload: { timeMs: 100 } });
  assert.equal(calls, 0);
  second();
  store.subscribe(listener);
  store.dispatch({ type: "SET_PLAYHEAD", payload: { timeMs: 200 } });
  assert.equal(calls, 1);
});

test("playhead notification honours listeners removed or added during dispatch", () => {
  const store = new EngineStoreClass();
  const calls: string[] = [];
  let removeSecond = () => {};
  let added = false;
  store.subscribe(() => {
    calls.push("first");
    removeSecond();
    if (!added) {
      added = true;
      store.subscribe(() => calls.push("new"));
    }
  });
  removeSecond = store.subscribe(() => calls.push("second"));
  store.dispatch({ type: "SET_PLAYHEAD", payload: { timeMs: 100 } });
  assert.deepEqual(calls, ["first", "new"]);
});

test("non-playhead changes still notify structural subscribers", () => {
  const store = new EngineStoreClass();
  let calls = 0;
  store.subscribe(() => { calls++; }, { skipPlayhead: true });
  store.dispatch({ type: "SET_PLAYING", payload: { playing: true } });
  assert.equal(calls, 1);
});
