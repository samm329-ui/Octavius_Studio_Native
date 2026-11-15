"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import React, { useState, useMemo, useCallback } from "react";
import { cn } from "@/lib/utils";
import {
  VIDEO_EFFECTS,
  VideoEffectDef,
  EFFECT_CATEGORY_LABELS,
  EFFECT_CATEGORY_ORDER,
  getEffectsByCategory,
  isEffectDisabled,
} from "../../data/video-effects";
import { setDragData } from "@/components/shared/drag-data";
export const EDIT_OBJECT = "EDIT_OBJECT";

export const dispatch = (key: string, payload: { payload?: unknown; options?: unknown }) => {
  console.log("dispatch", key, payload);
};

export type SubTab = "effects" | "audio" | "transitions";

export const EffectCard: React.FC<{
  effect: VideoEffectDef;
  onApply: (effect: VideoEffectDef) => void;
  disabled?: boolean;
}> = ({ effect, onApply, disabled = false }) => {
  const handleDragStart = useCallback(
    (e: React.DragEvent) => {
      if (disabled) { e.preventDefault(); return; }
      e.dataTransfer.effectAllowed = "copy";
      const payload = {
        type: "video-effect",
        effectKind: effect.kind,
        effectName: effect.name,
      };
      setDragData(payload);
      e.dataTransfer.setData("text/plain", JSON.stringify(payload));
    },
    [effect, disabled]
  );

  return (
    <div
      data-no-panel-toggle
      draggable={!disabled}
      onDragStart={handleDragStart}
      onDoubleClick={disabled ? undefined : (e: React.MouseEvent) => { e.stopPropagation(); onApply(effect); }}
      title={
        disabled
          ? `${effect.name} — disabled (coming soon)`
          : `${effect.name} — ${effect.description}\n\nDouble-click to apply | Drag to clip`
      }
      className={cn(
        "group flex items-center gap-2 px-2.5 py-1.5 rounded transition-colors select-none",
        disabled
          ? "opacity-40 cursor-not-allowed"
          : "cursor-grab active:cursor-grabbing hover:bg-white/8"
      )}
    >
      <div className={cn("flex-none w-1 h-5 flex flex-col gap-[2px] justify-center", disabled ? "opacity-20" : "opacity-30 group-hover:opacity-60")}>
        {[0, 1, 2].map((i) => (
          <div key={i} className="w-1 h-[2px] rounded-full bg-current" />
        ))}
      </div>

      <span className="text-[11px] font-light tracking-wide text-foreground/75 truncate flex-1 leading-tight">
        {effect.name}
      </span>

      {disabled ? (
        <span className="text-[9px] font-light tracking-wide text-muted-foreground/50 shrink-0 italic">Disabled</span>
      ) : (
        <button
          onClick={(e) => { e.stopPropagation(); onApply(effect); }}
          className="opacity-0 group-hover:opacity-100 transition-opacity text-[9px] font-light tracking-wide text-primary/70 hover:text-primary px-1.5 py-0.5 rounded bg-primary/10 hover:bg-primary/15 shrink-0"
        >
          Apply
        </button>
      )}
    </div>
  );
};
