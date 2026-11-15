"use client";

/**
 * automation-lane-editor.tsx — the keyframe editor pane of the Automation
 * dock: lane toolbar (point add, all-points interpolation, copy/paste) +
 * the shared KeyframeTimelineLane.
 */

import React from "react";
import { Copy, ClipboardPaste, Diamond } from "lucide-react";
import KeyframeTimelineLane from "../components/keyframe-timeline-lane";
import { useEngineDispatch, useEnginePlayhead } from "../../engine";
import { selectFps } from "../../engine/selectors";
import { useEngineSelector } from "../../engine";
import { setPlayhead } from "../../engine/commands";
import type { useKeyframeStore } from "../../store/use-keyframe-store";

export function AutomationLaneEditor({
  clipId,
  laneLabel,
  property,
  clipFrom,
  clipTo,
  playheadLocal,
  kfStore,
  onAddPoint,
  onSetInterpolation,
}: {
  clipId: string;
  laneLabel: string;
  property: string;
  clipFrom: number;
  clipTo: number;
  playheadLocal: number;
  kfStore: ReturnType<typeof useKeyframeStore>;
  onAddPoint: () => void;
  onSetInterpolation: (interpolation: "linear" | "bezier" | "hold") => void;
}) {
  const dispatch = useEngineDispatch();
  const playhead = useEnginePlayhead();
  const fpsSelector = useEngineSelector(selectFps);
  const fps = typeof fpsSelector === "number" && fpsSelector > 0 ? fpsSelector : 30;

  return (
    <div className="p-1.5">
      <div className="flex items-center justify-between px-1 pb-1 gap-2">
        <span className="text-[9px] font-semibold text-foreground/90 truncate">{laneLabel}</span>
        <div className="flex items-center gap-1 flex-none">
          <button
            onClick={onAddPoint}
            title="Add a keyframe at the playhead"
            className="h-5 px-1.5 rounded flex items-center gap-1 text-[8px] font-semibold text-[#A78BFA] border border-[#A78BFA]/30 hover:bg-[#A78BFA]/15"
          >
            <Diamond className="w-2.5 h-2.5" /> Point
          </button>
          <div
            className="flex items-center rounded border border-white/10 overflow-hidden"
            title="Interpolation for all points in this lane"
          >
            {(["linear", "bezier", "hold"] as const).map((interp) => (
              <button
                key={interp}
                onClick={() => onSetInterpolation(interp)}
                className="px-1.5 py-0.5 text-[8px] uppercase tracking-wider text-muted-foreground hover:text-foreground hover:bg-white/5"
              >
                {interp}
              </button>
            ))}
          </div>
          <button
            onClick={() => clipId && kfStore.copyKeyframes(clipId, property as never)}
            title="Copy keyframes"
            className="w-5 h-5 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
          >
            <Copy className="w-3 h-3" />
          </button>
          <button
            onClick={() =>
              clipId &&
              kfStore.pasteKeyframes(clipId, property as never, Math.max(0, playheadLocal))
            }
            title="Paste keyframes at the playhead"
            className="w-5 h-5 rounded flex items-center justify-center text-muted-foreground hover:text-foreground hover:bg-white/5"
          >
            <ClipboardPaste className="w-3 h-3" />
          </button>
        </div>
      </div>
      <KeyframeTimelineLane
        clipId={clipId}
        property={property as never}
        clipFromMs={clipFrom}
        clipToMs={clipTo}
        currentTimeMs={Math.max(clipFrom, Math.min(clipTo, playhead))}
        isSelected={true}
        onSelect={() => {}}
        onSeek={(ms) => dispatch(setPlayhead(ms))}
        height={96}
        fps={fps}
      />
      <p className="px-1 pt-1 text-[7.5px] text-muted-foreground/55 leading-snug">
        Double-click the lane to add a point · drag points to move · double-click a point to remove it ·
        the rack's rotary controls follow the evaluated lane during playback.
      </p>
    </div>
  );
}
