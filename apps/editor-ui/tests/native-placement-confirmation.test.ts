import assert from "node:assert/strict";
import { nativeAiTest } from "./ai-native-fixture";
import { addFileToTimeline } from "../src/store/upload-store";
import { nativeProjectionTransactions } from "../src/features/editor/bridge/native-projection-transactions";

nativeAiTest("committed placement with a failed projection is reported without resubmission", async (store) => {
  const track = Object.values((await store.project()).tracks).find(t => t.type === "video")!;
  const original = nativeProjectionTransactions.waitForReconciled;
  nativeProjectionTransactions.waitForReconciled = async () => false;
  try {
    const result = await addFileToTimeline({
      id: "test-image", fileName: "still.png", filePath: "C:/media/still.png",
      nativePath: "C:/media/still.png", fileSize: 100, contentType: "image/png",
      type: "image", objectUrl: "asset://localhost/still.png", status: "completed",
      progress: 100, createdAt: Date.now(), duration: 4,
    }, track.id, 1000, undefined, "exact", true);
    assert.equal(result.success, false);
    assert.equal(result.nativeCommitted, true);
    assert.ok(result.clipId);
    const clips = Object.values((await store.project()).clips).filter(c => c.assetId === "test-image");
    assert.equal(clips.length, 1);
    assert.equal(clips[0].id, result.clipId);
  } finally {
    nativeProjectionTransactions.waitForReconciled = original;
  }
});
