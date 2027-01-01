import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import test from "node:test";
import {
  createEditorBatchDispatcher, createEditorDispatcher, drainPendingNativeDispatches,
} from "../src/features/editor/bridge/dispatch-facade";
import { createNativeContentRouter, type ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";
import { runProjectSwitch } from "../src/features/editor/bridge/project-switch";
import { EngineStore, type EditorCommand, type Project } from "../src/features/editor/engine/engine-core";

// Opt-in fixture. Build the octavius-app editor_bridge_probe example first.
// The transport substitutes JSON lines for Tauri IPC and does not test WebView events.
const executable = process.env.OCTAVIUS_STORE_PROBE;
test("production editor dispatch through a real native Store", { skip: !executable }, async () => {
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
  let reconciliations = 0;
  const deps = {
    isShell: () => true, isAuthority: () => true, router,
    reportError: () => {}, reconcileDecline: () => { reconciliations++; },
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
  const compare = async (ids: string[]) => {
    const native = (await envelope()).project as unknown as Project;
    for (const id of ids) {
      assert.deepEqual(store.getState().clips[id]?.display, native.clips[id]?.display);
      assert.deepEqual(store.getState().clips[id]?.appliedEffects, native.clips[id]?.appliedEffects);
    }
  };
  try {
    const initial = await envelope();
    hydrate(initial.project);
    const track = Object.values(store.getState().tracks).find((t) => t.type === "video");
    assert.ok(track);
    const clip = (id: string, from: number) => ({
      id, type: "colormatte", trackId: track.id, display: { from, to: from + 1000 },
      trim: { from: 0, to: 1000 }, details: { color: "#00ff00" },
      appliedEffects: [{ id: `fx-${id}`, kind: "brightness", params: { amount: 0.1 }, enabled: true }],
    });
    assert.equal(await batch([
      cmd("ADD_CLIP", { clip: clip("a", 0), trackId: track.id }),
      cmd("ADD_CLIP", { clip: clip("b", 0), trackId: track.id }),
      cmd("ADD_CLIP", { clip: clip("c", 3000), trackId: track.id }),
      cmd("LINK_CLIPS", { clipIds: ["a", "b"] }),
    ]), true);
    hydrate((await envelope()).project);
    assert.equal(await batch([
      cmd("MOVE_CLIP", { clipId: "a", newStart: 1200 }),
      cmd("MOVE_CLIP", { clipId: "b", newStart: 1200 }),
    ]), true);
    await compare(["a", "b", "c"]);
    assert.equal(await batch([
      cmd("TRIM_CLIP_EDGE", { clipId: "a", edge: "right", newTrim: { from: 0, to: 800 }, ripple: true }),
    ]), true);
    await compare(["a", "b", "c"]);
    assert.equal(store.getState().clips.c.display.from, 2800);

    const before = await envelope();
    assert.equal(await batch([
      cmd("MOVE_CLIP", { clipId: "a", newStart: 2200 }),
      cmd("MOVE_CLIP", { clipId: "absent", newStart: 0 }),
    ]), false);
    assert.deepEqual(await envelope(), before);
    assert.ok(reconciliations > 0);
    // The injected reconciliation hook records the request; the desktop hook performs the read.
    hydrate((await envelope()).project);
    await compare(["a", "b", "c"]);

    assert.equal(await dispatch(cmd("UPDATE_EFFECT", { clipId: "a", effectId: "fx-a", params: { amount: 0.3 } })), true);
    assert.equal(await dispatch(cmd("UPDATE_EFFECT", { clipId: "b", effectId: "fx-b", params: { amount: 0.7 } })), true);
    await compare(["a", "b"]);
    assert.equal(await invoke<boolean>("octavius_undo"), true);
    hydrate((await envelope()).project);
    await compare(["a", "b"]);
    assert.equal(await invoke<boolean>("octavius_redo"), true);
    hydrate((await envelope()).project);
    router.resetForProjectSwitch?.();
    await compare(["a", "b"]);

    // Characterize the remaining legacy ownership hazard. An unscoped native
    // cancellation restores the entire batch, including another control's edit.
    const beforeLegacy = await envelope();
    await router.batchBegin();
    assert.equal(await dispatch(cmd("UPDATE_EFFECT", { clipId: "a", effectId: "fx-a", params: { amount: 0.4 } })), true);
    assert.equal(await dispatch(cmd("UPDATE_EFFECT", { clipId: "b", effectId: "fx-b", params: { amount: 0.8 } })), true);
    await router.batchCancel(true);
    const afterLegacy = await envelope();
    assert.deepEqual(
      (afterLegacy.project.clips as unknown as Project["clips"]).b.appliedEffects,
      (beforeLegacy.project.clips as unknown as Project["clips"]).b.appliedEffects,
      "legacy cancellation also restores the unrelated control",
    );
    hydrate(afterLegacy.project);

    // Keyframe edits and retiming are computed by the production Rust Store.
    assert.equal(await dispatch(cmd("EDIT_KEYFRAME", {
      clipId: "a", property: "opacity", timeMs: 100, defaultValue: 1,
      patch: { value: 0.5, interpolation: "linear" },
    })), true);
    const key = store.getState().keyframesByClip.a.opacity.keyframes[0];
    assert.equal(await dispatch(cmd("EDIT_KEYFRAME", {
      clipId: "a", property: "opacity", keyframeId: key.id, timeMs: 200,
      patch: { outHandle: [0.3, 0.2] },
    })), true);
    assert.equal(store.getState().keyframesByClip.a.opacity.keyframes[0].time, 200);
    assert.equal(await dispatch(cmd("SET_SPEED_RAMP", {
      clipId: "a", mode: "steps", segments: [
        { fromMs: 0, toMs: 300, ratePercent: 50 },
        { fromMs: 300, toMs: 800, ratePercent: 150 },
      ],
    })), true);
    assert.equal(store.getState().keyframesByClip.a.timeRemap.keyframes[0].value, 50);

    // A task uses the native batch's history entry and revision fence.
    const beforeTask = await envelope();
    await router.batchBegin();
    assert.equal(await dispatch(cmd("MOVE_CLIP", { clipId: "a", newStart: 1700 })), true);
    const taskFence = await router.batchEnd();
    assert.ok(taskFence);
    const undone = await invoke<import("../src/features/editor/bridge/native-content-driver").RevisionFence>(
      "octavius_history_fenced", { expectedFence: taskFence, redo: false },
    );
    assert.deepEqual((await envelope()).project.clips, beforeTask.project.clips);
    const redone = await invoke<import("../src/features/editor/bridge/native-content-driver").RevisionFence>(
      "octavius_history_fenced", { expectedFence: undone, redo: true },
    );
    assert.ok(redone.revision > undone.revision);
    await assert.rejects(invoke("octavius_history_fenced", { expectedFence: taskFence, redo: false }));
    hydrate((await envelope()).project);

    const outgoing = await envelope();
    await runProjectSwitch(async () => {
      assert.equal(await dispatch(cmd("MOVE_CLIP", { clipId: "a", newStart: 5000 })), false);
      const fresh = await router.enqueuePersistence(() => invoke<Record<string, unknown>>("octavius_new_project", { name: "Replacement" }));
      assert.ok(fresh);
      hydrate(fresh);
    });
    assert.equal(store.getState().clips.a, undefined);
    assert.equal(((await envelope()).project.clips as Record<string, unknown>).a, undefined);
    await assert.rejects(
      invoke("octavius_dispatch_fenced", {
        transactionId: crypto.randomUUID(), expectedFence: outgoing.fence,
        command: cmd("MOVE_CLIP", { clipId: "a", newStart: 9000 }),
      }),
      (error: unknown) => typeof error === "object" && error !== null &&
        "code" in error && error.code === "stateDiverged",
      "a late command from the outgoing epoch must be rejected",
    );
    await drainPendingNativeDispatches();
  } finally {
    child.stdin.end();
    child.kill();
  }
});
