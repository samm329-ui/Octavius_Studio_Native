"use client";

/**
 * scene/native-preview-surface.tsx
 *
 * The desktop Program Monitor's ONLY pixel surface. There is no native
 * child window and no swapchain: Rust owns playback, rendering and the
 * playhead; this component mounts the WebGPU <canvas> that receives the
 * decoded frame stream and paints it (see `webgpu-preview-canvas.tsx`).
 *
 * The non-`live` states are honest, quiet empty states:
 * - `waiting`: the shell is streaming but no frame has decoded yet;
 * - `failed`: WebGPU unavailable or the stream reported a fault (the exact
 *   reason is on the banner, straight from the bridge);
 * - `no-shell`: outside the Tauri host (browser dev) — nothing pretends.
 *
 * Preview UI chrome (zoom, grid, guides, drawing overlay, interactions,
 * transport strip) lives around this surface in `scene.tsx`; this file owns
 * exactly the pixels, the skipped-sources badge and the blocked-state hint.
 */

import React, {
	useEffect,
	useRef,
	useState,
	useSyncExternalStore,
} from "react";
import { nativeReadbackClient } from "../bridge/native-readback-client";
import {
	classifyPreviewRaster,
	recordExecution,
} from "../player/native-execution-proof";
import {
	type PreviewSurfaceState,
	getNativePreviewDeliveryStats,
	getNativePreviewImage,
	getPreviewSurfaceState,
	getSharedPreviewActive,
	getSharedPreviewEvidence,
	getSharedPreviewRate,
	getSharedPreviewStats,
	nativePreviewStreamState,
	subscribeNativePreview,
	subscribeNativePreviewChange,
	subscribeSharedPreviewChange,
} from "../player/native-preview";
import { resizeNativePreview } from "../player/native-preview-driver";
import {
	applyPreviewQualityCap,
	getPlaybackResolution,
	getPreviewQuality,
	subscribePlaybackResolution,
	subscribePreviewQuality,
} from "../player/preview-quality";
import type { DisplayMode } from "../player/preview-geometry";
import {
	getWebGPUPreviewSnapshot,
	subscribeWebGPUPreview,
} from "../player/webgpu-preview-state";
import {
	useNativeSurfaceActive,
	useNativeSurfaceGeometry,
	useNativeSurfaceStatus,
} from "../player/native-preview-surface-host";
import WebGPUPreviewCanvas from "../player/webgpu-preview-canvas";
import { diagnostics } from "../render/diagnostics";

/**
 * Marks the program monitor surface in the DOM. Descriptive `data-*`
 * convention, matching the raster layer (`data-native-preview-overlay`).
 */
export const NATIVE_PREVIEW_SURFACE_ATTR =
	"data-native-preview-surface" as const;

function bannerFor(state: Exclude<PreviewSurfaceState, "live">): string {
	const snapshot = getWebGPUPreviewSnapshot();
	switch (state) {
		case "no-shell":
			return "Preview is available in the desktop app";
		case "off":
			return "Native preview is off";
		case "failed":
			return snapshot.detail ?? "The preview stream reported a failure.";
		case "waiting": {
			if (nativePreviewStreamState() === "failed") {
				return "Native preview stream failed — see the execution readout";
			}
			// A monitor never goes black on a missing frame; it retains the
			// last one. Say so explicitly instead of letting a stale frame
			// (often the previous playback raster) read as the current image.
			return snapshot.framesPresented > 0
				? "Updating preview — showing the previous frame"
				: "Buffering preview…";
		}
	}
}

/**
 * Ask the shell why there are no pixels, and say the actual reason.
 */
