import test from "node:test";
import assert from "node:assert/strict";
import { audioLabSourceRange, isAudioLabBakeCurrent } from "../src/features/editor/panels/audio-lab/audio-lab-ownership";
import type { ProjectEnvelope } from "../src/features/editor/bridge/native-content-driver";

function envelope(epoch = "one", from = 1000, path = "voice.wav", revision = 1): ProjectEnvelope {
  return {
    fence: { epoch, revision },
    project: {
      clips: { voice: { id: "voice", assetId: "asset", trim: { from, to: 3000 } } },
      mediaAssets: [{ id: "asset", nativePath: path }],
    },
  };
}

test("Audio Lab maps a trimmed baked window back to its root source", () => {
  assert.deepEqual(audioLabSourceRange(200, 1200, 1000), { inMs: 1200, outMs: 2200 });
  assert.deepEqual(audioLabSourceRange(1000, 3000), { inMs: 1000, outMs: 3000 });
  assert.equal(audioLabSourceRange(5, 5), null);
  assert.equal(audioLabSourceRange(0, Infinity), null);
});

test("Audio Lab rejects a changed source, trim, or same-ID replacement", () => {
  const start = envelope();
  assert.equal(isAudioLabBakeCurrent(start, envelope("one", 1000, "voice.wav", 2), "voice", ["asset"]), true);
  assert.equal(isAudioLabBakeCurrent(start, envelope("two"), "voice", ["asset"]), false);
  assert.equal(isAudioLabBakeCurrent(start, envelope("one", 1500), "voice", ["asset"]), false);
  assert.equal(isAudioLabBakeCurrent(start, envelope("one", 1000, "relinked.wav"), "voice", ["asset"]), false);
  const removed = envelope();
  removed.project.clips = {};
  assert.equal(isAudioLabBakeCurrent(start, removed, "voice", ["asset"]), false);
});
