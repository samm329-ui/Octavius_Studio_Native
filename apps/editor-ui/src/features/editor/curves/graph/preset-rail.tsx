"use client";

/**
 * preset-rail — 39-preset thumbnail grid — SPEC COMPLIANT (§19-§23)
 *
 * Spec contract:
 * - Right side rail: Search 32px radius 7 + category filter 26-28px chips
 * - Cards 80-95 x 62-72, bg #0B0B0E, border rgba(255,255,255,.06), radius 7
 * - Thumbnail SVG miniature curve only, muted white/gray
 * - Label 10-11px centered single line ellipsis
 * - Selected: border 1px #A78BFA + subtle outer ring, no thick glow
 * - Hover: brighter border + lighter surface + brighter thumb, NO scaling
 * - Grid: 3 columns expanded (4 if width supports without tiny cards), internal scroll only
 * - Category: All Basic Power Sine Expo Back Elastic Bounce — active purple text/underline
 */

import React, { useMemo, useState } from "react";
import { Search } from "lucide-react";
import { cn } from "@/lib/utils";
import { EASING_PRESETS, type EasingPreset } from "../easing-catalog";
import { evaluatePreset } from "../easing-wasm";

function thumbnailPath(preset: EasingPreset, w: number, h: number, pad: number): string {
  const samples = 28;
  const points: [number, number][] = [];
  for (let i = 0; i <= samples; i++) {
    const u = i / samples;
    let y = evaluatePreset(preset.id, undefined, u);
    if (!Number.isFinite(y)) y = u;
    const cy = Math.max(-0.2, Math.min(1.2, y));
    const x = pad + u * (w - pad * 2);
    const yy = pad + (1 - cy) * (h - pad * 2);
    points.push([x, yy]);
  }
  let d = `M ${points[0][0].toFixed(1)},${points[0][1].toFixed(1)}`;
  for (let i = 1; i < points.length; i++) d += ` L ${points[i][0].toFixed(1)},${points[i][1].toFixed(1)}`;
  return d;
}

const CATEGORIES: { id: string; label: string; match: (p: EasingPreset) => boolean }[] = [
  { id: "all", label: "All", match: () => true },
  { id: "basic", label: "Basic", match: (p) => ["linear", "polynomial", "ease"].includes(p.family) },
  { id: "sine", label: "Sine", match: (p) => p.family === "sine" },
  { id: "expo", label: "Expo", match: (p) => p.family === "expo" || p.family === "circ" },
  { id: "back", label: "Back", match: (p) => p.family === "back" || p.family === "overshoot" },
  { id: "elastic", label: "Elastic", match: (p) => p.family === "elastic" },
  { id: "bounce", label: "Bounce", match: (p) => p.family === "bounce" },
  { id: "spring", label: "Spring", match: (p) => p.family === "spring" },
  { id: "snappy", label: "Snappy", match: (p) => p.family === "snappy" },
];

const PresetCard: React.FC<{
  preset: EasingPreset;
  selected: boolean;
  onClick: () => void;
}> = ({ preset, selected, onClick }) => {
  const d = useMemo(() => thumbnailPath(preset, 44, 34, 4), [preset]);

  return (
    <button
      onClick={onClick}
      title={`${preset.name} · ${preset.family}${preset.sourceStatus !== "observed" ? ` · ${preset.sourceStatus}` : ""}`}
      className={cn(
        "group flex flex-col items-center justify-center gap-1 rounded-[7px] border p-1.5 cursor-pointer transition-colors",
        "w-full h-[68px]",
        selected
          ? "bg-[#A78BFA]/[0.09] border-[#A78BFA] ring-1 ring-[#A78BFA]/20"
          : "bg-[#0B0B0E] border-white/[0.06] hover:border-white/[0.10] hover:bg-[#101014]",
      )}
    >
      <svg viewBox="0 0 44 34" width={44} height={28} className="block shrink-0">
        {/* Track diagonal faint */}
        <line x1={4} y1={28} x2={40} y2={6} stroke="rgba(255,255,255,0.06)" strokeWidth={0.6} strokeDasharray="2 2" />
        {/* Curve: muted gray default, purple selected, brighter on hover */}
        <path
          d={d}
          fill="none"
          stroke={selected ? "#A78BFA" : "rgba(255,255,255,0.55)"}
          strokeWidth={1.35}
          strokeLinejoin="round"
          strokeLinecap="round"
          className={cn(!selected && "group-hover:stroke-[rgba(255,255,255,0.78)]")}
        />
      </svg>
      <span
        className={cn(
          "text-[10px] leading-none tracking-wide truncate max-w-[72px] text-center",
          selected ? "text-[#C4B2FF] font-medium" : "text-white/45 group-hover:text-white/65",
        )}
      >
        {preset.name}
      </span>
    </button>
  );
};

