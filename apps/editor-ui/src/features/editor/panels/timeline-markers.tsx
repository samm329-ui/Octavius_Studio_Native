"use client";

/**
 * Timeline Markers UI â€” Premium Edition
 * Renders premium marker pins on the ruler row.
 * Includes editor dialog, navigation helpers, and keyboard shortcuts.
 */

import React, { useState, useEffect, useRef, useCallback, useMemo } from "react";
import { createPortal } from "react-dom";
import { cn } from "@/lib/utils";
import { X, Trash2, Check, ChevronDown } from "lucide-react";
import {
  useTimelineMarkers,
  engineStore,
  type TimelineMarker,
  type MarkerColor,
} from "../engine";
import {
  addMarker,
  removeMarker as removeMarkerCmd,
  updateMarker,
  clearMarkers,
} from "../engine/commands";
import {
  useEnginePlayhead,
  useEngineDuration,
  useEngineZoom,
} from "../engine/engine-provider";
import { zoomToPixelsPerMs } from "../engine/time-scale";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";

// â”€â”€â”€ Premium Marker Colors â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
// Designed for dark UI â€” high saturation, strong contrast, accessible on #0B0B0E

const MARKER_COLORS: Record<MarkerColor, { bg: string; glow: string; label: string }> = {
  color1:  { bg: "#FF6B6B", glow: "rgba(255,107,107,0.5)", label: "Red" },
  color2:  { bg: "#FFA94D", glow: "rgba(255,169,77,0.5)",  label: "Orange" },
  color3:  { bg: "#FFD43B", glow: "rgba(255,212,59,0.5)",  label: "Yellow" },
  color4:  { bg: "#69DB7C", glow: "rgba(105,219,124,0.5)",  label: "Green" },
  color5:  { bg: "#38D9A9", glow: "rgba(56,217,169,0.5)",   label: "Teal" },
  color6:  { bg: "#4DABF7", glow: "rgba(77,171,247,0.5)",   label: "Blue" },
  color7:  { bg: "#9775FA", glow: "rgba(151,117,250,0.5)",  label: "Purple" },
  color8:  { bg: "#F783AC", glow: "rgba(247,131,172,0.5)",  label: "Pink" },
  color9:  { bg: "#868E96", glow: "rgba(134,142,150,0.5)",  label: "Gray" },
  color10: { bg: "#20C997", glow: "rgba(32,201,151,0.5)",   label: "Mint" },
};

const COLORS: MarkerColor[] = [
  "color1", "color2", "color3", "color4", "color5",
  "color6", "color7", "color8", "color9", "color10",
];

// â”€â”€â”€ Store Hook â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

export function useMarkerStore() {
  const markers = useTimelineMarkers();

  return useMemo(() => ({
    markers,
    addMarker: (marker: Omit<TimelineMarker, "id">) => {
      const id = crypto.randomUUID();
      const newMarker: TimelineMarker = { id, ...marker };
      void dispatchEditorCommand(addMarker(newMarker));
      return newMarker;
    },
    removeMarker: (id: string) => void dispatchEditorCommand(removeMarkerCmd(id)),
    updateMarker: (id: string, updates: Partial<TimelineMarker>) =>
      void dispatchEditorCommand(updateMarker(id, updates)),
    clearAll: () => void dispatchEditorCommand(clearMarkers()),
    getMarkersInRange: (fromMs: number, toMs: number) =>
      markers.filter((m) => m.timeMs >= fromMs && m.timeMs <= toMs),
    getMarkerTimes: () => markers.map((m) => m.timeMs),
    getNextMarker: (afterMs: number) => {
      const sorted = [...markers].sort((a, b) => a.timeMs - b.timeMs);
      return sorted.find((m) => m.timeMs > afterMs + 0.5) ?? null;
    },
    getPreviousMarker: (beforeMs: number) => {
      const sorted = [...markers].sort((a, b) => b.timeMs - a.timeMs);
      return sorted.find((m) => m.timeMs < beforeMs - 0.5) ?? null;
    },
    getSelectedMarker: () => {
      const state = engineStore.getState();
      const sel = state.ui?.selection ?? [];
      return markers.find((m) => sel.includes(m.id)) ?? null;
    },
  }), [markers]);
}

