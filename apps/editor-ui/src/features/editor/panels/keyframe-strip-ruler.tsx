"use client";

/**
 * keyframe-strip-ruler.tsx
 * Frame-aware ruler for the Keyframe Editor strip: major time divisions
 * (HH:MM:SS:FF labels at the sequence frame rate) above an empty gutter cell.
 * Click/drag positions the playhead via `onSeek(fraction)`.
 */

import React from "react";
import { formatTimecode } from "../utils/time";

const RULER_H = 22;

function pickInterval(pxPerSecond: number, minPx: number): number {
  for (const iv of [0.25, 0.5, 1, 2, 5, 10, 15, 30, 60]) {
    if (iv * pxPerSecond >= minPx) return iv;
  }
  return 60;
}

export const KeyframeStripRuler: React.FC<{
  durationSec: number;
  leftColumnPx: number;
  totalWidthPx: number;
  pxPerSecond: number;
  fps: number;
  onSeekFraction: (fraction: number) => void;
}> = ({ durationSec, leftColumnPx, totalWidthPx, pxPerSecond, fps, onSeekFraction }) => {
  const labelInterval = pickInterval(pxPerSecond, 90);
  const tickCount = Math.max(2, Math.ceil(durationSec / labelInterval));

  return (
    <div
      className="sticky top-0 z-20 flex border-b border-[#2E2E37] bg-[#1B1B21] cursor-pointer select-none"
      style={{ height: RULER_H, width: leftColumnPx + totalWidthPx }}
      onPointerDown={(e) => {
        e.preventDefault();
        const rect = e.currentTarget.getBoundingClientRect();
        const contentX = e.clientX - rect.left - leftColumnPx;
        const fraction = Math.max(0, Math.min(1, totalWidthPx > 0 ? contentX / totalWidthPx : 0));
        onSeekFraction(fraction);
      }}
    >
      <div
        className="sticky left-0 z-10 flex-none bg-[#1B1B21] border-r border-[#2E2E37] flex items-center px-2"
        style={{ width: leftColumnPx }}
      >
        <span className="text-[8px] uppercase tracking-[0.08em] font-medium text-muted-foreground/45">
          Tracks
        </span>
      </div>
      <div className="relative flex-1">
        {Array.from({ length: tickCount + 1 }, (_, i) => i * labelInterval).map((sec) => {
          if (sec > durationSec + 0.001) return null;
          const x = sec * pxPerSecond;
          return (
            <React.Fragment key={sec}>
              <div className="absolute bottom-0 w-px bg-white/[0.14]" style={{ left: x, height: 7 }} />
              <span
                className="absolute top-0.5 text-[8px] font-mono tabular-nums text-muted-foreground/60"
                style={{ left: x + 3 }}
              >
                {formatTimecode(sec * 1000, fps)}
              </span>
            </React.Fragment>
          );
        })}
      </div>
    </div>
  );
};

export default KeyframeStripRuler;