function useBlockingReason(state: PreviewSurfaceState): string | null {
	const [reason, setReason] = useState<string | null>(null);
	useEffect(() => {
		if (state !== "waiting") {
			setReason(null);
			return;
		}
		let cancelled = false;
		const probe = (structuralOnly: boolean) => {
			void nativeReadbackClient
				.readPreviewDiagnostics()
				.then((d) => {
					if (cancelled || !d) return;
					if (d.blobSrcClips.length > 0) {
						setReason(
							`${d.blobSrcClips.length} clip(s) still point at browser blob media, which the native renderer cannot open — re-import the media.`,
						);
						return;
					}
					if (d.nativeClipCount === 0 || d.nativeDurationMs <= 0) {
						setReason(
							"The native project has no timeline yet, so playback cannot start.",
						);
						return;
					}
					if (!structuralOnly && !d.previewEnabled) {
						setReason("Native preview is disabled in the shell.");
					}
				})
				.catch(() => {
					/* diagnostics are best-effort; the generic banner remains */
				});
		};
		probe(true);
		const timer = window.setTimeout(() => probe(false), 600);
		return () => {
			cancelled = true;
			window.clearTimeout(timer);
		};
	}, [state]);
	return reason;
}

/**
 * Reports which implementation owns the monitor's pixels.
 */
function usePreviewExecutionProof(): void {
	const lastSummaryMsRef = useRef(0);
	useEffect(() => {
		const report = () => {
			const { path, reason } = classifyPreviewRaster(
				getSharedPreviewActive()
					? getSharedPreviewEvidence()
					: getNativePreviewImage(),
			);
			recordExecution("player.preview-raster", path, reason);
			const nowMs = performance.now();
			if (nowMs - lastSummaryMsRef.current >= 1000) {
				lastSummaryMsRef.current = nowMs;
				const stats = getNativePreviewDeliveryStats();
				const shared = getSharedPreviewStats();
				const rate = getSharedPreviewRate();
				diagnostics.emit("native-preview-delivery", {
					arrived: stats.arrived,
					delivered: stats.delivered,
					decoded: stats.decoded,
					decodeErrors: stats.decodeErrors,
					coalesced: stats.coalesced,
					sharedReceived: shared.received,
					sharedPresented: shared.presented,
					sharedCoalesced: shared.coalesced,
					sharedErrors: shared.errors,
					sharedBridge: shared.bridge,
					sharedArrivalsPerSec: rate.arrivalsPerSec,
					presentGapP50: rate.presentGapP50,
					presentGapP95: rate.presentGapP95,
					presentGapMaxMs: rate.presentGapMaxMs,
				});
				void nativeReadbackClient
					.readPreviewDiag()
					.then((diag) => {
						if (!diag) return;
						const c = diag.counters ?? {};
						diagnostics.emit("native-preview-stage", {
							stage: String(c["diag.active_stage"] ?? "unknown"),
							stageMs: Number(c["diag.active_stage_ms"] ?? 0),
							frame: Number(c["diag.active_stage_frame"] ?? 0),
							generation: Number(c["diag.active_stage_gen"] ?? 0),
						});
						diagnostics.emit("native-preview-perf", {
							workerState: c["diag.worker_state"] ?? "unknown",
							workerMsSinceProgress: Number(
								c["diag.worker_ms_since_progress"] ?? 0,
							),
							workerLoops: Number(c["diag.worker_loops"] ?? 0),
							renderRequest: Number(c["diag.render_requests"] ?? 0),
							renderCompleted: Number(c["diag.render_completed"] ?? 0),
							decodeError: Number(c["diag.decode_error"] ?? 0),
							lastError: c["diag.last_error"] ?? "",
							ringDepth: Number(c["diag.ring_depth"] ?? 0),
							streamSent: Number(c["diag.stream_sent"] ?? 0),
						});
					})
					.catch(() => {
						/* diagnostics must never break the surface */
					});
			}
		};
		report();
		return subscribeNativePreview(report);
	}, []);
}

/**
 * Geometry the stage presents the surface at. The container is `canvasSize`
 * CSS px scaled by `zoom`, so the device-pixel target the shell should
 * render is `canvas × zoom × dpr` — capped where Rust caps, in the same
 * units, with the aspect ratio preserved before sending.
 */
