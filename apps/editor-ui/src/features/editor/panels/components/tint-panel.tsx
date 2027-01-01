"use client";

import React, { useCallback, useState, useRef, useEffect } from "react";
import { Slider } from "@/components/ui/slider";
import { Input } from "@/components/ui/input";
import {
  ChevronDown,
  ChevronRight,
  RotateCcw,
  Trash2,
  Pipette,
  MoreHorizontal,
} from "@/components/shared/premium-lucide";
import { cn } from "@/lib/utils";
import type { AppliedEffect } from "../../data/video-effects";
import { getEffectDef } from "../../data/video-effects";
import { useEngineDispatch } from "../../engine/engine-provider";
import { useKeyframeStore } from "../../store/use-keyframe-store";
import { useEffectParamKeyframes, ParamStopwatch } from "./effect-keyframe-control";
import { PresetDropdown } from "./preset-dropdown";
import EffectMaskEditor from "./effect-mask-editor";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectCanvasSize } from "../../engine/selectors";
import {
  beginEffectDrag,
  endEffectDrag,
  tickEffectDrag,
} from "../../player/effect-drag";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface TintPanelProps {
  effect: AppliedEffect;
  clipId: string;
  onRemove: () => void;
}

// ---------------------------------------------------------------------------
// Color Swatch + Eyedropper row
// ---------------------------------------------------------------------------

const ColorParamRow: React.FC<{
  label: string;
  color: string;
  isMuted: boolean;
  onColorChange: (hex: string) => void;
  onReset: () => void;
  animated: boolean;
  atPlayhead: boolean;
  onAddKeyframe: () => void;
  onRemoveKeyframe: () => void;
}> = ({ label, color, isMuted, onColorChange, onReset, animated, atPlayhead, onAddKeyframe, onRemoveKeyframe }) => {
  const handleEyedropper = useCallback(async () => {
    if (!("EyeDropper" in window)) {
      alert("Eyedropper requires Chrome or Edge");
      return;
    }
    try {
      const eyeDropper = new (window as any).EyeDropper();
      const result = await eyeDropper.open();
      const hex = result.sRGBHex || "#000000";
      onColorChange(hex);
    } catch {
      // user cancelled
    }
  }, [onColorChange]);

  return (
    <div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
      <ParamStopwatch
        atPlayhead={atPlayhead}
        animated={animated}
        onAdd={onAddKeyframe}
        onRemove={onRemoveKeyframe}
      />

      <span className="text-[9px] text-muted-foreground flex-1 truncate">
        {label}
      </span>

      <div className="flex items-center gap-0.5 shrink-0">
        {/* Color swatch */}
        <div className="relative">
          <input
            type="color"
            value={color}
            onChange={(e) => !isMuted && onColorChange(e.target.value)}
            disabled={isMuted}
            className="w-5 h-4 rounded cursor-pointer border border-border/40 disabled:opacity-50"
            style={{ padding: 0 }}
          />
        </div>

        {/* Eyedropper */}
        <button
          onClick={handleEyedropper}
          disabled={isMuted}
          className="w-4 h-4 flex items-center justify-center text-muted-foreground/60 hover:text-white transition-colors disabled:opacity-50"
          title="Sample color from screen"
        >
          <Pipette className="w-2.5 h-2.5" />
        </button>

        {/* Reset (appears on hover) */}
        <button
          onClick={onReset}
          className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
          title={`Reset ${label}`}
        >
          <RotateCcw className="w-2 h-2" />
        </button>
      </div>
    </div>
  );
};

// ---------------------------------------------------------------------------
// Amount row — slider + numeric %
// ---------------------------------------------------------------------------

