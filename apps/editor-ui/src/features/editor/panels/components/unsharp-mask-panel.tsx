"use client";

import React, { useCallback, useState, useRef, useEffect } from "react";
import { Slider } from "@/components/ui/slider";
import { Input } from "@/components/ui/input";
import {
  ChevronDown, ChevronRight, RotateCcw, Trash2, MoreHorizontal,
} from "@/components/shared/premium-lucide";
import { cn } from "@/lib/utils";
import type { AppliedEffect } from "../../data/video-effects";
import { getEffectDef } from "../../data/video-effects";
import { useEngineDispatch } from "../../engine/engine-provider";
import { useKeyframeStore } from "../../store/use-keyframe-store";
import { useEffectParamKeyframes, ParamStopwatch } from "./effect-keyframe-control";
import EffectMaskEditor from "./effect-mask-editor";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectCanvasSize } from "../../engine/selectors";
import {
  beginEffectDrag,
  endEffectDrag,
  tickEffectDrag,
} from "../../player/effect-drag";

interface Props { effect: AppliedEffect; clipId: string; onRemove: () => void; }

const UnsharpMaskPanel: React.FC<Props> = ({ effect, clipId, onRemove }) => {
  const dispatch = useEngineDispatch();
  const canvasSize = useEngineSelector(selectCanvasSize);
  const { hasKeyframes, addKeyframe } = useKeyframeStore();
  const effectDef = getEffectDef(effect.kind);
  const isMuted = !!effect.params?.__muted;
  const amount: number = (effect.params?.amount as number) ?? 0;
  const radius: number = (effect.params?.radius as number) ?? 1.0;
  const threshold: number = (effect.params?.threshold as number) ?? 0;
  const [collapsed, setCollapsed] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!menuOpen) return;
    const h = (e: MouseEvent) => { if (menuRef.current && !menuRef.current.contains(e.target as Node)) setMenuOpen(false); };
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, [menuOpen]);

  // Unmount mid-drag must not leak the gesture (batch + flag).
  useEffect(() => {
    return () => {
      endEffectDrag("unsharp mask unmounted mid-drag");
    };
  }, []);

  const kf = useEffectParamKeyframes(clipId, effect);

  const update = useCallback((k: string, v: any) => {
    kf.updateEffectParam(k, v);
  }, [clipId, effect, dispatch, kf]);

  const resetAll = useCallback(() => {
    if (!effectDef) return;
    const d: Record<string, any> = {};
    for (const c of effectDef.controls) d[c.key] = c.default;
    d.maskEnabled = false; d.maskType = "none"; d.maskFeather = 0; d.maskOpacity = 100; d.maskExpansion = 0; d.maskInvert = false;
    dispatch({ type: "UPDATE_EFFECT", payload: { clipId, effectId: effect.id, params: d } });
  }, [clipId, effect, effectDef, dispatch]);

  const key = kf.propertyId;
  const isAnim = kf.isAnimated;
  // Position-aware diamond + evaluated display values (Premiere semantics).
  const atPlayhead = (p: string) => !!kf.keyframeAtPlayhead(p);
  const shownNum = (p: string, fallback: number): number => {
    if (!isAnim(p)) return fallback;
    const v = kf.displayValue(p, fallback);
    return typeof v === "number" && Number.isFinite(v) ? v : fallback;
  };
  const addKf = (p: string, v: number) => kf.addAtPlayhead(p, v);
  const rmKf = (p: string) => kf.removeAtPlayhead(p);

  if (!effectDef) return null;

  return (
    <div className={cn("border-b border-border/20 last:border-b-0", isMuted && "opacity-50")}>
      {/* Header */}
      <div className="flex items-center gap-1 px-1.5 py-1">
        <button onClick={() => setCollapsed(!collapsed)} title={collapsed ? "Expand" : "Collapse"}
          className="w-4 h-4 flex items-center justify-center rounded hover:bg-white/10 text-muted-foreground hover:text-foreground transition-colors shrink-0">
          {collapsed ? <ChevronRight className="w-3 h-3" /> : <ChevronDown className="w-3 h-3" />}
        </button>
        <button onClick={() => update("__muted", !isMuted)}
          className={cn("text-[8px] font-bold px-1 py-0.5 rounded transition-colors shrink-0",
            isMuted ? "text-muted-foreground/40 line-through" : "text-foreground hover:text-white")}
          title={isMuted ? "Enable Unsharp Mask" : "Disable Unsharp Mask"}>
          FX
        </button>
        <span className="text-[9px] font-medium flex-1 text-muted-foreground/90 truncate">{effectDef.name}</span>
        <div className="relative" ref={menuRef}>
          <button onClick={() => setMenuOpen(!menuOpen)}
            className="w-4 h-4 flex items-center justify-center text-muted-foreground/50 hover:text-white transition-colors shrink-0"
            title="Effect options">
            <MoreHorizontal className="w-3 h-3" />
          </button>
          {menuOpen && (
            <div className="absolute right-0 top-5 z-50 bg-popover border border-border/40 rounded shadow-lg py-0.5 min-w-[100px]">
              <button onClick={() => { resetAll(); setMenuOpen(false); }}
                className="flex items-center gap-1.5 w-full px-2 py-1 text-[9px] text-muted-foreground hover:text-white hover:bg-white/10 transition-colors">
                <RotateCcw className="w-2.5 h-2.5" /> Reset
              </button>
              <button onClick={() => { onRemove(); setMenuOpen(false); }}
                className="flex items-center gap-1.5 w-full px-2 py-1 text-[9px] text-red-400 hover:text-red-300 hover:bg-white/10 transition-colors">
                <Trash2 className="w-2.5 h-2.5" /> Remove
              </button>
            </div>
          )}
        </div>
      </div>

      {/* Parameters */}
      {!collapsed && (
        <div className="pb-1 space-y-0.5">
          {/* Amount */}
          <div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
            <ParamStopwatch
              atPlayhead={atPlayhead("amount")}
              animated={isAnim("amount")}
              onAdd={() => addKf("amount", shownNum("amount", amount))}
              onRemove={() => rmKf("amount")}
            />
            <span className="text-[9px] text-muted-foreground flex-none truncate">Amount</span>
            <div className="flex-1 min-w-0">
              <Slider value={[shownNum("amount", amount)]} min={0} max={500} step={1}
                onValueChange={([v]) => { if (!isMuted) { update("amount", v); tickEffectDrag(); } }}
                onPointerDown={() => beginEffectDrag()}
                onValueCommit={() => endEffectDrag("unsharp amount")}
                disabled={isMuted} className="h-0.5" />
            </div>
            <Input type="number" value={shownNum("amount", amount).toFixed(1)} min={0} max={500} step={1}
              onChange={(e) => { if (!isMuted) { const v = parseFloat(e.target.value); if (!isNaN(v)) update("amount", Math.max(0, Math.min(500, v))); } }}
              disabled={isMuted} className="w-12 h-4 px-0.5 text-[10px] text-center bg-transparent border-border/40 shrink-0" />
            <button onClick={() => update("amount", 0)}
              className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
              title="Reset Amount">
              <RotateCcw className="w-2 h-2" />
            </button>
          </div>

          {/* Radius */}
          <div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
            <ParamStopwatch
              atPlayhead={atPlayhead("radius")}
              animated={isAnim("radius")}
              onAdd={() => addKf("radius", shownNum("radius", radius))}
              onRemove={() => rmKf("radius")}
            />
            <span className="text-[9px] text-muted-foreground flex-none truncate">Radius</span>
            <div className="flex-1 min-w-0">
              <Slider value={[shownNum("radius", radius)]} min={0.1} max={64} step={0.1}
                onValueChange={([v]) => { if (!isMuted) { update("radius", v); tickEffectDrag(); } }}
                onPointerDown={() => beginEffectDrag()}
                onValueCommit={() => endEffectDrag("unsharp radius")}
                disabled={isMuted} className="h-0.5" />
            </div>
            <Input type="number" value={shownNum("radius", radius).toFixed(3)} min={0.1} max={64} step={0.1}
              onChange={(e) => { if (!isMuted) { const v = parseFloat(e.target.value); if (!isNaN(v)) update("radius", Math.max(0.1, Math.min(64, v))); } }}
              disabled={isMuted} className="w-14 h-4 px-0.5 text-[10px] text-center bg-transparent border-border/40 shrink-0" />
            <button onClick={() => update("radius", 1.0)}
              className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
              title="Reset Radius">
              <RotateCcw className="w-2 h-2" />
            </button>
          </div>

          {/* Threshold */}
          <div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
            <ParamStopwatch
              atPlayhead={atPlayhead("threshold")}
              animated={isAnim("threshold")}
              onAdd={() => addKf("threshold", shownNum("threshold", threshold))}
              onRemove={() => rmKf("threshold")}
            />
            <span className="text-[9px] text-muted-foreground flex-none truncate">Threshold</span>
            <div className="flex-1 min-w-0">
              <Slider value={[shownNum("threshold", threshold)]} min={0} max={255} step={1}
                onValueChange={([v]) => { if (!isMuted) { update("threshold", v); tickEffectDrag(); } }}
                onPointerDown={() => beginEffectDrag()}
                onValueCommit={() => endEffectDrag("unsharp threshold")}
                disabled={isMuted} className="h-0.5" />
            </div>
            <Input type="number" value={shownNum("threshold", threshold).toFixed(2)} min={0} max={255} step={1}
              onChange={(e) => { if (!isMuted) { const v = parseFloat(e.target.value); if (!isNaN(v)) update("threshold", Math.max(0, Math.min(255, v))); } }}
              disabled={isMuted} className="w-14 h-4 px-0.5 text-[10px] text-center bg-transparent border-border/40 shrink-0" />
            <button onClick={() => update("threshold", 0)}
              className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
              title="Reset Threshold">
              <RotateCcw className="w-2 h-2" />
            </button>
          </div>

          {/* Mask Section */}
          <EffectMaskEditor
            effect={effect}
            clipId={clipId}
            canvasWidth={canvasSize?.width ?? 1920}
            canvasHeight={canvasSize?.height ?? 1080}
            onUpdate={update}
            disabled={isMuted}
          />
        </div>
      )}
    </div>
  );
};

export default UnsharpMaskPanel;
