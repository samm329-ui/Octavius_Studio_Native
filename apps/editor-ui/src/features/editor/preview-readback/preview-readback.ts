/**
 * preview-readback/preview-readback.ts
 *
 * Phase 1 shared readback: the ONE interpretation of a native readback frame.
 *
 * Every analysis consumer (scopes, AI vision, eyedropper) funnels through
 * here so they cannot disagree about stride, packing, or identity:
 * - frames are memoised by `sequence` — a scopes tick at 30 Hz reuses the
 *   decoded bytes until the monitor actually advances, instead of
 *   re-transferring and re-decoding an unchanged frame;
 * - stride is honoured on decode (the tap serves tight packing today, but
 *   the wire contract allows padding, and the old `.player-container` path
 *   taught us never to assume `stride == width * 4`);
 * - every decoded frame carries its `sequence`, so a consumer records which
 *   monitor frame it analysed.
 *
 * Off-shell or pre-delivery this resolves null and the caller falls back to
 * its legacy DOM path — loudly, never with invented pixels.
 */

import { isNativeShell } from "../bridge/native-event-bridge";
import { getObservedPreviewIdentity } from "../player/preview-context";
import {
	type NativePreviewReadback,
	type NativeReadbackClient,
	nativeReadbackClient,
} from "../bridge/native-readback-client";

/** A decoded readback frame: tight RGBA plus the identity it was delivered with. */
export interface DecodedPreviewFrame {
	sequence: number;
	timestamp_us: number;
	generation: number;
	revision: number;
	context_id: number;
	context_kind: number;
	width: number;
	height: number;
	data: Uint8ClampedArray<ArrayBuffer>;
}

let lastSequence: number | null = null;
let lastFrame: DecodedPreviewFrame | null = null;

function base64ToBytes(base64: string): Uint8Array {
	const binary = atob(base64);
	const out = new Uint8Array(binary.length);
	for (let i = 0; i < binary.length; i += 1) {
		out[i] = binary.charCodeAt(i);
	}
	return out;
}

/**
 * Compact one wire frame to tight RGBA. The tap serves tight packing, so
 * this is normally a copy; when a padded producer ever arrives the rows are
 * compacted here, once, instead of in every consumer.
 */
export function decodeReadbackFrame(
	view: NativePreviewReadback,
): DecodedPreviewFrame {
	const bytes = base64ToBytes(view.rgba_base64);
	const tight = view.width * 4;
	// Always own the backing store (a `subarray` view keeps the whole
	// transfer buffer alive and trips the DOM `ImageData` overloads) —
	// one copy here, then every consumer shares the decoded frame.
	const data =
		view.stride === tight && bytes.length >= tight * view.height
			? copyTightBytes(bytes, tight * view.height)
			: compactStridedRows(bytes, view.width, view.height, view.stride);
	return {
		sequence: view.sequence,
		timestamp_us: view.timestamp_us,
		generation: view.generation,
		revision: view.revision,
		context_id: view.context_id,
		context_kind: view.context_kind,
		width: view.width,
		height: view.height,
		data,
	};
}

function copyTightBytes(
	bytes: Uint8Array,
	length: number,
): Uint8ClampedArray<ArrayBuffer> {
	const out = new Uint8ClampedArray(length);
	out.set(bytes.subarray(0, length));
	return out;
}

function compactStridedRows(
	bytes: Uint8Array,
	width: number,
	height: number,
	stride: number,
): Uint8ClampedArray<ArrayBuffer> {
	const tight = width * 4;
	const out = new Uint8ClampedArray(tight * height);
	const rowStride = Math.max(stride, tight);
	for (let y = 0; y < height; y += 1) {
		const srcStart = y * rowStride;
		const srcEnd = Math.min(srcStart + tight, bytes.length);
		if (srcStart >= bytes.length) break;
		out.set(bytes.subarray(srcStart, srcEnd), y * tight);
	}
	return out;
}

/**
 * Read the newest delivered frame, memoised by sequence. Null off-shell,
 * pre-delivery, or on any IPC fault — the caller falls back loudly.
 *
 * COST — READ THIS BEFORE CALLING IN A LOOP
 * -----------------------------------------
 * The memoisation below avoids the *decode*, not the *transfer*. Every call
 * still issues `octavius_preview_readback`, and every call allocates the
 * base64 payload — ~1.2 MB of string per frame at 640x360. Calling this from
 * a `requestAnimationFrame` loop therefore churns tens of MB per second, and
 * with several consumers each holding their own loop it is enough to make the
 * WebView unresponsive and then kill it.
 *
 * Loop consumers must use {@link sampleNativeFrameThrottled}, which shares one
 * transfer across all callers and bounds the rate. One-shot consumers (the
 * eyedropper, an AI capture) may call this directly.
 */
