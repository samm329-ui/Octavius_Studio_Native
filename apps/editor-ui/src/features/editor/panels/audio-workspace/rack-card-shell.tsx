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
  CLIP: "bg-[#1B1E28] border-[#292C37] text-[#A9ACB9]",
  RANGE: "bg-[rgba(125,211,252,0.08)] border-[rgba(125,211,252,0.3)] text-[#7DD3FC]",
  TRACK: "bg-[rgba(167,139,250,0.08)] border-[rgba(167,139,250,0.3)] text-[#C4B5FD]",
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
        "relative flex-none w-[152px] h-[54px] rounded border bg-[#1B1E28] select-none outline-none cursor-grab active:cursor-grabbing transition-colors flex flex-col overflow-hidden",
        selected ? "border-[rgba(167,139,250,0.5)] bg-[#1A1B26]"
          : isDropTarget
            ? "border-[rgba(167,139,250,0.35)]"
            : "border-[#292C37] hover:border-[#383C4A]",
        bypassed && "opacity-55",
      )}
    >
      {/* Row 1 — order · name · remove */}
      <div className="flex items-center gap-1 h-[26px] pl-1.5 pr-0.5 border-b border-[#20222D]">
        <span className="flex-none text-[8px] font-mono text-[#5C606E] w-4">
          {String(order).padStart(2, "0")}
        </span>
        <span className="flex-1 min-w-0 text-[10px] font-medium text-[#E7E8EF] truncate leading-none">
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
            className="flex-none w-4 h-4 rounded-sm text-[#5C606E] hover:text-[#F06C72] hover:bg-white/[0.04] flex items-center justify-center"
          >
            <X className="w-3 h-3" />
          </button>
        )}
      </div>
      {/* Row 2 — scope chip · bypass · expand · grip */}
      <div className="flex items-center gap-1 h-[27px] px-1">
        <span
          className={cn(
            "flex-none h-4 px-1 rounded-md border text-[8px] font-medium inline-flex items-center",
            SCOPE_STYLE[scope],
          )}
        >
          {scope}
        </span>
        {scopeDetail && (
          <span className="flex-none h-4 px-1 rounded-sm border border-[#292C37] text-[8px] font-mono text-[#858A99] inline-flex items-center tabular-nums">
            {scopeDetail}
          </span>
        )}
        {spectralHint && (
          <span className="flex-none h-4 px-1 rounded-sm border border-[rgba(125,211,252,0.3)] text-[8px] font-mono text-[#7DD3FC] inline-flex items-center">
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
            "flex-none h-5 min-w-[30px] px-1.5 rounded-md border text-[8px] font-medium transition-colors",
            bypassed ? "border-[#292C37] text-[#5C606E]" : "border-[rgba(167,139,250,0.4)] text-[#A78BFA]",
          )}
        >
          {bypassed ? "Off" : "On"}
        </button>
        <span className="flex-1" />
        <ChevronRight className="flex-none w-3 h-3 text-[#383C4A]" aria-hidden />
        <GripVertical className="flex-none w-3.5 h-3.5 text-[#383C4A]" aria-hidden />
      </div>
    </div>
  );
}
