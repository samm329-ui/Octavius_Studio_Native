import assert from "node:assert/strict";
/**
 * media-project-reconciliation.test.ts
 *
 * The media library must agree with the ACTIVE PROJECT.
 *
 * The failure this pins: a clip whose media row pointed at a file OUTSIDE the
 * project rendered as a blank frame with a "clip not shown" badge, while the
 * audio companion (registered in the project) played fine. The native resolver
 * said exactly why:
 *
 *   "clip 949015a11f15423198bfe references asset 34fe9669-…,
 *    which is not registered in project 0b4858d524a04ca2ba7bf"
 *
 * The scope check was right; nothing reconciled the row with the project, so
 * there was no repair path. The identical bytes were ALREADY in the project's
 * content-addressed storage — the row just still named the original location.
 *
 * Run with: node --import tsx --test tests/media-project-reconciliation.test.ts
 */
import { test } from "node:test";
import { nativeAiTest } from "./ai-native-fixture";
import {
	isInsideProjectAssets,
	pathBehindAssetUrl,
	reconcileProjectMedia,
  relinkUploadMedia,
	rowSourcePath,
} from "../src/features/editor/bridge/media-reconciliation";
import { captureOwnedEditSnapshot } from "../src/features/editor/bridge/dispatch-facade";
import type { NativeMediaClient } from "../src/features/editor/bridge/native-media-client";
import {
	addClip,
	addTrack,
	addUpload,
} from "../src/features/editor/engine/commands";
import {
	createTrack,
	engineStore,
} from "../src/features/editor/engine/engine-core";

const ASSETS_DIR =
	"C:\\Users\\jishu\\AppData\\Roaming\\studio.octavius.editor\\projects\\project-p1\\assets";
const OUTSIDE_DIR = "C:\\Users\\jishu\\Downloads";

/** A native client that records what it was asked to adopt. */
function stubClient(
	storedPath: string,
	assetId = "asset-adopted",
): { client: NativeMediaClient; asked: string[] } {
	const asked: string[] = [];
	const client = {
		prepareRelinkMedia: async (path: string) => {
			asked.push(path);
			return {
				id: assetId,
				name: "clip.mp4",
				source_name: "clip.mp4",
				kind: "video",
				duration_ms: 9109,
				width: 720,
				height: 1280,
				fps: 30,
				path: storedPath,
				size_bytes: 8_078_318,
				mime: "video/mp4",
			};
		},
	} as unknown as NativeMediaClient;
	return { client, asked };
}

function reconcileTestProject(assetsDir: string, client: NativeMediaClient) {
  return reconcileProjectMedia(assetsDir, client);
}

// ── the pure path helpers ───────────────────────────────────────────────────

test("isInsideProjectAssets: a file under the assets dir is inside", () => {
	assert.equal(
		isInsideProjectAssets(ASSETS_DIR, `${ASSETS_DIR}\\b98578cf3f00a2b2.mp4`),
		true,
	);
});

test("isInsideProjectAssets: a file outside the assets dir is outside", () => {
	assert.equal(
		isInsideProjectAssets(ASSETS_DIR, `${OUTSIDE_DIR}\\clip.mp4`),
		false,
	);
});

test("isInsideProjectAssets: a sibling directory that merely shares a prefix is outside", () => {
	// `...\\project-p1\\assets-extra` must NOT count as inside `...\\assets`.
	assert.equal(
		isInsideProjectAssets(ASSETS_DIR, `${ASSETS_DIR}-extra\\clip.mp4`),
		false,
	);
});

test("pathBehindAssetUrl: decodes the Windows asset-protocol URL", () => {
	const url =
		"http://asset.localhost/C%3A%5CUsers%5Cjishu%5CDownloads%5Ccartesia_audio.mp4";
	assert.equal(
		pathBehindAssetUrl(url),
		"C:\\Users\\jishu\\Downloads\\cartesia_audio.mp4",
	);
});

test("pathBehindAssetUrl: ignores a URL that is not an asset URL", () => {
	assert.equal(pathBehindAssetUrl("https://example.com/a.mp4"), null);
});

test("rowSourcePath: prefers the native path, then the URL behind the object url", () => {
	assert.equal(
		rowSourcePath({
			nativePath: "C:\\a\\b.mp4",
			objectUrl: "http://asset.localhost/C%3A%5Cb.mp4",
		}),
		"C:\\a\\b.mp4",
	);
	assert.equal(
		rowSourcePath({
			nativePath: null,
			objectUrl:
				"http://asset.localhost/C%3A%5CUsers%5Cjishu%5CDownloads%5Cb.mp4",
		}),
		"C:\\Users\\jishu\\Downloads\\b.mp4",
	);
	assert.equal(rowSourcePath({ nativePath: null, objectUrl: null }), null);
});

// ── the reconciliation itself ───────────────────────────────────────────────

test("reconcileProjectMedia: a row inside the project is left alone", async () => {
	const { client, asked } = stubClient(`${ASSETS_DIR}\\stored.mp4`);
	const outcome = await reconcileTestProject(ASSETS_DIR, client);
	assert.equal(outcome.adoptedUploads, 0);
	assert.deepEqual(asked, [], "a project-owned row must never be re-imported");
});

