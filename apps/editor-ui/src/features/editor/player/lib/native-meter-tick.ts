/**
 * player/lib/native-meter-tick.ts
 *
 * Shared client for the native session tap when what a caller wants is a
 * plain level meter (RMS/peak dB) rather than the graph telemetry frames.
 *
 * The web meter path (audio-data.ts, web-decoded PCM through Remotion's
 * visualizeAudio) was removed: it metered the file, not the engine's output,
 * and it forced a full-file decode in the webview. The one post-rack mix
 * exists natively — `octavius_audio_session_tap` — so the meter reads the same
 * truth the graphs do.
 */

import { nativeAudioTransport } from "../../bridge/native-audio-transport";
import type { NativeSessionTap, NativeTrackTap } from "../../bridge/native-audio-transport";

export interface NativeMeterFrame {
	/** Post-rack stereo RMS in dB (−Infinity of silence is clamped by the caller as needed). */
	rmsDb: number;
	/** Post-rack stereo peak in dB. */
	peakDb: number;
	/** Post-rack per-channel peak in dB (fall back to the stereo peak when the tap omits them). */
	leftPeakDb: number;
	rightPeakDb: number;
	/** Post-rack per-channel RMS in dB (fall back to the stereo RMS when the tap omits them). */
	leftRmsDb: number;
	rightRmsDb: number;
	/** True when the tap saw signal in the window. */
	hasSignal: boolean;
}

const TAP_ARGS = { frames: 2048, columns: 16, fftSize: 256 } as const;

function finiteOr(value: number | null | undefined, fallback: number): number {
	return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

/**
 * One tap call, normalized to a meter frame. Returns null when the native
 * session is unavailable (off-shell) or the call fails — callers must treat
 * that as "meter dark" (hold the last value), never as silence.
 */
export async function pollNativeMeter(): Promise<NativeMeterFrame | null> {
	try {
		const tap: NativeSessionTap | null = await nativeAudioTransport.sessionTap({ ...TAP_ARGS });
		if (!tap) return null;
		return {
			rmsDb: finiteOr(tap.rmsDb, -Infinity),
			peakDb: finiteOr(tap.peakDb, -Infinity),
			leftPeakDb: finiteOr(tap.leftPeakDb, finiteOr(tap.peakDb, -Infinity)),
			rightPeakDb: finiteOr(tap.rightPeakDb, finiteOr(tap.peakDb, -Infinity)),
			leftRmsDb: finiteOr(tap.leftRmsDb, finiteOr(tap.rmsDb, -Infinity)),
			rightRmsDb: finiteOr(tap.rightRmsDb, finiteOr(tap.rmsDb, -Infinity)),
			hasSignal: tap.hasSignal,
		};
	} catch {
		return null;
	}
}

/**
 * One per-track tap call, normalized. Returns null when the native session
 * is unavailable or the track is unknown — callers must treat that as "meter
 * dark" (hold the last value), never as silence.
 */
export async function pollTrackTap(trackId: string): Promise<NativeTrackTap | null> {
	try {
		return await nativeAudioTransport.sessionTrackTap(trackId);
	} catch {
		return null;
	}
}

/** Normalize dB to the meter's 0–1 range: −60 dB → 0, 0 dB → 1 (clamped). */
export function meterDbToUnit(db: number): number {
	if (!Number.isFinite(db)) return 0;
	return Math.max(0, Math.min(1, (db - -60) / (0 - -60)));
}
