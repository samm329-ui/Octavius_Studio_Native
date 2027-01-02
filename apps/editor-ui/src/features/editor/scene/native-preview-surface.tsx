"use client";

/** Program monitor host for the native swapchain and editor status chrome. */

import React, {
	useEffect,
	useRef,
	useSyncExternalStore,
} from "react";
import { nativeReadbackClient } from "../bridge/native-readback-client";
import {
	classifyPreviewRaster,
	recordExecution,
} from "../player/native-execution-proof";
import {
	getNativePreviewDeliveryStats,
	getNativePreviewImage,
	getSharedPreviewActive,
	getSharedPreviewEvidence,
	getSharedPreviewRate,
	getSharedPreviewStats,
	subscribeNativePreview,
	subscribeNativePreviewChange,
	subscribeSharedPreviewChange,
} from "../player/native-preview";
import { resizeNativePreview } from "../player/native-preview-driver";
import { refreshNativePreviewNow } from "../player/native-preview-scrub";
import {
	applyPreviewQualityCap,
	getPlaybackResolution,
	getPreviewQuality,
	subscribePlaybackResolution,
	subscribePreviewQuality,
} from "../player/preview-quality";
import type { DisplayMode } from "../player/preview-geometry";
import {
	useNativeSurfaceActive,
	useNativeSurfaceGeometry,
	useNativeSurfaceStatus,
} from "../player/native-preview-surface-host";
import { diagnostics } from "../render/diagnostics";
import { useFullscreen } from "../layout/editor-context";
import { useNativePreviewCovered } from "../player/native-preview-ownership";
import { InteractivePreviewFrame } from "./interactive-preview-frame";

/**
 * Marks the program monitor surface in the DOM. Descriptive `data-*`
 * convention, matching the raster layer (`data-native-preview-overlay`).
 */
export const NATIVE_PREVIEW_SURFACE_ATTR =
	"data-native-preview-surface" as const;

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
	/** The stage clips the zoomed canvas to this editor-owned rectangle. */
	clipRef?: React.RefObject<HTMLElement | null>;
	/** Project canvas width in CSS px (layout size, before zoom). */
	canvasWidth: number;
	/** Project canvas height in CSS px (layout size, before zoom). */
	canvasHeight: number;
	/** Stage zoom the container is scaled by. */
	zoom: number;
	/** Active display mode; the canvas applies the letterbox math. */
	displayMode: DisplayMode;
	/**
	 * Whether the native child may own the pixels. Editor overlays and guides
	 * need the WebView above the footage; passing false hides the child while
	 * leaving its presenter/HWND alive for a fast resume.
	 */
	presenting?: boolean;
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
	clipRef,
	canvasWidth,
	canvasHeight,
	zoom,
	displayMode,
	presenting = true,
	pixelAspectNum,
	pixelAspectDen,
}) => {
	const { fullscreenPanel } = useFullscreen();
	const coveredByFloatingPanel = useNativePreviewCovered();
	// The expanded Timeline and other floating panels cover the editor in a
	// WebView layer. A Win32 child would otherwise remain above that layer.
	const nativePresenting = presenting && !coveredByFloatingPanel &&
		(fullscreenPanel === null || fullscreenPanel === "scene");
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
	usePreviewExecutionProof();
	// Rust owns activation. When a swapchain is live the pixel surface is a
	// native child window; otherwise the unchanged WebGPU canvas is mounted.
	const nativeStatus = useNativeSurfaceStatus();
	const nativeActive = useNativeSurfaceActive();
	const nativeHostRef = useRef<HTMLDivElement>(null);
	useNativeSurfaceGeometry(nativeHostRef, nativeStatus.optedIn, nativePresenting, refreshNativePreviewNow, clipRef, zoom);

	// Request a fresh native still when the surface becomes available again.
	useEffect(() => {
		if (!nativePresenting || !nativeStatus.optedIn) return;
		const frame = window.requestAnimationFrame(() => refreshNativePreviewNow());
		return () => window.cancelAnimationFrame(frame);
	}, [nativePresenting, nativeStatus.optedIn, nativeStatus.detail]);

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
			{!presenting && !coveredByFloatingPanel && (fullscreenPanel === null || fullscreenPanel === "scene") && nativeStatus.optedIn && (
				<InteractivePreviewFrame width={canvasWidth * zoom} height={canvasHeight * zoom} />
			)}
			{nativePresenting && !nativeActive && (
				<div role="status" style={{ position: "absolute", inset: 0, display: "grid", placeItems: "center", color: "#aaa", fontSize: 12, pointerEvents: "none" }}>
					{nativeStatus.optedIn && !nativeStatus.detail ? "Starting native preview…" : "Native preview unavailable"}
				</div>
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

		</div>
	);
};

export default NativePreviewSurface;
