/**
 * timeline-overlays-layer.tsx
 *
 * Renders visual overlays atop the timeline tracks:
 * - Razor cut-line & frame badge
 * - Mark In / Out range and boundary indicator lines
 * - External drop ghost placement preview
 * - Ripple delete preview region highlights
 */

import React from "react";
import type { RipplePlan } from "../engine/ripple-delete";

interface TimelineOverlaysLayerProps {
  markIn: number | null;
  markOut: number | null;
  pixelsPerMs: number;
  dragGhost: {
    visible: boolean;
    x: number;
    y: number;
    width: number;
    height: number;
  };
  razorHover: {
    visible: boolean;
    x: number;
    top: number;
    height: number;
    frame: number;
  } | null;
  ripplePreview: RipplePlan | null;
}

export const TimelineOverlaysLayer: React.FC<TimelineOverlaysLayerProps> = ({
  markIn,
  markOut,
  pixelsPerMs,
  dragGhost,
  razorHover,
  ripplePreview,
}) => {
  return (
    <>
      {/* Razor cut-line hairline & frame badge */}
      {razorHover && razorHover.visible && (
        <>
          <div
            className="absolute z-40 pointer-events-none"
            style={{
              left: `${razorHover.x}px`,
              top: `${razorHover.top}px`,
              width: 1,
              height: `${razorHover.height}px`,
              backgroundColor: "rgba(255,255,255,0.95)",
              boxShadow: "0 0 0 1px rgba(0,0,0,0.65), 0 0 6px rgba(255,255,255,0.45)",
            }}
          />
          <div
            className="absolute z-40 pointer-events-none px-1 py-px rounded-sm text-[9px] font-mono"
            style={{
              left: `${razorHover.x + 4}px`,
              top: `${Math.max(0, razorHover.top - 14)}px`,
              backgroundColor: "rgba(255,255,255,0.92)",
              color: "rgba(0,0,0,0.85)",
              boxShadow: "0 0 0 1px rgba(0,0,0,0.5)",
              whiteSpace: "nowrap",
            }}
          >
            F{razorHover.frame}
          </div>
        </>
      )}

      {/* Mark In/Out range overlay */}
      {markIn != null && markOut != null && markIn < markOut && (
        <div
          className="absolute top-0 pointer-events-none"
          style={{
            left: `${markIn * pixelsPerMs}px`,
            width: `${(markOut - markIn) * pixelsPerMs}px`,
            height: "100%",
            backgroundColor: "rgba(59, 130, 246, 0.08)",
            borderTop: "1px solid rgba(59, 130, 246, 0.4)",
            borderBottom: "1px solid rgba(59, 130, 246, 0.4)",
            zIndex: 2,
          }}
        />
      )}

      {/* Mark In indicator line */}
      {markIn != null && (
        <div
          className="absolute top-0 pointer-events-none"
          style={{
            left: `${markIn * pixelsPerMs}px`,
            width: "2px",
            height: "100%",
            backgroundColor: "rgba(255, 255, 255, 0.85)",
            zIndex: 45,
          }}
        />
      )}

      {/* Mark Out indicator line */}
      {markOut != null && (
        <div
          className="absolute top-0 pointer-events-none"
          style={{
            left: `${markOut * pixelsPerMs}px`,
            width: "2px",
            height: "100%",
            backgroundColor: "rgba(255, 255, 255, 0.85)",
            zIndex: 45,
          }}
        />
      )}

      {/* Drop ghost preview */}
      {dragGhost.visible && (
        <div
          className="absolute z-30 pointer-events-none rounded-sm border-2 border-dashed border-blue-400/70 bg-blue-400/10"
          style={{
            left: `${dragGhost.x}px`,
            top: `${dragGhost.y}px`,
            width: `${Math.max(dragGhost.width, 20)}px`,
            height: dragGhost.height,
          }}
        >
          <div className="px-1.5 py-0.5 text-[8px] text-blue-300 font-medium truncate">
            Drop here
          </div>
        </div>
      )}

      {/* Ripple Delete Preview overlay */}
      {ripplePreview && (
        <>
          {ripplePreview.regions.map((r, idx) => {
            const left = r.from * pixelsPerMs;
            const width = Math.max(2, (r.to - r.from) * pixelsPerMs);
            const secs = ((r.to - r.from) / 1000).toFixed(1);
            return (
              <div
                key={`ripple-${idx}`}
                className="absolute top-0 bottom-0 pointer-events-none z-[25] bg-[rgba(255,70,80,0.15)] border-x border-[rgba(255,70,80,0.55)]"
                style={{ left, width }}
              >
                <div className="absolute -top-[1px] left-1/2 -translate-x-1/2 whitespace-nowrap rounded-b bg-[#FF4D5D] px-1.5 py-0.5 text-[9px] font-semibold leading-none text-white shadow">
                  ← {secs}s will be removed →
                </div>
              </div>
            );
          })}
          <div className="absolute top-1 right-2 z-[26] pointer-events-none hidden sm:flex items-center gap-1 rounded bg-[#111116] border border-[#272731] px-1.5 py-1 text-[9px] font-medium text-[#B7C7D8] shadow-lg">
            <span className="h-1.5 w-1.5 rounded-full bg-[#FF4D5D] animate-pulse" />
            Preview — no changes yet
          </div>
        </>
      )}
    </>
  );
};
