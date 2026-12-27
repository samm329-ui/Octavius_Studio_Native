/**
 * bridge/native-mask-tracking-client.ts
 *
 * Native mask-tracking surface: runs the vendored donor tracker
 * (`mask_tracking.rs` — Shi-Tomasi + pyramidal LK + RANSAC) over the clip's
 * decoded frames and returns one affine per tracked frame.
 *
 * The result is written into the ORDINARY keyframe system as
 * `mask.{maskId}.{a|b|c|d|tx|ty}` tracks, so preview (DOM sampling) and
 * export/native preview (evaluator) consume the same data.
 *
 * CONVENTIONS (same as every surface in this directory):
 * - command strings are literals directly inside invoke calls (gate-visible);
 * - off-shell (invoke returns null) the caller surfaces "unavailable";
 * - rejections propagate — reporting is the caller's job.
 */

import { invokeNative, listenNativeEvent } from "./native-event-bridge";

/** The injectable IPC entry point, so the client is testable without Tauri. */
export type NativeInvoke = <T>(
	command: string,
	args?: Record<string, unknown>,
) => Promise<T> | null;

/** Event the shell emits while a tracking pass decodes/tracks frames. */
export const MASK_TRACK_PROGRESS_EVENT = "octavius://mask-track-progress";

export interface MaskTrackProgressEvent {
	requestId: string;
	done: number;
	total: number;
}

export type MaskTrackingMethod =
	| "position"
	| "position-rotation"
	| "position-scale-rotation";

/** One tracked frame (Rust `MaskKeyframe`, camelCase via serde). */
export interface NativeMaskKeyframe {
	/** Clip-local ms relative to the tracking start (0 = seed frame). */
	time: number;
	/** Seed→frame affine in element-fraction space. Identity at time 0. */
	a: number;
	b: number;
	c: number;
	d: number;
	tx: number;
	ty: number;
	/** Resulting geometry in source-fraction coordinates (diagnostics). */
	centerX: number;
	centerY: number;
	radiusX: number;
	radiusY: number;
	x: number;
	y: number;
	width: number;
	height: number;
	points: [number, number][];
	inliers: number;
	state?: string;
	confidence?: number;
}

export interface NativeMaskTrackResult {
	keyframes: NativeMaskKeyframe[];
	lastTrackedFrame: number;
	lostReason: string | null;
	state?: string;
	confidence?: number;
}

export interface TrackMaskRequest {
	clipId: string;
	maskId: string;
	/** Clip-local times in tracking order. Neural tracking resolves the scene source mapping. */
	timesMs: number[];
	/** Legacy scalar hint for the optical-flow tracking endpoint. */
	sourceStartMs?: number;
	/** Legacy scalar rate hint for the optical-flow tracking endpoint. */
	sourceRate?: number;
	method?: MaskTrackingMethod;
}

export interface NativeMaskTrackingClient {
	trackMask(
		request: TrackMaskRequest,
		onProgress?: (done: number, total: number) => void,
	): Promise<NativeMaskTrackResult | null>;
}

/** Unique per call so progress events from other runs are ignored. */
let requestCounter = 0;

function nextRequestId(): string {
	requestCounter += 1;
	return `mask-track-${Date.now().toString(36)}-${requestCounter}`;
}

export function createNativeMaskTrackingClient(
	invoke: NativeInvoke,
): NativeMaskTrackingClient {
	return {
		trackMask: (request, onProgress) => {
			const requestId = nextRequestId();
			const unlisten = onProgress
				? listenNativeEvent<MaskTrackProgressEvent>(
						MASK_TRACK_PROGRESS_EVENT,
						(progress) => {
							if (progress?.requestId !== requestId) return;
							onProgress(progress.done, progress.total);
						},
					)
				: null;
			const pending =
				invoke<NativeMaskTrackResult>("octavius_track_mask", {
					// The command signature is `(state, payload: Value)`, so the
					// request must arrive under the `payload` key — a flat argument
					// object is rejected by Tauri's arg parser.
					payload: {
						requestId,
						clipId: request.clipId,
						maskId: request.maskId,
						timesMs: request.timesMs,
						sourceStartMs: request.sourceStartMs,
						sourceRate: request.sourceRate,
						method: request.method ?? "position-scale-rotation",
					},
				}) ?? Promise.resolve(null);
			return pending.finally(() => unlisten?.());
		},
	};
}

/** The client bound to the real IPC entry point. */
export const nativeMaskTrackingClient: NativeMaskTrackingClient =
	createNativeMaskTrackingClient(invokeNative);
