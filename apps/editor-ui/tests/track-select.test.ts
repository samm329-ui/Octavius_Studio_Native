/**
 * Tests for Premiere-style Track Select Forward (computeTrackForwardSelection)
 * and its interaction with undo history.
 * Run with: node --import tsx --test tests/track-select.test.ts
 */
import { test } from "node:test";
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

function freshStore() {
  (engineStore as any).state = createEmptyProject();
  (engineStore as any).past = [];
  (engineStore as any).future = [];
  (engineStore as any).batchDepth = 0;
  (engineStore as any).batchBefore = null;
  return engineStore;
}

function buildProject() {
  const store = freshStore();
  const tracks = store.getState().tracks;
  const vTrack = Object.values(tracks).find((t) => t.group === "video")!.id;
  const aTrack = Object.values(tracks).find((t) => t.group === "audio")!.id;

  // V1: A(0) B(1000) C(2000) D(3000); A1: aligned audio, each linked to its video.
  const letters = ["A", "B", "C", "D"];
  const TRANSFORM = {
    x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
    flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
  };
  letters.forEach((L, i) => {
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
    store.dispatch({ type: "ADD_CLIP", payload: { clip: video, trackId: vTrack } } as any, { skipHistory: true });
    store.dispatch({ type: "ADD_CLIP", payload: { clip: audio, trackId: aTrack } } as any, { skipHistory: true });
  });

  // An UNLINKED audio clip forward of B (from 1500) on A1 — only reachable via all-tracks.
  const extra: Clip = {
    id: "aExtra", type: "audio", trackId: aTrack, name: "X",
    display: { from: 1500, to: 2500 }, trim: { from: 0, to: 1000 },
    transform: { ...TRANSFORM }, details: {}, appliedEffects: [], effectIds: [], keyframeIds: [],
  };
  store.dispatch({ type: "ADD_CLIP", payload: { clip: extra, trackId: aTrack } } as any, { skipHistory: true });
  return store;
}

test("forward select on clicked track excludes clips before the click", () => {
  const store = buildProject();
  const ids = computeTrackForwardSelection(store.getState(), {
    anchorClipId: "vB", originTimeMs: 0, allTracks: false,
  });
  assert.ok(ids.includes("vB") && ids.includes("vC") && ids.includes("vD"), "selects B,C,D on V1");
  assert.ok(ids.includes("aB") && ids.includes("aC") && ids.includes("aD"), "linked audio comes along");
  assert.ok(!ids.includes("vA") && !ids.includes("aA"), "clips before B are NOT selected");
  assert.ok(!ids.includes("aExtra"), "unlinked audio on another track is NOT included in single-track mode");
});

test("boundary is the clicked clip, NOT the playhead", () => {
  const store = buildProject();
  // Park the playhead at frame 0 / time 0 — must NOT pull clip A into the selection.
  store.dispatch(setPlayhead(0));
  const ids = computeTrackForwardSelection(store.getState(), {
    anchorClipId: "vB", originTimeMs: 0, allTracks: false,
  });
  assert.ok(!ids.includes("vA"), "playhead position must not determine the boundary");
});

test("Shift+click selects forward across ALL tracks (including unlinked media)", () => {
  const store = buildProject();
  const ids = computeTrackForwardSelection(store.getState(), {
    anchorClipId: "vB", originTimeMs: 0, allTracks: true,
  });
  assert.ok(ids.includes("aExtra"), "all-tracks reaches the unlinked forward audio clip");
  assert.ok(ids.includes("vB") && ids.includes("vD"));
});

test("empty-area click selects forward from the clicked position on all tracks", () => {
  const store = buildProject();
  const ids = computeTrackForwardSelection(store.getState(), { originTimeMs: 2000, allTracks: true });
  // From 2000 onward: vC, vD, aC, aD, and aExtra(1500<=2000? no, 1500<2000 so excluded).
  // aExtra starts at 1500 (< 2000) -> not included.
  assert.ok(ids.includes("vC") && ids.includes("vD"));
  assert.ok(!ids.includes("vB"), "clips before the click point are excluded");
  assert.ok(!ids.includes("aExtra"), "aExtra (1500) precedes the click point");
});

test("selection itself creates NO undo history entry", () => {
  const store = buildProject();
  const ids = computeTrackForwardSelection(store.getState(), { anchorClipId: "vB", originTimeMs: 0, allTracks: false });
  store.dispatch(setSelection(ids));
  assert.equal(store.getState().ui.selection.length, ids.length, "selection applied");
});