export interface NativePreviewSurfaceProps {
	/** Project canvas width in CSS px (layout size, before zoom). */
	canvasWidth: number;
	/** Project canvas height in CSS px (layout size, before zoom). */
	canvasHeight: number;
	/** Stage zoom the container is scaled by. */
	zoom: number;
	/** Active display mode; the canvas applies the letterbox math. */
	displayMode: DisplayMode;
	/** Sequence pixel aspect (D9); absent = square. */
	pixelAspectNum?: number;
	pixelAspectDen?: number;
}

/** Mirrors Rust `PreviewConfig::MAX_DIMENSION` — keep the two in step. */
const MAX_DEVICE_EDGE = 3840;
/** Mirrors Rust `PreviewConfig::MIN_DIMENSION`. */
const MIN_DEVICE_EDGE = 16;
/** Trailing debounce: zoom is dragged continuously; the shell only needs the settled geometry. */
const RESIZE_DEBOUNCE_MS = 150;

const SKIPS_SEP = "";
const emptySkips = () => "";

function subscribeSkippedSources(notify: () => void): () => void {
	const offMirror = subscribeNativePreviewChange(notify);
	const offShared = subscribeSharedPreviewChange(notify);
	return () => {
		offMirror();
		offShared();
	};
}

function skippedSourcesSnapshot(): string {
	const sources = getNativePreviewImage()?.skipped_sources;
	return sources?.join(SKIPS_SEP) ?? emptySkips();
}

