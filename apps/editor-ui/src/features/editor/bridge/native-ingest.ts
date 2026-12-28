/**
 * bridge/native-ingest.ts
 *
 * Phase 0 default ingest: stream webview-side bytes into project-owned
 * native storage through the `octavius_ingest_blob_*` session.
 *
 * WHY A SESSION
 * -------------
 * A whole video as one IPC payload would balloon the JSON bridge, so the
 * file is sliced into 1 MiB base64 chunks. The shell stages them in a temp
 * file and only on finish moves them into the project's asset directory,
 * probes them, and registers the library row — one transaction, so a dropped
 * connection can never leave a truncated asset behind.
 *
 * FAILURE POLICY (Lock 7): any failure aborts the session (staged bytes are
 * deleted shell-side) and throws. Callers decide whether that is fatal; this
 * module never invents a row.
 */

import {
	type NativeImportResult,
	type NativeMediaClient,
	nativeMediaClient,
} from "./native-media-client";

/** IPC-friendly chunk size: ~1.3 MB of base64 per call. */
export const NATIVE_INGEST_CHUNK_BYTES = 1024 * 1024;
export const MAX_NATIVE_BLOB_BYTES = 2 * 1024 * 1024 * 1024;

function arrayBufferToBase64(buffer: ArrayBuffer): string {
	const bytes = new Uint8Array(buffer);
	let binary = "";
	const STEP = 0x8000;
	for (let i = 0; i < bytes.length; i += STEP) {
		binary += String.fromCharCode(...bytes.subarray(i, i + STEP));
	}
	return btoa(binary);
}

/**
 * Stream `source` into native project storage and return the import row.
 * `fileName` supplies the extension hint; the stored name is
 * content-addressed, so the original name never reaches disk.
 */
export async function streamFileToNativeStorage(
	source: Blob,
	fileName: string,
	onProgress?: (fraction: number) => void,
	client: NativeMediaClient = nativeMediaClient,
): Promise<NativeImportResult> {
	if (source.size > MAX_NATIVE_BLOB_BYTES) {
		throw new Error("Use Import media in the desktop app for files larger than 2 GiB");
	}
	// [media-debug] import diagnosis: trace the bytes shell-side and back.
	console.debug("[media-debug] ingest start", {
		fileName,
		size: source.size,
		chunks: Math.ceil(source.size / NATIVE_INGEST_CHUNK_BYTES),
	});
	const uploadId = await client.ingestBlobStart(fileName);
	if (!uploadId) {
		console.debug("[media-debug] ingest start returned no uploadId (off-shell?)", { fileName });
		throw new Error(
			"Native blob ingest is unavailable outside the desktop app.",
		);
	}
	console.debug("[media-debug] ingest session", { fileName, uploadId });
	let finishing = false;
	try {
		const size = source.size;
		let sent = 0;
		for (let offset = 0; offset < size; offset += NATIVE_INGEST_CHUNK_BYTES) {
			const chunk = await source
				.slice(offset, offset + NATIVE_INGEST_CHUNK_BYTES)
				.arrayBuffer();
			const written = await client.ingestBlobChunk(uploadId, arrayBufferToBase64(chunk));
			if (written !== sent + chunk.byteLength) throw new Error("Native upload chunk was not accepted.");
			sent += chunk.byteLength;
			onProgress?.(size > 0 ? sent / size : 1);
		}
		console.debug("[media-debug] ingest chunks done, finishing", { fileName, uploadId, sent });
		finishing = true;
		let imported: NativeImportResult | null;
		try {
			imported = await client.ingestBlobFinish(uploadId);
		} catch (error) {
			// A rejected invoke can leave native work running or already committed.
			if (!client.ingestBlobStatus) throw new Error(`Import outcome unknown for ${uploadId}: ${String(error)}`);
			imported = null;
			for (let attempt = 0; attempt < 300; attempt++) {
				const status = await client.ingestBlobStatus(uploadId);
				if (status?.state === "completed") { imported = status.result; break; }
				if (status?.state === "failed") throw new Error(status.error);
				if (status?.state !== "running") throw new Error(`Import outcome unknown for ${uploadId}`);
				await new Promise((resolve) => setTimeout(resolve, 1000));
			}
			if (!imported) throw new Error(`Import still running or unknown: ${uploadId}`);
		}
		if (!imported) {
			throw new Error("Native blob ingest finished without an import row.");
		}
		console.debug("[media-debug] ingest finish -> import row", {
			fileName,
			id: imported.id,
			name: imported.name,
			source_name: imported.source_name ?? null,
			kind: imported.kind,
			duration_ms: imported.duration_ms,
			width: imported.width,
			height: imported.height,
			fps: imported.fps ?? null,
			rotation_deg: imported.rotation_deg ?? null,
			vfr: imported.vfr ?? null,
			path: imported.path ?? null,
			size_bytes: imported.size_bytes ?? null,
			mime: imported.mime ?? null,
		});
		return imported;
	} catch (error) {
		console.debug(finishing ? "[media-debug] ingest finish failed or is unknown" : "[media-debug] ingest failed, aborting session", {
			fileName,
			uploadId,
			error: error instanceof Error ? error.message : String(error),
		});
		if (!finishing) await client.ingestBlobAbort(uploadId).catch(() => null);
		throw error;
	}
}
