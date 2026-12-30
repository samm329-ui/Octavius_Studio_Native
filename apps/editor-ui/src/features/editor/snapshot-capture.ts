/**
 * Snapshot capture — grab the current preview frame as a PNG and add it
 * to project media through the SAME ingest path as uploads
 * (`handleFileUpload`), so the result is a real, persisted media asset
 * in both the browser build and the native shell.
 *
 * False-success contract (U1): success is reported only after the ingest
 * confirms the asset (`uploaded` non-empty, `failed` empty). A missing
 * frame, a declined/failed ingest, or an empty report is an explicit
 * failure with the reason — never a silent no-op or a bare "done".
 * (Previously the toolbar Snapshot button was `onClick={() => {}}`.)
 */

export interface SnapshotUploadReport {
	uploaded: unknown[];
	failed: Array<{ reason: string }>;
}

export interface SnapshotDeps {
	captureFrame: () => Promise<File | null>;
	upload: (file: File) => Promise<SnapshotUploadReport>;
}

export type SnapshotResult =
	| { ok: true; fileName: string }
	| { ok: false; error: string };

export async function takeSnapshot(deps: SnapshotDeps): Promise<SnapshotResult> {
	let file: File | null;
	try {
		file = await deps.captureFrame();
	} catch {
		file = null;
	}
	if (!file) {
		return {
			ok: false,
			error:
				"no preview frame is available yet — play or scrub the timeline, then try again",
		};
	}
	let report: SnapshotUploadReport;
	try {
		report = await deps.upload(file);
	} catch (error) {
		return {
			ok: false,
			error: error instanceof Error ? error.message : String(error),
		};
	}
	if (report.failed.length > 0) {
		return { ok: false, error: report.failed[0]?.reason ?? "media ingest failed" };
	}
	if (report.uploaded.length === 0) {
		return { ok: false, error: "the frame was not added to media" };
	}
	return { ok: true, fileName: file.name };
}

function canvasToPngFile(canvas: HTMLCanvasElement): Promise<File | null> {
	return new Promise((resolve) => {
		try {
			canvas.toBlob((blob) => {
				resolve(
					blob
						? new File([blob], `snapshot-${Date.now()}.png`, {
								type: "image/png",
							})
						: null,
				);
			}, "image/png");
		} catch {
			// Tainted canvas (cross-origin video) throws synchronously.
			resolve(null);
		}
	});
}

/**
 * Capture the currently presented frame at full resolution.
 * Native shell: the delivered-frame readback tap (the exact monitor
 * pixels, one-shot API). Browser build: the visible `<video>` surface —
 * the WebGPU canvas is deliberately not sampled, its backing store is
 * not 2D-readable (same rule as the scopes capture).
 */
export async function capturePreviewFrameFile(): Promise<File | null> {
	try {
		const { readLatestNativeFrame, frameToImageData } = await import(
			"./preview-readback/preview-readback"
		);
		const frame = await readLatestNativeFrame();
		if (frame) {
			const canvas = document.createElement("canvas");
			canvas.width = frame.width;
			canvas.height = frame.height;
			const ctx = canvas.getContext("2d");
			if (!ctx) return null;
			ctx.putImageData(frameToImageData(frame), 0, 0);
			return canvasToPngFile(canvas);
		}
	} catch {
		// Native readback unavailable.
	}
	const { isNativeShell } = await import("./bridge/native-event-bridge");
	if (isNativeShell()) return null;
	if (typeof document === "undefined") return null;
	const source = Array.from(
		document.querySelectorAll<HTMLVideoElement>(".player-container video"),
	).find((el) => {
		const rect = el.getBoundingClientRect();
		return rect.width >= 2 && rect.height >= 2 && el.readyState >= 2 && el.videoWidth > 0;
	});
	if (!source) return null;
	const canvas = document.createElement("canvas");
	canvas.width = source.videoWidth;
	canvas.height = source.videoHeight;
	const ctx = canvas.getContext("2d");
	if (!ctx) return null;
	try {
		ctx.drawImage(source, 0, 0);
	} catch {
		return null;
	}
	return canvasToPngFile(canvas);
}

/** Production wiring: real capture + the shared upload ingest path. */
export async function takeEditorSnapshot(): Promise<SnapshotResult> {
	return takeSnapshot({
		captureFrame: capturePreviewFrameFile,
		upload: async (file) => {
			const { handleFileUpload } = await import("@/store/upload-store");
			return handleFileUpload([file]);
		},
	});
}
