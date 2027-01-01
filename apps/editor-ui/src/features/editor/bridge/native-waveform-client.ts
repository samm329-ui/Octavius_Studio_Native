/**
 * bridge/native-waveform-client.ts
 *
 * Native waveform peak and preparation commands.
 *
 * Only compact peak envelopes cross the bridge. Native paths are resolved
 * by the same project-scoped media layer used by the audio engine.
 *
 * CONVENTIONS (same as every surface in this directory):
 * - command strings are literals directly inside invoke calls (gate-visible);
 * - off-shell (invoke returns null) every leg resolves null and issues nothing;
 * - rejections propagate (I.3) — reporting is the caller's job.
 */

import { invokeNative } from "./native-event-bridge";

/** The injectable IPC entry point, so the client is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

/** One envelope bucket from `ner_audio::analysis::PeakBucket`. */
export interface NativeWaveformPeakBucket {
	min: number;
	max: number;
	peak: number;
	rms: number;
}

/** `WaveformPeaksView` wire shape — a few KiB instead of a whole WAV. */
export interface NativeWaveformPeaks {
	assetId: string;
	analysisVersion: number;
	sampleRate: number;
	durationSecs: number;
	startSec: number;
	endSec: number;
	level: {
		bucketCount: number;
		framesPerBucket: number;
		frames: number;
		buckets: NativeWaveformPeakBucket[];
	};
	/** Optional source-grid channel statistics. The returned range can extend
	 * beyond the viewport to complete a bucket. Counts are sample frames per
	 * channel, and RMS is sqrt(sumSquares / sampleFrames). */
	channelLevel?: {
		sourceStartFrame: number;
		sampleRate: number;
		framesPerBucket: number;
		channels: number;
		buckets: Array<Array<{
			min: number;
			max: number;
			sumSquares: number;
			sampleFrames: number;
		}>>;
	};
	cache: "hit" | "generated";
}

/**
 * Routes waveform analysis requests to the native engine.
 *
 * Pure with respect to app state — the choice between this and the `src`
 * fetch belongs to the caller (AudioWaveform prefers `nativePath` in the
 * shell, `src` everywhere else).
 */
export interface NativeWaveformClient {
	/** Read a compact peak envelope for a zoom/scroll window. Null off-shell. */
	readWaveformPeaks(request: {
		nativePath: string;
		startSec: number;
		durationSec: number;
		buckets: number;
		assetId?: string;
		audioStream?: number;
	}): Promise<NativeWaveformPeaks | null>;
	/**
	 * Ask the native side to build one whole-asset fine envelope in the
	 * background. Fire-and-forget: later viewport requests consume it from the
	 * same bounded cache. Null off-shell.
	 */
	prepareWaveform(request: {
		nativePath: string;
		durationSec: number;
		assetId?: string;
		audioStream?: number;
	}): Promise<unknown | null>;
}

/**
 * Build the client over an injectable `invoke`.
 *
 * Literals stay directly inside the invoke calls: the bridge-wiring gate
 * scans source text for `invoke("<command>")`.
 */
export function createNativeWaveformClient(
	invoke: NativeInvoke,
): NativeWaveformClient {
	const settle = <T>(pending: Promise<T> | null): Promise<T | null> =>
		pending ?? Promise.resolve(null);

	return {
		// Literal and camelCase args are gate-visible on purpose. Rust owns
		// decode + caching; only the envelope crosses IPC.
		readWaveformPeaks: (request) =>
			settle(
				invoke<NativeWaveformPeaks>("octavius_audio_waveform_peaks", {
					nativePath: request.nativePath,
					startSec: request.startSec,
					durationSec: request.durationSec,
					buckets: request.buckets,
					assetId: request.assetId ?? null,
					audioStream: request.audioStream ?? null,
				}),
			),
		prepareWaveform: (request) =>
			settle(
				invoke<unknown>("octavius_audio_waveform_prepare", {
					nativePath: request.nativePath,
					durationSec: request.durationSec,
					assetId: request.assetId ?? null,
					audioStream: request.audioStream ?? null,
				}),
			),
	};
}

/** The client bound to the real IPC entry point. */
export const nativeWaveformClient: NativeWaveformClient =
	createNativeWaveformClient(invokeNative);