// â”€â”€â”€ Marker Pin â€” Premium Fused Triangle-Rectangle Design â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const MarkerPin: React.FC<{
  marker: TimelineMarker;
  xPx: number;
  pixelsPerMs: number;
  onEdit: (m: TimelineMarker) => void;
  onMove: (id: string, timeMs: number) => void;
  onSelect: (id: string) => void;
  isSelected: boolean;
}> = ({ marker, xPx, pixelsPerMs, onEdit, onMove, onSelect, isSelected }) => {
  const colors = MARKER_COLORS[marker.color];
  const [hover, setHover] = useState(false);

  const handleMouseDown = useCallback(
    (e: React.MouseEvent) => {
      if (e.button !== 0) return;
      e.stopPropagation();
      onSelect(marker.id);

      const startX = e.clientX;
      const startTime = marker.timeMs;
      let didMove = false;
      const DRAG_THRESHOLD_PX = 3;

      let rafId: number | null = null;
      let pendingDtMs = 0;
      const handleMouseMove = (me: MouseEvent) => {
        const dx = me.clientX - startX;
        if (!didMove && Math.abs(dx) < DRAG_THRESHOLD_PX) return;
        didMove = true;
        pendingDtMs = dx / pixelsPerMs;
        if (rafId === null) {
          rafId = requestAnimationFrame(() => {
            rafId = null;
            onMove(marker.id, Math.max(0, startTime + pendingDtMs));
          });
        }
      };

      const handleMouseUp = () => {
        if (rafId !== null) cancelAnimationFrame(rafId);
        window.removeEventListener("mousemove", handleMouseMove);
        window.removeEventListener("mouseup", handleMouseUp);
      };

      window.addEventListener("mousemove", handleMouseMove);
      window.addEventListener("mouseup", handleMouseUp);
    },
    [marker, pixelsPerMs, onMove, onSelect]
  );

  const handleDoubleClick = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      onEdit(marker);
    },
    [marker, onEdit]
  );

  return (
    <div
      className="absolute z-30 cursor-pointer select-none group"
      style={{ left: xPx - 5, top: 0, pointerEvents: "auto" }}
      onMouseDown={handleMouseDown}
      onDoubleClick={handleDoubleClick}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
    >
      {/* Fused triangle-rectangle marker â€” premium rounded shape */}
      <svg
        width="10"
        height="20"
        viewBox="0 0 10 20"
        fill="none"
        xmlns="http://www.w3.org/2000/svg"
        style={{
          filter: isSelected
            ? `drop-shadow(0 0 4px ${colors.glow}) drop-shadow(0 0 8px ${colors.glow})`
            : hover
            ? `drop-shadow(0 0 3px ${colors.glow})`
            : "none",
          transition: "filter 0.2s ease",
        }}
      >
        <defs>
          <linearGradient id={`grad-${marker.id}`} x1="5" y1="0" x2="5" y2="20" gradientUnits="userSpaceOnUse">
            <stop offset="0%" stopColor={colors.bg} />
            <stop offset="100%" stopColor={colors.bg} stopOpacity="0.7" />
          </linearGradient>
        </defs>
        {/* Fused shape: rounded top rect + downward pointing triangle with no sharp edges */}
        <path
          d={`
            M 1.5 0
            Q 1.5 0 2.5 0
            L 7.5 0
            Q 8.5 0 8.5 1
            L 8.5 7
            Q 8.5 7.5 8 8
            L 6 13.5
            Q 5.5 14.5 5 15.5
            Q 4.5 14.5 4 13.5
            L 2 8
            Q 1.5 7.5 1.5 7
            Z
          `}
          fill={isSelected ? "#FFFFFF" : colors.bg}
          stroke={isSelected ? colors.bg : "none"}
          strokeWidth={isSelected ? 1 : 0}
          opacity={isSelected ? 1 : 1}
        />
        {/* Inner highlight line for premium feel */}
        {!isSelected && (
          <path
            d={`
              M 3 1
              L 7 1
              Q 7.5 1 7.5 1.5
              L 7.5 6.5
              Q 7.5 7 7.3 7.2
              L 5.3 12
              Q 5 12.5 5 12.5
              Q 5 12.5 4.7 12
              L 2.7 7.2
              Q 2.5 7 2.5 6.5
              L 2.5 1.5
              Q 2.5 1 3 1
            `}
            fill="none"
            stroke="rgba(255,255,255,0.3)"
            strokeWidth="0.4"
          />
        )}
      </svg>

      {/* Hover label tooltip â€” premium pill style */}
      {(hover || isSelected) && marker.label && (
        <div
          className="absolute left-1/2 -translate-x-1/2 px-2 py-0.5 rounded-full text-[9px] font-medium shadow-lg whitespace-nowrap z-50 pointer-events-none"
          style={{
            top: 22,
            backgroundColor: colors.bg,
            color: "#fff",
            boxShadow: `0 2px 6px ${colors.glow}, 0 4px 12px rgba(0,0,0,0.4)`,
          }}
        >
          {marker.label}
        </div>
      )}
    </div>
  );
};

// â”€â”€â”€ Marker Editor Dialog â€” Premium Design â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

