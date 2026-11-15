/**
 * timeline-drop-helpers.ts
 *
 * Helper constants, type validators, and drop handlers for external media,
 * transitions, and effects onto the timeline.
 */

import React from "react";
import { getTrackGroup, newEffectId, type Clip } from "../engine/engine-core";
import { isVisualTransitionTarget } from "../engine/engine-core";
import { pxToMs } from "../engine/time-scale";
import { toast } from "sonner";
import { timelineScrollSync } from "./scroll-sync";
import { applyTransition } from "../engine/commands";
import { isTransitionDisabled } from "../data/video-transitions";
import { getEffectDef } from "../data/video-effects";
import { getAudioEffectDef, defaultAudioParams } from "../data/audio-effects";
import { pickApplyTargetClip } from "../utils/effect-apply-target";
import { resolveMediaInsertionRange } from "@/store/upload-store";
import { PREVIEW_TRACK_ID } from "./new-track-drop-resolver";

export const TRACK_HEIGHT = 36;
export const TRACK_LABEL_WIDTH = 140;
export const GROUP_SEPARATOR_HEIGHT = 4;

export const FILE_TYPE_TO_TRACK_GROUP: Record<string, string> = {
  video: "video",
  image: "video",
  audio: "audio",
  text: "text",
  caption: "subtitle",
  adjustment: "video",
  colormatte: "video",
  overlay: "video",
  shape: "video",
  transition: "video",
};

export function getTrackGroupForFileType(fileType: string): string {
  return FILE_TYPE_TO_TRACK_GROUP[fileType] || "video";
}

export const TRACK_GROUP_HOVER_COLOR: Record<string, string> = {
  video: "rgba(77, 82, 217, 0.25)",
  audio: "rgba(84, 227, 168, 0.25)",
  text: "rgba(124, 92, 255, 0.25)",
  subtitle: "rgba(163, 163, 163, 0.25)",
};

export function isTrackValidForFileType(trackGroup: string, fileType: string): boolean {
  const requiredGroup = getTrackGroupForFileType(fileType);
  return trackGroup === requiredGroup;
}

export function getFileTypeFromDrag(dragData: Record<string, any> | null): string {
  if (!dragData) return "video";
  if (dragData.mediaType) return dragData.mediaType;
  if (dragData.type === "track-item") return dragData.fileType || "video";
  return dragData.type || dragData.fileType || "video";
}

export function getDragTiming(dragData: Record<string, any>): {
  sourceDurationMs: number;
  sourceInMs: number;
  sourceOutMs: number;
  placedDurationMs: number;
} {
  const rawDurationMs = Number(dragData.durationMs);
  const rawDurationSeconds = Number(dragData.duration);
  const rawDisplayTo = Number(dragData.display?.to);
  const sourceDurationMs =
    Number.isFinite(rawDurationMs) && rawDurationMs > 0
      ? rawDurationMs
      : Number.isFinite(rawDurationSeconds) && rawDurationSeconds > 0
        ? rawDurationSeconds * 1000
        : Number.isFinite(rawDisplayTo) && rawDisplayTo > 0
          ? rawDisplayTo * 1000
          : 5000;
  const resolved = resolveMediaInsertionRange(sourceDurationMs, {
    sourceInMs: dragData.sourceInMs,
    sourceOutMs: dragData.sourceOutMs,
  });
  return {
    sourceDurationMs,
    sourceInMs: resolved.sourceInMs,
    sourceOutMs: resolved.sourceOutMs,
    placedDurationMs: resolved.durationMs,
  };
}

export function getTrackGroups(
  tracks: { id: string; type: string; group?: string; name?: string }[],
) {
  const groups: {
    group: string;
    tracks: { id: string; type: string; group?: string; name?: string }[];
  }[] = [];
  const groupMap = new Map<string, { id: string; type: string; group?: string }[]>();

  for (const track of tracks) {
    const group = getTrackGroup(track);
    if (!groupMap.has(group)) {
      groupMap.set(group, []);
    }
    groupMap.get(group)!.push(track);
  }

  for (const group of ["subtitle", "text", "video", "audio"]) {
    const groupTracks = groupMap.get(group);
    if (groupTracks && groupTracks.length > 0) {
      const trs = group === "audio" ? groupTracks : [...groupTracks].reverse();
      groups.push({ group, tracks: trs });
    }
  }

  return groups;
}

