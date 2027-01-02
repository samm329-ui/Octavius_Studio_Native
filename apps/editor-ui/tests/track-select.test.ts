/**
 * Tests for Premiere-style Track Select Forward (computeTrackForwardSelection)
 * and its interaction with undo history.
 * Run with: node --import tsx --test tests/track-select.test.ts
 */
import { nativeAiTest } from "./ai-native-fixture";
import { addClip } from "../src/features/editor/engine/commands";
import assert from "node:assert/strict";
import {
  engineStore,
  createEmptyProject,
  type Project,
  type Clip,
} from "../src/features/editor/engine/engine-core";
import { computeTrackForwardSelection } from "../src/features/editor/engine/track-select";
import { setSelection, moveClip, setPlayhead } from "../src/features/editor/engine/commands";

const FRAME = 1000 / 30;

type NativeStore = Parameters<Parameters<typeof import("./native-store-probe-fixture").withNativeTestStore>[0]>[0];
async function buildProject(native: NativeStore) {
  const tracks = (await native.project()).tracks;
  const vTrack = Object.values(tracks).find((t) => t.group === "video")!.id;
  const aTrack = Object.values(tracks).find((t) => t.group === "audio")!.id;

  // V1: A(0) B(1000) C(2000) D(3000); A1: aligned audio, each linked to its video.
  const letters = ["A", "B", "C", "D"];
  const TRANSFORM = {
    x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
    flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
  };
  for (const [i, L] of letters.entries()) {
    const from = i * 1000;
    const video: Clip = {
      id: `v${L}`, type: "video", trackId: vTrack, name: L,
      display: { from, to: from + 1000 }, trim: { from: 0, to: 1000 },
      transform: { ...TRANSFORM }, details: {}, linkGroupId: `g${L}`, appliedEffects: [], effectIds: [], keyframeIds: [],
    };
    const audio: Clip = {
      id: `a${L}`, type: "audio", trackId: aTrack, name: L,
      display: { from, to: from + 1000 }, trim: { from: 0, to: 1000 },
      transform: { ...TRANSFORM }, details: {}, linkGroupId: `g${L}`, appliedEffects: [], effectIds: [], keyframeIds: [],
    };
    await native.dispatch(addClip(video, vTrack));
    await native.dispatch(addClip(audio, aTrack));
  }

  // An UNLINKED audio clip forward of B (from 1500) on A1 — only reachable via all-tracks.
  const extra: Clip = {
    id: "aExtra", type: "audio", trackId: aTrack, name: "X",
    display: { from: 1500, to: 2500 }, trim: { from: 0, to: 1000 },
    transform: { ...TRANSFORM }, details: {}, appliedEffects: [], effectIds: [], keyframeIds: [],
  };
  await native.dispatch(addClip(extra, aTrack));
  engineStore.replaceProjection(await native.project());
  return engineStore;
}

nativeAiTest("forward select on clicked track excludes clips before the click", async (native) => {
  const store = await buildProject(native);
  const ids = computeTrackForwardSelection(store.getState(), {
    anchorClipId: "vB", originTimeMs: 0, allTracks: false,
  });
  assert.ok(ids.includes("vB") && ids.includes("vC") && ids.includes("vD"), "selects B,C,D on V1");
  assert.ok(ids.includes("aB") && ids.includes("aC") && ids.includes("aD"), "linked audio comes along");
  assert.ok(!ids.includes("vA") && !ids.includes("aA"), "clips before B are NOT selected");
  assert.ok(!ids.includes("aExtra"), "unlinked audio on another track is NOT included in single-track mode");
});

nativeAiTest("boundary is the clicked clip, NOT the playhead", async (native) => {
  const store = await buildProject(native);
  // Park the playhead at frame 0 / time 0 — must NOT pull clip A into the selection.
  store.applyPresentation(setPlayhead(0));
  const ids = computeTrackForwardSelection(store.getState(), {
    anchorClipId: "vB", originTimeMs: 0, allTracks: false,
  });
  assert.ok(!ids.includes("vA"), "playhead position must not determine the boundary");
});

nativeAiTest("Shift+click selects forward across ALL tracks (including unlinked media)", async (native) => {
  const store = await buildProject(native);
  const ids = computeTrackForwardSelection(store.getState(), {
    anchorClipId: "vB", originTimeMs: 0, allTracks: true,
  });
  assert.ok(ids.includes("aExtra"), "all-tracks reaches the unlinked forward audio clip");
  assert.ok(ids.includes("vB") && ids.includes("vD"));
});

nativeAiTest("empty-area click selects forward from the clicked position on all tracks", async (native) => {
  const store = await buildProject(native);
  const ids = computeTrackForwardSelection(store.getState(), { originTimeMs: 2000, allTracks: true });
  // From 2000 onward: vC, vD, aC, aD, and aExtra(1500<=2000? no, 1500<2000 so excluded).
  // aExtra starts at 1500 (< 2000) -> not included.
  assert.ok(ids.includes("vC") && ids.includes("vD"));
  assert.ok(!ids.includes("vB"), "clips before the click point are excluded");
  assert.ok(!ids.includes("aExtra"), "aExtra (1500) precedes the click point");
});

nativeAiTest("selection itself creates NO undo history entry", async (native) => {
  const store = await buildProject(native);
  const before = await native.invoke("octavius_undo_redo_state");
  const ids = computeTrackForwardSelection(store.getState(), { anchorClipId: "vB", originTimeMs: 0, allTracks: false });
  store.applyPresentation(setSelection(ids));
  assert.deepEqual(await native.invoke("octavius_undo_redo_state"), before);
  assert.equal(store.getState().ui.selection.length, ids.length, "selection applied");
});