const MarkerEditorDialog: React.FC<{
  marker: TimelineMarker;
  onClose: () => void;
}> = ({ marker, onClose }) => {
  const { updateMarker, removeMarker } = useMarkerStore();
  const [label, setLabel] = useState(marker.label);
  const [color, setColor] = useState<MarkerColor>(marker.color);
  const [notes, setNotes] = useState(marker.notes ?? "");
  const labelInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    labelInputRef.current?.focus();
    labelInputRef.current?.select();
  }, []);

  const handleSave = () => {
    updateMarker(marker.id, { label, color, notes });
    onClose();
  };

  const handleDelete = () => {
    removeMarker(marker.id);
    onClose();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
      handleSave();
    }
    if (e.key === "Escape") {
      onClose();
    }
  };

  const currentColors = MARKER_COLORS[color];

  return createPortal(
    <div
      className="fixed inset-0 bg-black/60 backdrop-blur-sm flex items-center justify-center z-[10050]"
      onKeyDown={handleKeyDown}
      onClick={onClose}
    >
      <div
        className="bg-[#1A1A22] border border-white/10 rounded-xl w-[340px] shadow-2xl overflow-hidden"
        onClick={(e) => e.stopPropagation()}
        style={{
          boxShadow: `0 0 0 1px rgba(255,255,255,0.05), 0 8px 40px rgba(0,0,0,0.6)`,
        }}
        role="dialog"
        aria-modal="true"
      >
        {/* Header */}
        <div
          className="px-5 pt-5 pb-4"
          style={{
            background: `linear-gradient(135deg, ${currentColors.bg}15, transparent)`,
          }}
        >
          <div className="flex items-center justify-between mb-1">
            <div className="flex items-center gap-2.5">
              <div
                className="w-3 h-3 rounded-full"
                style={{
                  backgroundColor: currentColors.bg,
                }}
              />
              <h3 className="text-sm font-semibold text-white tracking-tight">
                Edit Marker
              </h3>
            </div>
            <button
              onClick={onClose}
              className="w-6 h-6 flex items-center justify-center rounded-md text-white/40 hover:text-white hover:bg-white/10 transition-colors"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
          <p className="text-[11px] text-white/40 mt-1">
            Position: {Math.round(marker.timeMs)}ms
          </p>
        </div>

        {/* Content */}
        <div className="px-5 pb-5 space-y-4">
          {/* Label */}
          <div>
            <label className="text-[11px] font-medium text-white/50 uppercase tracking-wider">
              Label
            </label>
            <input
              ref={labelInputRef}
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              className="w-full mt-1.5 px-3 py-2 bg-white/5 border border-white/10 rounded-lg text-sm text-white placeholder-white/20 focus:outline-none focus:border-white/20 focus:bg-white/[0.07] transition-[color,background-color,border-color]"
              placeholder="Enter marker label..."
            />
          </div>

          {/* Color Palette */}
          <div>
            <label className="text-[11px] font-medium text-white/50 uppercase tracking-wider">
              Color
            </label>
            <div className="flex gap-1.5 mt-2">
              {COLORS.map((c) => {
                const cData = MARKER_COLORS[c];
                const isActive = color === c;
                return (
                  <button
                    key={c}
                    onClick={() => setColor(c)}
                    className={cn(
                      "relative w-7 h-7 rounded-lg flex items-center justify-center transition-[color,background-color,border-color] duration-150",
                      isActive
                        ? "scale-110"
                        : "hover:scale-105 opacity-70 hover:opacity-100"
                    )}
                    style={{
                      backgroundColor: isActive ? cData.bg : `${cData.bg}40`,
                    }}
                    title={cData.label}
                  >
                    {isActive && <Check className="w-3.5 h-3.5 text-white" strokeWidth={3} />}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Notes */}
          <div>
            <label className="text-[11px] font-medium text-white/50 uppercase tracking-wider">
              Notes
            </label>
            <textarea
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              className="w-full mt-1.5 px-3 py-2 bg-white/5 border border-white/10 rounded-lg text-sm text-white placeholder-white/20 resize-none focus:outline-none focus:border-white/20 focus:bg-white/[0.07] transition-[color,background-color,border-color]"
              rows={3}
              placeholder="Add notes..."
            />
          </div>
        </div>

        {/* Footer Actions */}
        <div className="px-5 py-3 bg-black/20 border-t border-white/5 flex items-center justify-between">
          <button
            onClick={handleDelete}
            className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium text-red-400 hover:text-red-300 hover:bg-red-500/10 transition-[color,background-color,border-color]"
          >
            <Trash2 className="w-3.5 h-3.5" />
            Delete
          </button>
          <div className="flex items-center gap-2">
            <button
              onClick={onClose}
              className="px-3 py-1.5 rounded-lg text-xs font-medium text-white/50 hover:text-white hover:bg-white/10 transition-[color,background-color,border-color]"
            >
              Cancel
            </button>
            <button
              onClick={handleSave}
              className="px-4 py-1.5 rounded-lg text-xs font-semibold text-white transition-[color,background-color,border-color]"
              style={{
                backgroundColor: currentColors.bg,
              }}
            >
              Save
            </button>
          </div>
        </div>
      </div>
    </div>,
    document.body
  );
};

// â”€â”€â”€ Markers Layer (rendered on ruler) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

export const TimelineMarkersLayer: React.FC<{ scrollLeft: number }> = ({ scrollLeft }) => {
  const engineZoom = useEngineZoom();
  const { markers, removeMarker, updateMarker, getMarkersInRange } = useMarkerStore();
  const duration = useEngineDuration();
  const [editingMarker, setEditingMarker] = useState<TimelineMarker | null>(null);
  const [selectedMarkerId, setSelectedMarkerId] = useState<string | null>(null);

  const pixelsPerMs = zoomToPixelsPerMs(engineZoom);
  const visibleMarkers = getMarkersInRange(0, duration);

  // Delete key handler
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if ((e.key === "Delete" || e.key === "Backspace") && selectedMarkerId) {
        e.preventDefault();
        removeMarker(selectedMarkerId);
        setSelectedMarkerId(null);
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [selectedMarkerId, removeMarker]);

  // Expose selectedMarkerId for menu bar integration
  useEffect(() => {
    (window as any).__timelineMarkerSelectedId = selectedMarkerId;
    return () => {
      delete (window as any).__timelineMarkerSelectedId;
    };
  }, [selectedMarkerId]);

  // Listen for edit-marker custom event from menu bar
  useEffect(() => {
    const handler = (e: CustomEvent) => {
      if (e.detail) {
        setEditingMarker(e.detail);
      }
    };
    window.addEventListener("edit-marker", handler as EventListener);
    return () => window.removeEventListener("edit-marker", handler as EventListener);
  }, []);

  return (
    <>
      {visibleMarkers.map((marker) => (
        <MarkerPin
          key={marker.id}
          marker={marker}
          xPx={marker.timeMs * pixelsPerMs}
          pixelsPerMs={pixelsPerMs}
          onEdit={setEditingMarker}
          onMove={(id, timeMs) => updateMarker(id, { timeMs })}
          onSelect={setSelectedMarkerId}
          isSelected={selectedMarkerId === marker.id}
        />
      ))}

      {editingMarker && (
        <MarkerEditorDialog
          marker={editingMarker}
          onClose={() => setEditingMarker(null)}
        />
      )}
    </>
  );
};

// â”€â”€â”€ Keyboard Shortcuts â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

export function useMarkerShortcuts(
  onOpenEditor?: (marker: TimelineMarker) => void
): void {
  const { addMarker } = useMarkerStore();
  const playheadTime = useEnginePlayhead();

  React.useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
      if (e.key === "m" || e.key === "M") {
        e.preventDefault();
        const marker = addMarker({
          timeMs: playheadTime,
          label: "Marker",
          color: "color1",
          type: "sequence",
        });
        if (e.shiftKey && onOpenEditor) {
          onOpenEditor(marker);
        }
      }
    };

    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [addMarker, playheadTime, onOpenEditor]);
}