export function detectTrackFromMousePosition(
  clientY: number,
  timelineElement: HTMLElement,
  displayTracks: any[],
  segmentHeights: Record<string, number>,
): { trackId: string; trackGroup: string } | null {
  const scrollContainer = timelineElement.matches?.("[data-timeline]")
    ? timelineElement
    : timelineElement.querySelector("[data-timeline]");
  let trackAreaTop = 0;
  let scrollTop = 0;

  if (scrollContainer) {
    const rect = scrollContainer.getBoundingClientRect();
    trackAreaTop = rect.top;
    scrollTop = scrollContainer.scrollTop;
  } else {
    const rect = timelineElement.getBoundingClientRect();
    trackAreaTop = rect.top + 50;
  }

  const relativeY = clientY - trackAreaTop + scrollTop;
  let cumulativeY = 0;
  const trackGroupsList = getTrackGroups(displayTracks);

  for (let gi = 0; gi < trackGroupsList.length; gi++) {
    const { group, tracks: groupTracks } = trackGroupsList[gi];
    if (gi > 0) cumulativeY += GROUP_SEPARATOR_HEIGHT;
    const trackHeight = segmentHeights[group] ?? 36;

    for (const track of groupTracks) {
      if (relativeY >= cumulativeY && relativeY < cumulativeY + trackHeight) {
        return { trackId: track.id, trackGroup: group };
      }
      cumulativeY += trackHeight;
    }
  }

  return null;
}

export function resolveLiveTrackInfo(
  clientY: number,
  target: EventTarget | null,
  timelineElement: HTMLElement,
  tracksRecord: Record<string, any>,
  displayTracks: any[],
  segmentHeights: Record<string, number>,
): { trackId: string; trackGroup: string } | null {
  const lane = (target as HTMLElement | null)?.closest?.("[data-track-id]") as HTMLElement | null;
  const laneTrackId = lane?.dataset?.trackId ?? null;
  if (laneTrackId && laneTrackId !== PREVIEW_TRACK_ID) {
    const laneTrack = tracksRecord[laneTrackId];
    if (laneTrack) {
      return { trackId: laneTrackId, trackGroup: getTrackGroup(laneTrack) };
    }
  }
  return detectTrackFromMousePosition(clientY, timelineElement, displayTracks, segmentHeights);
}

export function resolveTimelineContent(
  timelineElement: HTMLElement,
  contentRef: React.RefObject<HTMLDivElement | null>,
): HTMLElement {
  return (
    contentRef.current ??
    (timelineElement.querySelector("[data-timeline-content]") as HTMLElement) ??
    timelineElement
  );
}

/** Handles dropping transitions onto clips/junctions */
export function handleTransitionDrop(params: {
  e: React.DragEvent;
  dragData: Record<string, any>;
  pixelsPerMs: number;
  allClips: Clip[];
  dispatch: (cmd: any) => void;
  setDragOverTime: (t: number | null) => void;
  clearDragData: () => void;
}) {
  const { e, dragData, pixelsPerMs, allClips, dispatch, setDragOverTime, clearDragData } = params;
  const videoClips = allClips
    .filter((c: Clip) => c.type !== "audio" && c.type !== "transition")
    .sort((a: Clip, b: Clip) => a.display.from - b.display.from);

  const rect = e.currentTarget.getBoundingClientRect();
  const x = e.clientX - rect.left + timelineScrollSync.get();
  const dropTimeMs = x > 0 ? pxToMs(x, pixelsPerMs) : 0;
  const kind = dragData.kind || dragData.id || "cross-dissolve";
  const transDurationMs = (dragData.duration || 1) * 1000;

  if (isTransitionDisabled(kind)) {
    setDragOverTime(null);
    clearDragData();
    return;
  }

  let outgoingClip: Clip | null = null;
  let incomingClip: Clip | null = null;
  let bestJunctionDist = Infinity;

  for (let i = 0; i < videoClips.length - 1; i++) {
    const current = videoClips[i] as Clip;
    const next = videoClips[i + 1] as Clip;
    const junction = current.display.to;
    const dist = Math.abs(dropTimeMs - junction);

    if (dist < bestJunctionDist && dist < 3000) {
      bestJunctionDist = dist;
      outgoingClip = current;
      incomingClip = next;
    }
  }

  if (outgoingClip && incomingClip) {
    // Never silently no-op: a video transition between non-visual clips is
    // declined by the reducer anyway — report it instead of pretending success.
    if (!isVisualTransitionTarget(outgoingClip) || !isVisualTransitionTarget(incomingClip)) {
      toast.error("Transitions apply to video or image clips only");
      setDragOverTime(null);
      clearDragData();
      return;
    }
    const command = applyTransition(outgoingClip.id, incomingClip.id, kind, transDurationMs);
    dispatch(command);
    setDragOverTime(null);
    clearDragData();
    return;
  }

  let edgeClip: Clip | null = null;
  let bestEdgeDist = Infinity;

  for (const clip of videoClips) {
    const distToStart = Math.abs(dropTimeMs - clip.display.from);
    const distToEnd = Math.abs(dropTimeMs - clip.display.to);

    if (distToStart < bestEdgeDist && distToStart < 3000) {
      bestEdgeDist = distToStart;
      edgeClip = clip;
    }
    if (distToEnd < bestEdgeDist && distToEnd < 3000) {
      bestEdgeDist = distToEnd;
      edgeClip = clip;
    }
  }

  if (edgeClip) {
    if (!isVisualTransitionTarget(edgeClip)) {
      toast.error("Transitions apply to video or image clips only");
      setDragOverTime(null);
      clearDragData();
      return;
    }
    const command = applyTransition(edgeClip.id, null, kind, transDurationMs);
    dispatch(command);
    setDragOverTime(null);
    clearDragData();
    return;
  }

  setDragOverTime(null);
  clearDragData();
}

