/**
 * bridge/native-media-client.ts
 *
 * Native media-ingest surface (plan V2 Phase 7).
 *
 * WHAT THIS IS
 * ------------
 * Injectable client over the EXISTING media endpoints (`octavius_pick_media`,
 * `octavius_probe_media`, `octavius_import_media`, `octavius_get_media` in
 * apps/desktop/src-tauri/src/lib.rs): ffprobe probing, SHA-256 hashing and
 * transactional ADD_MEDIA_ASSET — all stateless except import (which owns one
 * undo entry natively).
 *
 * PHASE 0 (native ingest): the blob→native cutover has landed. `assetsInit`
 * points the shell at project-owned storage once per boot, and the
 * `ingestBlob*` session moves webview-side bytes (fresh `File`s and legacy
 * OPFS rows) into that storage in base64 chunks. Probe failures arrive as
 * DATA (ProbeResult.error), so callers treat corrupt files as product
 * outcomes, never IPC faults.
 *
 * CONVENTIONS (same as every surface in this directory):
 * - command strings are literals directly inside invoke calls (gate-visible);
 * - off-shell (invoke returns null) every leg resolves null and issues nothing;
 * - rejections propagate (I.3) — reporting is the caller's job.
 */

import { invokeNative } from "./native-event-bridge";
import type { NativeInvokeOptions } from "./native-invoke";

/** The injectable IPC entry point, so the client is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
	options?: NativeInvokeOptions,
) => Promise<T> | null;

/** `ProbeResult` wire shape (Rust struct, serde field names verbatim). */
export interface NativeProbeResult {
	path: string;
	kind: string;
	duration_ms: number | null;
	width: number | null;
	height: number | null;
	fps: number | null;
	sample_rate: number | null;
	channels: number | null;
	/** Display rotation in degrees, when the probe detected one. */
	rotation_deg?: number | null;
	/** Variable-frame-rate flag: average rate reported, frames unevenly spaced. */
	vfr?: boolean;
	hash: string | null;
	/** Real on-disk size. Absent in older builds — treat as unknown, never 0. */
	size_bytes?: number;
	/** MIME type derived from the extension. */
	mime?: string;
	error: string | null;
}

/** `ImportResult` wire shape. */
export interface NativeImportResult {
	id: string;
	/**
	 * Display name for the media library. Equals the stored file's name unless
	 * an original filename was preserved, in which case it is what the user
	 * actually picked (`holiday.mp4`, not `a1b2c3d4e5f67890.mp4`).
	 */
	name: string;
	/**
	 * The user's original filename, always preserved. Project storage is
	 * content-addressed, so this is the only record of the real name once the
	 * bytes have been copied. Absent in older builds — fall back to `name`.
	 */
	source_name?: string;
	kind: string;
	duration_ms: number | null;
	width: number | null;
	height: number | null;
	/**
	 * Real probed frame rate. Absent in older builds. Needed to time the clip
	 * that import produces; without it the editor falls back to a flat 30fps.
	 */
	fps?: number | null;
	/** Display rotation in degrees, when the probe detected one. */
	rotation_deg?: number | null;
	/** Variable-frame-rate flag: average rate reported, frames unevenly spaced. */
	vfr?: boolean;
	/** Absolute native path — the asset's canonical source identity. */
	path?: string;
	/** Real on-disk size in bytes. */
	size_bytes?: number;
	/** MIME type derived from the extension. */
	mime?: string;
	/** F3 step 2: `"managed"` | `"linked"`. Absent in older builds. */
	storage_mode?: string;
	/** F3 step 2: SHA-256 for managed imports; absent/null for linked. */
	content_hash?: string | null;
}

/** Media-library row view (`MediaRowView`). */
export type NativeMediaRow = Record<string, unknown>;

/**
 * Routes media-ingest intents to the native engine.
 *
 * Pure with respect to app state — it only issues commands and returns the
 * wire results. Applying results (library merge, timeline insert) is the
 * caller's job, once M1 lands.
 */
