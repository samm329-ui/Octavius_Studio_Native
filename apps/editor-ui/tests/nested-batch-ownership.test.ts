import assert from "node:assert/strict";
import test from "node:test";
import { EngineStore } from "../src/features/editor/engine/engine-core";

test("cancelling a nested batch retains the outer edit and its undo entry", () => {
  const store = new EngineStore();
  const original = store.getState();
  store.beginBatch();
  store.dispatch({ type: "SET_PROJECT_NAME", payload: { name: "outer" } });
  store.beginBatch();
  store.dispatch({ type: "SET_PROJECT_NAME", payload: { name: "inner" } });
  store.cancelBatch(original);
  assert.equal(store.getState().name, "outer");
  store.endBatch("outer");
  store.undo();
  assert.equal(store.getState().name, original.name);
  store.redo();
  assert.equal(store.getState().name, "outer");
});

test("a late cancellation cannot restore a project replaced during a batch", () => {
  const store = new EngineStore();
  const outgoing = store.getState();
  const replacement = new EngineStore();
  replacement.dispatch({ type: "SET_PROJECT_NAME", payload: { name: "replacement" } });
  store.beginBatch();
  store.dispatch({ type: "SET_PROJECT_NAME", payload: { name: "outgoing edit" } });
  store.dispatch({ type: "LOAD_PROJECT", payload: { project: replacement.getState() } }, { skipHistory: true });
  store.cancelBatch(outgoing);
  assert.equal(store.getState().name, "replacement");
  store.dispatch({ type: "SET_PROJECT_NAME", payload: { name: "new edit" } });
  store.undo();
  assert.equal(store.getState().name, "replacement");
});
