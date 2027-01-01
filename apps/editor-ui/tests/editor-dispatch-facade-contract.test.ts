import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  createEditorBatchDispatcher, createEditorDispatcher, drainPendingNativeDispatches,
  type FacadeDeps, type LocalDispatch,
} from "../src/features/editor/bridge/dispatch-facade";
import { addClip, addTrack, setPlayhead, setSceneMoveableRef, updateTransition } from "../src/features/editor/engine/commands";
import { createTrack, type Clip, type EditorCommand } from "../src/features/editor/engine/engine-core";

function fixture(options: { shell?: boolean; result?: boolean | null; fail?: boolean } = {}) {
  const local: EditorCommand[] = [];
  const native: EditorCommand[] = [];
  const batches: { commands: readonly EditorCommand[]; scopeId?: string }[] = [];
  const errors: unknown[] = [];
  const reconciled: string[] = [];
  const dispatchLocal: LocalDispatch = command => { local.push(command); };
  const result = () => options.fail ? Promise.reject(new Error("ipc down")) :
    Promise.resolve(options.result === undefined ? true : options.result);
  const deps: FacadeDeps = {
    isShell: () => options.shell !== false, isAuthority: () => true,
    router: {
      dispatch: command => { native.push(command); return result(); },
      batchCommands: (commands, opts) => { batches.push({ commands, scopeId: opts?.scopeId }); return result(); },
    },
    reportError: error => errors.push(error),
    reconcileDecline: type => reconciled.push(type),
  };
  return { local, native, batches, errors, reconciled, deps, dispatchLocal };
}

test("content is sent to Rust without applying a local mutation", async () => {
  const f = fixture();
  const command = updateTransition("t1", { durationMs: 900 });
  assert.equal(await createEditorDispatcher(f.dispatchLocal, f.deps)(command), true);
  assert.deepEqual(f.local, []);
  assert.deepEqual(f.native, [command]);
  assert.notStrictEqual(f.native[0], command);
});

test("commands are frozen at dispatch time", async () => {
  const f = fixture();
  const command = updateTransition("t1", { durationMs: 900 });
  const pending = createEditorDispatcher(f.dispatchLocal, f.deps)(command);
  if (command.type === "UPDATE_TRANSITION") command.payload.changes.durationMs = 10;
  await pending;
  assert.notDeepEqual(f.native[0], command);
});

test("content cannot execute locally outside the native shell", async () => {
  const f = fixture({ shell: false });
  assert.equal(await createEditorDispatcher(f.dispatchLocal, f.deps)(updateTransition("t", {})), null);
  assert.deepEqual(f.local, []);
  assert.deepEqual(f.native, []);
  assert.equal(f.errors.length, 1);
});

test("presentation state is applied immediately", async () => {
  const f = fixture();
  const command = setPlayhead(500);
  const pending = createEditorDispatcher(f.dispatchLocal, f.deps)(command);
  assert.deepEqual(f.local, [command]);
  await pending;
});

test("runtime references never cross the native bridge", async () => {
  const f = fixture();
  const command = setSceneMoveableRef({} as never);
  assert.equal(await createEditorDispatcher(f.dispatchLocal, f.deps)(command), null);
  assert.equal(f.local.length, 1);
  assert.deepEqual(f.native, []);
});

test("a declined content command is reported and reconciled once", async () => {
  const f = fixture({ result: false });
  assert.equal(await createEditorDispatcher(f.dispatchLocal, f.deps)(updateTransition("missing", {})), false);
  assert.deepEqual(f.local, []);
  assert.equal(f.errors.length, 1);
  assert.deepEqual(f.reconciled, ["UPDATE_TRANSITION"]);
});

test("native failure reaches the caller's handler and reconciles content", async () => {
  const f = fixture({ fail: true });
  const errors: unknown[] = [];
  assert.equal(await createEditorDispatcher(f.dispatchLocal, f.deps)(updateTransition("t", {}), {
    onNativeError: e => errors.push(e),
  }), null);
  assert.equal(errors.length, 1);
  assert.deepEqual(f.errors, []);
  assert.deepEqual(f.reconciled, ["UPDATE_TRANSITION"]);
});

test("a failed presentation update does not trigger project reconciliation", async () => {
  const f = fixture({ fail: true });
  await createEditorDispatcher(f.dispatchLocal, f.deps)(setPlayhead(500));
  assert.deepEqual(f.reconciled, []);
});

test("batch preserves command order and forwards its owner", async () => {
  const f = fixture();
  const track = createTrack("video", { name: "V1", order: 0 });
  const commands = [addTrack(track), addClip({ id: "c" } as Clip, track.id)];
  assert.equal(await createEditorBatchDispatcher(f.dispatchLocal, f.deps)(commands, { scopeId: "scope" }), true);
  assert.deepEqual(f.local, []);
  assert.deepEqual(f.batches, [{ commands, scopeId: "scope" }]);
});

test("a declined batch reconciles without local content execution", async () => {
  const f = fixture({ result: false });
  const track = createTrack("video", { name: "V1", order: 0 });
  assert.equal(await createEditorBatchDispatcher(f.dispatchLocal, f.deps)([addTrack(track)]), false);
  assert.deepEqual(f.local, []);
  assert.deepEqual(f.reconciled, ["ADD_TRACK"]);
});

test("a failed batch reports and reconciles once", async () => {
  const f = fixture({ fail: true });
  assert.equal(await createEditorBatchDispatcher(f.dispatchLocal, f.deps)([updateTransition("t", {})]), null);
  assert.equal(f.errors.length, 1);
  assert.deepEqual(f.reconciled, ["UPDATE_TRANSITION"]);
});

test("empty and UI-only batches do not create native transactions", async () => {
  const f = fixture();
  const dispatch = createEditorBatchDispatcher(f.dispatchLocal, f.deps);
  assert.equal(await dispatch([]), null);
  await dispatch([setSceneMoveableRef({} as never)]);
  assert.equal(f.local.length, 1);
  assert.deepEqual(f.batches, []);
});

test("off-shell batches cannot mutate project content", async () => {
  const f = fixture({ shell: false });
  assert.equal(await createEditorBatchDispatcher(f.dispatchLocal, f.deps)([updateTransition("t", {})]), null);
  assert.deepEqual(f.local, []);
  assert.deepEqual(f.batches, []);
  assert.equal(f.errors.length, 1);
});

test("draining observes pending native declines", async () => {
  const f = fixture({ result: false });
  const pending = createEditorDispatcher(f.dispatchLocal, f.deps)(updateTransition("t", {}));
  assert.equal(await drainPendingNativeDispatches(), false);
  await pending;
});

test("the facade routes through the content bridge", () => {
  const src = readFileSync(new URL("../src/features/editor/bridge/dispatch-facade.ts", import.meta.url), "utf8")
    .replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
  assert.ok(src.includes("native-content-driver"));
  assert.doesNotMatch(src, /invoke\s*\(\s*["']octavius_/);
});
