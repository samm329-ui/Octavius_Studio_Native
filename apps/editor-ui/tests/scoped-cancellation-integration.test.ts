import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import test from "node:test";
import { createEditorBatchDispatcher, createEditorDispatcher } from "../src/features/editor/bridge/dispatch-facade";
import { createNativeContentRouter, type ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";
import { EngineStore, type EditorCommand, type Project } from "../src/features/editor/engine/engine-core";
import { ProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";
import { getProjectSwitchGeneration, isProjectSwitchInProgress, subscribeProjectSwitch } from "../src/features/editor/bridge/project-switch";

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
  const projection = new ProjectionTransactions<ProjectEnvelope>({
    generation: getProjectSwitchGeneration,
    switching: isProjectSwitchInProgress,
    read: () => router.enqueuePersistence(() => router.getProjectEnvelope?.() ?? Promise.resolve(null)),
    apply: (value, current) => { if (current()) store.replaceProjection(value.project as unknown as Project); },
    fence: value => value.fence,
    report: error => { throw error; },
  });
  const unsubscribe = subscribeProjectSwitch(() => projection.reset());
  const deps = {
    isShell: () => true, isAuthority: () => true, router, projection,
    reportError: () => {}, reconcileDecline: () => {},
  };
  const local = (command: EditorCommand) => store.applyPresentation(command);
  const send = createEditorDispatcher(local, deps);
  const sendBatch = createEditorBatchDispatcher(local, deps);
  const dispatch = async (command: EditorCommand) => {
    const applied = await send(command);
    if (applied) hydrate((await envelope()).project);
    return applied;
  };
  const batch = async (commands: readonly EditorCommand[]) => {
    const applied = await sendBatch(commands);
    if (applied) hydrate((await envelope()).project);
    return applied;
  };
  const cmd = (type: string, payload: object) => ({ type, payload }) as unknown as EditorCommand;
  const envelope = () => invoke<ProjectEnvelope>("octavius_project_envelope");
  const hydrate = (project: Record<string, unknown>) =>
    store.replaceProjection(project as unknown as Project);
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
    unsubscribe();
    projection.reset();
    child.stdin.end();
    child.kill();
  }
});

test("a scoped cancellation cannot roll back a later independent native edit", { skip: !executable }, async () => {
  const child = spawn(executable!, [], { stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let queue: Promise<unknown> = Promise.resolve();
  const invoke = <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    const result = queue.then(async () => {
      child.stdin.write(JSON.stringify({ command, args }) + "\n");
      const line = await lines.next();
      if (line.done) throw new Error("Store probe exited");
      const reply = JSON.parse(line.value) as { ok?: T; error?: unknown };
      if (reply.error) throw reply.error;
      return reply.ok as T;
    });
    queue = result.catch(() => {});
    return result;
  };
  const router = createNativeContentRouter(invoke);
  const rename = (name: string) => ({type: "SET_PROJECT_NAME", payload: {name}}) as EditorCommand;
  try {
    const scopeId = await router.beginEditScope();
    assert.ok(scopeId);
    assert.equal(await router.batchCommands!([rename("owned")], {transactionId: crypto.randomUUID(), scopeId}), true);
    assert.equal(await router.batchCommands!([rename("independent")]), true);
    await assert.rejects(router.finishEditScope(scopeId, false));
    const envelope = await invoke<ProjectEnvelope>("octavius_project_envelope");
    assert.equal(envelope.project.name, "independent");
    assert.equal(await invoke<boolean>("octavius_undo"), true);
    const undone = await invoke<ProjectEnvelope>("octavius_project_envelope");
    assert.equal(undone.project.name, "owned");
  } finally {
    child.stdin.end();
    child.kill();
  }
});