// â”€â”€â”€ Navigation Helpers (used by menu bar) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

export function goToNextMarker(): void {
  const markers = engineStore.getState().timelineMarkers ?? [];
  const playhead = engineStore.getState().ui?.playheadTime ?? 0;
  const sorted = [...markers].sort((a, b) => a.timeMs - b.timeMs);
  const next = sorted.find((m) => m.timeMs > playhead + 0.5);
  if (next) {
    void dispatchEditorCommand({ type: "SET_PLAYHEAD", payload: { timeMs: next.timeMs } });
  }
}

export function goToPreviousMarker(): void {
  const markers = engineStore.getState().timelineMarkers ?? [];
  const playhead = engineStore.getState().ui?.playheadTime ?? 0;
  const sorted = [...markers].sort((a, b) => b.timeMs - a.timeMs);
  const prev = sorted.find((m) => m.timeMs < playhead - 0.5);
  if (prev) {
    void dispatchEditorCommand({ type: "SET_PLAYHEAD", payload: { timeMs: prev.timeMs } });
  }
}

export function deleteSelectedMarker(): void {
  const sel = (window as any).__timelineMarkerSelectedId as string | undefined;
  if (sel) {
    void dispatchEditorCommand(removeMarkerCmd(sel));
  }
}

export { MarkerEditorDialog, MARKER_COLORS };
export default TimelineMarkersLayer;
