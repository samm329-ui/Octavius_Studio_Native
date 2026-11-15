"use client";

import { cn } from "@/lib/utils";
import { Film, Music } from "lucide-react";
import { useTrackPreview } from "./track-preview-manager";
import { PREVIEW_TRACK_ID } from "./new-track-drop-resolver";
import { isTrackValidForFileType } from "./timeline-drop-helpers";

function typeIcon(type?: string) {
  const t = (type ?? "video").toLowerCase();
  if (t.startsWith("audio") || t === "sound") return Music;
  return Film;
}

/**
 * Timeline tracks layer — renders the virtual "new track" drop affordance
 * at the correct position for the video and audio stacks. The affordance is
 * shown whenever an eligible video/audio drag is in flight; it becomes a
 * fully drop-target when hovered (the preview's `active` flag waves the
 * drop through). Otherwise a drop on the real lane is required to move the
 * clip/media there.
 *
 * Self-subscribes to the preview manager — only this lane repaints at
 * pointer rate, not the whole timeline.
 */
export function NewTrackPreviewLane({
  label,
  trackHeight,
  isAudio,
}: {
  label: string;
  trackHeight: number;
  isAudio?: boolean;
}) {
  const { payload, active, collapsing } = useTrackPreview();
  const Icon = (payload?.type ?? "") === "audio" || isAudio === true ? Music : Film;
  const isAudioTrack = (payload?.type ?? "") === "audio" || isAudio === true;
  const armed = active === true;
  const laneTone = armed
    ? isAudioTrack
      ? "border-green-400 bg-green-500/20"
      : "border-primary bg-primary/20"
    : isAudioTrack
      ? "border-green-400/30 bg-green-500/[0.05]"
      : "border-primary/30 bg-primary/[0.05]";
  const chipTone = isAudioTrack ? "bg-green-500 text-white" : "bg-primary text-primary-foreground";
  const durText =
    payload && Number.isFinite(payload.durationMs)
      ? `${(payload.durationMs / 1000).toFixed(1)}s`
      : null;
  const x = payload ? Math.max(0, payload.x) : 0;

  return (
    <div
      className={cn(
        "border-2 border-dashed flex items-stretch overflow-hidden select-none relative",
        laneTone,
        collapsing ? "opacity-60" : "opacity-100",
      )}
      style={{
        height: trackHeight,
        transition: "height 140ms ease-out, opacity 140ms ease-out, background-color 140ms ease-out",
      }}
      data-preview-track
      data-preview-label={label}
      aria-label={`New track ${label}`}
    >
      {/* Drop-time hairline only while the target is armed (hovered); it vanishes
          once unarmed so the lane reads as an affordance, not a ghost drop line. */}
      {payload && armed && (
        <div
          aria-hidden
          className="absolute top-0 bottom-0 z-[1] w-[2px] bg-primary/90"
          style={{ left: x }}
        />
      )}
      <div className="flex-1 relative min-w-0">
        {armed ? (
          <>
            <div className="absolute left-2 top-1/2 -translate-y-1/2 flex items-center gap-1.5 pointer-events-none z-[2]">
              <span className={cn("inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[10px] font-semibold tracking-wide shadow-sm", chipTone)}>
                <Icon className="h-3 w-3" />
                {label}
              </span>
              <span className="text-[10px] font-medium text-primary/70">New track</span>
            </div>

            {/* Clip preview ghost inside the lane */}
            {payload && (
              <div
                className="absolute top-1 bottom-1 rounded-[3px] border border-primary/70 bg-primary/25 flex items-center px-2 min-w-0 overflow-hidden z-[1]"
                style={{
                  left: x + 3,
                  width: Math.max(24, Math.min(payload.widthPx, 900)),
                }}
              >
                <Icon className="h-3 w-3 text-primary shrink-0 mr-1.5" />
                <span className="text-[10px] font-medium truncate text-primary-foreground/95">
                  {payload.name}
                </span>
                {durText && (
                  <span className="ml-1.5 text-[9px] text-primary/80 shrink-0">{durText}</span>
                )}
              </div>
            )}
          </>
        ) : (
          <div className="absolute left-2 top-1/2 -translate-y-1/2 flex items-center gap-1.5 pointer-events-none">
            <Icon className="h-4 w-4 text-primary/50" />
            <span className="text-[11px] font-medium text-primary/60">
              + Drop here to create new {isAudioTrack ? "audio" : "video"} track
            </span>
          </div>
        )}
      </div>
    </div>
  );
}

