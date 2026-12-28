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
import { acceptsProgramReadback, getObservedPreviewIdentity } from "../player/preview-context";
import {
	type NativePreviewReadback,
	type NativeReadbackClient,
	nativeReadbackClient,
} from "../bridge/native-readback-client";

/** A decoded readback frame: tight RGBA plus the identity it was delivered with. */
export interface DecodedPreviewFrame {
	frame_index?: number;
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
let readbackEpoch = 0;

/** Retire cached and in-flight analysis when project content changes. */
export function invalidatePreviewReadback(): void {
	readbackEpoch += 1;
	lastSequence = null;
	lastFrame = null;
	throttleLastAt = 0;
	throttleInFlight = null;
}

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
	const tight = view.width * 4;
	if (
		view.pixel_format !== "rgba8" ||
		!Number.isSafeInteger(view.width) || !Number.isSafeInteger(view.height) ||
		!Number.isSafeInteger(view.stride) || view.width <= 0 || view.height <= 0 ||
		view.stride < tight || !Number.isSafeInteger(view.stride * view.height)
	) throw new Error("Invalid preview frame dimensions.");
	const bytes = base64ToBytes(view.rgba_base64);
	if (bytes.length !== view.stride * view.height) {
		throw new Error("Incomplete preview frame.");
	}
	// Always own the backing store (a `subarray` view keeps the whole
	// transfer buffer alive and trips the DOM `ImageData` overloads) —
	// one copy here, then every consumer shares the decoded frame.
	const data =
		view.stride === tight && bytes.length >= tight * view.height
			? copyTightBytes(bytes, tight * view.height)
			: compactStridedRows(bytes, view.width, view.height, view.stride);
	return {
		frame_index: view.frame_index,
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
	const epoch = readbackEpoch;
	let view: NativePreviewReadback | null = null;
	try {
		view = await client.readPreviewFrame();
	} catch {
		return null;
	}
	if (epoch !== readbackEpoch) return null;
	if (!view || view.width === 0 || view.height === 0 || view.pixel_format !== "rgba8") return null;
	const byteLength = view.stride * view.height;
	if (!Number.isSafeInteger(byteLength) || byteLength <= 0 ||
		view.rgba_base64.length !== 4 * Math.ceil(byteLength / 3)) return null;
	// Check the current binding before using even a previously decoded frame.
	if (!analysisFrameIsCurrent({
		...view, data: new Uint8ClampedArray(0),
	})) {
		lastSequence = null;
		lastFrame = null;
		return null;
	}
	if (lastFrame !== null && view.sequence === lastSequence &&
		view.context_id === lastFrame.context_id && view.context_kind === lastFrame.context_kind &&
		view.generation === lastFrame.generation && view.revision === lastFrame.revision &&
		view.width === lastFrame.width && view.height === lastFrame.height &&
		view.timestamp_us === lastFrame.timestamp_us) return lastFrame;
	let decoded: DecodedPreviewFrame;
	try {
		decoded = decodeReadbackFrame(view);
	} catch {
		return null;
	}
	// Analysis must never silently present an obsolete generation/revision or
	// a frame from a different preview context. Slower memoised updates inside
	// the SAME generation are intentional and preserved.
	if (!acceptsProgramReadback(decoded)) {
		lastSequence = null;
		lastFrame = null;
		return null;
	}
	lastSequence = decoded.sequence;
	lastFrame = decoded;
	return decoded;
}

/** Read exactly one native presentation, or reject when it has expired. */
export async function readExactNativeFrame(
  sequence: number, client: NativeReadbackClient = nativeReadbackClient,
): Promise<DecodedPreviewFrame> {
  const epoch = readbackEpoch;
  const view = await client.readPreviewFrame(sequence);
  if (!view || view.sequence !== sequence || epoch !== readbackEpoch) {
    throw new Error("STALE_PREVIEW_FRAME: requested sequence is unavailable.");
  }
  const frame = decodeReadbackFrame(view);
  if (!analysisFrameIsCurrent(frame)) throw new Error("STALE_PREVIEW_FRAME: program changed.");
  return frame;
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
	if (throttleInFlight !== null) return throttleInFlight.then(
		(frame) => frame && analysisFrameIsCurrent(frame) ? frame : null,
	);
	if (now - throttleLastAt < minIntervalMs) {
		// Inside the interval: serve the memoised frame without a transfer.
		return Promise.resolve(lastFrame && analysisFrameIsCurrent(lastFrame) ? lastFrame : null);
	}
	throttleLastAt = now;
	const pending = readLatestNativeFrame(client).finally(() => {
		if (throttleInFlight === pending) throttleInFlight = null;
	});
	throttleInFlight = pending;
	return pending;
}

/** True only while the analysis frame belongs to the currently admitted era. */
export function analysisFrameIsCurrent(frame: DecodedPreviewFrame): boolean {
	return acceptsProgramReadback(frame);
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
	if (!Number.isFinite(nx) || !Number.isFinite(ny)) return null;
	const x = Math.floor(nx * frame.width);
	const y = Math.floor(ny * frame.height);
	if (x < 0 || y < 0 || x >= frame.width || y >= frame.height) return null;
	const i = (y * frame.width + x) * 4;
	return { r: frame.data[i], g: frame.data[i + 1], b: frame.data[i + 2] };
}

/** Test seam: drop the memoised frame so sequences re-decode. */
export function __resetReadbackMemoForTests(): void {
	invalidatePreviewReadback();
}
