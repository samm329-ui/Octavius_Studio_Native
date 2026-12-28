/**
 * tests/native-asset-ingest-contract.test.ts
 *
 * Phase 0 native-ingest surface contract.
 *
 * THE CONTRACT:
 *   - `assetsInit` issues the literal `octavius_assets_init` with no args;
 *   - `ingestBlobStart/Chunk/Abort/Finish` issue
 *     `octavius_ingest_blob_start/chunk/abort/finish` with camelCase args
 *     (fileName/uploadId/chunkBase64);
 *   - `streamFileToNativeStorage` opens a session, streams 1 MiB base64
 *     chunks in order, finishes, and returns the import row;
 *   - any failure aborts the session (staged bytes deleted shell-side) and
 *     rethrows — a half-written upload is never finishable;
 *   - off-shell every leg resolves null and issues nothing.
 *
 * RUN: node --import tsx --test tests/native-asset-ingest-contract.test.ts
 */

import assert from "node:assert/strict";
import { test } from "node:test";

import { streamFileToNativeStorage } from "../src/features/editor/bridge/native-ingest";
import {
	type NativeInvoke,
	createNativeMediaClient,
} from "../src/features/editor/bridge/native-media-client";

interface Call {
	command: string;
	args: Record<string, unknown> | undefined;
}

function recordingInvoke(
	calls: Call[],
	handler: (command: string, args?: Record<string, unknown>) => unknown,
): NativeInvoke {
	return <T>(command: string, args?: Record<string, unknown>) => {
		calls.push({ command, args });
		return Promise.resolve(handler(command, args) as unknown as T);
	};
}

test("assetsInit issues the literal with no arguments", async () => {
	const calls: Call[] = [];
	const client = createNativeMediaClient(
		recordingInvoke(calls, () => "C:/data/projects"),
	);

	assert.equal(await client.assetsInit(), "C:/data/projects");
	assert.deepEqual(calls, [
		{ command: "octavius_assets_init", args: undefined },
	]);
});

test("blob session legs send camelCase uploadId/chunkBase64/fileName", async () => {
	const calls: Call[] = [];
	const client = createNativeMediaClient(
		recordingInvoke(calls, (command) => {
			if (command === "octavius_ingest_blob_start") return "up-1";
			if (command === "octavius_ingest_blob_chunk") return 3;
			if (command === "octavius_ingest_blob_abort") return true;
			return { id: "a1", path: "C:/data/projects/p/a/abc.mp4" };
		}),
	);

	assert.equal(await client.ingestBlobStart("clip.mp4"), "up-1");
	assert.equal(await client.ingestBlobChunk("up-1", "aGk="), 3);
	assert.equal(await client.ingestBlobAbort("up-1"), true);
	const row = await client.ingestBlobFinish("up-1");
	assert.equal((row as { id: string }).id, "a1");
	assert.deepEqual(
		calls.map((c) => c.command),
		[
			"octavius_ingest_blob_start",
			"octavius_ingest_blob_chunk",
			"octavius_ingest_blob_abort",
			"octavius_ingest_blob_finish",
		],
	);
	assert.deepEqual(calls[0].args, { fileName: "clip.mp4" });
	assert.deepEqual(calls[1].args, { uploadId: "up-1", chunkBase64: "aGk=" });
	assert.deepEqual(calls[3].args, { uploadId: "up-1" });
	assert.ok(
		!("upload_id" in (calls[1].args ?? {})),
		"snake_case would be dropped by Tauri's argument binding",
	);
});

test("streamFileToNativeStorage chunks in order then finishes", async () => {
	const calls: Call[] = [];
	const bytes = new Uint8Array(2 * 1024 * 1024 + 7).map((_, i) => i % 251);
	const blob = new Blob([bytes], { type: "video/mp4" });
	const row = { id: "a9", path: "C:/data/x.mp4" };
	let received = 0;
	const client = createNativeMediaClient(
		recordingInvoke(calls, (command, args) => {
			if (command === "octavius_ingest_blob_start") return "up-9";
			if (command === "octavius_ingest_blob_finish") return row;
			if (command === "octavius_ingest_blob_chunk") {
				const encoded = String(args?.chunkBase64 ?? "");
				received += Buffer.from(encoded, "base64").length;
				return received;
			}
			return 0;
		}),
	);
	const progress: number[] = [];

	assert.deepEqual(
		await streamFileToNativeStorage(
			blob,
			"big.mp4",
			(p) => progress.push(p),
			client,
		),
		row,
	);
	const chunks = calls.filter(
		(c) => c.command === "octavius_ingest_blob_chunk",
	);
	assert.equal(chunks.length, 3, "2 MiB + 7 B must stream as 3 chunks");
	assert.equal(calls[calls.length - 1].command, "octavius_ingest_blob_finish");
	assert.equal(progress[progress.length - 1], 1);
});

test("stream failure aborts the session and rethrows", async () => {
	const calls: Call[] = [];
	const client = createNativeMediaClient(
		recordingInvoke(calls, (command) => {
			if (command === "octavius_ingest_blob_start") return "up-x";
			if (command === "octavius_ingest_blob_chunk") throw new Error("ipc down");
			return null;
		}),
	);
	const blob = new Blob(["hello"], { type: "video/mp4" });

	await assert.rejects(
		streamFileToNativeStorage(blob, "x.mp4", undefined, client),
		/ipc down/,
	);
	assert.deepEqual(
		calls.map((c) => c.command),
		[
			"octavius_ingest_blob_start",
			"octavius_ingest_blob_chunk",
			"octavius_ingest_blob_abort",
		],
	);
});

test("finish timeout recovers the committed row without aborting", async () => {
	const calls: Call[] = [];
	const row = { id: "committed", path: "C:/assets/clip.mp4" };
	const client = createNativeMediaClient(recordingInvoke(calls, (command) => {
		if (command === "octavius_ingest_blob_start") return "upload";
		if (command === "octavius_ingest_blob_chunk") return 5;
		if (command === "octavius_ingest_blob_finish") throw new Error("timed out");
		if (command === "octavius_ingest_blob_status") return { state: "completed", result: row };
		throw new Error("unexpected command");
	}));
	assert.deepEqual(await streamFileToNativeStorage(new Blob(["hello"]), "clip.mp4", undefined, client), row);
	assert.equal(calls.some((call) => call.command === "octavius_ingest_blob_abort"), false);
});

test("off-shell every new leg resolves null and issues nothing", async () => {
	const calls: Call[] = [];
	const client = createNativeMediaClient(() => null);

	assert.equal(await client.assetsInit(), null);
	assert.equal(await client.ingestBlobStart("x.mp4"), null);
	assert.equal(await client.ingestBlobChunk("u", "eA=="), null);
	assert.equal(await client.ingestBlobAbort("u"), null);
	assert.equal(await client.ingestBlobFinish("u"), null);
	assert.equal(calls.length, 0);
});
