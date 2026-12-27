/**
 * Mask Path tracking run execution and orchestration.
 */

import { engineStore } from "../../engine/engine-core";
import {
	nativeMaskTrackingClient,
	type MaskTrackingMethod,
	type NativeMaskKeyframe,
} from "../../bridge/native-mask-tracking-client";
import { invokeNative, listenNativeEvent } from "../../bridge/native-event-bridge";
import { getClipLocalTimeMs } from "../../engine/clip-time";
import { writeMaskAffineTracks } from "./mask-tracking-keyframes";

/** Maximum track window (bounded, resumable full-duration tracking). */
const MAX_TRACK_WINDOW_MS = 3_600_000;
/** Hard cap on decoded frames per run. */
const MAX_TRACK_FRAMES = 100_000;

export type MaskTrackDirection = "forward" | "backward" | "both";

export interface MaskTrackProgress {
	done: number;
	total: number;
	direction: MaskTrackDirection;
}

export interface ClipTiming {
	displayFrom: number;
	durationMs: number;
	fps: number;
	trimFromMs: number;
	sourceRate: number;
}

interface EngineClipLike {
	display?: { from?: number; to?: number };
	trim?: { from?: number };
	details?: Record<string, unknown>;
}

export function readClipTiming(clipId: string): ClipTiming | null {
	const state = engineStore.getState() as {
		clips?: Record<string, EngineClipLike>;
		sequences?: Record<string, { fps?: number }>;
		rootSequenceId?: string;
	};
	const clip = state.clips?.[clipId];
	if (!clip) return null;
	const displayFrom = Number(clip.display?.from ?? 0);
	const displayTo = Number(clip.display?.to ?? displayFrom);
	const fpsRaw = state.sequences?.[state.rootSequenceId ?? ""]?.fps ?? 30;
	const fps = Number.isFinite(fpsRaw) && fpsRaw > 0 ? fpsRaw : 30;
	const details = clip.details ?? {};
	const playbackRate = Number(details.playbackRate ?? 1) || 1;
	const timeRemap = Number(details.timeRemap ?? 0);
	const sourceRate = Math.max(
		0.0625,
		(timeRemap > 0 ? timeRemap / 100 : 1) * playbackRate,
	);
	return {
		displayFrom,
		durationMs: Math.max(0, displayTo - displayFrom),
		fps,
		trimFromMs: Number(clip.trim?.from ?? 0),
		sourceRate,
	};
}

export interface MaskTrackRunOutcome {
	frames: number;
	lastTrackedFrame: number;
	lostReason: string | null;
	confidence: number | null;
	unavailable: boolean;
	error: string | null;
	direction: MaskTrackDirection;
}

export function emptyOutcome(
	direction: MaskTrackDirection,
	patch: Partial<MaskTrackRunOutcome> = {},
): MaskTrackRunOutcome {
	return {
		frames: 0,
		lastTrackedFrame: -1,
		lostReason: null,
		confidence: null,
		unavailable: false,
		error: null,
		direction,
		...patch,
	};
}

export function buildFrameTimes(
	timing: ClipTiming,
	startLocalMs: number,
	direction: "forward" | "backward",
): number[] {
	const frameMs = 1000 / timing.fps;
	const times: number[] = [];
	if (direction === "forward") {
		const end = Math.min(timing.durationMs, startLocalMs + MAX_TRACK_WINDOW_MS);
		for (let t = startLocalMs; t <= end + 1e-6 && t < timing.durationMs; t += frameMs) {
			times.push(Math.round(t * 1000) / 1000);
			if (times.length >= MAX_TRACK_FRAMES) break;
		}
	} else {
		const end = Math.max(0, startLocalMs - MAX_TRACK_WINDOW_MS);
		for (let t = startLocalMs; t >= end - 1e-6; t -= frameMs) {
			times.push(Math.round(t * 1000) / 1000);
			if (times.length >= MAX_TRACK_FRAMES) break;
		}
	}
	if (times.length < 2) return [];
	return times;
}

export interface DirectionRun {
	direction: "forward" | "backward";
	startLocalMs: number;
	keyframes: NativeMaskKeyframe[];
	lostReason: string | null;
	confidence: number | null;
	unavailable: boolean;
	error: string | null;
}

