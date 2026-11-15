"use client";

/**
 * rack-card-shell.tsx — compact insert-chain card for the Effect Rack.
 *
 * One uniform card per processor, sized to the rack's single horizontal
 * row (~54 px): processing order, effect name, scope chip, bypass and
 * remove. Cards are drag sources/targets — drop reorders the chain within
 * the same scope. The full parameter surface lives in the right Inspector
 * (select the card) — never in the rack row.
 */

import React from "react";
import { cn } from "@/lib/utils";
import { X, GripVertical, ChevronRight } from "lucide-react";

export type RackScope = "CLIP" | "RANGE" | "TRACK";

const SCOPE_STYLE: Record<RackScope, string> = {
  CLIP: "bg-white/5 border-white/10 text-muted-foreground/80",
  RANGE: "bg-[#7DD3FC]/10 border-[#7DD3FC]/30 text-[#7DD3FC]",
  TRACK: "bg-violet-500/10 border-violet-500/30 text-violet-300",
};

export function RackCardShell({
  order,
  scope,
  scopeDetail,
  spectralHint,
  name,
  description,
  selected,
  bypassed,
  dragId,
  isDropTarget,
  onSelect,
  onToggleBypass,
  onRemove,
  onDragStart,
  onDragOver,
  onDragLeave,
  onDrop,
}: {
  /** 1-based position within its scope chain. */
  order: number;
  scope: RackScope;
  /** Extra scope context, e.g. "0.80–2.35s" for a range window. */
  scopeDetail?: string;
  spectralHint?: string;
  name: string;
  description?: string;
  selected: boolean;
  bypassed?: boolean;
  /** Opaque drag identity; null when the section does not support DnD. */
  dragId: string | null;
  isDropTarget?: boolean;
  onSelect: () => void;
  onToggleBypass: () => void;
  onRemove?: () => void;
  onDragStart?: (e: React.DragEvent<HTMLDivElement>) => void;
  onDragOver?: (e: React.DragEvent<HTMLDivElement>) => void;
  onDragLeave?: () => void;
  onDrop?: (e: React.DragEvent<HTMLDivElement>) => void;
}) {
  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      aria-label={`${scope} effect ${order}: ${name}`}
      draggable={!!dragId}
      onDragStart={onDragStart}
      onDragOver={onDragOver}
      onDragLeave={onDragLeave}
      onDrop={onDrop}
      onClick={onSelect}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect();
        }
      }}
      title={description ? `${name} — ${description}\nClick to edit in the inspector · drag to reorder` : `${name}\nClick to edit in the inspector · drag to reorder`}
      className={cn(
        "relative flex-none w-[152px] h-[54px] rounded border bg-[#121419] select-none outline-none cursor-grab active:cursor-grabbing transition-colors flex flex-col overflow-hidden",
        selected
          ? "border-[#A78BFA]/60 shadow-[0_0_0_1px_rgba(167,139,250,0.45)]"
          : isDropTarget
            ? "border-violet-400/60"
            : "border-white/8 hover:border-white/20",
        bypassed && "opacity-55",
      )}
    >
      {/* Row 1 — order · name · remove */}
      <div className="flex items-center gap-1 h-[26px] pl-1 pr-0.5 border-b border-white/5">
        <span className="flex-none text-[8px] font-mono font-semibold text-muted-foreground/50 tabular-nums w-4">
          {String(order).padStart(2, "0")}
        </span>
        <span className="flex-1 min-w-0 text-[9px] font-semibold text-foreground/90 truncate leading-none">
          {name}
        </span>
        {onRemove && (
          <button
            type="button"
            onClick={(e) => {
              e.stopPropagation();
              onRemove();
            }}
            title="Remove from chain"
            aria-label={`Remove ${name}`}
            className="flex-none w-4 h-4 rounded-sm text-muted-foreground/60 hover:text-red-400 hover:bg-white/5 flex items-center justify-center"
          >
            <X className="w-3 h-3" />
          </button>
        )}
      </div>
      {/* Row 2 — scope chip · bypass · expand · grip */}
      <div className="flex items-center gap-1 h-[27px] px-1">
        <span
          className={cn(
            "flex-none h-4 px-1 rounded-sm border text-[6.5px] font-bold uppercase tracking-wider inline-flex items-center",
            SCOPE_STYLE[scope],
          )}
        >
          {scope}
        </span>
        {scopeDetail && (
          <span className="flex-none h-4 px-1 rounded-sm border border-white/10 text-[6.5px] font-mono text-muted-foreground/70 inline-flex items-center tabular-nums">
            {scopeDetail}
          </span>
        )}
        {spectralHint && (
          <span className="flex-none h-4 px-1 rounded-sm border border-[#7DD3FC]/30 text-[6.5px] font-mono text-[#7DD3FC] inline-flex items-center">
            {spectralHint}
          </span>
        )}
        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onToggleBypass();
          }}
          title={bypassed ? "Enable" : "Bypass"}
          aria-pressed={!!bypassed}
          className={cn(
            "flex-none h-4 px-1 rounded-sm border text-[6.5px] font-bold uppercase tracking-wider",
            !bypassed
              ? "border-violet-400/40 text-violet-300 bg-violet-400/10"
              : "border-amber-400/30 text-amber-400/80",
          )}
        >
          {bypassed ? "Off" : "On"}
        </button>
        <span className="flex-1" />
        <ChevronRight className="flex-none w-3 h-3 text-muted-foreground/40" aria-hidden />
        <GripVertical className="flex-none w-3.5 h-3.5 text-muted-foreground/30" aria-hidden />
      </div>
    </div>
  );
}
