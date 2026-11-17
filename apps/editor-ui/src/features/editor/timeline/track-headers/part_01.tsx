"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import type { Track } from "../../engine/engine-core";
import { createTrack, getTrackGroup, engineStore } from "../../engine/engine-core";
export function assignLabels(tracks: Track[]) {
  const labels = new Map<string, { label: string; group: string }>();
  const groupOrder: { group: string; tracks: Track[] }[] = [];
  
  const groups = { subtitle: [] as Track[], video: [] as Track[], text: [] as Track[], audio: [] as Track[] };
  
  for (const track of tracks) {
    const group = getTrackGroup(track);
    if (groups[group]) {
      groups[group].push(track);
    }
  }
  
  for (const group of ["subtitle", "text", "video", "audio"] as const) {
    if (groups[group].length > 0) {
      // Visual tracks (video/text/subtitle) grow upward: reverse so V2 is above V1
      const tracks = group === "audio" ? groups[group] : [...groups[group]].reverse();
      groupOrder.push({ group, tracks });
    }
  }
  
  for (const { group, tracks: groupTracks } of groupOrder) {
    for (const track of groupTracks) {
      const format = (track as { format?: string }).format;
      const badge = format === "mono" ? " · Mono"
        : format === "adaptive" ? " · Adaptive"
        : format === "5.1" ? " · 5.1"
        : ""; // stereo renders like today
      labels.set(track.id, { label: `${track.name}${badge}`, group });
    }
  }
  
  return { labels, groupOrder };
}

export interface TrackHeadersProps {
  scrollLeft?: number;
  tracks: Track[];
  segmentHeights?: Record<string, number>;
  /** Fallback lane height when the group has no explicit height (audio mode passes 64). */
  defaultLaneHeight?: number;
  /** Cumulative delta from drag start (px, positive = taller). */
  onSegmentResize?: (group: string, deltaY: number) => void;
  /** Called once at drag start so the parent can reset its delta bookkeeping. */
  onSegmentResizeStart?: (group: string) => void;
  contentMinHeight?: number;
  previewTrackId?: string;
  previewCollapsing?: boolean;
  previewActive?: boolean;
}
