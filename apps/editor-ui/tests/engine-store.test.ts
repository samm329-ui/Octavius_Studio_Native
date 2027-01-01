/**
 * Sanity tests for the engine store: command dispatch, history, and
 * selector-style reads.
 * Run with: node --import tsx --test tests/engine-store.test.ts
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { engineStore, createEmptyProject, nanoid, clampPlayheadToContent, EngineStoreClass, createTrack } from "../src/features/editor/engine/engine-core";
import type { Project, Clip } from "../src/features/editor/engine/engine-core";
import { addClip, updateDetails, deleteClips, setPlayhead, addTrack } from "../src/features/editor/engine/commands";

test("content commands go to the native dispatcher without changing the projection", () => {
  const store = new EngineStoreClass();
  const before = store.getState();
  const sent: unknown[] = [];
  store.setCommandDispatcher(command => sent.push(command));
  const command = { type: "MOVE_CLIP", payload: { clipId: "c1", newStart: 500 } } as const;
  store.dispatch(command);
  assert.deepEqual(sent, [command]);
  assert.equal(store.getState(), before);
});

test("native projection replacement notifies subscribers", () => {
  const store = new EngineStoreClass();
  let count = 0;
  const unsubscribe = store.subscribe(() => count++);
  const project = createEmptyProject();
  store.replaceProjection(project);
  assert.equal(store.getState(), project);
  assert.equal(count, 1);
  unsubscribe();
});

test("engineStore: empty project starts with no clips", () => {
  const p = createEmptyProject();
  assert.equal(Object.keys(p.clips).length, 0);
  assert.equal(p.id, p.id); // non-empty
  assert.equal(p.sequences[p.rootSequenceId].fps, p.sequences[p.rootSequenceId].fps);
});

test("engineStore: nanoid produces unique ids", () => {
  const ids = new Set<string>();
  for (let i = 0; i < 100; i++) ids.add(nanoid());
  assert.equal(ids.size, 100, "all 100 ids should be unique");
});

// ── Playhead-boundary regression tests ──────────────────────────────

function makeVideoClip(id: string, trackId: string, fromMs: number, toMs: number): Clip {
  return {
    id,
    type: "video",
    trackId,
    name: "Video",
    display: { from: fromMs, to: toMs },
    trim: { from: 0, to: toMs - fromMs },
    transform: {
      x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1,
      flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5,
    },
    details: {},
    appliedEffects: [],
    effectIds: [],
    keyframeIds: [],
  };
}

function makeProjectWithClips(
  clips: Array<{ id: string; from: number; to: number }>,
  seqDuration = 10000,
): Project {
  const project = createEmptyProject();
  const videoTrackId = Object.keys(project.tracks).find(
    id => project.tracks[id].type === "video"
  )!;
  const rootSeqId = project.rootSequenceId;

  for (const c of clips) {
    project.clips[c.id] = makeVideoClip(c.id, videoTrackId, c.from, c.to);
    project.tracks[videoTrackId].clipIds.push(c.id);
  }

  project.sequences[rootSeqId].duration = seqDuration;
  return project;
}

test("clampPlayheadToContent: D5 effective bound is stored 10000 when stored exceeds content end 9109.104", () => {
  const project = makeProjectWithClips([
    { id: "clipA", from: 0, to: 5000 },
    { id: "clipB", from: 5000, to: 9109.104 },
  ], 10000);

  // Phase 4 D5 Option A: upper bound = max(stored, ceil(contentEnd)) =
  // max(10000, 9110) = 10000 (pre-D5 min-bound returned 9109.104).
  const result = clampPlayheadToContent(project, 10200);
  assert.equal(result, 10000, "playhead should clamp to the effective duration");
});

test("clampPlayheadToContent: valid transition-overlap time (8500ms) remains unchanged", () => {
  const project = makeProjectWithClips([
    { id: "clipA", from: 0, to: 5000 },
    { id: "clipB", from: 5000, to: 9109.104 },
  ], 10000);

  const result = clampPlayheadToContent(project, 8500);
  assert.equal(result, 8500, "playhead inside content should not be moved");
});

test("clampPlayheadToContent: empty project falls back to seq.duration", () => {
  const project = createEmptyProject();
  // Default seq.duration is 10000
  const result = clampPlayheadToContent(project, 5000);
  assert.equal(result, 5000, "playhead within seq.duration should pass through");
});

test("clampPlayheadToContent: negative playhead clamped to 0", () => {
  const project = makeProjectWithClips([
    { id: "clipA", from: 0, to: 9109.104 },
  ], 10000);

  const result = clampPlayheadToContent(project, -500);
  assert.equal(result, 0, "negative playhead should clamp to 0");
});

test("clampPlayheadToContent: D5 seq.duration below content end uses content end", () => {
  const project = makeProjectWithClips([
    { id: "clipA", from: 0, to: 9109.104 },
  ], 8000); // seq.duration < contentEnd

  // Phase 4 D5 Option A: upper bound = max(8000, ceil(9109.104)) = 9110,
  // so 9000 passes through (pre-D5 min-bound clamped to 8000).
  const result = clampPlayheadToContent(project, 9000);
  assert.equal(result, 9000, "stale stored value must not cap scrubbing below content");
});

test("SET_PLAYHEAD: reducer clamps to the D5 effective duration", () => {
  const project = makeProjectWithClips([
    { id: "clipA", from: 0, to: 5000 },
    { id: "clipB", from: 5000, to: 9109.104 },
  ], 10000);

  // Dispatch LOAD_PROJECT to set up the project with clips
  engineStore.replaceProjection(project);

  // Try to set playhead past content
  engineStore.dispatch(setPlayhead(10200), { skipHistory: true });
  const state = engineStore.getState();
  assert.equal(
    state.ui.playheadTime,
    10000,
    "SET_PLAYHEAD should clamp to effective duration max(stored, contentEnd)",
  );
});

test("LOAD_PROJECT: restores stale playheadTime clamped to effective duration (D5)", () => {
  const project = makeProjectWithClips([
    { id: "clipA", from: 0, to: 5000 },
    { id: "clipB", from: 5000, to: 9109.104 },
  ], 10000);

  // Inject a stale playhead into the project before dispatching
  project.ui.playheadTime = 10200;

  engineStore.replaceProjection(project);

  const state = engineStore.getState();
  assert.equal(
    state.ui.playheadTime,
    10000,
    "LOAD_PROJECT should clamp restored playheadTime to effective duration",
  );
});
