/**
 * media-relink-f09.test.ts — F-09 user-facing media relinking.
 *
 * Covers the authoritative state transition (bridge/media-reconciliation.ts
 * relinkUploadMedia / findMissingUploads) over the real engine store:
 * probe-gated replacement, identity preservation, clip re-pointing, and
 * no-partial-update guarantees on failure. Dispatch is the real local
 * reducer behind a programmable outcome (facade semantics: local leg applies,
 * native outcome decides).
 *
 * Run: node --import tsx --test tests/media-relink-f09.test.ts
 */
import assert from "node:assert/strict";
import { nativeAiTest } from "./ai-native-fixture";
import { dispatchEditorCommand, submitOwnedNativeBatch } from "../src/features/editor/bridge/dispatch-facade";
type NativeStore = Parameters<Parameters<typeof import("./native-store-probe-fixture").withNativeTestStore>[0]>[0];

import {
	findMissingUploads,
	relinkUploadMedia,
} from "../src/features/editor/bridge/media-reconciliation";
import { captureOwnedEditSnapshot } from "../src/features/editor/bridge/dispatch-facade";
import type { NativeMediaClient } from "../src/features/editor/bridge/native-media-client";
import {
	addClip,
	addMediaAsset,
	addTrack,
	addUpload,
} from "../src/features/editor/engine/commands";
import {
	createTrack,
	engineStore,
} from "../src/features/editor/engine/engine-core";

const ASSETS_DIR =
	"C:\\Users\\jishu\\AppData\\Roaming\\studio.octavius.editor\\projects\\project-p1\\assets";
const OLD_DIR = "C:\\Users\\jishu\\Videos\\old-folder";
const NEW_DIR = "C:\\Users\\jishu\\Videos\\new-folder";

interface FakeClientOpts {
	probeErrorFor?: (path: string) => boolean;
	importImpl?: (path: string) => Promise<unknown>;
}

function fakeClient(opts: FakeClientOpts = {}) {
	const probes: string[] = [];
	const imports: string[] = [];
	const client = {
		probeMedia: async (path: string) => {
			probes.push(path);
			if (opts.probeErrorFor?.(path)) {
				return { path, kind: "video", error: "no such file", duration_ms: null, width: null, height: null, fps: null, sample_rate: null, channels: null, hash: null, size_bytes: 0, mime: "video/mp4" };
			}
			return { path, kind: "video", error: null, duration_ms: 5000, width: 1920, height: 1080, fps: 30, sample_rate: null, channels: null, hash: "abc", size_bytes: 1234, mime: "video/mp4" };
		},
		prepareRelinkMedia: async (path: string) => {
			imports.push(path);
			if (opts.importImpl) return opts.importImpl(path);
			return {
				id: "import-fresh-uuid",
				name: "replacement.mp4",
				source_name: "replacement.mp4",
				kind: "video",
				duration_ms: 5000,
				width: 1920,
				height: 1080,
				fps: 30,
				path: `${ASSETS_DIR}\\stored-replacement.mp4`,
				size_bytes: 9999,
				mime: "video/mp4",
				storage_mode: "managed",
				content_hash: "def456",
			};
		},
	} as unknown as NativeMediaClient;
	return { client, probes, imports };
}

const captureTestOwner = captureOwnedEditSnapshot;

function testSubmit(accept: boolean, seen: string[] = []) {
  return async (commands: Parameters<typeof submitOwnedNativeBatch>[0], fence: Parameters<typeof submitOwnedNativeBatch>[1]) => {
    seen.push(...commands.map(c => c.type));
    if (!accept) return { status: "notCommitted" as const };
    return submitOwnedNativeBatch(commands, fence);
  };
}

async function seedRowAndClip(store: NativeStore, prefix: string) {
	const rowId = `${prefix}-row`;
	const oldPath = `${OLD_DIR}\\${prefix}.mp4`;
	const oldUrl = `http://asset.localhost/C%3A%5CUsers%5Cjishu%5CVideos%5Cold-folder%5C${prefix}.mp4`;
	await store.dispatch(
		addUpload({
			id: rowId,
			fileName: `${prefix}.mp4`,
			objectUrl: oldUrl,
			nativePath: oldPath,
			type: "video",
			status: "completed",
			progress: 100,
			createdAt: Date.now(),
			fileSize: 111,
			contentType: "video/mp4",
			filePath: oldPath,
		} as never),
	);
	await store.dispatch(
		addMediaAsset({
			id: rowId,
			name: `${prefix}.mp4`,
			kind: "video",
			nativePath: oldPath,
		} as never),
	);
	const track = createTrack("video", { name: `V-${prefix}` });
	await store.dispatch(addTrack(track));
	const clipId = `${prefix}-clip`;
	await store.dispatch(
		addClip(
			{
				id: clipId,
				type: "video",
				trackId: track.id,
				assetId: rowId,
				name: `${prefix}.mp4`,
				display: { from: 1000, to: 4000 },
				trim: { from: 500, to: 3500 },
              transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
              details: { src: oldUrl, nativePath: oldPath }, appliedEffects: [], effectIds: [], keyframeIds: [],
			} as never,
			track.id,
		),
	);
	engineStore.replaceProjection(await store.project());
	return { rowId, clipId, oldPath, oldUrl };
}

