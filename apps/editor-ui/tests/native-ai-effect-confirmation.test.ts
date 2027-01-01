import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { test } from "node:test";
import { buildEffectsTools } from "../src/features/editor/ai/tools/effects-tools";
import { buildTextTools } from "../src/features/editor/ai/tools/text-tools";
import { buildCaptionTools } from "../src/features/editor/ai/tools/caption-tools";
import { buildClipOpsTools } from "../src/features/editor/ai/tools/clip-ops-tools";
import { buildControlTools } from "../src/features/editor/ai/tools/control-tools";
import { buildTimelineTools } from "../src/features/editor/ai/tools/timeline-tools";
import { buildTransformTools } from "../src/features/editor/ai/tools/transform-tools";
import { buildMarkerTools } from "../src/features/editor/ai/tools/marker-tools";
import { buildSequenceTools } from "../src/features/editor/ai/tools/sequence-tools";
import { buildTrackTools } from "../src/features/editor/ai/tools/track-tools";
import { buildLumetriTools } from "../src/features/editor/ai/tools/lumetri-tools";
import { buildMaskTools } from "../src/features/editor/ai/tools/mask-tools";
import { buildMediaTools } from "../src/features/editor/ai/tools/media-tools";
import { engineStore, type Project } from "../src/features/editor/engine/engine-core";
import type { ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";

// Exercises the production tool, bridge and Rust Store over a Tauri-shaped
// transport. The probe does not cover desktop events or native rendering.
const executable = process.env.OCTAVIUS_STORE_PROBE;
test("AI effect tools wait for native confirmation and reject failed edits", { skip: !executable }, async () => {
  const child = spawn(executable!, [], { stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let stderr = "";
  child.stderr.setEncoding("utf8").on("data", (chunk: string) => { stderr += chunk; });
  let queue: Promise<unknown> = Promise.resolve();
  const native = <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    const operation = queue.then(async () => {
      child.stdin.write(JSON.stringify({ command, args }) + "\n");
      const line = await lines.next();
      if (line.done) throw new Error("Store probe exited: " + stderr);
      const response = JSON.parse(line.value) as { ok?: T; error?: unknown };
      if (response.error) throw response.error;
      return response.ok as T;
    });
    queue = operation.catch(() => {});
    return operation;
  };
  const global = globalThis as unknown as { window?: unknown };
  const previous = global.window;
  const previousProject = engineStore.getState();
  let release!: () => void;
  let started!: () => void;
  const gate = new Promise<void>((resolve) => { release = resolve; });
  const dispatched = new Promise<void>((resolve) => { started = resolve; });
  let hold = true;
  let rejectNext = false;
  try {
    const initial = await native<ProjectEnvelope>("octavius_project_envelope");
    const track = Object.values(initial.project.tracks as Project["tracks"]).find(t => t.type === "video");
    assert.ok(track);
    const seeded = await native<{ applied: boolean }>("octavius_dispatch_fenced", {
      transactionId: crypto.randomUUID(), expectedFence: initial.fence,
      command: { type: "ADD_CLIP", payload: { trackId: track.id, clip: {
        id: "ai-test-clip", type: "colormatte", trackId: track.id,
        display: { from: 0, to: 1000 }, trim: { from: 0, to: 1000 },
        details: { color: "#00ff00" }, appliedEffects: [],
      } } },
    });
    assert.equal(seeded.applied, true);
    const envelope = await native<ProjectEnvelope>("octavius_project_envelope");
    engineStore.replaceProjection(envelope.project as unknown as Project);
    global.window = { __TAURI_INTERNALS__: {
      transformCallback: () => 1, unregisterCallback: () => {},
      invoke: async (command: string, args?: Record<string, unknown>) => {
        if (command === "octavius_dispatch_fenced" && hold) {
          hold = false;
          started();
          await gate;
        }
        if (command === "octavius_dispatch_fenced" && rejectNext) {
          rejectNext = false;
          throw { code: "invalidInput", message: "test rejection" };
        }
        return native(command, args);
      },
    } };
    const tools = buildEffectsTools();
    const execute = (tool: unknown, input: Record<string, unknown>) =>
      (tool as { execute: (input: Record<string, unknown>, options: object) => Promise<Record<string, unknown>> })
        .execute(input, {});
    let finished = false;
    const pending = execute(tools.apply_effect, { clipId: "ai-test-clip", kind: "gaussian-blur" })
      .then(result => { finished = true; return result; });
    await dispatched;
    assert.equal(finished, false, "tool must wait for the native command");
    release();
    const applied = await pending;
    assert.equal(applied.ok, true);
    assert.equal(applied.verified, true);
    const effectId = String(applied.effectId);
    // Projection reconciliation is asynchronous. Use the native envelope for
    // this fixture's next interaction, just as a settled editor projection does.
    const refresh = async () => engineStore.replaceProjection(
      (await native<ProjectEnvelope>("octavius_project_envelope")).project as unknown as Project,
    );
    await refresh();
    rejectNext = true;
    const rejected = await execute(tools.update_effect, {
      clipId: "ai-test-clip", effectId, params: {},
    });
    assert.equal(rejected.ok, false);
    await refresh();
    const removed = await execute(tools.remove_effect, { clipId: "ai-test-clip", effectId });
    assert.equal(removed.ok, true);
    const final = await native<ProjectEnvelope>("octavius_project_envelope");
    const clip = (final.project.clips as Project["clips"])["ai-test-clip"];
    assert.equal(clip.appliedEffects.some(effect => effect.id === effectId), false);
    // The receipt precedes the asynchronous projection read. Keep the
    // transport alive until that read has reconciled the editor store.
    if (engineStore.getState().clips["ai-test-clip"].appliedEffects.some(e => e.id === effectId)) {
      await new Promise<void>((resolve, reject) => {
        const timer = setTimeout(() => {
          unsubscribe();
          reject(new Error("Native projection did not settle"));
        }, 5000);
        const unsubscribe = engineStore.subscribe(() => {
          const current = engineStore.getState().clips["ai-test-clip"];
          if (current && !current.appliedEffects.some(e => e.id === effectId)) {
            clearTimeout(timer);
            unsubscribe();
            resolve();
          }
        });
      });
    }
    const title = await execute(buildTextTools().add_text, { text: "Title" });
    const caption = await execute(buildCaptionTools().add_caption, { text: "Caption" });
    assert.equal(title.ok, true);
    assert.equal(caption.ok, true);
    const created = await native<ProjectEnvelope>("octavius_project_envelope");
    const clips = created.project.clips as Project["clips"];
    assert.equal(clips[String(title.clipId)].trackId, title.trackId);
    assert.equal(clips[String(caption.clipId)].trackId, caption.trackId);
    const isProjected = () => Boolean(
      engineStore.getState().clips[String(title.clipId)] &&
      engineStore.getState().clips[String(caption.clipId)],
    );
    if (!isProjected()) {
      await new Promise<void>((resolve, reject) => {
        const timer = setTimeout(() => {
          unsubscribe();
          reject(new Error("Text and caption projections did not settle"));
        }, 5000);
        const unsubscribe = engineStore.subscribe(() => {
          if (isProjected()) {
            clearTimeout(timer);
            unsubscribe();
            resolve();
          }
        });
      });
    }
    await refresh();
    const renamed = await execute(buildClipOpsTools().rename_clip, { clipId: "ai-test-clip", name: "Renamed" });
    assert.equal(renamed.ok, true);
    await refresh();
    rejectNext = true;
    const rejectedRename = await execute(buildClipOpsTools().rename_clip, { clipId: "ai-test-clip", name: "Rejected" });
    assert.equal(rejectedRename.ok, false);
    rejectNext = true;
    const rejectedTrack = await execute(buildControlTools().update_track, { trackId: track.id, name: "Rejected" });
    assert.equal(rejectedTrack.ok, false);
    rejectNext = true;
    const rejectedMove = await execute(buildTimelineTools().move_clip, { clipId: "ai-test-clip", toMs: 2000 });
    assert.equal(rejectedMove.ok, false);
    const transformed = await execute(buildTransformTools().update_clip_properties, { clipId: "ai-test-clip", opacity: 0.5 });
    assert.equal(transformed.ok, true);
    await refresh();
    const duplicate = await execute(buildTimelineTools().duplicate_clip, { clipId: "ai-test-clip" });
    assert.equal(duplicate.ok, true);
    assert.notEqual(duplicate.newClipId, "ai-test-clip");
    await refresh();
    rejectNext = true;
    const rejectedMarker = await execute(buildMarkerTools().add_marker, { timeMs: 500 });
    assert.equal(rejectedMarker.ok, false);
    rejectNext = true;
    const rejectedFps = await execute(buildSequenceTools().set_fps, { fps: 24 });
    assert.equal(rejectedFps.ok, false);
    const addedTracks = await execute(buildTrackTools().add_tracks, {
      type: "video", count: 2, afterTrackId: track.id,
    });
    assert.equal(addedTracks.ok, true);
    const createdTracks = addedTracks.created as { trackId: string; name: string }[];
    assert.equal(createdTracks.length, 2);
    assert.notEqual(createdTracks[0].trackId, createdTracks[1].trackId);
    await refresh();
    const insertedTrack = await execute(buildTrackTools().insert_track, {
      trackId: track.id, position: "below",
    });
    assert.equal(insertedTrack.ok, true);
    await refresh();
    const reorderedTrack = await execute(buildTrackTools().reorder_track, {
      trackId: insertedTrack.trackId, toIndex: 0,
    });
    assert.equal(reorderedTrack.ok, true);
    await refresh();
    const grade = await execute(buildLumetriTools().set_vignette, { clipId: "ai-test-clip", amount: 20, midpoint: 50, roundness: 0, feather: 50, invert: false });
    assert.equal(grade.ok, true);
    await refresh();
    rejectNext = true;
    const rejectedGrade = await execute(buildLumetriTools().update_color_grading, { clipId: "ai-test-clip", path: "basicCorrection.exposure", value: 1 });
    assert.equal(rejectedGrade.ok, false);
    await refresh();
    const mask = await execute(buildMaskTools().add_mask, { clipId: "ai-test-clip", shape: "rect", opacity: 80 });
    assert.equal(mask.ok, true);
    await refresh();
    rejectNext = true;
    const rejectedMask = await execute(buildMaskTools().update_mask, { clipId: "ai-test-clip", maskId: mask.maskId, opacity: 10 });
    assert.equal(rejectedMask.ok, false);
    await refresh();
    const folder = await execute(buildMediaTools().create_folder, { name: "Rushes" });
    assert.equal(folder.ok, true);
    await refresh();
    rejectNext = true;
    const rejectedFolder = await execute(buildMediaTools().rename_folder, { folderId: folder.id, name: "Rejected" });
    assert.equal(rejectedFolder.ok, false);
    const finalRename = await execute(buildClipOpsTools().rename_clip, { clipId: "ai-test-clip", name: "Final name" });
    assert.equal(finalRename.ok, true);
    const renamedInProjection = () => engineStore.getState().clips["ai-test-clip"]?.name === "Final name";
    if (!renamedInProjection()) {
      await new Promise<void>((resolve, reject) => {
        const timer = setTimeout(() => {
          unsubscribe();
          reject(new Error("Final native projection did not settle"));
        }, 5000);
        const unsubscribe = engineStore.subscribe(() => {
          if (renamedInProjection()) {
            clearTimeout(timer);
            unsubscribe();
            resolve();
          }
        });
      });
    }
  } finally {
    release();
    if (previous === undefined) delete global.window;
    else global.window = previous;
    engineStore.replaceProjection(previousProject);
    child.stdin.end();
    child.kill();
  }
});
