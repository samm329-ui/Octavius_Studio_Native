import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import test from "node:test";
import { createEditorBatchDispatcher, createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import { createNativeContentRouter, type ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";
import { EngineStore, type EditorCommand, type Project } from "../src/features/editor/engine/engine-core";

const executable = process.env.OCTAVIUS_STORE_PROBE;

test("rejected scoped edits preserve an independent control and its history", { skip: !executable }, async () => {
  const child = spawn(executable!, [], { stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
  let stderr = "";
  child.stderr.setEncoding("utf8").on("data", (chunk: string) => { stderr += chunk; });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let queue: Promise<unknown> = Promise.resolve();
  const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    const operation = queue.then(async () => {
      child.stdin.write(JSON.stringify({ command, args }) + "\n");
      const line = await lines.next();
      if (line.done) throw new Error(`Store probe exited: ${stderr}`);
      const response = JSON.parse(line.value) as { ok?: T; error?: unknown };
      if (response.error) throw response.error;
      return response.ok as T;
    });
    queue = operation.catch(() => {});
    return operation;
  };
  const store = new EngineStore();
  const router = createNativeContentRouter(invoke);
  const deps = {
    isShell: () => true, isAuthority: () => true, router,
    reportError: () => {}, reconcileDecline: () => {},
  };
  const local = (command: EditorCommand, opts?: { skipHistory?: boolean }) => store.dispatch(command, opts);
  const dispatch = createEditorDispatcher(local, deps);
  const batch = createEditorBatchDispatcher(local, deps);
  const cmd = (type: string, payload: object) => ({ type, payload }) as unknown as EditorCommand;
  const envelope = () => invoke<ProjectEnvelope>("octavius_project_envelope");
  const hydrate = (project: Record<string, unknown>) =>
    store.dispatch({ type: "LOAD_PROJECT", payload: { project: project as unknown as Project } }, { skipHistory: true });
  const amount = (project: Record<string, unknown>, clip: string) =>
    (project.clips as unknown as Project["clips"])[clip].appliedEffects[0].params.amount;
  try {
    hydrate((await envelope()).project);
    const track = Object.values(store.getState().tracks).find((item) => item.type === "video");
    assert.ok(track);
    const clip = (id: string) => ({
      id, type: "colormatte", trackId: track.id, display: { from: 0, to: 1000 },
      trim: { from: 0, to: 1000 }, details: { color: "#00ff00" },
      appliedEffects: [{ id: `fx-${id}`, kind: "brightness", params: { amount: 0.1 }, enabled: true }],
    });
    assert.equal(await batch([
      cmd("ADD_CLIP", { clip: clip("a"), trackId: track.id }),
      cmd("ADD_CLIP", { clip: clip("b"), trackId: track.id }),
    ]), true);
    hydrate((await envelope()).project);
    assert.equal(await dispatch(cmd("UPDATE_EFFECT", { clipId: "b", effectId: "fx-b", params: { amount: 0.7 } })), true);
    const before = await envelope();
    assert.equal(await batch([
      cmd("UPDATE_EFFECT", { clipId: "a", effectId: "fx-a", params: { amount: 0.4 } }),
      cmd("MOVE_CLIP", { clipId: "missing", newStart: 1000 }),
    ]), false);
    const rejected = await envelope();
    assert.deepEqual(rejected, before);
    assert.equal(amount(rejected.project, "a"), 0.1);
    assert.equal(amount(rejected.project, "b"), 0.7);
    hydrate(rejected.project);
    assert.equal(store.getState().clips.b.appliedEffects[0].params.amount, 0.7);
    assert.equal(await invoke<boolean>("octavius_undo"), true);
    assert.equal(amount((await envelope()).project, "b"), 0.1);
    assert.equal(await invoke<boolean>("octavius_redo"), true);
    assert.equal(amount((await envelope()).project, "b"), 0.7);
  } finally {
    child.stdin.end();
    child.kill();
  }
});