export interface PresetRailProps {
  activePresetId: string | null;
  onSelectPreset: (preset: EasingPreset) => void;
  filter?: string;
  onFilterChange?: (v: string) => void;
}

export const PresetRail: React.FC<PresetRailProps> = ({ activePresetId, onSelectPreset, filter = "", onFilterChange }) => {
  const [activeCategory, setActiveCategory] = useState<string>("all");

  const filtered = useMemo(() => {
    let list = EASING_PRESETS;
    if (activeCategory !== "all") {
      const cat = CATEGORIES.find((c) => c.id === activeCategory);
      if (cat) list = list.filter(cat.match);
    }
    if (filter) {
      const q = filter.toLowerCase();
      list = list.filter((p) => p.name.toLowerCase().includes(q) || p.family.toLowerCase().includes(q));
    }
    return list;
  }, [filter, activeCategory]);

  const internalSearch = onFilterChange ? filter : "";

  return (
    <div className="flex flex-col min-h-0 h-full bg-[#0B0B0E]/40">
      {/* Search — spec §19: 32px height radius 7 icon 16px */}
      <div className="shrink-0 px-2.5 pt-2.5 pb-2">
        <div className="relative">
          <Search className="absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-white/25 pointer-events-none" strokeWidth={1.75} />
          <input
            value={internalSearch}
            onChange={(e) => onFilterChange?.(e.target.value)}
            placeholder="Search presets…"
            className="w-full h-8 pl-8 pr-2.5 text-[11px] bg-[#09090C] border border-white/[0.06] rounded-[7px] placeholder:text-white/25 text-white/80 focus:outline-none focus:border-[#A78BFA]/30 transition-colors"
          />
        </div>
      </div>

      {/* Category filter — spec §20: 26-28px chips, horizontal scroll, active purple */}
      <div className="shrink-0 px-2.5 pb-2 border-b border-white/[0.04]">
        <div className="flex items-center gap-1 overflow-x-auto no-scrollbar">
          {CATEGORIES.map((cat) => {
            const active = activeCategory === cat.id;
            return (
              <button
                key={cat.id}
                onClick={() => setActiveCategory(cat.id)}
                className={cn(
                  "shrink-0 h-[26px] px-2.5 rounded-full text-[10px] font-medium tracking-wide transition-colors whitespace-nowrap border",
                  active
                    ? "bg-[#A78BFA]/10 border-[#A78BFA]/30 text-[#C4B2FF]"
                    : "bg-transparent border-transparent text-white/35 hover:text-white/60 hover:bg-white/[0.04]",
                )}
              >
                {cat.label}
              </button>
            );
          })}
        </div>
      </div>

      {/* Header row */}
      <div className="shrink-0 flex items-center justify-between px-2.5 py-2">
        <span className="text-[10px] tracking-[0.08em] font-medium text-white/30 uppercase">Presets</span>
        <span className="text-[9px] tabular-nums text-white/20">{filtered.length} / {EASING_PRESETS.length}</span>
      </div>

      {/* Grid — 3 columns × exactly 3 rows visible (9 cards) in BOTH modes;
          everything beyond scrolls vertically (user request) */}
      <div className="flex-1 min-h-0 overflow-y-auto no-scrollbar px-2 pb-2 max-h-[224px]">
        <div className="grid grid-cols-3 gap-1.5 content-start">
          {filtered.map((p) => (
            <PresetCard key={p.id} preset={p} selected={p.id === activePresetId} onClick={() => onSelectPreset(p)} />
          ))}
        </div>
        {filtered.length === 0 && (
          <p className="text-[10px] leading-relaxed text-white/30 text-center py-6">No presets match “{filter}”</p>
        )}
      </div>
    </div>
  );
};

export default PresetRail;
