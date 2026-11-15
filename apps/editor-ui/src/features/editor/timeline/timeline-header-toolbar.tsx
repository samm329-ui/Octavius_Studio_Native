/**
 * timeline-header-toolbar.tsx
 *
 * Renders the top header bar and ruler quick-action tool buttons (snap toggle, bookmark/marker).
 */

import React from "react";
import { Magnet, Bookmark } from "lucide-react";
import Header from "./header";

interface TimelineHeaderToolbarProps {
  snapEnabled: boolean;
  setSnapEnabled: (v: boolean | ((prev: boolean) => boolean)) => void;
  onAddMarker: () => void;
}

export const TimelineHeaderToolbar: React.FC<TimelineHeaderToolbarProps> = ({
  snapEnabled,
  setSnapEnabled,
  onAddMarker,
}) => {
  return (
    <>
      <div
        data-timeline-chrome
        className="shrink-0 border-b border-[#2E2E37] bg-[#141419]"
        style={{ minWidth: 0, overflow: "hidden", width: "100%" }}
      >
        <Header />
      </div>
      <div
        data-timeline-chrome
        className="shrink-0 border-b border-[#2E2E37] flex items-center gap-1 bg-[#17171C]"
        style={{ minWidth: 0, overflow: "hidden", width: "100%", height: 24 }}
      >
        <button
          onClick={() => setSnapEnabled((prev) => !prev)}
          className={`p-1 rounded transition-colors ${
            snapEnabled ? "text-primary" : "text-muted-foreground/50"
          }`}
          title={snapEnabled ? "Snap Enabled" : "Snap Disabled"}
        >
          <Magnet className="w-3.5 h-3.5 -rotate-45" />
        </button>
        <button
          onClick={onAddMarker}
          className="p-1 rounded text-muted-foreground/50 hover:text-muted-foreground transition-colors"
          title="Add Marker"
        >
          <Bookmark className="w-3.5 h-3.5" />
        </button>
      </div>
    </>
  );
};
