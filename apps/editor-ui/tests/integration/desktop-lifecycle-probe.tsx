"use client";

// Mount only in an isolated development route. This probe edits the current
// project, so the runner must use a disposable desktop profile.
import { useState } from "react";
import { engineStore, type EditorCommand } from "../../src/features/editor/engine/engine-core";
import { dispatchEditorCommand, dispatchEditorCommands, drainPendingNativeDispatches } from "../../src/features/editor/bridge/dispatch-facade";
import { nativeContentRouter, type ProjectEnvelope } from "../../src/features/editor/bridge/native-content-driver";
import { hydrateFromNativeProject } from "../../src/features/editor/bridge/native-authority-hydrate";
import { invokeNative, isNativeShell } from "../../src/features/editor/bridge/native-event-bridge";
import { beginEffectDrag, endEffectDrag } from "../../src/features/editor/player/effect-drag";
import { isEffectDragGestureActive } from "../../src/features/editor/player/native-preview-revision";
import { runProjectSwitch } from "../../src/features/editor/bridge/project-switch";
import { nativePersistenceClient } from "../../src/features/editor/bridge/native-persistence-client";
import { nativeProjectionTransactions } from "../../src/features/editor/bridge/native-projection-transactions";
import { commitProjectionBatch } from "../../src/features/editor/bridge/native-projection-commit";

type ClipView = { id: string; type: string; display: { from: number; to: number }; appliedEffects?: { id: string; params: Record<string, unknown> }[] };
type ProjectView = { tracks: Record<string, { id: string; type: string }>; clips: Record<string, ClipView> };
type Result = { name: string; pass: boolean; detail?: unknown };
type Scene = { clips: { clip_id: string }[] };

const command = (type: string, payload: object) => ({ type, payload }) as unknown as EditorCommand;
function check(condition: unknown, message: string): asserts condition {
  if (!condition) throw new Error(message);
}
async function envelope(): Promise<ProjectEnvelope> {
  const value = await invokeNative<ProjectEnvelope>("octavius_project_envelope");
  check(value, "Tauri IPC is unavailable");
  return value;
}
async function barrier() {
  await nativeContentRouter.enqueuePersistence(async () => undefined);
  await drainPendingNativeDispatches();
}
async function scene(timeMs: number): Promise<Scene> {
  const value = await invokeNative<Scene>("octavius_evaluate_scene", { timeMs });
  check(value, "scene evaluation unavailable");
  return value;
}
async function mirrorMatches(ids: string[]) {
  const native = (await envelope()).project as unknown as ProjectView;
  const local = engineStore.getState() as unknown as ProjectView;
  for (const id of ids) {
    const a = native.clips[id], b = local.clips[id];
    check(a && b && a.display.from === b.display.from && a.display.to === b.display.to, `mirror range differs for ${id}`);
    check(JSON.stringify(a.appliedEffects ?? []) === JSON.stringify(b.appliedEffects ?? []), `mirror effects differ for ${id}`);
  }
}

