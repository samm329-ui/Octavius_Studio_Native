"use client";

/**
 * KeyframeTimelineLane
 * ────────────────────
 * A single property lane on the shared keyframe timeline.
 * Shows diamond markers for each keyframe, a playhead line,
 * and supports click-to-seek and drag-to-move keyframes.
 *
 * Used inside the Keyframe Panel's timeline section.
 */

import React, { useRef, useCallback, useState } from "react";
import { cn } from "@/lib/utils";
import {
  useKeyframeStore,
  beginKeyframeEdit,
  endKeyframeEdit,
  type PropertyId,
} from "../../store/use-keyframe-store";
import type { Keyframe } from "../../engine/keyframe-engine";

interface KeyframeTimelineLaneProps {
  clipId: string;
  property: PropertyId;
  clipFromMs: number;
  clipToMs: number;
  currentTimeMs: number;
  isSelected: boolean;
  onSelect: () => void;
  onSeek: (timeMs: number) => void;
  height?: number;
  /** Sequence fps for frame-grid snapping (default 30). */
  fps?: number;
  onSelectKeyframe?: (keyframeId: string, localTimeMs: number) => void;
}

const DIAMOND_SIZE = 7;

const KeyframeTimelineLane: React.FC<KeyframeTimelineLaneProps> = ({
  clipId,
  property,
  clipFromMs,
  clipToMs,
  currentTimeMs,
  isSelected,
  onSelect,
  onSeek,
  height = 24,
  fps = 30,
  /** Called when a specific diamond is clicked — unified selection model. */
  onSelectKeyframe,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const { getTrack, moveKeyframe, removeKeyframe, snapTime, addKeyframe, getValue } = useKeyframeStore();
  const track = getTrack(clipId, property);
  const clipDuration = clipToMs - clipFromMs;

  // Drag state
  const [dragging, setDragging] = useState<string | null>(null);
  const dragStartX = useRef(0);
  const dragStartTime = useRef(0);

  // ALL times in this component are CLIP-LOCAL ms (canonical keyframe
  // domain). Absolute time only appears when seeking (onSeek(absTime)).
  const timeToX = useCallback(
    (localTimeMs: number): number => {
      if (clipDuration === 0) return 0;
      return (localTimeMs / clipDuration) * 100;
    },
    [clipDuration]
  );

  const xToTime = useCallback(
    (clientX: number): number => {
      const container = containerRef.current;
      if (!container || clipDuration === 0) return 0;
      const rect = container.getBoundingClientRect();
      const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
      return ratio * clipDuration;
    },
    [clipDuration]
  );

  // Double-click empty lane → create a keyframe at that exact clip-local
  // time with the currently evaluated value (spec — lane creation §6).
  const handleLaneDoubleClick = useCallback(
    (e: React.MouseEvent) => {
      if ((e.target as HTMLElement).closest("[data-kf-diamond]")) return;
      const localTime = Math.max(0, Math.round(xToTime(e.clientX)));
      const snapped = snapTime(clipId, property, localTime, { fps });
      const value = getValue(clipId, property, snapped);
      addKeyframe(clipId, property, snapped, value);
    },
    [clipId, property, xToTime, snapTime, fps, getValue, addKeyframe]
  );

  const handleMouseDown = useCallback(
    (e: React.MouseEvent, kf: Keyframe) => {
      e.stopPropagation();
      onSelect();
      // Unified selection: clicking a diamond selects it AND moves the
      // playhead to its time so value editors target exactly this keyframe.
      onSelectKeyframe?.(kf.id, kf.time);
      setDragging(kf.id);
      dragStartX.current = e.clientX;
      dragStartTime.current = kf.time;

      // Undo hardening (spec §27): a whole drag = ONE history entry.
      beginKeyframeEdit();
      const handleMouseMove = (me: MouseEvent) => {
        // Snapping (spec §29): sibling keyframes (cross-property) first,
        // then the frame grid.
        const raw = xToTime(me.clientX);
        const snapped = snapTime(clipId, property, raw, { fps, excludeIds: [kf.id] });
        moveKeyframe(clipId, property, kf.id, Math.max(0, snapped));
      };

      const handleMouseUp = () => {
        endKeyframeEdit(`move keyframe (${property})`);
        setDragging(null);
        window.removeEventListener("mousemove", handleMouseMove);
        window.removeEventListener("mouseup", handleMouseUp);
      };

      window.addEventListener("mousemove", handleMouseMove);
      window.addEventListener("mouseup", handleMouseUp);
    },
    [clipId, property, moveKeyframe, xToTime, snapTime, fps, onSelect, onSelectKeyframe]
  );

  const handleLaneClick = useCallback(
    (e: React.MouseEvent) => {
      // Don't seek if we clicked on a keyframe diamond
      if ((e.target as HTMLElement).closest("[data-kf-diamond]")) return;
      onSelect();
      onSeek(clipFromMs + xToTime(e.clientX));
    },
    [onSelect, onSeek, xToTime, clipFromMs]
  );

  const sorted = track ? [...track.keyframes].sort((a, b) => a.time - b.time) : [];

  return (
    <div
      ref={containerRef}
      data-no-panel-toggle
      className={cn(
        "relative w-full cursor-pointer transition-colors",
        isSelected ? "bg-white/5" : "bg-transparent hover:bg-white/[0.02]"
      )}
      style={{ height }}
      onClick={handleLaneClick}
      onDoubleClick={handleLaneDoubleClick}
    >
      {/* Keyframe diamonds */}
      {sorted.map((kf) => {
        const xPct = timeToX(kf.time);
        const isBeingDragged = dragging === kf.id;
        return (
          <div
            key={kf.id}
            data-kf-diamond
            className={cn(
              "absolute top-1/2 -translate-y-1/2 -translate-x-1/2 cursor-grab active:cursor-grabbing transition-opacity",
              isBeingDragged && "z-10"
            )}
            style={{ left: `${xPct}%` }}
            onMouseDown={(e) => handleMouseDown(e, kf)}
            onDoubleClick={(e) => {
              e.stopPropagation();
              removeKeyframe(clipId, property, kf.id);
            }}
            title={`Keyframe at ${kf.time.toFixed(0)}ms = ${typeof kf.value === "number" ? kf.value.toFixed(1) : String(kf.value)}`}
          >
            <svg
              width={DIAMOND_SIZE}
              height={DIAMOND_SIZE}
              viewBox={`0 0 ${DIAMOND_SIZE} ${DIAMOND_SIZE}`}
              className="block"
            >
              <rect
                x={DIAMOND_SIZE / 2}
                y={0}
                width={DIAMOND_SIZE / 1.414}
                height={DIAMOND_SIZE / 1.414}
                fill={isSelected ? "#A78BFA" : "rgba(255,255,255,0.42)"}
                stroke={isSelected ? "#C4B2FF" : "rgba(255,255,255,0.18)"}
                strokeWidth={0.6}
                transform={`rotate(45, ${DIAMOND_SIZE / 2}, ${DIAMOND_SIZE / 2})`}
              />
            </svg>
          </div>
        );
      })}

      {/* Playhead line */}
      {(() => {
        const localTime = currentTimeMs - clipFromMs;
        if (localTime < 0 || localTime > clipDuration) return null;
        const xPct = (localTime / clipDuration) * 100;
        return (
          <div
            className="absolute top-0 bottom-0 w-px bg-white/60 pointer-events-none"
            style={{ left: `${xPct}%` }}
          />
        );
      })()}

      {/* Selection indicator — subtle purple edge */}
      {isSelected && (
        <div className="absolute left-0 top-0 bottom-0 w-px bg-[#A78BFA]/40" />
      )}
    </div>
  );
};

export default KeyframeTimelineLane;