/** Handles dropping audio/video effects onto clips */
export function handleEffectDrop(params: {
  e: React.DragEvent;
  dragData: Record<string, any>;
  fileType: string;
  pixelsPerMs: number;
  hoveredTrackId: string | null;
  stateClips: Record<string, Clip>;
  selectionIds: string[];
  dispatch: (cmd: any) => void;
  setDropError: (err: string | null) => void;
  setDragOverTime: (t: number | null) => void;
  clearDragData: () => void;
}) {
  const {
    e,
    dragData,
    fileType,
    pixelsPerMs,
    hoveredTrackId,
    stateClips,
    selectionIds,
    dispatch,
    setDropError,
    setDragOverTime,
    clearDragData,
  } = params;

  const rect = e.currentTarget.getBoundingClientRect();
  const x = e.clientX - rect.left + timelineScrollSync.get();
  const dropTimeMs = x > 0 ? pxToMs(x, pixelsPerMs) : 0;
  const kind = dragData.kind as string;
  const allClips = Object.values(stateClips) as Clip[];

  const clipAtTime = (trackId?: string | null) =>
    allClips.find(
      (c) =>
        c.type !== "transition" &&
        (trackId == null || c.trackId === trackId) &&
        dropTimeMs >= c.display.from &&
        dropTimeMs < c.display.to,
    ) ?? null;

  const target = clipAtTime(hoveredTrackId) ?? clipAtTime(null);

  if (!target) {
    setDropError("Drop the effect onto a clip");
    setDragOverTime(null);
    clearDragData();
    return;
  }

  let effectParams: Record<string, number | string | boolean> = {};
  let ok = false;
  if (fileType === "audio-effect") {
    const def = getAudioEffectDef(kind);
    if (def && def.status !== "stub" && def.status !== "analysis") {
      effectParams = defaultAudioParams(def);
      ok = true;
    }
  } else {
    const def = getEffectDef(kind);
    if (def) {
      def.controls.forEach((c: any) => (effectParams[c.key] = c.default));
      ok = true;
    }
  }

  if (!ok) {
    setDropError(`Cannot apply "${kind}" to this clip`);
    setDragOverTime(null);
    clearDragData();
    return;
  }

  const clipId =
    pickApplyTargetClip({
      selectionIds,
      allClips: stateClips,
      interactionClip: target,
      preferredType: fileType === "audio-effect" ? "audio" : "video",
    }) ?? target.id;

  dispatch({
    type: "APPLY_EFFECT",
    payload: {
      clipId,
      effect: {
        id: newEffectId(kind),
        kind,
        params: effectParams,
        enabled: true,
      },
    },
  });
  dispatch({ type: "SET_SELECTION", payload: { clipIds: [clipId] } });
  setDragOverTime(null);
  clearDragData();
}
