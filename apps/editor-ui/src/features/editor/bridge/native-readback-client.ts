/**
 * bridge/native-readback-client.ts
 *
 * Phase 1 pixel-readback surface: one delivered preview frame, cloned out of
 * the shell's tap for analysis.
 *
 * WHAT THIS IS
 * ------------
 * Injectable client over `octavius_preview_readback` (apps/desktop/src-tauri/
 * src/lib.rs): sequence, timestamp_us, generation, revision, width, height,
 * stride, pixel_format, rgba_base64. The pixels are the newest frame the
 * delivery worker handed to the sink — a READ, never a render — so scopes,
 * AI vision and the eyedropper analyse the exact frame the monitor presents.
 * Consumers record `sequence` alongside their analysis; "scopes frame N ==
 * monitor frame N" is then checkable, not assumed.
 *
 * CONVENTIONS (same as every surface in this directory):
 * - command strings are literals directly inside invoke calls (gate-visible);
 * - off-shell (invoke returns null) the leg resolves null and issues nothing;
 * - `NO_DELIVERED_FRAME` arrives as a rejection (I.3) — preview never
 *   delivered is a product outcome the caller falls back from loudly, never
 *   invented pixels.
 */

import { invokeNative } from "./native-event-bridge";
import type { NativeInvoke } from "./native-media-client";

/** `PreviewReadbackView` wire shape (Rust struct, serde field names verbatim). */
export interface NativePreviewReadback {
	frame_index: number;
	sequence: number;
	timestamp_us: number;
	generation: number;
	revision: number;
	context_id: number;
	context_kind: number;
	width: number;
	height: number;
	stride: number;
	pixel_format: string;
	rgba_base64: string;
}

/**
 * Read one delivered preview frame out of the shell's tap.
 *
 * Pure with respect to app state — it only issues the command and returns
 * the wire result. Decoding, memoisation and fallback live in
 * `preview-readback/preview-readback.ts`, once, so the five consumers
 * cannot disagree about what a readback frame means.
 */
export interface NativeReadbackClient {
	/** Clone of the newest delivered frame; null off-shell. */
	readPreviewFrame(expectedSequence?: number): Promise<NativePreviewReadback | null>;
	/**
	 * Why the monitor has no pixels. Read-only and cheap; `null` off-shell.
	 *
	 * Added because the "imported video plays silent, monitor stuck on
	 * waiting" chain was invisible from the UI: `transport_play` refuses on an
	 * empty native timeline, the render worker stays parked, and the surface
	 * reported a generic "waiting" — indistinguishable from a hang.
	 */
	readPreviewDiagnostics(): Promise<NativePreviewDiagnostics | null>;
	/**
	 * Per-clip media resolution from the last native audio load.
	 *
	 * This is the native-side answer to "no sound": which reference arrived on
	 * each clip, which field it resolved through, the real file the mixer opened,
	 * and — when it could not — the reason. A browser asset URL that the asset
	 * protocol refuses (403) used to produce a zero-length PCM buffer and a
	 * silent sink with no error anywhere; this is what names it.
	 */
	readAudioDiagnostics(): Promise<AudioSourceReport[] | null>;
	/**
	 * Arm or disarm streaming-decode stall diagnosis.
	 *
	 * Off by default (a diagnosis-enabled decode takes extra locks per frame).
	 * Arm it, play, read `octavius_perf_snapshot`, disarm it. The
	 * `decode.stream.*` counters separate the three ways decode can be slow:
	 * per-frame ffmpeg respawns, a starved reader, or a fallback to one-shot
	 * decode.
	 */
	setDecodeDiagnosis(enabled: boolean): Promise<void>;
	/**
	 * Structured diagnostic snapshot of the whole native preview chain.
	 *
	 * This is the only way to split "the render worker produced nothing" from
	 * "the ring/sink dropped it": the page-side counters stop at the WebView2
	 * boundary, so `sharedReceived: 0` is equally consistent with a dead
	 * render loop and a full ring. `diag.render_requests` climbing with
	 * `diag.ring_published` flat means the loop is alive and dropping; both
	 * flat means the loop never ran.
	 *
	 * It also carries what `octavius_perf_snapshot` structurally cannot (that
	 * command is typed `HashMap<String, u64>`): the worker lifecycle STATE,
	 * its last error, and a bounded time-ordered event history.
	 */
	readPreviewDiag(): Promise<PreviewDiagSnapshot | null>;
}

/** Worker lifecycle state reported by the native render worker. */
export type PreviewWorkerState =
	| "unknown"
	| "starting"
	| "running"
	| "waiting"
	| "exited"
	| "panicked";

/** One bounded event-history entry from the native chain. */
export interface PreviewDiagEvent {
	at_ms: number;
	stage: string;
	kind: string;
	frame: number;
	seq: number;
	gen: number;
	rev: number;
	time_us: number;
	detail: number;
	message: string | null;
}

export interface PreviewDiagSnapshot {
	counters: Record<string, string>;
	events: PreviewDiagEvent[];
}

/** `AudioSourceReport` wire shape (camelCase, per the Rust serde rename). */
export interface AudioSourceReport {
	clipId: string;
	/** Whether a real file was found. */
	resolved: boolean;
	/** Which input produced the answer: `nativePath`, `src` or `assets-dir-name`. */
	via: string;
	/** The reference as it arrived on the clip. */
	reference: string;
	/** The real file the mixer will open, when one was found. */
	path: string | null;
	/** Why no file was found. */
	reason: string | null;
}

/** `PreviewDiagnosticsView` wire shape (camelCase, per the Rust serde rename). */
export interface NativePreviewDiagnostics {
	/** Clips in the NATIVE store — compare with the UI's own count. */
	nativeClipCount: number;
	/** The exact value `transport_play` refuses on when it is zero. */
	nativeDurationMs: number;
	/** Clips whose `src` is a `blob:` — always unresolvable natively. */
	blobSrcClips: string[];
	/** Clips whose `src` native can actually read. */
	nativeSrcClips: number;
	/** Clips with no `src` at all. */
	missingSrcClips: number;
	playing: boolean;
	playheadMs: number;
	previewEnabled: boolean;
}

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
export function createNativeReadbackClient(
	invoke: NativeInvoke,
): NativeReadbackClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		readPreviewFrame: (expectedSequence?: number) =>
			settle(invoke<NativePreviewReadback>("octavius_preview_readback",
              expectedSequence === undefined ? undefined : { expectedSequence })),
		readPreviewDiagnostics: () =>
			settle(invoke<NativePreviewDiagnostics>("octavius_preview_diagnostics")),
		readAudioDiagnostics: () =>
			settle(invoke<AudioSourceReport[]>("octavius_audio_diagnose")),
		setDecodeDiagnosis: (enabled: boolean) =>
			settle(invoke<void>("octavius_preview_decode_diagnosis", { enabled })).then(
				() => undefined,
			),
		readPreviewDiag: () =>
			settle(invoke<PreviewDiagSnapshot>("octavius_preview_diag")),
	};
}

/** The client bound to the real IPC entry point. */
export const nativeReadbackClient: NativeReadbackClient =
	createNativeReadbackClient(invokeNative);
