/**
 * player/webgpu-preview-state.ts
 *
 * The frontend's view of the streaming preview pipeline.
 *
 * Rust owns decode/composition/render; this module owns the tiny bit of
 * shared state the surface needs to render its status chrome: whether a
 * WebGPU device is live, whether frames are flowing, and the last failure.
 * It is deliberately dependency-free — no Tauri internals, no engine
 * imports — so both the canvas and the monitor surface can import it.
 */

export type WebGPUPreviewStatus =
	/** No shell / no WebGPU: the canvas cannot exist. */
	| "idle"
	/** Stream attached; no frame decoded yet. */
	| "waiting"
	/** Frames are flowing. */
	| "live"
	/** WebGPU unavailable, or the stream reported a terminal failure. */
	| "failed";

/** Phase 5: retained pixels are not proof of a current valid presentation. */
export type MonitorPresentationState =
	| "never-received"
	| "waiting"
	| "displaying"
	/** Pixels visible, but they belong to an earlier composition/asset. */
	| "obsolete"
	| "failed";

export interface FrameValidity {
	/** Displayed composition structure belongs to the expected composition. */
	validForCurrentAsset: boolean;
	/** Image matches the currently requested source position. */
	validForCurrentRequest: boolean;
}

export interface WebGPUPreviewSnapshot {
	status: WebGPUPreviewStatus;
	/** Frames painted since mount. */
	framesPresented: number;
	/** Wall-clock ms of the last presented frame (0 when never). */
	lastFrameAt: number;
	/** Human-readable failure reason, when status is "failed". */
	detail: string | null;
	/** Phase 5 monitor state (distinct from transport liveness `status`). */
	monitorPresentation: MonitorPresentationState;
	/** Phase 5 validity of the retained image. */
	validity: FrameValidity;
	/** Composition-level ORPV frame_index of the last accepted frame. */
	lastCompositionFrameIndex: number | null;
}

/** A monitor that has not presented for this long is not "live". */
import { noteFrozen } from "./playback-diagnostics";

export const PREVIEW_LIVENESS_MS = 1500;

let snapshot: WebGPUPreviewSnapshot = {
	status: "idle",
	framesPresented: 0,
	lastFrameAt: 0,
	detail: null,
	monitorPresentation: "never-received",
	validity: { validForCurrentAsset: false, validForCurrentRequest: false },
	lastCompositionFrameIndex: null,
};

let livenessTimer: ReturnType<typeof setTimeout> | null = null;
let livenessActive = true;

/** Control whether missing frames expire `status: "live"` into `"waiting"`.
 * Must be `false` while paused so a valid still frame never looks stalled. */
export function setPreviewLivenessActive(active: boolean): void {
	livenessActive = active;
	if (!active && livenessTimer !== null) {
		clearTimeout(livenessTimer);
		livenessTimer = null;
		return;
	}
	if (active && snapshot.status === "live" && livenessTimer === null) {
		livenessTimer = setTimeout(expireLiveness, PREVIEW_LIVENESS_MS);
	}
}

function expireLiveness(): void {
	livenessTimer = null;
	if (!livenessActive || snapshot.status !== "live") return;
	const remaining = PREVIEW_LIVENESS_MS - (Date.now() - snapshot.lastFrameAt);
	if (remaining > 0) {
		livenessTimer = setTimeout(expireLiveness, remaining);
		return;
	}
	setWebGPUPreviewStatus("waiting");
	noteFrozen();
}

const listeners = new Set<() => void>();

function emit(): void {
	for (const listener of [...listeners]) {
		try {
			listener();
		} catch {
			/* a broken subscriber must not wedge the painter */
		}
	}
}

export function setWebGPUPreviewStatus(
	status: WebGPUPreviewStatus,
	detail: string | null = null,
): void {
	if (snapshot.status === status && snapshot.detail === detail) return;
	snapshot = { ...snapshot, status, detail };
	emit();
}

/** Apply the NATIVE presentation verdict returned with the ack. The frontend
 * never invents its own validity claim. */
export function applyNativePresentationVerdict(verdict: {
	valid_for_current_asset: boolean;
	valid_for_current_request: boolean;
	monitor_presentation: MonitorPresentationState;
}): void {
	snapshot = {
		...snapshot,
		monitorPresentation: verdict.monitor_presentation,
		validity: {
			validForCurrentAsset: verdict.valid_for_current_asset,
			validForCurrentRequest: verdict.valid_for_current_request,
		},
	};
	emit();
}

export function noteFramePresented(compositionFrameIndex: number | null = null): void {
	const becameLive = snapshot.status !== "live";
	snapshot = {
		...snapshot,
		status: "live",
		framesPresented: snapshot.framesPresented + 1,
		lastFrameAt: Date.now(),
		detail: null,
		monitorPresentation: "displaying",
		validity: { validForCurrentAsset: true, validForCurrentRequest: true },
		lastCompositionFrameIndex: compositionFrameIndex ?? snapshot.lastCompositionFrameIndex,
	};
	if (becameLive) emit();
	if (livenessActive) {
		livenessTimer ??= setTimeout(expireLiveness, PREVIEW_LIVENESS_MS);
	}
}

/** Phase 5: a matching replacement was accepted but the requested source
 * position has since advanced (seek / playback). Pixels stay visible. */
export function noteRequestInvalidated(): void {
	if (!snapshot.validity.validForCurrentRequest) return;
	snapshot = {
		...snapshot,
		validity: { ...snapshot.validity, validForCurrentRequest: false },
	};
	emit();
}

/** Phase 5: composition/asset structure changed — retained pixels become
 * obsolete but are deliberately NOT cleared. */
export function noteCompositionObsolete(): void {
	snapshot = {
		...snapshot,
		monitorPresentation: "obsolete",
		validity: { validForCurrentAsset: false, validForCurrentRequest: false },
	};
	emit();
}

export function noteMonitorFailed(reason: string): void {
	snapshot = {
		...snapshot,
		monitorPresentation: "failed",
		detail: reason,
	};
	emit();
}

export function getWebGPUPreviewSnapshot(): WebGPUPreviewSnapshot {
	return snapshot;
}

export function subscribeWebGPUPreview(listener: () => void): () => void {
	listeners.add(listener);
	return () => {
		listeners.delete(listener);
	};
}
