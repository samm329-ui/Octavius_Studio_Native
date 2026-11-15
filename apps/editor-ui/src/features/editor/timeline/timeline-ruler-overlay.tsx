/**
 * timeline-ruler-overlay.tsx
 *
 * Isolated overlay components that decouple playhead and horizontal scroll
 * re-renders from the main Timeline root.
 */

import React, { useSyncExternalStore } from "react";
import { useEnginePlayhead, useEngineSelector } from "../engine/engine-provider";
import { selectFps } from "../engine/selectors";
import { formatTimecode } from "../utils/time";
import { timelineScrollSync } from "./scroll-sync";

/** Subscribes to live playhead — isolated so playhead ticks don't rerender the full Timeline */
export const TimecodeDisplay: React.FC = () => {
  const playheadTime = useEnginePlayhead();
  const fpsRaw = useEngineSelector(selectFps);
  const fps = fpsRaw > 0 && Number.isFinite(fpsRaw) ? fpsRaw : 30;
  return (
    <div
      className="shrink-0 border-b border-[#34343E] bg-[#14141A] flex items-center justify-center"
      style={{ height: 28 }}
    >
      <span className="text-[10px] font-mono tabular-nums text-zinc-400 tracking-wider select-none">
        {formatTimecode(playheadTime || 0, fps)}
      </span>
    </div>
  );
};

/**
 * Overlay leaf that re-renders ONLY on horizontal scroll. The scroll value
 * lives in the external scroll-sync store (see scroll-sync.ts), so scrolling
 * never touches the Timeline root — this wrapper and its render-prop child
 * are the only things that update, keeping scroll at browser-native speed.
 */
export function ScrollAwareOverlay({
  child,
}: {
  child: (scrollLeft: number) => React.ReactNode;
}) {
  const scrollLeft = useSyncExternalStore(
    timelineScrollSync.subscribe,
    timelineScrollSync.get,
    timelineScrollSync.get,
  );
  return <>{child(scrollLeft)}</>;
}