export async function readLatestNativeFrame(
	client: NativeReadbackClient = nativeReadbackClient,
): Promise<DecodedPreviewFrame | null> {
	if (!isNativeShell()) return null;
	let view: NativePreviewReadback | null = null;
	try {
		view = await client.readPreviewFrame();
	} catch {
		return null;
	}
	if (!view || view.width === 0 || view.height === 0) return null;
	if (lastFrame !== null && view.sequence === lastSequence) return lastFrame;
	const decoded = decodeReadbackFrame(view);
	// Analysis must never silently present an obsolete generation/revision or
	// a frame from a different preview context. Slower memoised updates inside
	// the SAME generation are intentional and preserved.
	const observed = getObservedPreviewIdentity();
	if (
		observed !== null &&
		(decoded.generation !== observed.generation ||
			decoded.revision !== observed.revision ||
			decoded.context_id !== observed.contextId ||
			decoded.context_kind !== observed.kind)
	) {
		lastSequence = null;
		lastFrame = null;
		return null;
	}
	lastSequence = decoded.sequence;
	lastFrame = decoded;
	return decoded;
}

/** Default sampling interval for loop consumers: ~12 Hz. */
export const READBACK_THROTTLE_MS = 80;

let throttleInFlight: Promise<DecodedPreviewFrame | null> | null = null;
let throttleLastAt = 0;

/**
 * Rate-limited, de-duplicated readback for animation-loop consumers.
 *
 * Two guarantees the raw readback cannot give:
 * 1. **One transfer at a time.** Concurrent callers (the scopes grid and the
 *    embedded scopes both run their own rAF loop) share the in-flight promise
 *    instead of each issuing their own IPC.
 * 2. **A bounded rate.** At most one transfer per {@link READBACK_THROTTLE_MS},
 *    so the cost is independent of the display refresh rate and of how many
 *    consumers are mounted.
 *
 * A consumer that arrives inside the interval gets the memoised frame from
 * `readLatestNativeFrame` — still a transfer, but a caller that already has a
 * frame should keep using it. Loop consumers are expected to skip work when
 * the returned `sequence` has not advanced.
 */
export function sampleNativeFrameThrottled(
	minIntervalMs: number = READBACK_THROTTLE_MS,
	client: NativeReadbackClient = nativeReadbackClient,
): Promise<DecodedPreviewFrame | null> {
	const now = Date.now();
	if (throttleInFlight !== null) return throttleInFlight;
	if (now - throttleLastAt < minIntervalMs) {
		// Inside the interval: serve the memoised frame without a transfer.
		return Promise.resolve(lastFrame);
	}
	throttleLastAt = now;
	throttleInFlight = readLatestNativeFrame(client).finally(() => {
		throttleInFlight = null;
	});
	return throttleInFlight;
}

/** True only while the analysis frame belongs to the currently admitted era. */
export function analysisFrameIsCurrent(frame: DecodedPreviewFrame): boolean {
	const observed = getObservedPreviewIdentity();
	if (observed === null) return true;
	return (
		frame.generation === observed.generation &&
		frame.revision === observed.revision &&
		frame.context_id === observed.contextId &&
		frame.context_kind === observed.kind
	);
}

/** How many admitted presentations behind the monitor the analysis frame is. */
export function analysisLagFrames(frame: DecodedPreviewFrame): number {
	const observed = getObservedPreviewIdentity();
	if (observed === null || !analysisFrameIsCurrent(frame)) return 0;
	return Math.max(0, observed.sequence - frame.sequence);
}

/** Paint a decoded frame into an `ImageData` for canvas-bound consumers. */
export function frameToImageData(frame: DecodedPreviewFrame): ImageData {
	return new ImageData(frame.data, frame.width, frame.height);
}

/** Sample one normalized point of a decoded frame. Null outside bounds. */
export function sampleNativePixel(
	frame: DecodedPreviewFrame,
	nx: number,
	ny: number,
): { r: number; g: number; b: number } | null {
	const x = Math.floor(nx * frame.width);
	const y = Math.floor(ny * frame.height);
	if (x < 0 || y < 0 || x >= frame.width || y >= frame.height) return null;
	const i = (y * frame.width + x) * 4;
	return { r: frame.data[i], g: frame.data[i + 1], b: frame.data[i + 2] };
}

/** Test seam: drop the memoised frame so sequences re-decode. */
export function __resetReadbackMemoForTests(): void {
	lastSequence = null;
	lastFrame = null;
	throttleLastAt = 0;
	throttleInFlight = null;
}
