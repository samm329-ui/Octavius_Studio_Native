/**
 * timeline-tracks-layer.tsx
 *
 * Renders the track background lanes, group separators, virtual new-track preview lane,
 * and the collection of clips on the timeline canvas.
 */

import { getDragData } from "@/components/shared/drag-data";
import React from "react";
import { type Clip, getTrackGroup } from "../engine/engine-core";
import { LABEL_COLORS } from "./clip-context-menu";
import TimelineClip from "./items/timeline-clip";
import {
	PREVIEW_TRACK_ID,
	computeNewAudioTrackIdentity,
	computeNewVideoTrackIdentity,
	getBottomAudioLaneBottomY,
	getTopVideoLaneTopY,
} from "./new-track-drop-resolver";
import {
	TRACK_GROUP_HOVER_COLOR,
	getFileTypeFromDrag,
	getTrackGroups,
	isTrackValidForFileType,
} from "./timeline-drop-helpers";
import { NewTrackPreviewLane, InLaneDropGhost } from "./track-preview-lane";
import type { TrackPreviewNonPayload } from "./track-preview-manager";

/** Soft tint for every lane that can accept the dragged file type, shown
 *  only during an in-flight drag. */
const VALID_LANE_TINT: Record<string, string> = {
	video: "rgba(77, 82, 217, 0.12)",
	audio: "rgba(84, 227, 168, 0.12)",
	text: "rgba(124, 92, 255, 0.12)",
	subtitle: "rgba(163, 163, 163, 0.12)",
};

export const getTypeColor = (type: string) => {
	switch (type) {
		case "video":
			// Muted purple — the app's accent hue, desaturated for a pro NLE look.
			return "bg-[#8B6FE8]/25 border-[#8B78D6]/40 text-[#B7A9E8]";
		case "audio":
			return "bg-[#5B7290]/25 border-[#7A8CA3]/45 text-[#A9BCCF]";
		case "image":
			return "bg-[#6C6198]/20 border-[#8B78D6]/35 text-[#B7A9E8]";
		case "text":
			return "bg-[#B45309]/25 border-[#D97706]/40 text-[#E7C58A]";
		default:
			return "bg-[#777E89]/20 border-[#8E8E9A]/35 text-[#C9C9D1]";
	}
};

interface TimelineTracksLayerProps {
	displayTracks: any[];
	tracks: any[];
	segmentHeights: Record<string, number>;
	getTrackHeight: (group: string) => number;
	hoveredTrackId: string | null;
	dropError: string | null;
	previewState: TrackPreviewNonPayload;
	clips: Clip[];
	trackInfoById: Map<
		string,
		{ group: string; height: number; locked: boolean }
	>;
	trackPositions: Map<string, number>;
	pixelsPerMs: number;
	selectedIdSet: Set<string>;
	isDraggingClip: boolean;
	dragClipId: string | null;
	snapBoundaryClipId: string | null;
	activeTool: string;
	/** Audio Workspace: view mode per audio clip (waveform/spectrogram/combined). */
	audioViewMode?: "waveform" | "spectrogram" | "combined" | null;
	/** Audio Workspace: effective editing tool (drives cursor + trim handles). */
	audioTool?: "select" | "split" | "move" | "envelope" | null;
	/** Audio Workspace: double-click selects the entire visible range. */
	handleClipDoubleClickFor?: (e: React.MouseEvent, clipId: string) => void;
	handleClipClickFor: (e: React.MouseEvent, clipId: string) => void;
	handleClipMouseDownFor: (e: React.MouseEvent, clipId: string) => void;
	handleClipMouseMoveFor: (e: React.MouseEvent, clipId: string) => void;
	handleClipMouseLeaveStable: () => void;
	handleTrimStartFor: (
		clipId: string,
		edge: "left" | "right",
		e: React.MouseEvent,
	) => void;
	scrollContainerRef?: React.RefObject<HTMLDivElement | null>;
}

const CLIP_VIRTUALIZE_THRESHOLD = 40;
const CLIP_OVERSCAN_PX = 400;

