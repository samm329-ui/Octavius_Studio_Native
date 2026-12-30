// Run from apps/editor-ui with node --import tsx ../../docs/native-professional-qualification-2026-12-26/verify-media-relink-retry.ts
import assert from "node:assert/strict";
import { relinkUploadMedia } from "../../apps/editor-ui/src/features/editor/bridge/media-reconciliation";
import { addClip, addMediaAsset, addTrack, addUpload } from "../../apps/editor-ui/src/features/editor/engine/commands";
import { createTrack, engineStore } from "../../apps/editor-ui/src/features/editor/engine/engine-core";

const track = createTrack("video", { name: "audit-relink" });
engineStore.dispatch(addTrack(track));
const stored = "C:\\audit\\assets\\replacement.mp4";
const client = {
  probeMedia: async () => ({ error: null }),
  importMedia: async () => ({ path: stored, kind: "video", name: "replacement.mp4", size_bytes: 9999 }),
};
function seed(id: string, old: string) {
  engineStore.dispatch(addUpload({ id, fileName: id, nativePath: old, objectUrl: old } as never));
  engineStore.dispatch(addMediaAsset({ id, name: id, kind: "video", nativePath: old } as never));
  engineStore.dispatch(addClip({ id: id + "-clip", type: "video", trackId: track.id,
    assetId: id, display: { from: 0, to: 1000 }, trim: { from: 0, to: 1000 },
    details: { src: old, nativePath: old } } as never, track.id));
}
function clipPath(id: string) {
  return (engineStore.getState().clips[id + "-clip"]?.details as Record<string, unknown>)?.nativePath;
}
async function run(id: string, reject?: string) {
  const calls: string[] = [];
  const dispatch = async (command: { type: string; payload?: { id?: string; patch?: Record<string, unknown> } }) => {
    calls.push(command.type);
    if (command.type === reject) return false;
    if (command.type === "UPDATE_UPLOAD") {
      const row = engineStore.getState().uploads.find(u => u.id === command.payload?.id);
      if (row && Object.entries(command.payload?.patch ?? {}).every(([key, value]) =>
        value === undefined || (row as unknown as Record<string, unknown>)[key] === value)) {
        calls.push("native-noop");
        return false;
      }
    }
    engineStore.dispatch(command as never);
    return true;
  };
  const outcome = await relinkUploadMedia(id, stored, { client: client as never, dispatch: dispatch as never });
  return { outcome, calls };
}

async function main() {
for (const rejected of ["ADD_MEDIA_ASSET", "UPDATE_CLIP"]) {
  const id = "audit-" + rejected;
  const old = "C:\\old\\" + id + ".mp4";
  seed(id, old);
  const first = await run(id, rejected);
  assert.equal(first.outcome.ok, false);
  const retry = await run(id);
  const actual = clipPath(id);
  console.log(JSON.stringify({ rejected, first, retry, clipPath: actual, expected: stored }));
  assert.equal(retry.outcome.ok, false);
  assert.equal(retry.outcome.reason, "native-dispatch-rejected");
  assert.deepEqual(retry.calls, ["UPDATE_UPLOAD", "native-noop"]);
  assert.equal(actual, old, "current retry leaves the clip on the old path");
}

const shared = "C:\\old\\shared.mp4";
seed("audit-shared-a", shared);
seed("audit-shared-b", shared);
const result = await run("audit-shared-a");
console.log(JSON.stringify({ sharedPath: shared, result, otherAssetClip: clipPath("audit-shared-b") }));
assert.equal(clipPath("audit-shared-b"), stored, "current path matching also changes the other asset's clip");
}
main().catch(error => { console.error(error); process.exitCode = 1; });