function meanInliers(keyframes: NativeMaskKeyframe[]): number | null {
	if (keyframes.length === 0) return null;
	const total = keyframes.reduce((sum, k) => sum + (Number(k.inliers) || 0), 0);
	return total / keyframes.length;
}

export async function runDirection(
	clipId: string,
	maskId: string,
	method: MaskTrackingMethod,
	timing: ClipTiming,
	startLocalMs: number,
	direction: "forward" | "backward",
	onProgress?: (progress: MaskTrackProgress) => void,
): Promise<DirectionRun> {
	const times = buildFrameTimes(timing, startLocalMs, direction);
	if (times.length === 0) {
		return {
			direction,
			startLocalMs,
			keyframes: [],
			lostReason: "not enough frames in this direction",
			confidence: null,
			unavailable: false,
			error: null,
		};
	}
	const result = await (async () => {
		try {
			return await nativeMaskTrackingClient.trackMask(
				{
					clipId,
					maskId,
					timesMs: times,
					sourceStartMs: timing.trimFromMs,
					sourceRate: timing.sourceRate,
					method,
				},
				(done, total) => onProgress?.({ done, total, direction }),
			);
		} catch (error) {
			return {
				failed: error instanceof Error ? error.message : String(error),
			} as const;
		}
	})();
	if (result && "failed" in result) {
		return {
			direction,
			startLocalMs,
			keyframes: [],
			lostReason: null,
			confidence: null,
			unavailable: false,
			error: result.failed,
		};
	}
	if (!result) {
		return {
			direction,
			startLocalMs,
			keyframes: [],
			lostReason: null,
			confidence: null,
			unavailable: true,
			error: null,
		};
	}
	return {
		direction,
		startLocalMs,
		keyframes: result.keyframes,
		lostReason: result.lostReason,
		confidence: meanInliers(result.keyframes),
		unavailable: false,
		error: null,
	};
}

export async function trackMask(
	clipId: string,
	maskId: string,
	method: MaskTrackingMethod = "position-scale-rotation",
	direction: MaskTrackDirection = "forward",
	onProgress?: (progress: MaskTrackProgress) => void,
): Promise<MaskTrackRunOutcome> {
	const timing = readClipTiming(clipId);
	if (!timing) return emptyOutcome(direction, { error: "Clip not found" });
	if (timing.durationMs <= 0) {
		return emptyOutcome(direction, { error: "Clip has no duration" });
	}
	const frameMs = 1000 / timing.fps;
	const startLocalMs = Math.min(
		Math.max(0, getClipLocalTimeMs(clipId)),
		Math.max(0, timing.durationMs - frameMs),
	);
	const directions: ("forward" | "backward")[] =
		direction === "both" ? ["forward", "backward"] : [direction];

	const runs: DirectionRun[] = [];
	for (const dir of directions) {
		const run = await runDirection(
			clipId,
			maskId,
			method,
			timing,
			startLocalMs,
			dir,
			onProgress,
		);
		runs.push(run);
	}

	const anyUnavailable = runs.some((r) => r.unavailable);
	if (anyUnavailable) {
		return emptyOutcome(direction, { unavailable: true });
	}

	const anyError = runs.find((r) => r.error);
	if (anyError?.error && runs.every((r) => r.keyframes.length === 0)) {
		return emptyOutcome(direction, { error: anyError.error });
	}

	writeMaskAffineTracks(clipId, maskId, runs);

	const trackedFrames = runs.reduce((sum, r) => sum + r.keyframes.length, 0);
	const confidences = runs
		.map((r) => r.confidence)
		.filter((c): c is number => c !== null);
	const lastRun = runs[runs.length - 1];

	return emptyOutcome(direction, {
		frames: trackedFrames,
		lastTrackedFrame: lastRun.keyframes[lastRun.keyframes.length - 1]
			? Math.round(lastRun.keyframes[lastRun.keyframes.length - 1].time)
			: 0,
		confidence:
			confidences.length > 0
				? confidences.reduce((sum, c) => sum + c, 0) / confidences.length
				: null,
		lostReason:
			runs.find((r) => r.lostReason)?.lostReason ??
			runs.find((r) => r.error)?.error ??
			null,
	});
}

