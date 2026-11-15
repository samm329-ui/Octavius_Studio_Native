"use client";

/**
 * history-panel.tsx — History tab of the inspector: recent edits + undo/redo.
 */

import React from "react";
import { RotateCcw, RotateCw } from "lucide-react";
import {
  performUndo,
  performRedo,
} from "../../bridge/native-history-actions";
import { useCanUndo, useCanRedo, useRecentHistory } from "../../engine/engine-hooks";

const HISTORY_LABELS: Record<string, string> = {
  APPLY_EFFECT: "Add effect",
  REMOVE_EFFECT: "Remove effect",
  UPDATE_EFFECT: "Adjust effect params",
  TOGGLE_EFFECT: "Toggle effect",
  UPDATE_CLIP: "Edit clip",
  UPDATE_TRACK: "Edit track",
  ADD_CLIP: "Add clip",
  MOVE_CLIP: "Move clip",
  TRIM_CLIP: "Trim clip",
  SPLIT_CLIP: "Split clip",
  DELETE_CLIP: "Delete clip",
};

const prettyHistoryLabel = (t: string) =>
  HISTORY_LABELS[t] ?? t.toLowerCase().replace(/_/g, " ").replace(/^\w/, (c) => c.toUpperCase());

export function HistoryPanel() {
  const canUndo = useCanUndo();
  const canRedo = useCanRedo();
  const recentHistory = useRecentHistory(8);

  return (
    <div className="p-2">
      <div className="flex items-center justify-between">
        <span className="text-[8px] uppercase tracking-widest text-muted-foreground/60">Recent edits</span>
        <div className="flex items-center gap-1">
          <button
            onClick={() => void performUndo()}
            disabled={!canUndo}
            title="Undo"
            className="p-1 rounded text-muted-foreground hover:text-foreground hover:bg-white/5 disabled:opacity-30"
          >
            <RotateCcw className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={() => void performRedo()}
            disabled={!canRedo}
            title="Redo"
            className="p-1 rounded text-muted-foreground hover:text-foreground hover:bg-white/5 disabled:opacity-30"
          >
            <RotateCw className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>
      <div className="mt-1 space-y-0.5">
        {recentHistory.length === 0 ? (
          <p className="text-[9px] text-muted-foreground/60 p-2">No edits recorded yet in this session.</p>
        ) : (
          recentHistory.map((entry, i) => (
            <div
              key={`${i}-${entry.commandType}`}
              className="px-2 py-1 rounded hover:bg-white/5 text-[9px] text-foreground/85"
            >
              {entry.description ?? prettyHistoryLabel(entry.commandType)}
              {entry.detail ? <span className="text-muted-foreground/60"> ({entry.detail})</span> : null}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