export function NewTrackPreviewHeaderRow({
  label,
  trackHeight,
  collapsing,
  isAudio,
  active,
}: {
  label: string;
  trackHeight: number;
  collapsing: boolean;
  isAudio?: boolean;
  active?: boolean;
}) {
  const Icon = isAudio ? Music : Film;
  const toneUnarmed = isAudio ? "bg-green-500/[0.05] border-green-400/30" : "bg-primary/[0.05] border-primary/30";
  const toneArmed = isAudio ? "bg-green-500/15 border-green-400" : "bg-primary/15 border-primary";
  const tone = active ? toneArmed : toneUnarmed;
  const text = isAudio ? "text-green-300/80" : "text-primary/60";
  return (
    <div
      className={cn(
        "flex items-center justify-between px-2.5 border-y-2 border-dashed",
        tone,
        collapsing ? "opacity-60" : "opacity-100",
      )}
      style={{
        height: trackHeight,
        transition: "height 140ms ease-out, opacity 140ms ease-out",
      }}
      data-preview-track-header
    >
      <span className={cn("flex items-center gap-1.5 text-[11px] font-semibold", text)}>
        <Icon className="h-3.5 w-3.5" />
        {label}
      </span>
      <span className={cn("text-[9px] font-medium", text)}>New</span>
    </div>
  );
}

/**
 * In-lane drop shadow — clip-length translucent chip rendered inside the
 * hovered REAL lane while a media drag is in flight (affordance open and
 * payload live). Self-subscribes to the preview manager so only this tiny
 * chip repaints at pointer rate. Internal clip drags move the live clip
 * itself and are excluded upstream.
 */
export function InLaneDropGhost({
  hoveredTrackId,
  isInternalDrag,
  trackPositions,
  trackInfoById,
}: {
  hoveredTrackId: string | null;
  isInternalDrag: boolean;
  trackPositions: Map<string, number>;
  trackInfoById: Map<string, { group: string; height: number; locked: boolean }>;
}) {
  const { payload } = useTrackPreview();
  if (isInternalDrag) return null;
  if (!payload) return null;
  if (!hoveredTrackId || hoveredTrackId === PREVIEW_TRACK_ID) return null;
  const laneTop = trackPositions.get(hoveredTrackId);
  const laneInfo = trackInfoById.get(hoveredTrackId);
  if (laneTop === undefined || !laneInfo) return null;
  const type = String(payload.type ?? "video");
  if (!isTrackValidForFileType(laneInfo.group, type)) return null;
  const isAudioLane = laneInfo.group === "audio" || type === "audio";
  const GhostIcon = isAudioLane ? Music : Film;
  const durText = Number.isFinite(payload.durationMs)
    ? `${(payload.durationMs / 1000).toFixed(1)}s`
    : null;
  return (
    <div
      aria-hidden
      className={`absolute z-[1] pointer-events-none rounded-[4px] border flex items-center px-2 overflow-hidden min-w-0 ${
        isAudioLane
          ? "border-[#6FD3A4]/60 bg-green-500/20"
          : "border-[#A78BFA]/60 bg-[#8B6FE8]/25"
      }`}
      style={{
        left: Math.max(0, payload.x),
        top: laneTop + 2,
        width: Math.max(24, Math.min(payload.widthPx ?? 120, 4000)),
        height: Math.max(8, laneInfo.height - 3),
      }}
    >
      <GhostIcon className={`h-3 w-3 shrink-0 mr-1.5 ${isAudioLane ? "text-[#6FD3A4]" : "text-[#C4B2FF]"}`} />
      <span className="text-[10px] font-medium truncate text-white/85">
        {payload.name}
      </span>
      {durText && (
        <span className="ml-1.5 text-[9px] text-white/55 shrink-0">{durText}</span>
      )}
    </div>
  );
}