function rowOf(id: string) {
	return engineStore.getState().uploads.find((u) => u.id === id);
}
function assetOf(id: string) {
	return (engineStore.getState().mediaAssets ?? []).find((a) => a.id === id);
}
function clipOf(id: string) {
	return engineStore.getState().clips[id];
}

nativeAiTest("F-09 findMissingUploads flags only unresolvable stored paths", async (store) => {
	const { rowId, oldPath } = await seedRowAndClip(store, "f09-missing");
	// A web-blob row has no filesystem path and must never be flagged.
	await store.dispatch(addUpload({
		id: "f09-blob-row", fileName: "blob.mp4", objectUrl: "blob:http://localhost/xyz",
		filePath: "", fileSize: 0, contentType: "video/mp4",
		nativePath: null, type: "video", status: "completed", progress: 100, createdAt: Date.now(),
	} as never));

	engineStore.replaceProjection(await store.project());
	const { client } = fakeClient({
		probeErrorFor: (p) => p === oldPath,
	});
	const missing = await findMissingUploads(client);
	assert.deepEqual(missing, [rowId]);
});

nativeAiTest("F-09 relink publishes one batch and preserves asset identity", async (store) => {
  const { rowId, clipId, oldPath } = await seedRowAndClip(store, "f09-ok");
  const { client, probes, imports } = fakeClient();
  const seen: string[] = [];
  const replacement = `${NEW_DIR}\\f09-ok.mp4`;
  const outcome = await relinkUploadMedia(rowId, replacement, {
    client, capture: captureTestOwner, submit: testSubmit(true, seen),
  });
  assert.equal(outcome.ok, true, JSON.stringify(outcome));
  assert.equal(outcome.relinkedClips, 1);
  assert.deepEqual(probes, [replacement]);
  assert.deepEqual(imports, [replacement]);
  assert.deepEqual(seen, ["UPDATE_UPLOAD", "ADD_MEDIA_ASSET", "UPDATE_CLIP"]);
  assert.notEqual(rowOf(rowId)?.nativePath, oldPath);
  assert.equal(clipOf(clipId)?.assetId, rowId);
  assert.equal(clipOf(clipId)?.details.nativePath, assetOf(rowId)?.nativePath);
});

nativeAiTest("F-09 rejection leaves row, asset and clip intact and permits retry", async (store) => {
  const { rowId, clipId, oldPath } = await seedRowAndClip(store, "f09-retry");
  const { client } = fakeClient();
  const rejected = await relinkUploadMedia(rowId, "replacement.mp4", {
    client, capture: captureTestOwner, submit: testSubmit(false),
  });
  assert.equal(rejected.ok, false);
  assert.equal(rowOf(rowId)?.nativePath, oldPath);
  assert.equal(assetOf(rowId)?.nativePath, oldPath);
  assert.equal(clipOf(clipId)?.details.nativePath, oldPath);
  const retry = await relinkUploadMedia(rowId, "replacement.mp4", {
    client, capture: captureTestOwner, submit: testSubmit(true),
  });
  assert.equal(retry.ok, true);
});

nativeAiTest("F-09 distinct assets sharing a path are never repointed together", async (store) => {
  const a = await seedRowAndClip(store, "f09-identity-a");
  const b = await seedRowAndClip(store, "f09-identity-b");
  const { updateDetails } = await import("../src/features/editor/engine/commands");
  await store.dispatch(updateDetails(b.clipId, { nativePath: a.oldPath, src: a.oldUrl }));
  engineStore.replaceProjection(await store.project());
  const { client } = fakeClient();
  const outcome = await relinkUploadMedia(a.rowId, "replacement.mp4", {
    client, capture: captureTestOwner, submit: testSubmit(true),
  });
  assert.equal(outcome.ok, true);
  assert.equal(outcome.relinkedClips, 1);
  assert.equal(clipOf(b.clipId)?.details.nativePath, a.oldPath);
  assert.equal(clipOf(b.clipId)?.assetId, b.rowId);
});

nativeAiTest("F-09 probe failure and stale preparation never submit", async (store) => {
  const { rowId, clipId, oldPath } = await seedRowAndClip(store, "f09-stale");
  const rejected = await relinkUploadMedia(rowId, "missing.mp4", {
    client: fakeClient({ probeErrorFor: () => true }).client,
    capture: captureTestOwner, submit: testSubmit(true),
  });
  assert.equal(rejected.ok, false);
  const { client } = fakeClient({ importImpl: async () => {
    await dispatchEditorCommand(addTrack(createTrack("video", { name: "changed during preparation" })));
    engineStore.replaceProjection(await store.project());
    return { path: "replacement.mp4" };
  }});
  const seen: string[] = [];
  const stale = await relinkUploadMedia(rowId, "replacement.mp4", {
    client, capture: captureTestOwner, submit: testSubmit(true, seen),
  });
  assert.equal(stale.ok, false);
  assert.deepEqual(seen, []);
  assert.equal(clipOf(clipId)?.details.nativePath, oldPath);
});

nativeAiTest("F-09 unknown receipt is reported without retrying", async (store) => {
  const { rowId } = await seedRowAndClip(store, "f09-unknown");
  const result = await relinkUploadMedia(rowId, "replacement.mp4", {
    client: fakeClient().client, capture: captureTestOwner,
    submit: async () => ({ status: "unknown", transactionId: "tx" }),
  });
  assert.equal(result.reason, "outcome-unknown:tx");
});
