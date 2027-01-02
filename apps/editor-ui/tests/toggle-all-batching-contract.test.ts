/**
 * tests/toggle-all-batching-contract.test.ts
 *
 * D33: toggling output for every track dispatched one command per track, so
 * the gesture cost N undo entries on both stacks. It must run inside one local
 * batch and one native batch, like the track-delete gesture in the same file.
 *
 * No DOM harness exists for the component, so the structural guarantee is
 * pinned at the source level.
 *
 * RUN: node --import tsx --test tests/toggle-all-batching-contract.test.ts
 */

import { test } from "node:test";
import { nativeAiTest, settleNativeAiProjection } from "./ai-native-fixture";
import { submitOwnedNativeBatch } from "../src/features/editor/bridge/dispatch-facade";
import { updateTrack } from "../src/features/editor/engine/commands";
import type { ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const HERE = dirname(fileURLToPath(import.meta.url));
const code = readFileSync(
	join(HERE, "../src/features/editor/timeline/track-headers/part_02.tsx"),
	"utf8",
);

test("D33: toggle-all delegates to the fenced native batch", () => {
  const start = code.indexOf("const toggleAllOutput");
  const body = code.slice(start, code.indexOf("const handleToggleAllVideoOutput"));
  assert.match(body, /commitTrackCommands\(commands, allTracks, "Toggle all output"\)/);
  const helper = code.slice(code.indexOf("async function commitTrackCommands"), code.indexOf("export default function TrackHeaders"));
  assert.match(helper, /submitOwnedNativeBatch\(commands, owner\.fence\)/);
});

nativeAiTest("track output changes share one native undo entry", async (store) => {
  const envelope = await store.invoke<ProjectEnvelope>("octavius_project_envelope");
  const project = await store.project();
  const tracks = Object.values(project.tracks).filter(t => t.type === "video" || t.type === "audio");
  assert.ok(tracks.length >= 2);
  const commands = tracks.map(t => updateTrack(t.id, { hidden: !t.hidden }));
  const result = await submitOwnedNativeBatch(commands, envelope.fence);
  assert.equal(result.status, "committed");
  await settleNativeAiProjection();
  const changed = await store.project();
  for (const t of tracks) assert.equal(changed.tracks[t.id].hidden, !t.hidden);
  assert.equal(await store.invoke("octavius_undo"), true);
  const restored = await store.project();
  for (const t of tracks) assert.equal(restored.tracks[t.id].hidden, t.hidden);
});

test("D33: both toolbar handlers delegate to the batched helper", () => {
	assert.match(code, /handleToggleAllVideoOutput[\s\S]*?toggleAllOutput\("video"\)/);
	assert.match(code, /handleToggleAllAudioOutput[\s\S]*?toggleAllOutput\("audio"\)/);
});
