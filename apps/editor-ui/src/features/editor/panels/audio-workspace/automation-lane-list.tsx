"use client";

/**
 * automation-lane-list.tsx — the lane column of the Automation dock.
 * Pure presentation: rows with live evaluated values + remove buttons.
 */

import React from "react";
import { cn } from "@/lib/utils";
import { Trash2 } from "lucide-react";

export interface LaneRowData {
  id: string;
  property: string;
  label: string;
  count: number;
  color: string;
  value: number;
}

export function AutomationLaneList({
  lanes,
  selectedLaneId,
  onSelect,
  onRemove,
}: {
  lanes: LaneRowData[];
  selectedLaneId: string | null;
  onSelect: (id: string) => void;
  onRemove: (property: string) => void;
}) {
  return (
    <div className="w-[210px] flex-none border-r border-border/30 bg-[#0F1116] flex flex-col overflow-y-auto custom-scrollbar">
      {lanes.length === 0 ? (
        <div className="p-2 text-[9px] text-muted-foreground/80 space-y-1">
          <p className="font-medium text-muted-foreground">No lanes yet</p>
          <p>Use + Lane, or the ◇ stopwatch on any range slider in the rack.</p>
        </div>
      ) : (
        lanes.map((lane) => (
          <button
            key={lane.id}
            onClick={() => onSelect(lane.id)}
            className={cn(
              "flex items-center gap-1.5 px-2 py-1 text-left border-b border-white/5 transition-colors",
              selectedLaneId === lane.id
                ? "bg-[#A78BFA]/12 text-foreground border-l-2 border-l-[#A78BFA]"
                : "text-muted-foreground hover:bg-white/5",
            )}
          >
            <span className="w-1.5 h-1.5 rounded-full shrink-0" style={{ background: lane.color }} />
            <span className="flex-1 min-w-0">
              <span className="block truncate text-[9px] font-medium">{lane.label}</span>
              <span className="block text-[7.5px] font-mono text-muted-foreground/60">
                {lane.value.toFixed(2)} · {lane.count} pt{lane.count === 1 ? "" : "s"}
              </span>
            </span>
            <span
              role="button"
              tabIndex={0}
              title="Remove lane (deletes its keyframes — undoable)"
              onClick={(e) => {
                e.stopPropagation();
                onRemove(lane.property);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.stopPropagation();
                  onRemove(lane.property);
                }
              }}
              className="p-1 rounded text-muted-foreground/50 hover:text-red-400 hover:bg-white/5"
            >
              <Trash2 className="w-3 h-3" />
            </span>
          </button>
        ))
      )}
    </div>
  );
}

export function LaneSearchPopup({
  query,
  onQueryChange,
  candidates,
  onPick,
}: {
  query: string;
  onQueryChange: (q: string) => void;
  candidates: Array<{ property: string; label: string; group: string }>;
  onPick: (property: string) => void;
}) {
  return (
    <div className="absolute right-0 top-full z-40 mt-1 w-72 rounded-md border border-white/10 bg-[#171920] shadow-2xl overflow-hidden">
      <div className="flex items-center gap-1.5 px-2 py-1.5 border-b border-white/5">
        <svg viewBox="0 0 24 24" className="w-3 h-3 text-muted-foreground" fill="none" stroke="currentColor" strokeWidth="2">
          <circle cx="11" cy="11" r="7" />
          <path d="m21 21-4.3-4.3" />
        </svg>
        <input
          autoFocus
          value={query}
          onChange={(e) => onQueryChange(e.target.value)}
          placeholder="Search parameters..."
          className="flex-1 bg-transparent text-[10px] focus:outline-none placeholder:text-muted-foreground/50"
        />
      </div>
      <div className="max-h-56 overflow-y-auto py-1">
        {candidates.length === 0 ? (
          <p className="px-3 py-2 text-[9px] text-muted-foreground/60">
            No automatable parameters match — everything available is already lane-bound.
          </p>
        ) : (
          candidates.map((cand) => (
            <button
              key={cand.property}
              onClick={() => onPick(cand.property)}
              className="w-full text-left px-3 py-1 hover:bg-[#A78BFA]/15 flex items-baseline gap-2"
            >
              <span className="text-[7px] uppercase tracking-wider text-[#A78BFA]/70 w-8 flex-none">
                {cand.group}
              </span>
              <span className="text-[9.5px] text-foreground/90 truncate">{cand.label}</span>
            </button>
          ))
        )}
      </div>
    </div>
  );
}