nativeAiTest("reconcileProjectMedia: a row outside the project is adopted and its clip re-pointed", async (store) => {
	const { client, asked } = stubClient(`${ASSETS_DIR}\\b98578cf3f00a2b2.mp4`);
	const storedPath = `${ASSETS_DIR}\\b98578cf3f00a2b2.mp4`;
	const externalUrl =
		"http://asset.localhost/C%3A%5CUsers%5Cjishu%5CDownloads%5Cclip.mp4";

	// A row pointing at a file OUTSIDE the project.
	await store.dispatch(
		addUpload({
			id: "row-outside",
			filePath: `${OUTSIDE_DIR}\\clip.mp4`, fileSize: 1234, contentType: "video/mp4",
			fileName: "clip.mp4",
			objectUrl: externalUrl,
			nativePath: `${OUTSIDE_DIR}\\clip.mp4`,
			type: "video",
			status: "completed",
			progress: 100,
			createdAt: Date.now(),
		} as never),
	);
	// A clip that references that row — the shape that rendered black.
	const track = createTrack("video", { name: "V1" });
	await store.dispatch(addTrack(track));
	await store.dispatch(
		addClip(
			{
				id: "clip-outside",
				type: "video",
				trackId: track.id,
				assetId: "row-outside", name: "clip.mp4",
                transform: { x: 0, y: 0, scaleX: 1, scaleY: 1, rotate: 0, opacity: 1, flipX: false, flipY: false, anchorX: 0.5, anchorY: 0.5 },
                appliedEffects: [], effectIds: [], keyframeIds: [],
				display: { from: 0, to: 1000 },
				trim: { from: 0, to: 1000 },
				details: { src: externalUrl, nativePath: `${OUTSIDE_DIR}\\clip.mp4` },
			} as never,
			track.id,
		),
	);

	engineStore.replaceProjection(await store.project());
	const outcome = await reconcileTestProject(ASSETS_DIR, client);

	assert.deepEqual(
		asked,
		[`${OUTSIDE_DIR}\\clip.mp4`],
		"the external file must be handed to the shell for adoption",
	);
	assert.equal(outcome.adoptedUploads, 1);
	assert.equal(outcome.relinkedClips, 1);
	assert.deepEqual(outcome.skipped, []);

	// The row now names the project's stored copy.
	const row = engineStore
		.getState()
		.uploads.find((u) => u.id === "row-outside");
	assert.equal(row?.nativePath, storedPath);

	// The clip now names the project's stored copy too — this is the write
	// that tells the renderer the media is project-owned.
	const clip = engineStore.getState().clips["clip-outside"];
	assert.equal(
		(clip?.details as Record<string, unknown>)?.nativePath,
		storedPath,
	);
	assert.ok(
		String((clip?.details as Record<string, unknown>)?.src).includes(
			"b98578cf3f00a2b2.mp4",
		),
		"the clip's src must name the stored copy",
	);

	// THE MEDIA ASSET IS REGISTERED UNDER THE ROW'S ID — the id the clip
	// already names. A clip's `assetId` is the upload row's id, so
	// registering the adopted copy under the import's fresh uuid would leave
	// the clip pointing at an id the project does not have, and the renderer
	// would fall back to the repair path on every render request.
	const assets = engineStore.getState().mediaAssets ?? [];
	const registered = assets.find((a) => a.id === "row-outside");
	assert.ok(
		registered,
		"the adopted copy must be registered under the row's id",
	);
	assert.equal(registered?.nativePath, storedPath);
	assert.equal(
		assets.filter((a) => a.id === "asset-adopted").length,
		0,
		"the import's own uuid must not become a second library row",
	);
});

nativeAiTest("reconcileProjectMedia: a row that cannot be adopted is reported, never deleted", async (store) => {
	const client = {
		prepareRelinkMedia: async () => {
			throw new Error("no such file");
		},
	} as unknown as NativeMediaClient;

	await store.dispatch(
		addUpload({
			id: "row-missing",
			filePath: "C:\\gone.mp4", fileSize: 1234, contentType: "video/mp4",
			fileName: "gone.mp4",
			objectUrl: "http://asset.localhost/C%3A%5Cgone.mp4",
			nativePath: "C:\\gone.mp4",
			type: "video",
			status: "completed",
			progress: 100,
			createdAt: Date.now(),
		} as never),
	);

	engineStore.replaceProjection(await store.project());
	const outcome = await reconcileTestProject(ASSETS_DIR, client);
	assert.equal(outcome.adoptedUploads, 0);
	assert.equal(outcome.skipped.length, 1);
	assert.equal(outcome.skipped[0].id, "row-missing");
	assert.match(outcome.skipped[0].reason, /adopt-error/);

	// The row survives: a failed adoption must not lose the user's media.
	const row = engineStore
		.getState()
		.uploads.find((u) => u.id === "row-missing");
	assert.ok(row, "a row that could not be adopted must not be deleted");
});
