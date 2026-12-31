/**
 * scene/scene.tsx — ENGINE-FIRST
 *
 * Canvas size comes from engine. Clip presence check uses engine selector.
 *
 * Phase 3: the Program Monitor's only pixel surface is
 * `NativePreviewSurface` (Rust playback + renderer + playhead). No Remotion
 * player is mounted — the preview UI chrome (zoom, grid, guides, drawing
 * overlay, interactions, transport) is unchanged around the surface.
 */

import {
	forwardRef,
	useCallback,
	useImperativeHandle,
	useRef,
	useState,
} from "react";
import { useEngineSelector } from "../engine/engine-provider";
import { selectCanvasSize, selectClipCount, selectPixelAspect } from "../engine/selectors";
import useZoom from "../hooks/use-zoom";
import type { DisplayMode } from "../player/preview-geometry";
import {
	MonitorCompareProvider,
	type MonitorCompareSide,
} from "../player/monitor-compare";
import { HSLEyedropperOverlay } from "../player/components/hsl-eyedropper-overlay";
import { PreviewDrawingOverlay } from "../player/preview-drawing-overlay";
import { MaskOverlayHost } from "../player/mask-overlay-host";
import { NativeMaskInteraction } from "../player/native-mask-interaction";
import type { NativeOverlay } from "./guides/native-overlay-geometry";
import { ObjectSelectionOverlay } from "../player/object-selection-overlay";
import Board from "./board";
import SceneEmpty from "./empty";
import GuideLayer from "./guides/GuideLayer";
import { useNativePassiveOverlays } from "./guides/native-passive-overlays";
import type { PreviewGuideState } from "./guides/types";
import { SceneInteractions } from "./interactions";
import MonitorGrid, {
	nextGridMode,
	type MonitorGridMode,
} from "./monitor-grid";
import { useNativeSurfaceActive } from "../player/native-preview-surface-host";
import { useMaskDrawing } from "../panels/mask-drawing-context";
import { useOptionalHSLEyedropper } from "../panels/hsl-eyedropper-context";
import NativePreviewSurface from "./native-preview-surface";
import PreviewTransport from "./preview-transport";
import { SceneRef } from "./scene.types";

export interface SceneProps {
	/**
	 * The render input of this surface. "graded" (the default) renders the
	 * clip's grade as authored; "original" asks the render layer for the
	 * SAME source frame without the grade. A compare view mounts one
	 * surface per side — see `player/monitor-compare.tsx`.
	 */
	grade?: MonitorCompareSide;
	/**
	 * Whether to draw the monitor's chrome (the transport strip and the
	 * reference grid). A compare view mounts TWO surfaces, so the chrome
	 * would be drawn twice; the viewer there draws its own transport.
	 */
	chrome?: boolean;
}

