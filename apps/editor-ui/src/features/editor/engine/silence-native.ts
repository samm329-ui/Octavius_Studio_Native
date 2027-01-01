/**
 * engine/silence-native.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Native measurement adapter for Auto Cut Silence.
 *
 * The speech-island decision logic is pure TypeScript (silence-detection.ts),
 * but the ENERGY it consumes must come from the Rust analysis engine — the
 * same decoder playback and export use. This module:
 *
 *   1. resolves a clip's stored asset path (nativePath / filesystem src),
 *   2. asks `octavius_audio_analyze` for the finest waveform envelope,
 *   3. folds the envelope into ≈30ms RMS windows.
 *
 * There is deliberately NO browser decode fallback. Off-shell (or a clip with
 * no native-stored asset) raises a typed `NativeAudioUnsupportedError`; the UI
 * must surface that instead of silently measuring different samples.
 */

import {
	nativeAudioAnalysisClient,
	type AnalysisOptions,
	type AudioAnalysisReport,
} from "../bridge/native-audio-analysis-client";
import { NativeAudioUnsupportedError } from "../bridge/native-audio-errors";
import { engineStore, type Clip } from "./engine-core";
import { clipIsReversed, clipSourceRate } from "./clip-source-time";
import { getProjectSwitchGeneration, isProjectSwitchInProgress } from "../bridge/project-switch";
import { stableEditJson } from "../bridge/dispatch-facade";
import {
	ANALYSIS_WINDOW_MS,
	energyWindowsFromAnalysis,
	peakEnvelopeFromAnalysis,
	type SpeechEnergyWindows,
} from "./silence-detection";

/** Minimal clip shape needed to locate its native asset. */
export interface NativeAssetClipLike {
	assetId?: string;
	details?: Record<string, unknown>;
}

/** A filesystem path, as opposed to a browser/asset URL. */
function isFilesystemPath(value: string): boolean {
	return (
		value.startsWith("/") ||
		/^[A-Za-z]:[\\/]/.test(value) ||
		value.startsWith("\\\\")
	);
}

/**
 * The clip's native-stored asset path, or null when none is available.
 *
 * Priority: an explicit `details.nativePath`, a filesystem `details.src`
 * (native resolution rewrites `src` to the real file), then the linked
 * upload's `nativePath`.
 */
export function resolveClipNativePath(clip: NativeAssetClipLike): string | null {
	const details = clip.details ?? {};
	const nativePath = details.nativePath;
	if (typeof nativePath === "string" && nativePath.trim()) {
		return nativePath.trim();
	}
	const src = details.src;
	if (typeof src === "string" && isFilesystemPath(src)) {
		return src;
	}
	if (clip.assetId) {
		try {
			const uploads = engineStore.getState().uploads as
				| Array<{ id?: string; nativePath?: string }>
				| undefined;
			const upload = uploads?.find((u) => u.id === clip.assetId);
			if (upload?.nativePath && upload.nativePath.trim()) {
				return upload.nativePath.trim();
			}
		} catch {
			/* store unavailable — fall through */
		}
	}
	return null;
}

/**
 * Ask the native engine for enough waveform resolution to build ≈30ms energy
 * windows across `estimatedDurationMs`. The Rust side clamps the request.
 */
export function silenceAnalysisOptions(estimatedDurationMs: number): AnalysisOptions {
	const buckets = Math.max(
		64,
		Math.min(65536, Math.ceil(Math.max(0, estimatedDurationMs) / ANALYSIS_WINDOW_MS) + 1),
	);
	return {
		waveformBuckets: buckets,
		waveformLevels: 1,
		spectrumFftSize: 0,
		spectrumPositionSec: null,
		loudness: false,
		truePeak: false,
		stereo: false,
		detection: false,
	};
}

export interface NativeSpeechMeasurement {
	report: AudioAnalysisReport;
	windows: SpeechEnergyWindows;
	/** Amplitude envelope (0..1 per native bucket) for waveform drawing. */
	peaks: Float32Array;
	projectGeneration: number;
}