/** Exercises production TS dispatch and the real Tauri IPC/Store/evaluator. */
export async function runDesktopLifecycleProbe(): Promise<Result[]> {
  check(typeof window !== "undefined" && window.location.pathname === "/integration-proof" &&
    new URLSearchParams(window.location.search).get("disposable") === "1",
  "probe requires the isolated integration-proof route with disposable=1");
  const results: Result[] = [];
  const run = async (name: string, fn: () => Promise<unknown>) => {
    try { results.push({ name, pass: true, detail: await fn() }); }
    catch (error) { results.push({ name, pass: false, detail: String(error) }); }
  };
  check(isNativeShell(), "probe must run inside the desktop webview");
  const initial = await envelope();
  const track = Object.values((initial.project as unknown as ProjectView).tracks).find((t) => t.type === "video");
  check(track, "disposable project has no video track");
  await hydrateFromNativeProject(initial.project);
  const suffix = crypto.randomUUID();
  const a = `probe-a-${suffix}`, b = `probe-b-${suffix}`, c = `probe-c-${suffix}`;
  const fxA = `fx-a-${suffix}`, fxB = `fx-b-${suffix}`;
  const makeClip = (id: string, fx: string) => ({
    id, type: "colormatte", trackId: track.id,
    display: { from: 0, to: 1000 }, trim: { from: 0, to: 1000 },
    details: { color: "#00ff00" },
    appliedEffects: [{ id: fx, kind: "brightness", params: { amount: 0.1 }, enabled: true }],
  });
  await run("seed and link through production batch", async () => {
    const accepted = await dispatchEditorCommands([
      command("ADD_CLIP", { clip: makeClip(a, fxA), trackId: track.id }),
      command("ADD_CLIP", { clip: makeClip(b, fxB), trackId: track.id }),
      command("ADD_CLIP", { clip: { ...makeClip(c, `fx-c-${suffix}`), display: { from: 3000, to: 4000 } }, trackId: track.id }),
      command("LINK_CLIPS", { clipIds: [a, b] }),
    ]);
    check(accepted === true, "seed batch declined");
    await barrier();
    await hydrateFromNativeProject((await envelope()).project);
    await mirrorMatches([a, b]);
  });
  await run("linked move, receipt, mirror and scene", async () => {
    const before = await envelope();
    const accepted = await dispatchEditorCommands([
      command("MOVE_CLIP", { clipId: a, newStart: 1200 }),
      command("MOVE_CLIP", { clipId: b, newStart: 1200 }),
    ]);
    check(accepted === true, "move batch declined");
    await barrier();
    const after = await envelope();
    check(after.fence.revision > before.fence.revision, "revision did not advance");
    await mirrorMatches([a, b]);
    const oldIds = (await scene(200)).clips.map((c) => c.clip_id);
    const newIds = (await scene(1400)).clips.map((c) => c.clip_id);
    check(!oldIds.includes(a) && newIds.includes(a) && newIds.includes(b), "scene retained stale clip occupancy");
    return { before: before.fence.revision, after: after.fence.revision };
  });
  await run("linked ripple trim shifts downstream clips", async () => {
    const accepted = await dispatchEditorCommands([
      command("TRIM_CLIP_EDGE", { clipId: a, edge: "right", newTrim: { from: 0, to: 800 }, ripple: true }),
    ]);
    check(accepted === true, "ripple trim declined");
    await barrier();
    const project = (await envelope()).project as unknown as ProjectView;
    check(project.clips[a].display.to === 2000 && project.clips[b].display.to === 2000, "linked trim did not follow");
    check(project.clips[c].display.from === 2800, "downstream ripple did not shift");
    await mirrorMatches([a, b, c]);
    check((await scene(2850)).clips.some((clip) => clip.clip_id === c), "scene missed rippled clip");
  });
  await run("declined batch leaves native truth intact and reconciles", async () => {
    const before = await envelope();
    const accepted = await dispatchEditorCommands([
      command("MOVE_CLIP", { clipId: a, newStart: 2200 }),
      command("MOVE_CLIP", { clipId: "missing-probe-clip", newStart: 0 }),
    ]);
    check(accepted !== true, "invalid batch unexpectedly accepted");
    await barrier();
    // Reconciliation is asynchronous and queued behind the batch.
    await new Promise((resolve) => setTimeout(resolve, 100));
    const after = await envelope();
    check(after.fence.revision === before.fence.revision, "declined batch advanced revision");
    await mirrorMatches([a, b]);
  });
  await run("overlapping legacy effect controls retain independent ownership", async () => {
    beginEffectDrag();
    await dispatchEditorCommand(command("UPDATE_EFFECT", { clipId: a, effectId: fxA, params: { amount: 0.3 } }));
    beginEffectDrag();
    await dispatchEditorCommand(command("UPDATE_EFFECT", { clipId: b, effectId: fxB, params: { amount: 0.7 } }));
    endEffectDrag("first control");
    await barrier();
    const secondStillOpen = isEffectDragGestureActive();
    endEffectDrag("second control");
    await barrier();
    check(secondStillOpen, "ending the first control closed the second control's preview window");
    await mirrorMatches([a, b]);
  });
  await run("native undo and redo reach scene and UI projection", async () => {
    check(await invokeNative<boolean>("octavius_undo"), "undo declined");
    const undone = await envelope();
    await hydrateFromNativeProject(undone.project);
    await mirrorMatches([a, b]);
    check(await invokeNative<boolean>("octavius_redo"), "redo declined");
    const redone = await envelope();
    check(redone.fence.revision > undone.fence.revision, "redo revision did not advance");
    await hydrateFromNativeProject(redone.project);
    await mirrorMatches([a, b]);
    await scene(1400);
  });
  await run("project replacement rejects stale drafts and edits", async () => {
    const before = await envelope();
    const draft = nativeProjectionTransactions.begin(`stale:${a}`, before.fence.revision);
    try {
      await runProjectSwitch(async () => {
        const rejected = await dispatchEditorCommand(command("MOVE_CLIP", { clipId: a, newStart: 5000 }));
        check(rejected === false, "edit entered during project replacement");
        const fresh = await nativePersistenceClient.newProject("Disposable integration probe");
        check(fresh, "native project replacement failed");
        await hydrateFromNativeProject(fresh);
      });
      check(!(await commitProjectionBatch(draft, [command("MOVE_CLIP", { clipId: a, newStart: 5000 })])), "stale draft committed");
      const after = await envelope();
      check(!(after.project.clips as Record<string, unknown>)[a], "old clip survived replacement");
      check(!(engineStore.getState().clips as Record<string, unknown>)[a], "old projection survived replacement");
    } finally {
      nativeProjectionTransactions.cancel(draft);
      nativeProjectionTransactions.settle(draft);
    }
  });
  return results;
}

export default function DesktopLifecycleProbe() {
  const [output, setOutput] = useState("Ready");
  return <main><button onClick={() => {
    setOutput("Running");
    void runDesktopLifecycleProbe().then(
      (results) => setOutput(JSON.stringify(results, null, 2)),
      (error) => setOutput(String(error)),
    );
  }}>Run desktop lifecycle probe</button><pre id="probe-result">{output}</pre></main>;
}
