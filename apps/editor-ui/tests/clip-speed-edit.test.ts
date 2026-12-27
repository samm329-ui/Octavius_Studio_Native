import { test } from "node:test";
import assert from "node:assert/strict";
import { planClipSpeedEdit } from "../src/features/editor/engine/clip-speed-edit";
import { EngineStore } from "../src/features/editor/engine/engine-core/store";
import { createEmptyProject } from "../src/features/editor/engine/engine-core/factories";
import type { Clip } from "../src/features/editor/engine/engine-core/types";

function fixture() {
  const project = createEmptyProject();
  const clip = {
    id: "clip", type: "video", trackId: Object.keys(project.tracks)[0],
    display: { from: 2000, to: 6700 }, trim: { from: 1500, to: 6200 },
    details: { playbackRate: 1 }, transform: {}, appliedEffects: [],
    effectIds: [], keyframeIds: [],
  } as unknown as Clip;
  project.clips[clip.id] = clip;
  return project;
}

test("speed and display are one update, preserving source trim and undo", () => {
  const project = fixture();
  const commands = planClipSpeedEdit(project, ["clip", "clip"], 250);
  assert.equal(commands.length, 1);
  assert.deepEqual(commands[0], {
    type: "UPDATE_CLIP", payload: {
      clipId: "clip", details: { timeRemap: 250 },
      display: { from: 2000, to: 3880 }, trim: { from: 1500, to: 6200 },
    },
  });
  const store = new EngineStore(project);
  store.dispatch(commands[0]);
  assert.equal(store.getState().clips.clip.details.timeRemap, 250);
  assert.equal(store.getState().clips.clip.display.to, 3880);
  store.undo();
  assert.equal(store.getState().clips.clip.display.to, 6700);
  store.redo();
  assert.equal(store.getState().clips.clip.display.to, 3880);
});

test("speed planning respects the existing playback rate and rejects invalid values", () => {
  const project = fixture();
  project.clips.clip.details.playbackRate = 2;
  const command = planClipSpeedEdit(project, ["clip"], 100)[0];
  assert.equal(command.type, "UPDATE_CLIP");
  if (command.type === "UPDATE_CLIP") assert.equal(command.payload.display?.to, 4350);
  assert.deepEqual(planClipSpeedEdit(project, ["clip"], NaN), []);
  assert.deepEqual(planClipSpeedEdit(project, ["missing"], 100), []);
});