const AmountRow: React.FC<{
  value: number;
  isMuted: boolean;
  onChange: (v: number) => void;
  onReset: () => void;
  animated: boolean;
  atPlayhead: boolean;
  onAddKeyframe: () => void;
  onRemoveKeyframe: () => void;
}> = ({ value, isMuted, onChange, onReset, animated, atPlayhead, onAddKeyframe, onRemoveKeyframe }) => {
  const [localValue, setLocalValue] = useState(value);
  const isDraggingRef = useRef(false);
  const rafRef = useRef<number | null>(null);

  useEffect(() => {
    if (!isDraggingRef.current) {
      setLocalValue(value);
    }
  }, [value]);

  useEffect(() => {
    return () => {
      if (rafRef.current) cancelAnimationFrame(rafRef.current);
      // Unmount mid-drag must not leak the gesture (batch + flag).
      endEffectDrag("tint slider unmounted mid-drag");
    };
  }, []);

  const handleChange = (v: number) => {
    isDraggingRef.current = true;
    setLocalValue(v);
    if (rafRef.current) cancelAnimationFrame(rafRef.current);
    rafRef.current = requestAnimationFrame(() => {
      onChange(v);
      // Preview follow for the gesture (batch holds the native revision
      // flat, so this rev-less tick moves the image with the slider).
      tickEffectDrag();
    });
  };

  return (
    <div
      className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group"
      onPointerUp={() => { isDraggingRef.current = false; endEffectDrag("tint slider"); }}
      onPointerLeave={() => { isDraggingRef.current = false; endEffectDrag("tint slider"); }}
    >
      <ParamStopwatch
        atPlayhead={atPlayhead}
        animated={animated}
        onAdd={onAddKeyframe}
        onRemove={onRemoveKeyframe}
      />

      <span className="text-[9px] text-muted-foreground flex-none truncate">
        Amount to Tint
      </span>

      <div className="flex-1 min-w-0">
        <Slider
          value={[localValue]}
          min={0}
          max={100}
          step={1}
          onValueChange={([v]) => !isMuted && handleChange(v)}
          // One drag = one undo entry (batch opened here, closed on the
          // row's pointer-up/leave above) + preview follow (ticks).
          onPointerDown={() => beginEffectDrag()}
          disabled={isMuted}
          className="h-0.5"
        />
      </div>

      <Input
        type="number"
        value={Math.round(localValue)}
        min={0}
        max={100}
        step={1}
        onChange={(e) => {
          if (isMuted) return;
          const v = parseInt(e.target.value, 10);
          if (!isNaN(v)) handleChange(Math.min(100, Math.max(0, v)));
        }}
        disabled={isMuted}
        className="w-10 h-4 px-0.5 text-[10px] text-center bg-transparent border-border/40 shrink-0"
      />

      <span className="text-[9px] text-muted-foreground w-2 shrink-0">%</span>

      {/* Reset */}
      <button
        onClick={onReset}
        className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
        title="Reset Amount to Tint"
      >
        <RotateCcw className="w-2 h-2" />
      </button>
    </div>
  );
};

// ---------------------------------------------------------------------------
// Main TintPanel
// ---------------------------------------------------------------------------

