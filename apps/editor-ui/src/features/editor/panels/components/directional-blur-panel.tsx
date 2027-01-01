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

const DirectionalBlurPanel: React.FC<Props> = ({ effect, clipId, onRemove }) => {
  const dispatch = useEngineDispatch();
  const canvasSize = useEngineSelector(selectCanvasSize);
  const { hasKeyframes, addKeyframe } = useKeyframeStore();
  const effectDef = getEffectDef(effect.kind);
  const isMuted = !!effect.params?.__muted;
  const angle: number = (effect.params?.angle as number) ?? 0;
  const blurLength: number = (effect.params?.blurLength as number) ?? 10;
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
      endEffectDrag("directional blur unmounted mid-drag");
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
          title={isMuted ? "Enable Directional Blur" : "Disable Directional Blur"}>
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
          {/* Direction */}
          <div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
            <ParamStopwatch
              atPlayhead={atPlayhead("angle")}
              animated={isAnim("angle")}
              onAdd={() => addKf("angle", shownNum("angle", angle))}
              onRemove={() => rmKf("angle")}
            />
            <span className="text-[9px] text-muted-foreground flex-none truncate">Direction</span>
            <div className="flex-1 min-w-0">
              <Slider value={[shownNum("angle", angle)]} min={0} max={360} step={1}
                onValueChange={([v]) => { if (!isMuted) { update("angle", v); tickEffectDrag(); } }}
                onPointerDown={() => beginEffectDrag()}
                onValueCommit={() => endEffectDrag("directional blur angle")}
                disabled={isMuted} className="h-0.5" />
            </div>
            <Input type="number" value={shownNum("angle", angle).toFixed(1)} min={0} max={360} step={1}
              onChange={(e) => { if (!isMuted) { const v = parseFloat(e.target.value); if (!isNaN(v)) update("angle", Math.max(0, Math.min(360, v))); } }}
              disabled={isMuted} className="w-12 h-4 px-0.5 text-[10px] text-center bg-transparent border-border/40 shrink-0" />
            <button onClick={() => update("angle", 0)}
              className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
              title="Reset Direction">
              <RotateCcw className="w-2 h-2" />
            </button>
          </div>

          {/* Blur Length */}
          <div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
            <ParamStopwatch
              atPlayhead={atPlayhead("blurLength")}
              animated={isAnim("blurLength")}
              onAdd={() => addKf("blurLength", shownNum("blurLength", blurLength))}
              onRemove={() => rmKf("blurLength")}
            />
            <span className="text-[9px] text-muted-foreground flex-none truncate">Blur Length</span>
            <div className="flex-1 min-w-0">
              <Slider value={[shownNum("blurLength", blurLength)]} min={0} max={200} step={1}
                onValueChange={([v]) => { if (!isMuted) { update("blurLength", v); tickEffectDrag(); } }}
                onPointerDown={() => beginEffectDrag()}
                onValueCommit={() => endEffectDrag("directional blur length")}
                disabled={isMuted} className="h-0.5" />
            </div>
            <Input type="number" value={shownNum("blurLength", blurLength).toFixed(1)} min={0} max={200} step={1}
              onChange={(e) => { if (!isMuted) { const v = parseFloat(e.target.value); if (!isNaN(v)) update("blurLength", Math.max(0, Math.min(200, v))); } }}
              disabled={isMuted} className="w-12 h-4 px-0.5 text-[10px] text-center bg-transparent border-border/40 shrink-0" />
            <button onClick={() => update("blurLength", 10)}
              className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
              title="Reset Blur Length">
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

export default DirectionalBlurPanel;