export interface VosTrackRunOutcome {
	frames: number;
	matteSetId: string;
	matteVersion: number;
	lastTrackedFrame: number;
	lostReason: string | null;
	confidence: number | null;
	cancelled: boolean;
	error: string | null;
	direction: MaskTrackDirection;
}

/**
 * Neural VOS tracking (SAM 2.1 recurrent video object segmentation).
 * Runs the verified 5-graph engine over decoded frames and stages dense
 * mattes with `MatteSetStager` into project storage.
 */
export async function trackVosMask(
	clipId: string,
	maskId: string,
	direction: MaskTrackDirection = "forward",
	onProgress?: (progress: MaskTrackProgress) => void,
): Promise<VosTrackRunOutcome> {
	if (direction === "both") {
		return { frames: 0, matteSetId: "", matteVersion: 1, lastTrackedFrame: -1,
			lostReason: null, confidence: null, cancelled: false,
			error: "Bidirectional neural tracking is not supported.", direction };
	}
	const timing = readClipTiming(clipId);
	if (!timing) {
		return { frames: 0, matteSetId: "", matteVersion: 1, lastTrackedFrame: -1, lostReason: null, confidence: null, cancelled: false, error: "Clip not found", direction };
	}
	const frameMs = 1000 / timing.fps;
	const startLocalMs = Math.min(
		Math.max(0, getClipLocalTimeMs(clipId)),
		Math.max(0, timing.durationMs - frameMs),
	);
	const times = buildFrameTimes(timing, startLocalMs, direction === "backward" ? "backward" : "forward");
	if (times.length === 0) {
		return { frames: 0, matteSetId: "", matteVersion: 1, lastTrackedFrame: -1, lostReason: "no frames to track", confidence: null, cancelled: false, error: null, direction };
	}

	const reqId = `vos-${maskId}-${Date.now().toString(36)}`;
	const unlisten = onProgress
		? listenNativeEvent<{ requestId?: string; done: number; total: number }>(
				"octavius://mask-track-progress",
				(p) => {
					if (p && p.requestId === reqId) {
						onProgress({ done: p.done, total: p.total, direction });
					}
				},
		  )
		: null;

	try {
		const res = await (invokeNative as <T>(cmd: string, args: Record<string, unknown>) => Promise<T> | null)<{
			lastTrackedFrame: number;
			lostReason: string | null;
			cancelled: boolean;
			state: string;
			confidence: number;
			matteSetId: string;
			matteVersion: number;
		}>("octavius_mask_track_sequence", {
			input: {
				requestId: reqId,
				clipId,
				maskId,
				timesMs: times,
				direction,
				sourceStartMs: timing.trimFromMs,
				sourceRate: timing.sourceRate,
			},
		});

		if (!res) {
			return { frames: 0, matteSetId: "", matteVersion: 1, lastTrackedFrame: -1, lostReason: null, confidence: null, cancelled: false, error: "Native VOS engine unavailable", direction };
		}

		if (res.cancelled || res.state?.toLowerCase() === "failed") {
			return {
				frames: 0, matteSetId: "", matteVersion: 1, lastTrackedFrame: -1,
				lostReason: res.lostReason, confidence: null, cancelled: res.cancelled,
				error: res.cancelled ? null : (res.lostReason ?? "Mask tracking failed"), direction,
			};
		}
		return {
			frames: times.length,
			matteSetId: res.matteSetId,
			matteVersion: res.matteVersion,
			lastTrackedFrame: res.lastTrackedFrame,
			lostReason: res.lostReason,
			confidence: res.confidence,
			cancelled: res.cancelled,
			error: null,
			direction,
		};
	} catch (err) {
		return {
			frames: 0,
			matteSetId: "",
			matteVersion: 1,
			lastTrackedFrame: -1,
			lostReason: null,
			confidence: null,
			cancelled: false,
			error: err instanceof Error ? err.message : String(err),
			direction,
		};
	} finally {
		unlisten?.();
	}
}