export const TimelineTracksLayer: React.FC<TimelineTracksLayerProps> = ({
	displayTracks,
	tracks,
	segmentHeights,
	getTrackHeight,
	hoveredTrackId,
	dropError,
	previewState,
	clips,
	trackInfoById,
	trackPositions,
	pixelsPerMs,
	selectedIdSet,
	isDraggingClip,
	dragClipId,
	snapBoundaryClipId,
	activeTool,
	audioViewMode,
	audioTool,
	handleClipDoubleClickFor,
	handleClipClickFor,
	handleClipMouseDownFor,
	handleClipMouseMoveFor,
	handleClipMouseLeaveStable,
	handleTrimStartFor,
	scrollContainerRef,
}) => {
	// Horizontal viewport virtualization for large timelines: only mount
	// clips intersecting `[scrollLeft - overscan, scrollLeft + width + overscan]`
	// (plus selected/dragged clips). Small timelines (<40 clips) bypass filtering.
	const [viewportPx, setViewportPx] = React.useState<{ left: number; width: number } | null>(null);
	React.useEffect(() => {
		const el = scrollContainerRef?.current;
		if (!el) return;
		let rafId: number | null = null;
		const measure = () => {
			rafId = null;
			const left = el.scrollLeft;
			const width = el.clientWidth || 1600;
			setViewportPx((prev) =>
				prev && Math.abs(prev.left - left) < 80 && Math.abs(prev.width - width) < 40
					? prev
					: { left, width },
			);
		};
		const schedule = () => {
			if (rafId === null) rafId = requestAnimationFrame(measure);
		};
		measure();
		el.addEventListener("scroll", schedule, { passive: true });
		const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(schedule) : null;
		ro?.observe(el);
		return () => {
			if (rafId !== null) cancelAnimationFrame(rafId);
			el.removeEventListener("scroll", schedule);
			ro?.disconnect();
		};
	}, [scrollContainerRef]);

	const visibleClips = React.useMemo(() => {
		if (!viewportPx || clips.length <= CLIP_VIRTUALIZE_THRESHOLD || pixelsPerMs <= 0) {
			return clips;
		}
		const minPx = viewportPx.left - CLIP_OVERSCAN_PX;
		const maxPx = viewportPx.left + viewportPx.width + CLIP_OVERSCAN_PX;
		return clips.filter((clip) => {
			if (clip.id === dragClipId || selectedIdSet.has(clip.id)) return true;
			const left = clip.display.from * pixelsPerMs;
			const right = clip.display.to * pixelsPerMs;
			return right >= minPx && left <= maxPx;
		});
	}, [clips, viewportPx, pixelsPerMs, dragClipId, selectedIdSet]);
	// Memoized derivations — not recomputed on every store notification.
	const trackGroups = React.useMemo(
		() => getTrackGroups(displayTracks),
		[displayTracks],
	);
	const typeColorByClipId = React.useMemo(
		() => new Map(clips.map((c) => [c.id, getTypeColor(c.type)])),
		[clips],
	);
	// Drag-in-flight context — lane highlights and drop ghosts exist only
	// while an actual drag is happening (internal clip drag or panel media
	// drag). When the drop lands (or the drag is cancelled), everything resets.
	// For internal drags the "hovered" lane is the dragged clip's live lane;
	// for external drags it is the reported hovered lane.
	const draggedClip = React.useMemo(
		() =>
			isDraggingClip && dragClipId
				? clips.find((c) => c.id === dragClipId) ?? null
				: null,
		[isDraggingClip, dragClipId, clips],
	);
	const dragInFlight = isDraggingClip || hoveredTrackId != null;
	const dragType = dragInFlight
		? draggedClip?.type ?? getFileTypeFromDrag(getDragData())
		: null;
	const effectiveHoveredId = draggedClip?.trackId ?? hoveredTrackId;
	// PRA-05 D1/D2 (§3): the new-track strip is an absolute overlay at the
	// stack edge — never an in-flow lane. Showing/hiding it cannot move
	// any existing lane, and pointer-events-none means it can never
	// intercept a drop aimed at a real track. Placement mirrors the
	// resolver geometry exactly: video strip bottom-aligned to the top
	// video lane's top edge (clamped into the scrollport when the topmost
	// band lies in the ruler row), audio strip from the bottom audio
	// lane's bottom edge downward.
	const previewKind: "video" | "audio" | null =
		previewState.active || previewState.collapsing
			? previewState.trackGroup
			: previewState.affordance ?? null;
	const realTracksForPreview = tracks.filter((t) => t.id !== PREVIEW_TRACK_ID);
	let previewOverlay: { top: number; height: number; label: string; isAudio: boolean } | null = null;
	if (previewKind === "video") {
		const topY = getTopVideoLaneTopY(realTracksForPreview, segmentHeights);
		if (topY != null) {
			const h = getTrackHeight("video");
			previewOverlay = {
				top: Math.max(topY - h, 0),
				height: h,
				label: previewState.identity?.name ?? computeNewVideoTrackIdentity(realTracksForPreview).name,
				isAudio: false,
			};
		}
	} else if (previewKind === "audio") {
		const bottomY = getBottomAudioLaneBottomY(realTracksForPreview, segmentHeights);
		if (bottomY != null) {
			const h = getTrackHeight("audio");
			previewOverlay = {
				top: bottomY,
				height: h,
				label: previewState.identity?.name ?? computeNewAudioTrackIdentity(realTracksForPreview).name,
				isAudio: true,
			};
		}
	}
	let cumulativeHeight = 0;
	return (
		<>
			{/* Track lanes with group separators */}
			{trackGroups.map(({ group, tracks: groupTracks }, groupIndex) => {
				const trackHeight = getTrackHeight(group);
				return (
					<div key={group}>
						{groupIndex > 0 && (
							<div
								className="border-b border-border"
								style={{ height: 4 }}
							/>
						)}
						{groupTracks.map((track) => {
							// PRA-05: preview entries never render in-flow (displayTracks
							// are real-only; this is defensive) — the strip is the
							// absolute overlay rendered below, so lane geometry and
							// cumulative positions are identical with/without it.
							if (track.id === PREVIEW_TRACK_ID) return null;
							const trackTop = cumulativeHeight;
							cumulativeHeight += trackHeight;

							const isThisTrackHovered = effectiveHoveredId === track.id;
							const trackGroup = getTrackGroup(track);
							const fileType = dragType ?? getFileTypeFromDrag(getDragData());
							const isValidDrop =
								isTrackValidForFileType(trackGroup, fileType) && !dropError;

							let trackHoverStyle: React.CSSProperties = {};
							let trackHoverClass = "";
							if (dragInFlight && dragType) {
								// Dragging — valid lanes get a soft tint, the hovered lane
								// a strong tint + inset ring, an invalid hovered lane red.
								if (isThisTrackHovered) {
									if (!isValidDrop) {
										trackHoverClass = "bg-red-500/15";
									} else {
										const hoverColor = TRACK_GROUP_HOVER_COLOR[trackGroup];
										if (hoverColor)
											trackHoverStyle = { backgroundColor: hoverColor };
										else trackHoverClass = "bg-primary/20";
										trackHoverClass += " ring-1 ring-inset ring-white/20";
									}
								} else if (isValidDrop) {
									trackHoverStyle = {
										backgroundColor: VALID_LANE_TINT[trackGroup] ?? "rgba(77,82,217,0.12)",
									};
								}
							} else if (isThisTrackHovered) {
								if (dropError || !isValidDrop) {
									trackHoverClass = "bg-red-500/15";
								} else {
									const hoverColor = TRACK_GROUP_HOVER_COLOR[trackGroup];
									if (hoverColor)
										trackHoverStyle = { backgroundColor: hoverColor };
									else trackHoverClass = "bg-primary/20";
								}
							}

							return (
								<div
									key={`lane-${track.id}`}
									className={`border-b border-border/35 transition-colors ${trackHoverClass}`}
									style={{
										height: trackHeight,
										overflow: "hidden",
										...trackHoverStyle,
									}}
									data-track-id={track.id}
									data-track-top={trackTop}
									data-track-group={trackGroup}
								/>
							);
						})}
					</div>
				);
			})}

			{/* Show message if no tracks */}
			{tracks.length === 0 && (
				<div className="absolute inset-0 flex items-center justify-center text-muted-foreground text-sm">
					No tracks yet. Add media to create tracks.
				</div>
			)}

			{/* PRA-05 (§3): new-track preview strip as an absolute overlay at
			    the stack edge. Outside normal layout flow — lane positions are
			    identical whether it is shown or hidden — and pointer-events-none
			    so it can never intercept a drop aimed at an existing track. */}
			{previewOverlay && (
				<div
					className="absolute left-0 right-0 z-[3] pointer-events-none"
					style={{ top: previewOverlay.top, height: previewOverlay.height }}
					data-preview-overlay={previewKind ?? undefined}
				>
					<NewTrackPreviewLane
						label={previewOverlay.label}
						trackHeight={previewOverlay.height}
						isAudio={previewOverlay.isAudio}
					/>
				</div>
			)}

			{/* In-lane drop shadow — clip-length chip at the drop position in the
			    hovered real lane. Self-subscribed (only the chip repaints at
			    pointer rate); hidden during internal drags and once the drop lands. */}
			<InLaneDropGhost
				hoveredTrackId={hoveredTrackId}
				isInternalDrag={isDraggingClip}
				trackPositions={trackPositions}
				trackInfoById={trackInfoById}
			/>

			{/* Render clips (viewport-virtualized above threshold) */}
			{visibleClips.map((clip) => {
				const trackInfo = trackInfoById.get(clip.trackId);
				// audioOnly hides non-audio lanes — their clips must not render either.
				if (!trackInfo) return null;
				const clipHeight = trackInfo?.height ?? getTrackHeight("video");
				const displayY = trackPositions.get(clip.trackId) ?? 0;
				const left = Math.round(clip.display.from * pixelsPerMs * 100) / 100;
				const width =
					Math.round(
						(clip.display.to - clip.display.from) * pixelsPerMs * 100,
					) / 100;

				const isClipEnabled = clip.details?.enabled !== false;
				const clipLabelColor = clip.label
					? LABEL_COLORS[clip.label]
					: undefined;
				const isAudio = clip.type === "audio";
				// Keep source-time mapping tied to the actual clip width. Tile
				// requests are already quantized independently of geometry.
				const waveformWidth = isAudio ? Math.max(0, width) : 0;
				// Request only the viewport and its overscan. Snap to a pixel
				// grid so scrolling does not restart analysis for every pixel.
				const waveformStart = viewportPx
					? Math.max(0, Math.floor((viewportPx.left - CLIP_OVERSCAN_PX - left) / 128) * 128)
					: 0;
				const waveformEnd = viewportPx
					? Math.min(waveformWidth, Math.ceil((viewportPx.left + viewportPx.width + CLIP_OVERSCAN_PX - left) / 128) * 128)
					: scrollContainerRef ? 0 : waveformWidth;

				return (
					<TimelineClip
						key={`clip-${clip.id}`}
						clipId={clip.id}
						left={left}
						width={width}
						top={displayY}
						height={clipHeight - 1}
						typeColorClass={typeColorByClipId.get(clip.id) ?? "bg-gray-600/30 border-gray-500/50 text-gray-200"}
						labelColor={clipLabelColor}
						isAudio={isAudio}
						isSelected={selectedIdSet.has(clip.id)}
						isDragging={isDraggingClip && dragClipId === clip.id}
						isSnapBoundary={snapBoundaryClipId === clip.id}
						showTrimHandles={
							width >= 8 &&
							(audioTool ? audioTool === "move" : activeTool === "select" || activeTool === "rippleEdit")
						}
						cursorClass={
							isDraggingClip && dragClipId === clip.id
								? "cursor-grabbing"
								: audioTool
									? audioTool === "move"
										? "cursor-grab"
										: "cursor-crosshair"
									: activeTool === "select" || activeTool === "rippleEdit"
										? "cursor-grab"
										: "cursor-pointer"
						}
						label={clip.name || clip.type}
						enabled={isClipEnabled}
						waveformWidth={waveformWidth}
						waveformStart={Math.min(waveformWidth, waveformStart)}
						waveformEnd={Math.max(0, waveformEnd)}
						audioViewMode={audioViewMode}
						onDoubleClick={handleClipDoubleClickFor}
						onClick={handleClipClickFor}
						onMouseDown={handleClipMouseDownFor}
						onMouseMove={handleClipMouseMoveFor}
						onMouseLeave={handleClipMouseLeaveStable}
						onTrimStart={handleTrimStartFor}
					/>
				);
			})}
		</>
	);
};