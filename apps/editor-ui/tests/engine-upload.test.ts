/**
 * Tests for the Universal Import System Phase 2a: engine upload extensions.
 * Verifies ADD_UPLOAD, UPDATE_UPLOAD, new fields on UploadedFile/MediaAsset,
 * and the updateUpload command.
 * Run with: node --import tsx --test tests/engine-upload.test.ts
 */
import { test } from "node:test";
import { nativeAiTest, settleNativeAiProjection } from "./ai-native-fixture";
import { dispatchEditorCommand } from "../src/features/editor/bridge/dispatch-facade";
import type { EditorCommand } from "../src/features/editor/engine/engine-core";

async function dispatch(command: EditorCommand) {
  const result = await dispatchEditorCommand(command);
  await settleNativeAiProjection();
  return result;
}
import assert from "node:assert/strict";
import { engineStore, getTrackGroup, type UploadedFile, type MediaAsset } from "../src/features/editor/engine/engine-core";
import { resolveMediaInsertionRange } from "../src/store/upload-store";
import { addUpload, updateUpload, removeUpload, addMediaAsset } from "../src/features/editor/engine/commands";

function makeUpload(overrides?: Partial<UploadedFile>): UploadedFile {
  return {
    id: `upl_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
    fileName: "test.mp4",
    filePath: "local/test.mp4",
    fileSize: 1024 * 1024,
    contentType: "video/mp4",
    type: "video",
    objectUrl: "blob:test",
    status: "completed",
    progress: 100,
    createdAt: Date.now(),
    ...overrides,
  };
}

function makeMediaAsset(overrides?: Partial<MediaAsset>): MediaAsset {
  return {
    id: `asset_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`,
    name: "test.mp4",
    kind: "video",
    ...overrides,
  };
}

// ── ADD_UPLOAD ──────────────────────────────────────────────────────────────

nativeAiTest("ADD_UPLOAD: adds upload to state", async () => {
  const upload = makeUpload({ id: "upl_add_1" });
  await dispatch(addUpload(upload));
  const s = engineStore.getState();
  const found = s.uploads.find((u) => u.id === "upl_add_1");
  assert.ok(found, "upload should be present");
  assert.equal(found.fileName, "test.mp4");
});

nativeAiTest("ADD_UPLOAD: preserves new additive fields", async () => {
  const upload = makeUpload({
    id: "upl_add_2",
    probe: {
      version: 1,
      source: "browser",
      container: "mp4",
      streams: [],
      durationMs: { value: 5000, source: "browser", confidence: "exact" },
      diagnostics: [],
    },
    persistStatus: "pending",
    assetRef: "asset://sha256:abc123",
    decodeStrategy: "browser",
  });
  await dispatch(addUpload(upload));
  const s = engineStore.getState();
  const found = s.uploads.find((u) => u.id === "upl_add_2");
  assert.ok(found, "upload should be present");
  assert.equal(found.persistStatus, "pending");
  assert.equal(found.assetRef, "asset://sha256:abc123");
  assert.equal(found.decodeStrategy, "browser");
  assert.ok(found.probe, "probe should be set");
  assert.equal(found.probe?.container, "mp4");
});

// ── UPDATE_UPLOAD ───────────────────────────────────────────────────────────

nativeAiTest("UPDATE_UPLOAD: patches upload fields", async () => {
  const upload = makeUpload({ id: "upl_upd_1", persistStatus: "pending" });
  await dispatch(addUpload(upload));

  await dispatch(updateUpload("upl_upd_1", { persistStatus: "persisted" }));
  const s = engineStore.getState();
  const found = s.uploads.find((u) => u.id === "upl_upd_1");
  assert.equal(found?.persistStatus, "persisted");
});

nativeAiTest("UPDATE_UPLOAD: patches objectUrl", async () => {
  const upload = makeUpload({ id: "upl_upd_2", objectUrl: "blob:stale" });
  await dispatch(addUpload(upload));

  await dispatch(updateUpload("upl_upd_2", { objectUrl: "https://resolved.url/file.mp4" }));
  const s = engineStore.getState();
  const found = s.uploads.find((u) => u.id === "upl_upd_2");
  assert.equal(found?.objectUrl, "https://resolved.url/file.mp4");
});

nativeAiTest("UPDATE_UPLOAD: patches multiple fields at once", async () => {
  const upload = makeUpload({ id: "upl_upd_3" });
  await dispatch(addUpload(upload));

  await dispatch(updateUpload("upl_upd_3", {
    persistStatus: "failed",
    assetRef: "asset://sha256:newref",
    decodeStrategy: "transcode",
  }));
  const s = engineStore.getState();
  const found = s.uploads.find((u) => u.id === "upl_upd_3");
  assert.equal(found?.persistStatus, "failed");
  assert.equal(found?.assetRef, "asset://sha256:newref");
  assert.equal(found?.decodeStrategy, "transcode");
});

nativeAiTest("UPDATE_UPLOAD: no-op for non-existent id", async () => {
  const before = engineStore.getState().uploads.length;
  await dispatch(updateUpload("nonexistent_id", { persistStatus: "persisted" }));
  const after = engineStore.getState().uploads.length;
  assert.equal(before, after, "upload count should not change");
});

nativeAiTest("UPDATE_UPLOAD: does not affect other uploads", async () => {
  const a = makeUpload({ id: "upl_upd_a", persistStatus: "pending" });
  const b = makeUpload({ id: "upl_upd_b", persistStatus: "pending" });
  await dispatch(addUpload(a));
  await dispatch(addUpload(b));

  await dispatch(updateUpload("upl_upd_a", { persistStatus: "persisted" }));
  const s = engineStore.getState();
  const foundA = s.uploads.find((u) => u.id === "upl_upd_a");
  const foundB = s.uploads.find((u) => u.id === "upl_upd_b");
  assert.equal(foundA?.persistStatus, "persisted");
  assert.equal(foundB?.persistStatus, "pending", "other upload should be unchanged");
});

// ── REMOVE_UPLOAD still works ───────────────────────────────────────────────

nativeAiTest("REMOVE_UPLOAD: removes upload by id", async () => {
  const upload = makeUpload({ id: "upl_rm_1" });
  await dispatch(addUpload(upload));
  await dispatch(removeUpload("upl_rm_1"));
  const s = engineStore.getState();
  const found = s.uploads.find((u) => u.id === "upl_rm_1");
  assert.equal(found, undefined);
});

// ── MediaAsset additive fields ──────────────────────────────────────────────

nativeAiTest("ADD_MEDIA_ASSET: preserves new additive fields", async () => {
  const asset = makeMediaAsset({
    id: "asset_add_1",
    probe: {
      version: 1,
      source: "mediainfo",
      container: "mkv",
      streams: [],
      durationMs: { value: 10000, source: "mediainfo", confidence: "estimated" },
      diagnostics: [],
    },
    persistStatus: "persisted",
    assetRef: "asset://sha256:def456",
    decodeStrategy: "native",
  });
  await dispatch(addMediaAsset(asset));
  const s = engineStore.getState();
  const found = s.mediaAssets.find((a) => a.id === "asset_add_1");
  assert.ok(found, "media asset should be present");
  assert.equal(found.persistStatus, "persisted");
  assert.equal(found.assetRef, "asset://sha256:def456");
  assert.equal(found.decodeStrategy, "native");
  assert.ok(found.probe, "probe should be set");
  assert.equal(found.probe?.container, "mkv");
});

// ── updateUpload command ────────────────────────────────────────────────────

test("zero source range falls back to the full source", () => {
  assert.deepEqual(
    resolveMediaInsertionRange(5000, { sourceInMs: 0, sourceOutMs: 0 }),
    { sourceInMs: 0, sourceOutMs: 5000, durationMs: 5000 },
  );
});

test("positive source range is preserved", () => {
  assert.deepEqual(
    resolveMediaInsertionRange(5000, { sourceInMs: 500, sourceOutMs: 1500 }),
    { sourceInMs: 500, sourceOutMs: 1500, durationMs: 1000 },
  );
});

test("track group normalization handles empty and unknown groups", () => {
  assert.equal(getTrackGroup({ type: "video", group: "" }), "video");
  assert.equal(getTrackGroup({ type: "audio", group: "unknown" }), "audio");
  assert.equal(getTrackGroup({ type: "caption" }), "subtitle");
  assert.equal(getTrackGroup({ type: "text" }), "text");
});

test("updateUpload command: returns correct action shape", () => {
  const action = updateUpload("test_id", { persistStatus: "failed" });
  assert.equal(action.type, "UPDATE_UPLOAD");
  assert.deepEqual(action.payload, { id: "test_id", patch: { persistStatus: "failed" } });
});
