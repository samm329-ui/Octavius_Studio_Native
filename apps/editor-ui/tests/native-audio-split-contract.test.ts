/**
 * tests/native-audio-split-contract.test.ts
 *
 * Stage 1 — extracted-audio split must be NATIVE-OR-NOTHING, never silent.
 *
 * WHY THIS TEST EXISTS
 * --------------------
 * `addVideoWithAudioExtraction` re-encodes audio into fresh bytes in the
 * webview, then must store them through the same native ingest as every other
 * import. The old code kept a `blob:` companion URL when native ingest failed
 * while the video clip was muted — a timeline that looked complete and played
 * silent. It also fell back to `assetId: upload.id` (the VIDEO row) for the
 * wav companion, misattributing bytes for probe/reopen accounting.
 *
 * THE CONTRACT
 *   1. `adoptExtractedAudioUrl` throws on failure/off-shell — it never returns
 *      a blob URL with a null native identity.
 *   2. the companion's `assetId` is always the ingested wav's own id, never
 *      the original video upload's id.
 *   3. the companion clip always carries `details.nativePath` (unconditional).
 *   4. a native-ingest failure aborts the split with no clips placed — no
 *      muted video, no blob companion.
 *   5. the ingested wav is mirrored into the TS store (MediaAsset + upload
 *      row) under its own id so library/persistence/reopen agree with Rust.
 *   6. ordinary timeline clips carry `details.nativePath` when the upload has
 *      one, so `resolve_clip_media` prefers the canonical identity.
 *
 * RUN: node --import tsx --test tests/native-audio-split-contract.test.ts
 */

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const here = join(import.meta.dirname ?? ".", "..");

function read(rel: string): string {
	return readFileSync(join(here, rel), "utf8");
}

/** Strip comments so prose about a symbol cannot satisfy a code assertion. */
function code(src: string): string {
	return src
		.replace(/\/\*[\s\S]*?\*\//g, "")
		.replace(/(^|[^:])\/\/.*$/gm, "$1");
}

const UPLOAD_STORE = "src/store/upload-store.ts";

test("adoptExtractedAudioUrl never falls back to a blob URL", () => {
	const src = code(read(UPLOAD_STORE));
	assert.ok(
		!src.includes("return { url: extracted.url, nativePath: null"),
		`${UPLOAD_STORE}: adoptExtractedAudioUrl must not return a blob fallback — ` +
			`a blob companion with a muted video clip plays silent while looking healthy.`,
	);
	assert.ok(
		!src.includes("stays a blob and native playback will be silent"),
		`${UPLOAD_STORE}: the silent-blob outcome must be gone, not merely logged.`,
	);
});

test("adoptExtractedAudioUrl throws instead of degrading", () => {
	const src = code(read(UPLOAD_STORE));
	assert.ok(
		src.includes("refusing to leave a blob-only companion clip"),
		`${UPLOAD_STORE}: adopt failures must throw so the caller aborts the split loudly.`,
	);
});

test("the companion's asset identity is explicit for both source reuse and WAV fallback", () => {
	const src = code(read(UPLOAD_STORE));
	assert.ok(
		!src.includes("extractedAudioAssetId ?? upload.id"),
		`${UPLOAD_STORE}: asset identity must be chosen explicitly, never by a silent ` +
			`fallback expression that can misattribute the companion's bytes.`,
	);
	assert.ok(
		src.includes("assetId: extractedAudioAssetId,"),
		`${UPLOAD_STORE}: the audio clip must carry the identity chosen for its media path.`,
	);
});

test("the companion clip always carries details.nativePath", () => {
	const src = code(read(UPLOAD_STORE));
	assert.ok(
		src.includes("nativePath: extractedAudioNativePath,"),
		`${UPLOAD_STORE}: the companion clip must set details.nativePath unconditionally — ` +
			`resolve_clip_media prefers it and must never depend on asset-protocol scope.`,
	);
});

test("a native-ingest failure aborts the split with no clips placed", () => {
	const src = code(read(UPLOAD_STORE));
	assert.ok(
		src.includes("videoClipId: null, audioClipId: null"),
		`${UPLOAD_STORE}: adopt failure must return explicit null clip ids — ` +
			`no muted video, no blob companion, no silent timeline.`,
	);
});

test("the ingested wav is mirrored into the TS store under its own id", () => {
	const src = code(read(UPLOAD_STORE));
	assert.ok(
		src.includes("id: extractedAudioAssetId"),
		`${UPLOAD_STORE}: the wav MediaAsset/upload rows must use the ingested id ` +
			`so library, persistence and reopen agree with the Rust registry.`,
	);
});

test("native import prefers the original media as the audio companion (no WAV sidecar)", () => {
	const src = code(read(UPLOAD_STORE));
	const branch = src.indexOf("audioCompanionUsesOriginalSource = true");
	assert.ok(
		branch > -1,
		`${UPLOAD_STORE}: native video import must be able to reuse the original source ` +
			`as its audio companion instead of eagerly converting it to WAV.`,
	);
	assert.ok(
		src.includes("extractedAudioNativePath = upload.nativePath") &&
			src.includes("extractedAudioAssetId = upload.id"),
		`${UPLOAD_STORE}: direct-source companions must reuse the existing stored path/id, ` +
			`not create a second native asset.`,
	);
});

test("the companion's trim is source-relative for direct reuse, WAV-relative for fallback", () => {
	const src = code(read(UPLOAD_STORE));
	const start = src.indexOf("const audioWindow = audioCompanionUsesOriginalSource");
	const end = src.indexOf("const audioClipId = nanoid();", start);
	assert.ok(
		start > -1 && end > start,
		`${UPLOAD_STORE}: could not locate the companion timebase block`,
	);
	const block = src.slice(start, end);
	assert.ok(
		block.includes("trim: { from: sourceRange.sourceInMs, to: sourceRange.sourceOutMs }"),
		`${UPLOAD_STORE}: a direct-source companion must address the same source timestamps ` +
			`as the video clip.`,
	);
	assert.ok(
		block.includes("resolveExtractedAudioWindow({"),
		`${UPLOAD_STORE}: a WAV slice must still use its own sample-zero timebase.`,
	);
});

test("ordinary clips carry details.nativePath when the upload has one", () => {
	const src = code(read(UPLOAD_STORE));
	assert.ok(
		src.includes("...(upload.nativePath ? { nativePath: upload.nativePath } : {})"),
		`${UPLOAD_STORE}: addFileToTimeline clips must prefer the canonical native identity ` +
			`exactly like the extracted-audio companion does.`,
	);
});
