/**
 * player/presentation-trace.ts
 *
 * Stage D — GPU → canvas presentation timing, correlated by the ORPV v2 frame
 * identity. This EXTENDS the existing playback diagnostics with per-frame
 * timing; it does not replace the counters in `playback-diagnostics.ts`.
 *
 * The five events are kept strictly distinct:
 *   receive → parse/pad → writeTexture enqueue → GPU completion → canvas rAF
 * `canvas_raf_observed_us` is a requestAnimationFrame observation by the
 * canvas. It is NOT proof of physical display presentation and NOT a GPU
 * completion signal. `gpu_complete_us` stays 0 where no signal is available
 * (a WebView2 WebGPU canvas exposes no direct completion/vsync timestamp).
 *
 * Cost: opt-in. When disabled, `beginPresentationSample` returns null and the
 * hot path does one boolean check. When enabled, the ring is fixed-capacity
 * and overwrites oldest — bounded memory under sustained playback.
 */

import type { FrameIdentity } from "./preview-context";

export const PRESENTATION_RING_CAPACITY = 512;

export interface PresentationSample {
	context_id: number;
	generation: number;
	revision: number;
	sequence: number;
	frame_index: number;
	timestamp_us: number;
	/** performance.now()*1000 at frame receive. */
	receive_us: number;
	/** CPU-side header parse, microseconds. */
	parse_us: number;
	/** Row-padding copy inside the upload, microseconds. */
	padding_us: number;
	/** writeTexture enqueue only (padding excluded), microseconds. */
	enqueue_us: number;
	/** 0 when no GPU completion signal is measurable. */
	gpu_complete_us: number;
	/** Subsequent canvas rAF observation timestamp, microseconds (proxy). */
	canvas_raf_observed_us: number;
	/** Raw ORPV payload bytes for this frame. */
	payload_bytes: number;
}

const TRACE_FLAG = "octavius.presentationTrace";

/** Diagnostics-only opt-in read once at module load. Off by default. */
function initialEnabled(): boolean {
	try {
		return (
			typeof localStorage !== "undefined" &&
			localStorage.getItem(TRACE_FLAG) === "1"
		);
	} catch {
		return false;
	}
}

let enabled = initialEnabled();
let ring: PresentationSample[] = [];
let dropped = 0;

export function setPresentationTraceEnabled(on: boolean): void {
	enabled = on;
}

/**
 * Diagnostics-only DevTools handle, installed for the acceptance build so an
 * authorised tester can enable sampling and export the retained trace without
 * any UI or pipeline change. Example (WebView2 DevTools console):
 *   localStorage.setItem("octavius.presentationTrace", "1"); location.reload();
 *   JSON.stringify(window.__octaviusPresentationTrace.dump());
 */
if (typeof window !== "undefined") {
	(window as unknown as Record<string, unknown>).__octaviusPresentationTrace = {
		enable: (on: boolean) => setPresentationTraceEnabled(on),
		dump: () => ({
			enabled,
			retained: getPresentationTrace(),
			count: committed,
			dropped,
		}),
		reset: () => resetPresentationTrace(),
	};
}

export function isPresentationTraceEnabled(): boolean {
	return enabled;
}

/**
 * Begin a sample for one received frame. Returns a mutable handle the caller
 * fills through the pipeline, or null when sampling is off. The handle is
 * committed to the bounded ring only after the rAF observation.
 */
export function beginPresentationSample(
	identity: FrameIdentity,
	payloadBytes: number,
	receiveUs: number,
): PresentationSample | null {
	if (!enabled) return null;
	return {
		context_id: identity.context_id,
		generation: identity.generation,
		revision: identity.revision,
		sequence: identity.sequence,
		frame_index: identity.frame_index,
		timestamp_us: identity.timestamp_us,
		receive_us: receiveUs,
		parse_us: 0,
		padding_us: 0,
		enqueue_us: 0,
		gpu_complete_us: 0,
		canvas_raf_observed_us: 0,
		payload_bytes: payloadBytes,
	};
}

/** Commit a completed sample. Oldest is overwritten at capacity. */
export function commitPresentationSample(sample: PresentationSample): void {
	if (ring.length < PRESENTATION_RING_CAPACITY) {
		ring.push(sample);
	} else {
		// Overwrite-oldest without shifting the whole array every frame.
		ring[(commitWriteCursor++ ) % PRESENTATION_RING_CAPACITY] = sample;
	}
	committed += 1;
}

let commitWriteCursor = 0;
let committed = 0;

/** Oldest-first copy of the retained window. */
export function getPresentationTrace(): PresentationSample[] {
	if (ring.length < PRESENTATION_RING_CAPACITY) return [...ring];
	const start = commitWriteCursor % PRESENTATION_RING_CAPACITY;
	return [...ring.slice(start), ...ring.slice(0, start)];
}

/** Samples dropped because no rAF observation completed. */
export function presentationTraceDropped(): number {
	return dropped;
}

export function notePresentationTraceIncomplete(): void {
	dropped += 1;
}

/** Total samples ever committed (may exceed the retained window). */
export function presentationTraceCount(): number {
	return committed;
}

/** Clear the retained window and counters (does not change enabled state). */
export function resetPresentationTrace(): void {
	ring = [];
	commitWriteCursor = 0;
	committed = 0;
	dropped = 0;
}