const Scene = forwardRef<SceneRef, SceneProps>((props, ref) => {
	const videoAreaRef = useRef<HTMLDivElement>(null);
	const playerContainerRef = useRef<HTMLDivElement>(null);
	const grade = props.grade ?? "graded";
	const showChrome = props.chrome ?? true;

	// Monitor reference grid — cycled from the transport row
	// (none → thirds → center → grid)
	const [gridMode, setGridMode] = useState<MonitorGridMode>("none");
	const cycleGrid = useCallback(() => setGridMode((m) => nextGridMode(m)), []);

	// All project dimensions from engine
	const canvasSize = useEngineSelector(selectCanvasSize);
	const pixelAspect = useEngineSelector(selectPixelAspect);
	const engineClipCount = useEngineSelector(selectClipCount);
	const activeTool = useEngineSelector((s) => s.ui?.activeTool ?? "select");
	const guides = useEngineSelector((s) => (s.ui?.guides as PreviewGuideState | undefined) ?? null);
	const isPlaying = useEngineSelector((s) => !!s.ui?.isPlaying);
	const { isDrawingMode, isObjectSelectionMode, activeMaskTarget } = useMaskDrawing();
	const hasSelectedMasks = useEngineSelector((s) => {
		const id = s.ui?.selection?.[0];
		const masks = id ? s.clips?.[id]?.details?.masks as { masks?: unknown[] } | undefined : undefined;
		return !!masks?.masks?.length;
	});
	const [maskOverlay, setMaskOverlay] = useState<NativeOverlay | null>(null);
	const eyedropper = useOptionalHSLEyedropper();

	// Monitor-wide display mode — owned here, pushed to the native presenter
	// by the surface, and reflected by the Fit/Fill/Actual chips in the
	// transport strip.
	const [displayMode, setDisplayMode] = useState<DisplayMode>("fit");

	// Fit is measured against the VIDEO AREA only — the transport strip below
	// is a fixed-height control zone and must not overlap the fitted video.
	const { zoom, handlePinch, recalculateZoom } = useZoom(
		videoAreaRef as React.RefObject<HTMLDivElement>,
		canvasSize,
		displayMode,
		(next) => setDisplayMode(next),
		pixelAspect,
	);

	useImperativeHandle(ref, () => ({ recalculateZoom }));

	const hasClips = engineClipCount > 0;
	// Passive guides are drawn in the native presentation pass. Interactive
	// tools retain their existing ownership until Stage B is qualified.
	const customGuideVisible = !!(guides?.visible && guides.customOverlay.enabled);
	const maskInteraction = showChrome && grade === "graded" && !isObjectSelectionMode && !(eyedropper?.active ?? false) &&
		["select", "pen", "rectangle"].includes(activeTool) &&
		(isDrawingMode || activeTool === "pen" || activeTool === "rectangle" || !!activeMaskTarget || hasSelectedMasks);
	const editorOwnsMonitor =
		customGuideVisible ||
		(activeTool !== "select" && !maskInteraction) ||
		(isDrawingMode && !maskInteraction) ||
		isObjectSelectionMode ||
		(eyedropper?.active ?? false);
	useNativePassiveOverlays(canvasSize, showChrome ? gridMode : "none", guides, !editorOwnsMonitor, isPlaying, zoom, maskInteraction ? maskOverlay : null);
	const nativeSurfaceActive = useNativeSurfaceActive();

	return (
		<MonitorCompareProvider side={grade}>
			<div
				style={{
					width: "100%",
					height: "100%",
					position: "relative",
					flex: 1,
					overflow: "hidden",
					background: "transparent",
					display: "flex",
					flexDirection: "column",
				}}
			>
			{/* Video stage — controlled breathing room around the canvas (spec §4-5) */}
			<div
				ref={videoAreaRef}
				style={{
					position: "relative",
					flex: 1,
					minHeight: 0,
					overflow: "hidden",
					display: "flex",
					justifyContent: "center",
					alignItems: "center",
				}}
			>
				{/* Monitor reference grid — BEHIND the canvas (DOM order paints the
				    player container above it); belongs to the stage, not the
				    footage (spec §5). Cycled from the transport row. */}
				{showChrome && <MonitorGrid mode={gridMode} />}
				{!hasClips && <SceneEmpty />}
				<div
					style={{
						width: canvasSize.width,
						height: canvasSize.height,
						background: "#000000",
						transform: `scale(${zoom})`,
						transformOrigin: "center center",
						position: "relative",
						flexShrink: 0,
					}}
					ref={playerContainerRef}
					className="player-container bg-sidebar"
				>
					<div
						style={{
							position: "absolute",
							zIndex: 100,
							pointerEvents: "none",
							width: canvasSize.width,
							height: canvasSize.height,
							background: "transparent",
							boxShadow:
								"0 0 0 5000px #0C0D0F, 0 0 0 1px rgba(255,255,255,0.045)",
						}}
					/>
					<Board size={canvasSize}>
						<NativePreviewSurface
							clipRef={videoAreaRef}
							canvasWidth={canvasSize.width}
							canvasHeight={canvasSize.height}
							pixelAspectNum={pixelAspect.num}
							pixelAspectDen={pixelAspect.den}
							zoom={zoom}
							displayMode={displayMode}
							presenting={!editorOwnsMonitor}
						/>
						{nativeSurfaceActive && maskInteraction && !editorOwnsMonitor && (
							<NativeMaskInteraction width={canvasSize.width} height={canvasSize.height} onGeometry={setMaskOverlay}>
								{activeTool === "rectangle" ? <PreviewDrawingOverlay /> : <MaskOverlayHost />}
							</NativeMaskInteraction>
						)}
						{!nativeSurfaceActive && (
							<>
								{activeTool === "rectangle" && <PreviewDrawingOverlay
									containerRef={
										playerContainerRef as React.RefObject<HTMLDivElement>
									}
								/>}
								{/* Mask select / move / resize / bezier editing over the
								    footage — the same overlay the mask inspector drives,
								    tracking-aware at the current playhead. */}
								<MaskOverlayHost />
								{/* Interactive AI Object Selection canvas (SAM 2.1 positive/negative prompt overlay) */}
								<ObjectSelectionOverlay />
							</>
						)}
						<SceneInteractions
							containerRef={videoAreaRef as React.RefObject<HTMLDivElement>}
							playerContainerRef={
								playerContainerRef as React.RefObject<HTMLDivElement>
							}
							zoom={zoom}
							size={canvasSize}
						/>
					</Board>
					{/* Composition guide overlays — project-resolution SVG, zoom-inherited, UI-only */}
					{!nativeSurfaceActive && <GuideLayer />}
					{/* HSL Secondary eyedropper — click capture over the MONITOR.
					    The player container is exactly `canvasWidth × canvasHeight`
					    and carries the SAME zoom transform as the native surface
					    inside it, so the overlay's box IS the monitor's box: the
					    normalized click it samples maps 1:1 onto the frame the
					    user sees. */}
					{!nativeSurfaceActive && (
						<HSLEyedropperOverlay
							canvasWidth={canvasSize.width}
							canvasHeight={canvasSize.height}
						/>
					)}
				</div>
			</div>
			{/* Integrated monitor controls (spec §6-22) — compact strip, not a panel */}
			{showChrome && (
				<PreviewTransport
					gridMode={gridMode}
					onCycleGrid={cycleGrid}
					displayMode={displayMode}
					onDisplayModeChange={setDisplayMode}
				/>
			)}
			</div>
		</MonitorCompareProvider>
	);
});

Scene.displayName = "Scene";
export default Scene;
