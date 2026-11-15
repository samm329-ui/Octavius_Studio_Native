"use client";

/**
 * curve-tab — CURVE EDITOR (spec + user feedback revision)
 *
 * Layout:
 *   clip row (fixed) → property header (fixed) → SCROLLABLE MIDDLE → footer (fixed)
 *
 * Middle (vertically scrollable so nothing is ever tucked/clipped):
 *   mode segmented (Value | Velocity | Acceleration | All)
 *   workspace: graph (capped height — never oversized) | preset rail (side-by-side
 *   expanded, stacked compact) with 3-row vertically scrollable preset grid
 *   bezier readout → curve-shape sliders (time/speed) → preset params → Each Pair
 *
 * "All" mode = all-in-one overview: whole-track stitched curve, every keyframe
 * node, playhead across the full span; click a node to jump to its pair.
 */

import React, { useCallback, useMemo, useState } from "react";
import { Diamond, Copy, ClipboardPaste, RotateCcw, Check, ChevronLeft, ChevronRight, ChevronDown } from "lucide-react";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useEngineSelector } from "../../engine/engine-provider";
import type { Clip } from "../../engine/engine-core";
import { selectActiveClip, selectSelection, selectPlayheadTime } from "../../engine/selectors";
import { useKeyframeStore, getAnimatedPropertiesForClip, beginKeyframeEdit, endKeyframeEdit } from "../../store/use-keyframe-store";
import { useKeyframeSelection, requestKeyframePanelFocus } from "../../store/use-keyframe-selection";
import { resolvePropertyDefinition } from "../../engine/property-registry";
import type { KeyValue } from "../../engine/keyframe-engine";
import { resolveOutgoingHandle, resolveIncomingHandle } from "../../engine/keyframe-engine";
import { useCurveStaging } from "../use-curve-staging";
import { formatBezier, parseBezier } from "../curve-math";
import { getPreset } from "../easing-catalog";
import CurveGraph from "./curve-graph";
import PresetRail from "./preset-rail";
import ParamStrip from "./param-strip";
import CurveShapeControls from "./curve-shape-controls";

function formatValue(raw: unknown, def: ReturnType<typeof resolvePropertyDefinition>): string {
  if (typeof raw === "boolean") return raw ? "On" : "Off";
  if (typeof raw === "string") return raw;
  const n = typeof raw === "number" ? raw : Number(raw) || 0;
  const unit = def.unit ?? "";
  if (def.valueType === "color") return String(raw);
  const s = Math.abs(n) >= 1000 ? n.toFixed(0) : n.toFixed(2).replace(/\.00$/, "");
  return unit ? `${s} ${unit}` : s;
}

type ViewMode = "value" | "velocity" | "acceleration" | "track";

const MODES: { id: ViewMode; label: string; short: string }[] = [
  { id: "value", label: "Value", short: "Value" },
  { id: "velocity", label: "Velocity", short: "Vel" },
  { id: "acceleration", label: "Acceleration", short: "Acc" },
  { id: "track", label: "All", short: "All" },
];