const TintPanel: React.FC<TintPanelProps> = ({ effect, clipId, onRemove }) => {
  const engineDispatch = useEngineDispatch();
  const canvasSize = useEngineSelector(selectCanvasSize);
  const { hasKeyframes, addKeyframe, removeKeyframe } = useKeyframeStore();
  const kf = useEffectParamKeyframes(clipId, effect);

  const effectDef = getEffectDef(effect.kind);
  const isMuted = !!effect.params?.__muted;

  // Current values
  const mapBlack: string = (effect.params?.mapBlack as string) ?? "#000000";
  const mapWhite: string = (effect.params?.mapWhite as string) ?? "#ffffff";
  const tintAmount: number = (effect.params?.tintAmount as number) ?? 100;

  const [collapsed, setCollapsed] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);

  // Close menu on outside click
  useEffect(() => {
    if (!menuOpen) return;
    const handler = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [menuOpen]);

  // --- Param update helper ---
  const updateParam = useCallback(
    (key: string, value: string | number | boolean) => {
      kf.updateEffectParam(key, value);
    },
    [clipId, effect, engineDispatch, kf]
  );

  // --- FX toggle ---
  const handleToggleMute = useCallback(() => {
    updateParam("__muted", !isMuted);
  }, [isMuted, updateParam]);

  // --- Reset all ---
  const handleResetAll = useCallback(() => {
    if (!effectDef) return;
    const defaults: Record<string, number | string | boolean> = {};
    for (const ctrl of effectDef.controls) {
      defaults[ctrl.key] = ctrl.default;
    }
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: { clipId, effectId: effect.id, params: defaults },
    });
  }, [clipId, effect, effectDef, engineDispatch]);

  // --- Preset apply ---
  const handleApplyPreset = useCallback(
    (params: Record<string, unknown>) => {
      engineDispatch({
        type: "UPDATE_EFFECT",
        // Deep-clone: nested-section presets (FX-2) must not share identity.
        payload: { clipId, effectId: effect.id, params: JSON.parse(JSON.stringify(params)) },
      });
    },
    [clipId, effect, engineDispatch]
  );

  // --- Keyframe helpers (generic, registry-driven — spec Phase 10) ---
  const effectKey = kf.propertyId;
  const isAnimated = kf.isAnimated;
  // Position-aware diamond + evaluated display values (Premiere semantics).
  const atPlayhead = (prop: string) => !!kf.keyframeAtPlayhead(prop);
  const shownNum = (prop: string, fallback: number): number => {
    if (!isAnimated(prop)) return fallback;
    const v = kf.displayValue(prop, fallback);
    return typeof v === "number" && Number.isFinite(v) ? v : fallback;
  };
  const shownStr = (prop: string, fallback: string): string => {
    if (!isAnimated(prop)) return fallback;
    const v = kf.displayValue(prop, fallback);
    return typeof v === "string" ? v : fallback;
  };

  if (!effectDef) return null;

  return (
    <div className={cn("border-b border-border/20 last:border-b-0", isMuted && "opacity-50")}>
      {/* ─── Header Row ─── */}
      <div className="flex items-center gap-1 px-1.5 py-1">
        {/* Collapse toggle */}
        <button
          onClick={() => setCollapsed(!collapsed)}
          title={collapsed ? "Expand" : "Collapse"}
          className="w-4 h-4 flex items-center justify-center rounded hover:bg-white/10 text-muted-foreground hover:text-foreground transition-colors shrink-0"
        >
          {collapsed ? (
            <ChevronRight className="w-3 h-3" />
          ) : (
            <ChevronDown className="w-3 h-3" />
          )}
        </button>

        {/* FX toggle */}
        <button
          onClick={handleToggleMute}
          className={cn(
            "text-[8px] font-bold px-1 py-0.5 rounded transition-colors shrink-0",
            isMuted
              ? "text-muted-foreground/40 line-through"
              : "text-foreground hover:text-white"
          )}
          title={isMuted ? "Enable Tint" : "Disable Tint"}
        >
          FX
        </button>

        {/* Effect name */}
        <span className="text-[9px] font-medium flex-1 text-muted-foreground/90 truncate">
          {effectDef.name}
        </span>

        {/* Preset dropdown */}
        <PresetDropdown
          effect={effect}
          clipId={clipId}
          onApplyPreset={handleApplyPreset}
        />

        {/* Menu (Reset / Remove) */}
        <div className="relative" ref={menuRef}>
          <button
            onClick={() => setMenuOpen(!menuOpen)}
            className="w-4 h-4 flex items-center justify-center text-muted-foreground/50 hover:text-white transition-colors shrink-0"
            title="Effect options"
          >
            <MoreHorizontal className="w-3 h-3" />
          </button>

          {menuOpen && (
            <div className="absolute right-0 top-5 z-50 bg-popover border border-border/40 rounded shadow-lg py-0.5 min-w-[100px]">
              <button
                onClick={() => { handleResetAll(); setMenuOpen(false); }}
                className="flex items-center gap-1.5 w-full px-2 py-1 text-[9px] text-muted-foreground hover:text-white hover:bg-white/10 transition-colors"
              >
                <RotateCcw className="w-2.5 h-2.5" />
                Reset
              </button>
              <button
                onClick={() => { onRemove(); setMenuOpen(false); }}
                className="flex items-center gap-1.5 w-full px-2 py-1 text-[9px] text-red-400 hover:text-red-300 hover:bg-white/10 transition-colors"
              >
                <Trash2 className="w-2.5 h-2.5" />
                Remove
              </button>
            </div>
          )}
        </div>
      </div>

      {/* ─── Parameters ─── */}
      {!collapsed && (
        <div className="pb-1 space-y-0.5">
          {/* Map Black To */}
          <ColorParamRow
            label="Map Black To"
            color={shownStr("mapBlack", mapBlack)}
            isMuted={isMuted}
            onColorChange={(hex) => updateParam("mapBlack", hex)}
            onReset={() => updateParam("mapBlack", "#000000")}
            animated={isAnimated("mapBlack")}
            atPlayhead={atPlayhead("mapBlack")}
            onAddKeyframe={() => kf.addAtPlayhead("mapBlack", shownStr("mapBlack", mapBlack))}
            onRemoveKeyframe={() => kf.removeAtPlayhead("mapBlack")}
          />

          {/* Map White To */}
          <ColorParamRow
            label="Map White To"
            color={shownStr("mapWhite", mapWhite)}
            isMuted={isMuted}
            onColorChange={(hex) => updateParam("mapWhite", hex)}
            onReset={() => updateParam("mapWhite", "#ffffff")}
            animated={isAnimated("mapWhite")}
            atPlayhead={atPlayhead("mapWhite")}
            onAddKeyframe={() => kf.addAtPlayhead("mapWhite", shownStr("mapWhite", mapWhite))}
            onRemoveKeyframe={() => kf.removeAtPlayhead("mapWhite")}
          />

          {/* Amount to Tint */}
          <AmountRow
            value={shownNum("tintAmount", tintAmount)}
            isMuted={isMuted}
            onChange={(v) => updateParam("tintAmount", v)}
            onReset={() => updateParam("tintAmount", 100)}
            animated={isAnimated("tintAmount")}
            atPlayhead={atPlayhead("tintAmount")}
            onAddKeyframe={() => kf.addAtPlayhead("tintAmount", shownNum("tintAmount", tintAmount))}
            onRemoveKeyframe={() => kf.removeAtPlayhead("tintAmount")}
          />

          {/* Mask Section */}
          <EffectMaskEditor
            effect={effect}
            clipId={clipId}
            canvasWidth={canvasSize?.width ?? 1920}
            canvasHeight={canvasSize?.height ?? 1080}
            onUpdate={(key, value) => updateParam(key, value as string | number | boolean)}
            disabled={isMuted}
          />
        </div>
      )}
    </div>
  );
};

export default TintPanel;