export interface NativeMediaClient {
	/** Native open-file dialog; null when cancelled or off-shell. */
	pickMedia(): Promise<string | null>;
	/** Stateless ffprobe + hash; failures arrive as `error` data. */
	probeMedia(path: string): Promise<NativeProbeResult | null>;
	/** Transactional library import (one native undo entry). */
	importMedia(path: string): Promise<NativeImportResult | null>;
	/** Prepare a replacement without mutating the project. */
	prepareRelinkMedia?(path: string, expectedEpoch: string): Promise<(NativeImportResult & { probe?: unknown }) | null>;
	/**
	 * Stop the in-flight heavy media import. Cooperative: the ingest
	 * stages fail fast at their next checkpoint ("import cancelled") and
	 * nothing is registered into the project.
	 */
	cancelImport(): Promise<void>;
	/** List native library rows. */
	getMedia(): Promise<NativeMediaRow[] | null>;
	/** Extract audio natively from video via ffmpeg into project storage. */
	extractAudio(
		path: string,
		inMs?: number,
		outMs?: number,
	): Promise<NativeImportResult | null>;
	/** Point the shell at project-owned asset storage (once per boot). */
	assetsInit(): Promise<string | null>;
	/** Begin a blob-migration upload; returns the session id. */
	ingestBlobStart(fileName: string): Promise<string | null>;
	/** Append one base64 chunk; returns total bytes staged. */
	ingestBlobChunk(
		uploadId: string,
		chunkBase64: string,
	): Promise<number | null>;
	/** Abort a session, deleting staged bytes. */
	ingestBlobAbort(uploadId: string): Promise<boolean | null>;
	/** Finish a session: store + probe + register. Returns the import row. */
	ingestBlobFinish(uploadId: string): Promise<NativeImportResult | null>;
	ingestBlobStatus?(uploadId: string): Promise<NativeBlobFinishStatus | null>;
}

export type NativeBlobFinishStatus =
	| { state: "running" | "unknown" }
	| { state: "completed"; result: NativeImportResult }
	| { state: "failed"; error: string };

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
export function createNativeMediaClient(
	invoke: NativeInvoke,
): NativeMediaClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		pickMedia: () =>
			settle(
				invoke<string | null>("octavius_pick_media", undefined, {
					timeoutMs: 0,
				}),
			),

		// `path: String` needs no renaming (single word).
		probeMedia: (path: string) =>
			settle(invoke<NativeProbeResult>("octavius_probe_media", { path })),

		importMedia: (path: string) =>
			settle(invoke<NativeImportResult>("octavius_import_media", { path })),

		prepareRelinkMedia: (path: string, expectedEpoch: string) =>
			settle(invoke<NativeImportResult>("octavius_prepare_relink_media", { path, expectedEpoch })),

		cancelImport: () =>
			settle(invoke<void>("octavius_cancel_import")).then(() => undefined),

		getMedia: () => settle(invoke<NativeMediaRow[]>("octavius_get_media")),


		extractAudio: (path: string, inMs?: number, outMs?: number) =>
			settle(
				invoke<NativeImportResult>("octavius_extract_audio", {
					path,
					inMs,
					outMs,
				}),
			),

		assetsInit: () => settle(invoke<string>("octavius_assets_init")),

		ingestBlobStart: (fileName: string) =>
			settle(invoke<string>("octavius_ingest_blob_start", { fileName })),

		// `upload_id`/`chunk_base64` on Rust; camelCase from JS.
		ingestBlobChunk: (uploadId: string, chunkBase64: string) =>
			settle(
				invoke<number>("octavius_ingest_blob_chunk", { uploadId, chunkBase64 }),
			),

		ingestBlobAbort: (uploadId: string) =>
			settle(invoke<boolean>("octavius_ingest_blob_abort", { uploadId })),

		ingestBlobFinish: (uploadId: string) =>
			settle(
				invoke<NativeImportResult>("octavius_ingest_blob_finish", { uploadId }),
			),
		ingestBlobStatus: (uploadId: string) =>
			settle(invoke<NativeBlobFinishStatus>("octavius_ingest_blob_status", { uploadId })),
	};
}

/** The client bound to the real IPC entry point. */
export const nativeMediaClient: NativeMediaClient =
	createNativeMediaClient(invokeNative);
