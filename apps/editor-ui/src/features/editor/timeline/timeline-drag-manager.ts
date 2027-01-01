/**
 * timeline-drag-manager.ts
 *
 * Helpers for lane resolution during clip drags, linked clip movement,
 * and routing special drop types (transitions and effects).
 */

import React from "react";
import {
  engineStore,
  getTrackGroup,
  validateClipMoveToTrack,
  type Clip,
} from "../engine/engine-core";

import { msToPx } from "../engine/time-scale";
import {
  PREVIEW_TRACK_ID,
  computeNewVideoTrackIdentity,
  computeNewAudioTrackIdentity,
  deriveFileTypeGroup,
  resolveDropDestination,
  type DropDestination,
} from "./new-track-drop-resolver";
import { trackPreviewManager } from "./track-preview-manager";
import {
  getFileTypeFromDrag,
  handleTransitionDrop,
  handleEffectDrop,
  detectTrackFromMousePosition,
} from "./timeline-drop-helpers";
import { clearDragData } from "@/components/shared/drag-data";

export function resolveDragTargetLane(
  pointer: { x: number; y: number },
  clip: Clip,
  tracks: any[],
  segmentHeights: Record<string, number>,
  timelineRef: React.RefObject<HTMLDivElement | null>,
  previewState: any,
  pixelsPerMs: number,
  newStart: number,
  displayTracks?: any[],
): { moveLane: string | undefined; isPreview: boolean; destination: DropDestination } {
  // Walk the (already laid out) display track geometry arithmetically.
  // displayTracks are REAL tracks only (PRA-05): the preview strip is an
  // overlay and never participates in destination geometry.
  const timelineElement = timelineRef.current;
  const hit = timelineElement
    ? detectTrackFromMousePosition(pointer.y, timelineElement, displayTracks ?? tracks, segmentHeights)
    : null;
  const detectedTrackId: string | null = hit?.trackId ?? null;

  const clipGroup = deriveFileTypeGroup(clip.type);
  // PRA-05 D2: internal drags resolve through the SAME authoritative
  // destination contract as media drops (real lane hit wins; only the
  // strictly external band beyond a stack edge requests a new track).
  const rect = timelineElement?.getBoundingClientRect();
  const relativeY = rect ? pointer.y - rect.top + (timelineElement?.scrollTop ?? 0) : null;
  const destination = resolveDropDestination({
    fileGroup: clipGroup,
    hitTrackId: detectedTrackId,
    relativeY,
    tracks,
    segmentHeights,
  });
  const isOverVirtualLane = destination.kind === "new-track";

  // Track creation arms ONLY while the pointer is over the new-track
  // affordance lane itself. Real lanes, clips on them and arbitrary
  // whitespace never arm it — dropping there moves the clip; it never
  // creates a track.
  if (isOverVirtualLane && clipGroup === "video") {
    if (!previewState.active) {
      trackPreviewManager.show(computeNewVideoTrackIdentity(tracks), "internal", "video");
    }
  } else if (isOverVirtualLane && clipGroup === "audio") {
    if (!previewState.active) {
      trackPreviewManager.show(computeNewAudioTrackIdentity(tracks), "internal", "audio");
    }
  } else if (previewState.active && !isOverVirtualLane) {
    trackPreviewManager.collapse();
  }

  const previewActiveNow = isOverVirtualLane || previewState.active;
  if (previewActiveNow) {
    trackPreviewManager.updatePayload({
      name: clip.name || clip.type,
      type: clip.type,
      durationMs: clip.display.to - clip.display.from,
      timeMs: newStart,
      widthPx: (clip.display.to - clip.display.from) * pixelsPerMs,
      x: msToPx(newStart, pixelsPerMs),
    });
  }

  let moveLane: string | undefined;
  if (
    !previewActiveNow &&
    detectedTrackId &&
    detectedTrackId !== clip.trackId &&
    detectedTrackId !== PREVIEW_TRACK_ID
  ) {
    const targetTrack = engineStore.getState().tracks[detectedTrackId];
    if (targetTrack && validateClipMoveToTrack(clip.type, getTrackGroup(targetTrack))) {
      moveLane = detectedTrackId;
    }
  }

  return { moveLane, isPreview: previewActiveNow, destination };
}

export function handleSpecialDrop(
  e: React.DragEvent,
  dragData: Record<string, any>,
  pixelsPerMs: number,
  hoveredTrackId: string | null,
  dispatch: (cmd: any) => void,
  setDropError: (err: string | null) => void,
): boolean {
  const fileType = getFileTypeFromDrag(dragData);
  if (fileType === "transition") {
    handleTransitionDrop({
      e,
      dragData,
      pixelsPerMs,
      allClips: Object.values(engineStore.getState().clips) as Clip[],
      dispatch,
      setDragOverTime: () => {},
      clearDragData,
    });
    return true;
  }
  if (fileType === "audio-effect" || fileType === "video-effect") {
    handleEffectDrop({
      e,
      dragData,
      fileType,
      pixelsPerMs,
      hoveredTrackId,
      stateClips: engineStore.getState().clips,
      selectionIds: (engineStore.getState().ui?.selection as string[]) ?? [],
      dispatch,
      setDropError,
      setDragOverTime: () => {},
      clearDragData,
    });
    return true;
  }
  return false;
}