export const CurveTab: React.FC = () => {
  const clip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector((p) => {
    const s = p as { clips?: Record<string, Clip> };
    return s.clips ?? {};
  });
  const activeClip: Clip | null = (clip as Clip | null) ?? (selection.length > 0 ? (allClips[selection[0]] as Clip | undefined) ?? null : null);
  const playheadTime = useEngineSelector(selectPlayheadTime, { skipPlayhead: false });

  useKeyframeStore();
  const { selectedProperty, selectProperty } = useKeyframeSelection();

  const discovered = activeClip ? getAnimatedPropertiesForClip(activeClip.id) : [];
  const effectiveProperty: string | null = useMemo(() => {
    if (selectedProperty && discovered.some((d) => d.path === selectedProperty)) return selectedProperty;
    return discovered[0]?.path ?? null;
  }, [selectedProperty, discovered]);
  const handlePropertyChange = useCallback((v: string) => selectProperty(v), [selectProperty]);
  const def = useMemo(() => (effectiveProperty ? resolvePropertyDefinition(effectiveProperty) : null), [effectiveProperty]);

  const clipId = activeClip?.id ?? null;
  const staging = useCurveStaging(clipId, effectiveProperty);
  const displayTrack = staging.displayTrack;
  const sorted = useMemo(() => (displayTrack ? [...displayTrack.keyframes].sort((a, b) => a.time - b.time) : []), [displayTrack]);
  const pairCount = Math.max(0, sorted.length - 1);
  const activePairIndex = Math.min(staging.activePairIndex, Math.max(0, pairCount - 1));
  const pairInfo = useMemo(() => {
    if (sorted.length < 2 || !def) return null;
    const i = activePairIndex;
    const k0 = sorted[i];
    const k1 = sorted[i + 1];
    if (!k0 || !k1) return null;
    return { k0, k1, i, total: pairCount };
  }, [sorted, activePairIndex, pairCount, def]);

  const playheadRatio = useMemo(() => {
    if (!activeClip || !pairInfo) return null;
    const clipFrom = activeClip.display?.from ?? 0;
    const local = playheadTime - clipFrom;
    const { k0, k1 } = pairInfo;
    if (local < k0.time || local > k1.time) return null;
    const span = k1.time - k0.time;
    if (span <= 0) return null;
    return (local - k0.time) / span;
  }, [activeClip, pairInfo, playheadTime]);

  // Whole-track playhead ratio for the All overview (clamped so position is visible)
  const playheadRatioTrack = useMemo(() => {
    if (!activeClip || sorted.length < 2) return null;
    const clipFrom = activeClip.display?.from ?? 0;
    const local = playheadTime - clipFrom;
    const t0 = sorted[0].time;
    const t1 = sorted[sorted.length - 1].time;
    const span = t1 - t0;
    if (span <= 0) return null;
    return Math.max(0, Math.min(1, (local - t0) / span));
  }, [activeClip, sorted, playheadTime]);

  const [viewMode, setViewMode] = useState<ViewMode>("value");
  const [eachPair, setEachPair] = useState(false);
  const [presetFilter, setPresetFilter] = useState("");
  // Compact: collapsible presets menu above everything (collapsed by default
  // for maximum graph space / working speed)
  const [presetsOpen, setPresetsOpen] = useState(false);

  const bezierReadout = useMemo(() => {
    if (!pairInfo) return null;
    const { k0, k1 } = pairInfo;
    const outH = resolveOutgoingHandle(k0);
    const inH = resolveIncomingHandle(k1);
    return formatBezier({ x1: outH[0], y1: outH[1], x2: inH[0], y2: inH[1] });
  }, [pairInfo]);

  const [copied, setCopied] = useState(false);
  const handleCopy = useCallback(async () => {
    if (!bezierReadout) return;
    try {
      await navigator.clipboard.writeText(bezierReadout);
      setCopied(true);
      setTimeout(() => setCopied(false), 1200);
    } catch {}
  }, [bezierReadout]);
  const handlePaste = useCallback(async () => {
    if (!pairInfo || !activeClip || !effectiveProperty) return;
    try {
      const text = await navigator.clipboard.readText();
      const parsed = parseBezier(text.trim());
      if (!parsed) return;
      staging.stageHandle(pairInfo.k0.id, "out", parsed.x1, parsed.y1);
      staging.stageHandle(pairInfo.k1.id, "in", parsed.x2, parsed.y2);
    } catch {}
  }, [pairInfo, activeClip, effectiveProperty, staging]);

  const activePresetId = useMemo(() => {
    if (!pairInfo) return null;
    const k0 = pairInfo.k0 as unknown as { outgoingInterpolation?: string; interpolation?: string; presetRef?: { id: string } };
    const mode = k0.outgoingInterpolation ?? k0.interpolation;
    if (mode !== "preset") return null;
    return k0.presetRef?.id ?? null;
  }, [pairInfo]);
  const activePreset = useMemo(() => (activePresetId ? getPreset(activePresetId) ?? null : null), [activePresetId]);
  const handlePresetSelect = useCallback(
    (preset: { id: string; isMonotonic?: boolean }) => {
      if ((effectiveProperty === "timeRemap" || effectiveProperty === "playbackRate") && (preset as { isMonotonic?: boolean }).isMonotonic === false) return;
      const full = getPreset(preset.id);
      if (full && (effectiveProperty === "timeRemap" || effectiveProperty === "playbackRate") && !full.isMonotonic) return;
      staging.stagePreset(preset.id, undefined, eachPair);
    },
    [staging, eachPair, effectiveProperty],
  );
  const handleParamChange = useCallback(
    (key: string, value: number) => {
      if (!activePreset) return;
      const current = (pairInfo?.k0 as unknown as { presetRef?: { params?: Record<string, number> } })?.presetRef?.params ?? {};
      const next = { ...current, [key]: value };
      if (eachPair) { for (let i = 0; i < pairCount; i++) staging.stagePresetParamsAt(next, i); }
      else staging.stagePresetParams(next);
    },
    [activePreset, pairInfo, pairCount, staging, eachPair],
  );

  const isDiscrete = def?.discrete ?? false;
  const isEmpty = discovered.length === 0;
  const storeForNodes = useKeyframeStore();
  const handleAddNode = useCallback(
    (timeMs: number, value: number) => {
      if (!clipId || !effectiveProperty || isDiscrete) return;
      if (sorted.some((k) => k.time === timeMs)) return;
      beginKeyframeEdit();
      try { storeForNodes.addKeyframe(clipId, effectiveProperty, timeMs, value as KeyValue, "linear"); }
      finally { endKeyframeEdit("add curve node"); }
    },
    [clipId, effectiveProperty, isDiscrete, sorted, storeForNodes],
  );
  const handleDeleteNode = useCallback(
    (keyframeId: string) => {
      if (!clipId || !effectiveProperty || sorted.length <= 2) return;
      const idx = sorted.findIndex((k) => k.id === keyframeId);
      if (idx <= 0 || idx >= sorted.length - 1) return;
      beginKeyframeEdit();
      try { storeForNodes.removeKeyframe(clipId, effectiveProperty, keyframeId); }
      finally { endKeyframeEdit("delete curve node"); }
    },
    [clipId, effectiveProperty, sorted, storeForNodes],
  );
  const handleNodeClick = useCallback((keyframeId: string) => {
    const idx = sorted.findIndex((k) => k.id === keyframeId);
    if (idx < 0) return;
    if (idx < sorted.length - 1) staging.setActivePairIndex(idx);
    else if (idx > 0) staging.setActivePairIndex(idx - 1);
  }, [sorted, staging]);
  const isMultiPoint = sorted.length > 2;

  if (!activeClip) {
    return (
      <div className="flex flex-col h-full min-h-0 min-w-0 w-full overflow-hidden @container bg-[#101014] rounded-lg border border-white/[0.06]">
        <div className="flex-1 min-h-0 flex flex-col items-center justify-center px-6 py-16 text-center">
          <div className="w-9 h-9 rounded-full bg-white/[0.04] border border-white/[0.06] flex items-center justify-center">
            <Diamond className="w-3.5 h-3.5 text-white/25" strokeWidth={1.6} />
          </div>
          <p className="text-[13px] font-semibold tracking-[-0.01em] text-white/70 mt-4">No clip selected</p>
          <p className="text-[11px] leading-[17px] text-white/35 max-w-[260px] mt-1.5">Select a clip to edit its curves.</p>
        </div>
      </div>
    );
  }

  const modeNote =
    viewMode === "velocity" ? "Velocity (per ms, derived) — read-only"
    : viewMode === "acceleration" ? "Acceleration (per ms², derived) — read-only"
    : viewMode === "track" ? "All keyframes — click a node to select its pair"
    : null;

  return (
    <div
      className="flex flex-col h-full min-h-0 min-w-0 w-full overflow-hidden @container bg-[#101014] rounded-lg border border-white/[0.06] select-none"
      // preventDefault kills text-selection artifacts. No stopPropagation —
      // the dblclick bubbles to ResizablePanelWrapper so double-clicking
      // inside the Curve panel expands it. The graph (add-node dblclick)
      // opts out via its own data-no-panel-toggle / stopPropagation.
      onDoubleClick={(e) => {
        e.preventDefault();
      }}
    >
      {/* Clip identity row — fixed */}
      <div className="flex items-center gap-2 px-3 h-[40px] min-h-[40px] border-b border-white/[0.06] shrink-0 min-w-0">
        <span className="w-[7px] h-[7px] rounded-full shrink-0" style={{ background: TRACK_CLIP_COLORS[activeClip.type] ?? "#353437",  }} />
        <Diamond className="w-3 h-3 shrink-0 text-white/30" strokeWidth={1.8} />
        <span className="text-[13px] font-medium tracking-[-0.01em] text-white/90 truncate flex-1 min-w-0" title={activeClip.name}>{activeClip.name}</span>
        <span className="text-[10px] font-medium tracking-[0.08em] text-white/30 uppercase shrink-0">VIDEO</span>
      </div>

      {/* Property context header — fixed */}
      <div className="flex items-center gap-2 px-2.5 py-2 border-b border-white/[0.04] shrink-0 min-w-0 min-h-[48px]">
        <div className="flex items-center gap-2 flex-1 min-w-0">
          <span className="text-[10px] tracking-[0.08em] font-medium text-white/30 uppercase shrink-0">Property</span>
          <Select value={effectiveProperty ?? undefined} onValueChange={handlePropertyChange}>
            <SelectTrigger className="h-[34px] text-[13px] flex-1 min-w-0 max-w-[220px] bg-[#09090C] border-white/[0.08] rounded-[7px] truncate">
              <SelectValue placeholder="Select property" />
            </SelectTrigger>
            <SelectContent>
              {discovered.map((d) => (
                <SelectItem key={d.path} value={d.path} className="text-[11px] max-w-[260px] truncate">
                  {d.group === "effects" ? `${d.effectName ?? d.effectId} · ${d.label}` : d.label}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
        {pairInfo && def && (
          <div className="hidden @[760px]:flex items-center gap-1.5 shrink-0 ml-1">
            <span className="flex flex-col items-start leading-none">
              <span className="text-[10px] text-white/30">From</span>
              <span className="text-[12px] tabular-nums text-white/80">{formatValue(pairInfo.k0.value, def)}</span>
            </span>
            <span className="text-white/20 mx-1 text-[11px]">→</span>
            <span className="flex flex-col items-start leading-none">
              <span className="text-[10px] text-white/30">To</span>
              <span className="text-[12px] tabular-nums text-white/80">{formatValue(pairInfo.k1.value, def)}</span>
            </span>
          </div>
        )}
        {pairCount > 1 && (
          <div className="hidden @[760px]:flex items-center gap-1 shrink-0 ml-auto">
            <button onClick={() => staging.setActivePairIndex(Math.max(0, activePairIndex - 1))} disabled={activePairIndex <= 0} aria-label="Previous pair" className="w-7 h-7 flex items-center justify-center rounded-[6px] border border-white/[0.06] bg-white/[0.02] text-white/50 hover:text-white hover:bg-white/[0.06] disabled:opacity-30 disabled:pointer-events-none transition-colors cursor-pointer">
              <ChevronLeft className="w-3.5 h-3.5" strokeWidth={2} />
            </button>
            <span className="text-[11px] tabular-nums text-white/55 min-w-[40px] text-center px-1">{activePairIndex + 1} / {pairCount}</span>
            <button onClick={() => staging.setActivePairIndex(Math.min(pairCount - 1, activePairIndex + 1))} disabled={activePairIndex >= pairCount - 1} aria-label="Next pair" className="w-7 h-7 flex items-center justify-center rounded-[6px] border border-white/[0.06] bg-white/[0.02] text-white/50 hover:text-white hover:bg-white/[0.06] disabled:opacity-30 disabled:pointer-events-none transition-colors cursor-pointer">
              <ChevronRight className="w-3.5 h-3.5" strokeWidth={2} />
            </button>
          </div>
        )}
      </div>

      {isDiscrete && effectiveProperty ? (
        <div className="mx-2.5 mt-2 rounded-[7px] border border-amber-500/20 bg-amber-500/5 px-2.5 py-1.5 text-[10px] leading-relaxed text-amber-200/70 shrink-0">Hold — easing unavailable for discrete properties.</div>
      ) : isEmpty ? (
        // Empty state — §30-34: centered, 20px stroke icon, no overlap, no fake graph
        <div className="flex-1 min-h-0 min-w-0 flex flex-col items-center justify-center px-6 py-8 overflow-hidden">
          <div className="flex flex-col items-center text-center max-w-[220px] @[760px]:max-w-[300px] w-full">
            <svg width={20} height={20} viewBox="0 0 20 20" fill="none" className="mb-3.5" aria-hidden>
              <path d="M3 16 L3 4 M3 16 L16 16" stroke="rgba(255,255,255,0.30)" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" />
              <circle cx={5.5} cy={12.5} r={1.3} fill="rgba(255,255,255,0.35)" />
              <circle cx={10} cy={8} r={1.3} fill="rgba(255,255,255,0.35)" />
              <circle cx={14.5} cy={11.5} r={1.3} fill="rgba(255,255,255,0.35)" />
              <path d="M5.5 12.5 C7.5 10.5 8.5 9 10 8 C11.8 6.9 13 10.7 14.5 11.5" stroke="#A78BFA" strokeWidth={1.25} fill="none" strokeLinecap="round" opacity={0.9} />
            </svg>
            <p className="text-[13px] font-semibold tracking-[-0.01em] text-white/85 leading-tight">No animated properties<br />on this clip</p>
            <p className="text-[11px] leading-[17px] text-white/35 mt-2">Enable keyframing on any property (at least two keyframes) to edit its curve.</p>
            <button
              onClick={() => {
                // Open the Keyframes tab focused on a Motion property so the
                // user can start adding keyframes immediately (TransitionPanel
                // listens for focus requests and switches tabs).
                requestKeyframePanelFocus(activeClip.id, discovered[0]?.path ?? "positionX");
              }}
              className="mt-4 h-[32px] px-4 rounded-[7px] border border-[#A78BFA]/40 bg-transparent text-[12px] font-medium text-[#C4B2FF] hover:bg-[#A78BFA]/10 hover:border-[#A78BFA]/60 transition-colors cursor-pointer"
            >
              Add Keyframes
            </button>
          </div>
        </div>
      ) : (
        <>
          {/* SCROLLABLE MIDDLE — everything between header and footer; nothing tucked */}
          <div className="flex-1 min-h-0 overflow-y-auto no-scrollbar">
            {/* Compact: collapsible Presets menu above everything (speed of working) */}
            {!isDiscrete && pairCount > 0 && (
              <div className="@[760px]:hidden border-b border-white/[0.04] shrink-0">
                <button
                  onClick={() => setPresetsOpen((v) => !v)}
                  aria-expanded={presetsOpen}
                  className="flex w-full items-center gap-1.5 px-2.5 h-8 text-[10px] tracking-[0.08em] font-medium text-white/35 hover:text-white/60 hover:bg-white/[0.02] transition-colors cursor-pointer"
                >
                  {presetsOpen ? <ChevronDown className="w-3 h-3 opacity-60" /> : <ChevronRight className="w-3 h-3 opacity-60" />}
                  <span className="uppercase">Presets</span>
                  <span className="ml-auto text-[9px] tabular-nums text-white/20">{presetsOpen ? "hide" : "show"}</span>
                </button>
                {presetsOpen && (
                  <div className="border-t border-white/[0.04]">
                    <PresetRail activePresetId={activePresetId} onSelectPreset={handlePresetSelect} filter={presetFilter} onFilterChange={setPresetFilter} />
                  </div>
                )}
              </div>
            )}

            {/* Mode segmented — Value | Velocity | Acceleration | All (overview) */}
            {pairInfo && def && (
              <div className="flex items-center justify-between gap-2 px-2.5 py-1.5 border-b border-white/[0.04] sticky top-0 z-10 bg-[#101014]">
                <div className="flex items-center rounded-[7px] border border-white/[0.06] bg-white/[0.03] p-0.5 h-8 w-full max-w-[340px]">
                  {MODES.map((m) => {
                    const active = viewMode === m.id;
                    return (
                      <button
                        key={m.id}
                        onClick={() => setViewMode(m.id)}
                        className={cn(
                          "flex-1 min-w-0 h-7 rounded-[5px] text-[10px] @[420px]:text-[11px] font-medium tracking-wide transition-colors cursor-pointer truncate px-1",
                          active
                            ? m.id === "value"
                              ? "bg-[#A78BFA] text-[#1B1430] shadow-none"
                              : "bg-white/[0.10] text-white/90"
                            : "bg-transparent text-white/40 hover:text-white/70",
                        )}
                      >
                        <span className="hidden @[420px]:inline">{m.label}</span>
                        <span className="@[420px]:hidden">{m.short}</span>
                      </button>
                    );
                  })}
                </div>
                {modeNote && <span className="hidden @[760px]:inline text-[10px] tracking-wide text-white/25 shrink-0 truncate">{modeNote}</span>}
              </div>
            )}
            {modeNote && <p className="@[760px]:hidden text-[9px] tracking-wide text-white/25 text-center pt-1.5 px-2.5">{modeNote}</p>}

            {/* Workspace — expanded: graph bottom aligns with the 3rd preset row
                (row height 340 = preset column content ≈ 50+34+30+224 → symmetry);
                compact: graph over collapsible presets above */}
            <div className="grid grid-cols-1 @[760px]:grid-cols-[minmax(0,1fr)_minmax(268px,34%)] min-w-0 @[760px]:h-[340px]">
              {/* Graph — fills the row in expanded so bottoms align symmetrically */}
              <div className="min-w-0 min-h-0 flex flex-col p-2 @[760px]:p-2.5">
                <div className="h-[190px] @[760px]:h-full min-h-[150px] min-w-0">
                  <CurveGraph
                    track={staging.displayTrack}
                    activePairIndex={activePairIndex}
                    onHandleDrag={staging.stageHandle}
                    playheadRatio={playheadRatio}
                    playheadRatioTrack={playheadRatioTrack}
                    viewMode={viewMode}
                    multiPoint={isMultiPoint}
                    onAddNode={handleAddNode}
                    onDeleteNode={handleDeleteNode}
                    onNodeClick={handleNodeClick}
                  />
                </div>
              </div>

              {/* Preset rail — expanded side column only (compact uses the collapsible above) */}
              {!isDiscrete && pairCount > 0 && (
                <div className="hidden @[760px]:flex min-w-0 min-h-0 flex-col border-l border-white/[0.06] overflow-hidden bg-[#0B0B0E]/20">
                  <PresetRail activePresetId={activePresetId} onSelectPreset={handlePresetSelect} filter={presetFilter} onFilterChange={setPresetFilter} />
                </div>
              )}
            </div>

            {/* Bezier readout — always visible */}
            {pairInfo && bezierReadout && (
              <div className="flex items-center gap-2 px-2.5 py-2 border-t border-white/[0.04] min-w-0">
                <span className="text-[11px] font-medium text-white/60 shrink-0 truncate">Selected: {activePreset?.name ?? "Custom"}</span>
                <code className="flex-1 min-w-0 text-[11px] tabular-nums tracking-wide text-white/55 truncate bg-[#09090C] border border-white/[0.06] rounded-[6px] px-2 py-1 font-mono">{bezierReadout}</code>
                <button onClick={handleCopy} aria-label="Copy bezier" className="w-7 h-7 flex items-center justify-center rounded-[6px] border border-white/[0.06] bg-white/[0.02] text-white/40 hover:text-white hover:bg-white/[0.06] transition-colors shrink-0 cursor-pointer"><Copy className="w-3 h-3" strokeWidth={1.75} /></button>
                <button onClick={handlePaste} aria-label="Paste bezier" className="w-7 h-7 flex items-center justify-center rounded-[6px] border border-white/[0.06] bg-white/[0.02] text-white/40 hover:text-white hover:bg-white/[0.06] transition-colors shrink-0 cursor-pointer"><ClipboardPaste className="w-3 h-3" strokeWidth={1.75} /></button>
                {copied && <span className="text-[10px] text-emerald-400 shrink-0">Copied</span>}
              </div>
            )}

            {/* Curve shape sliders — time/speed control of the curve itself */}
            {pairInfo && !isDiscrete && (
              <div className="px-2.5 pb-2 min-w-0">
                <CurveShapeControls k0={pairInfo.k0} k1={pairInfo.k1} onHandleDrag={staging.stageHandle} disabled={false} />
              </div>
            )}

            {/* Preset params — family-aware */}
            {activePreset && activePreset.params.length > 0 && (
              <div className="px-2.5 pb-2 min-w-0">
                <ParamStrip preset={activePreset} params={(pairInfo?.k0 as unknown as { presetRef?: { params?: Record<string, number> } })?.presetRef?.params} onParamChange={handleParamChange} disabled={isDiscrete} />
              </div>
            )}

            {/* Each Pair */}
            {pairCount > 1 && (
              <div className="flex items-center gap-2 px-2.5 py-2 border-t border-white/[0.04] min-w-0">
                <label className="flex items-center gap-1.5 cursor-pointer select-none min-w-0">
                  <input type="checkbox" checked={eachPair} onChange={(e) => setEachPair(e.target.checked)} className="size-4 rounded-[4px] border-white/20 bg-transparent accent-[#A78BFA] shrink-0" />
                  <span className="text-[12px] tracking-wide text-white/60 truncate">Apply to each pair</span>
                </label>
                <span className="text-[10px] tabular-nums text-white/25 shrink-0">{eachPair ? `${pairCount} pairs` : `pair ${activePairIndex + 1} of ${pairCount}`}</span>
              </div>
            )}
          </div>
        </>
      )}

      {/* Footer — fixed, never scrolls away */}
      <div className="flex items-center justify-between gap-2 px-2.5 h-[50px] min-h-[50px] border-t border-white/[0.06] shrink-0 bg-[#101014] min-w-0">
        <div className="flex items-center gap-1.5 min-w-0">
          <Button variant="ghost" size="sm" className="h-[34px] text-[12px] px-2.5 text-white/50 hover:text-white/80 font-medium shrink-0" onClick={staging.resetToCommitted} disabled={!staging.hasStaged}><RotateCcw className="w-3 h-3 mr-1" strokeWidth={1.75} />Reset</Button>
          <Button variant="ghost" size="sm" className="h-[34px] text-[12px] px-2.5 text-white/50 hover:text-white/80 font-medium shrink-0" onClick={staging.revert} disabled={!staging.hasStaged}>Revert</Button>
        </div>
        <Button size="sm" className={cn("h-[34px] text-[12px] px-4 font-semibold rounded-[7px] gap-1.5 shrink-0", staging.hasStaged ? "bg-[#A78BFA] hover:bg-[#B4A0FB] text-[#1B1430]" : "bg-white/[0.06] text-white/30")} onClick={() => staging.commit("curve edit")} disabled={!staging.hasStaged}><Check className="w-3.5 h-3.5" strokeWidth={2} />Apply</Button>
      </div>
    </div>
  );
};

const TRACK_CLIP_COLORS: Record<string, string> = { video: "#8B6FE8", audio: "#54B989", text: "#7c5cff", caption: "#a3a3a3", image: "#7c5cff" };
export default CurveTab;