/** Map measured source windows into the clip's display-local time domain. */
export function speechWindowsForClip(windows: SpeechEnergyWindows, clip: Clip, animatedSpeed = false): SpeechEnergyWindows {
	if (animatedSpeed)
		throw new Error("Auto Cut cannot safely analyze an animated speed curve.");
	const rate = clipSourceRate(clip);
	const reverse = clipIsReversed(clip);
	const duration = clip.display.to - clip.display.from;
	const entries: { time: number; energy: number }[] = [];
	for (let i = 0; i < windows.energyDb.length; i++) {
		const start = Math.max(clip.trim.from, windows.windowTimeMs[i]);
		const end = Math.min(clip.trim.to, windows.windowTimeMs[i] + windows.windowMs, windows.totalDurationMs);
		if (!(end > start)) continue;
		const localStart = reverse ? (clip.trim.to - end) / rate : (start - clip.trim.from) / rate;
		const localEnd = reverse ? (clip.trim.to - start) / rate : (end - clip.trim.from) / rate;
		if (localStart >= duration || localEnd <= 0) continue;
		entries.push({ time: Math.max(0, localStart), energy: windows.energyDb[i] });
	}
	entries.sort((a, b) => a.time - b.time);
	return {
		energyDb: entries.map(e => e.energy),
		windowTimeMs: entries.map(e => e.time),
		windowMs: windows.windowMs / rate,
		totalDurationMs: duration,
	};
}

/** Crop and order the native waveform for the same display window as analysis. */
export function speechPeaksForClip(peaks: Float32Array, sourceMs: number, clip: Clip): Float32Array {
	if (!peaks.length || !(sourceMs > 0)) return new Float32Array(0);
	const rate = clipSourceRate(clip);
	const duration = clip.display.to - clip.display.from;
	if (!(duration > 0)) return new Float32Array(0);
	const count = Math.max(1, Math.min(peaks.length, Math.ceil(duration * rate / sourceMs * peaks.length)));
	const result = new Float32Array(count);
	const reverse = clipIsReversed(clip);
	for (let i = 0; i < count; i++) {
		const a = reverse ? clip.trim.to - i * duration * rate / count : clip.trim.from + i * duration * rate / count;
		const b = reverse ? clip.trim.to - (i + 1) * duration * rate / count : clip.trim.from + (i + 1) * duration * rate / count;
		const first = Math.max(0, Math.floor(Math.min(a, b) / sourceMs * peaks.length));
		const last = Math.min(peaks.length, Math.ceil(Math.max(a, b) / sourceMs * peaks.length));
		for (let j = first; j < last; j++) result[i] = Math.max(result[i], peaks[j]);
	}
	return result;
}

/**
 * Measure a clip's speech-energy windows natively. Throws
 * `NativeAudioUnsupportedError` when the native engine cannot supply them.
 */
export async function measureClipSpeechWindows(
	clip: Clip,
	estimatedDurationMs: number,
): Promise<NativeSpeechMeasurement> {
	const projectGeneration = getProjectSwitchGeneration();
	const clipSignature = stableEditJson(clip);
	const tracks = engineStore.getState().keyframesByClip[clip.id];
	const animatedSpeed = !!tracks && ["timeRemap", "playbackRate", "speed"]
		.some(key => !!(tracks as Record<string, unknown>)[key]);
	const nativePath = resolveClipNativePath(clip);
	if (!nativePath) {
		throw new NativeAudioUnsupportedError(
			"no-session",
			"silence analysis requires a native-stored asset; this clip has no resumable native path",
		);
	}
	const report = await nativeAudioAnalysisClient.analyze(
		nativePath,
		silenceAnalysisOptions(estimatedDurationMs),
	);
	if (!report) {
		throw new NativeAudioUnsupportedError(
			"no-session",
			"silence analysis requires the native audio engine; no native analysis is available in this build",
		);
	}
	if (isProjectSwitchInProgress() || projectGeneration !== getProjectSwitchGeneration() ||
		stableEditJson(engineStore.getState().clips[clip.id]) !== clipSignature)
		throw new Error("The clip changed during silence analysis. Analyze it again.");
	const windows = energyWindowsFromAnalysis(report);
	return {
		report,
		windows: speechWindowsForClip(windows, clip, animatedSpeed),
		peaks: speechPeaksForClip(peakEnvelopeFromAnalysis(report), windows.totalDurationMs, clip),
		projectGeneration,
	};
}
