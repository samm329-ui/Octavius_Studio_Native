import { test } from "node:test";
import assert from "node:assert/strict";
import { buildSourceClips } from "../src/features/editor/panels/source-monitor/source-edit";

test("source patching preserves audio ordinals for noncontiguous container streams", () => {
  const upload = {
    id: "asset", type: "video", fileName: "source.mp4",
    nativePath: "C:\\media\\source.mp4", objectUrl: "http://asset.localhost/source.mp4",
  } as unknown as Parameters<typeof buildSourceClips>[0];
  const entry = {
    durationMs: 5000, streams: [
      { index: 5, kind: "audio" }, { index: 0, kind: "video" },
      { index: 2, kind: "audio" },
    ],
  } as unknown as Parameters<typeof buildSourceClips>[1];
  const clips = buildSourceClips(upload, entry, {
    audio: [
      { streamIndex: 5, trackId: "a2" },
      { streamIndex: 2, trackId: "a1" },
      { streamIndex: 99, trackId: "a3" },
    ],
  }, 0);
  assert.deepEqual(clips.map((clip) => clip.details.audioStreamOrdinal), [1, 0]);
  assert.deepEqual(clips.map((clip) => clip.trackId), ["a2", "a1"]);
});