const NativePreviewSurface: React.FC<NativePreviewSurfaceProps> = ({
	canvasWidth,
	canvasHeight,
	zoom,
	displayMode,
	pixelAspectNum,
	pixelAspectDen,
}) => {
	// Preview quality caps the DELIVERED frame (the size the shell renders,
	// reads back and streams over IPC) — sequence dimensions, the timeline
	// frame rate and export quality are never affected by it.
	const previewQuality = useSyncExternalStore(
		subscribePreviewQuality,
		getPreviewQuality,
		getPreviewQuality,
	);
	const playbackResolution = useSyncExternalStore(
		subscribePlaybackResolution,
		getPlaybackResolution,
		getPlaybackResolution,
	);
	const state = useSyncExternalStore(
		subscribeNativePreviewChange,
		getPreviewSurfaceState,
		getPreviewSurfaceState,
	);
	// Stream lifecycle drives re-renders on attach/ready/fail even when no
	// frame arrives (a broken media file would otherwise read as a hang).
	const stream = useSyncExternalStore(
		subscribeWebGPUPreview,
		getWebGPUPreviewSnapshot,
		getWebGPUPreviewSnapshot,
	);
	usePreviewExecutionProof();
	const blockingReason = useBlockingReason(state);
	// Rust owns activation. When a swapchain is live the pixel surface is a
	// native child window; otherwise the unchanged WebGPU canvas is mounted.
	const nativeStatus = useNativeSurfaceStatus();
	const nativeActive = useNativeSurfaceActive();
	const nativeHostRef = useRef<HTMLDivElement>(null);
	useNativeSurfaceGeometry(nativeHostRef, nativeStatus.optedIn);

	// Tell the shell the pixels the monitor will actually paint.
	useEffect(() => {
		const dpr = Math.min(window.devicePixelRatio || 1, 2);
		let w = canvasWidth * zoom * dpr;
		let h = canvasHeight * zoom * dpr;
		const long = Math.max(w, h);
		if (long > MAX_DEVICE_EDGE) {
			const k = MAX_DEVICE_EDGE / long;
			w *= k;
			h *= k;
		}
		const short = Math.min(w, h);
		if (
			short > 0 &&
			short < MIN_DEVICE_EDGE &&
			long * (MIN_DEVICE_EDGE / short) <= MAX_DEVICE_EDGE
		) {
			const k = MIN_DEVICE_EDGE / short;
			w *= k;
			h *= k;
		}
		// Adaptive preview resolution: cap the delivered frame to the active
		// quality mode. Without this, expanded mode asked the shell for up to
		// 3840×2160 transport frames for a 720p sequence — render, readback,
		// IPC and texture-upload costs all scaled with the viewport and playback
		// lagged catastrophically. The cap preserves aspect and never touches
		// the sequence or export.
		const capped = applyPreviewQualityCap(w, h, previewQuality, Math.max(canvasWidth, canvasHeight));
		const width = capped.width;
		const height = capped.height;
		const timer = window.setTimeout(() => {
			resizeNativePreview(width, height);
		}, RESIZE_DEBOUNCE_MS);
		return () => window.clearTimeout(timer);
	}, [canvasWidth, canvasHeight, zoom, previewQuality, playbackResolution]);

	const skippedKey = useSyncExternalStore(
		subscribeSkippedSources,
		skippedSourcesSnapshot,
		emptySkips,
	);
	const skippedSources = skippedKey === "" ? [] : skippedKey.split(SKIPS_SEP);

	return (
		<div
			ref={nativeHostRef}
			data-native-preview-host=""
			{...{ [NATIVE_PREVIEW_SURFACE_ATTR]: "" }}
			style={{
				position: "absolute",
				inset: 0,
				width: "100%",
				height: "100%",
				background: nativeActive ? "transparent" : "#000000",
				overflow: "hidden",
			}}
		>
			{/* The native child HWND is parented to the main window and positioned
			    over this always-mounted rectangle. It is measured on every layout
			    change; presence of the RECT must not depend on the presenter being
			    active, or activation could never start. */}
			{!nativeActive && (
				<WebGPUPreviewCanvas
					sequenceWidth={canvasWidth}
					sequenceHeight={canvasHeight}
					pixelAspectNum={pixelAspectNum}
					pixelAspectDen={pixelAspectDen}
					displayMode={displayMode}
					customScale={zoom}
				/>
			)}
			{skippedSources.length > 0 && (
				<div
					data-native-preview-skipped={String(skippedSources.length)}
					title={skippedSources.join(", ")}
					style={{
						position: "absolute",
						top: 8,
						right: 8,
						maxWidth: "65%",
						fontSize: 11,
						fontFamily: "sans-serif",
						color: "rgba(255,220,160,0.95)",
						background: "rgba(30,20,0,0.75)",
						padding: "3px 8px",
						borderRadius: 5,
						pointerEvents: "none",
						whiteSpace: "nowrap",
						overflow: "hidden",
						textOverflow: "ellipsis",
						zIndex: 20,
					}}
				>
					{skippedSources.length} clip
					{skippedSources.length === 1 ? "" : "s"} not shown
				</div>
			)}
			{(state === "waiting" || state === "failed") && (
				<div
					data-native-preview-stale=""
					aria-hidden="true"
					style={{
						position: "absolute",
						inset: 0,
						background: "rgba(8,10,12,0.42)",
						pointerEvents: "none",
						zIndex: 15,
					}}
				/>
			)}
			{state !== "live" && (
				<div
					style={{
						position: "absolute",
						inset: 0,
						display: "flex",
						alignItems: "flex-end",
						justifyContent: "center",
						gap: 8,
						paddingBottom: 12,
						pointerEvents: "none",
						zIndex: 20,
					}}
				>
					<span
						data-native-preview-reason={blockingReason ?? stream.detail ?? undefined}
						style={{
							fontSize: 12,
							fontFamily: "sans-serif",
							color: "rgba(255,255,255,0.65)",
							background: "rgba(0,0,0,0.55)",
							padding: "4px 10px",
							borderRadius: 6,
						}}
					>
						{blockingReason ?? bannerFor(state)}
					</span>
				</div>
			)}
		</div>
	);
};

export default NativePreviewSurface;
