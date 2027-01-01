"use client";

import React, { useCallback, useState, useRef, useEffect } from "react";
import { Slider } from "@/components/ui/slider";
import { Input } from "@/components/ui/input";
import {
  ChevronDown,
  ChevronRight,
  RotateCcw,
  Trash2,
  MoreHorizontal,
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

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface ExtractPanelProps {
  effect: AppliedEffect;
  clipId: string;
  onRemove: () => void;
}

// ---------------------------------------------------------------------------
// Slider row — stopwatch + label + slider + numeric input
// ---------------------------------------------------------------------------

const SliderRow: React.FC<{
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit?: string;
  isMuted: boolean;
  onChange: (v: number) => void;
  onReset: () => void;
  animated: boolean;
  atPlayhead: boolean;
  onAddKeyframe: () => void;
  onRemoveKeyframe: () => void;
}> = ({
  label,
  value,
  min,
  max,
  step,
  unit,
  isMuted,
  onChange,
  onReset,
  animated,
  atPlayhead,
  onAddKeyframe,
  onRemoveKeyframe,
}) => {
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
      endEffectDrag("extract slider unmounted mid-drag");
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
      onPointerUp={() => {
        isDraggingRef.current = false;
        endEffectDrag("extract slider");
      }}
      onPointerLeave={() => {
        isDraggingRef.current = false;
        endEffectDrag("extract slider");
      }}
    >
      <ParamStopwatch
        atPlayhead={atPlayhead}
        animated={animated}
        onAdd={onAddKeyframe}
        onRemove={onRemoveKeyframe}
      />

      <span className="text-[9px] text-muted-foreground flex-none truncate">
        {label}
      </span>

      <div className="flex-1 min-w-0">
        <Slider
          value={[localValue]}
          min={min}
          max={max}
          step={step}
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
        min={min}
        max={max}
        step={step}
        onChange={(e) => {
          if (isMuted) return;
          const v = parseInt(e.target.value, 10);
          if (!isNaN(v)) handleChange(Math.max(min, Math.min(max, v)));
        }}
        disabled={isMuted}
        className="w-10 h-4 px-0.5 text-[10px] text-center bg-transparent border-border/40 shrink-0"
      />

      {unit && (
        <span className="text-[9px] text-muted-foreground w-2 shrink-0">
          {unit}
        </span>
      )}

      {/* Reset */}
      <button
        onClick={onReset}
        className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
        title={`Reset ${label}`}
      >
        <RotateCcw className="w-2 h-2" />
      </button>
    </div>
  );
};

// ---------------------------------------------------------------------------
// Checkbox row — for Invert toggle
// ---------------------------------------------------------------------------

const CheckboxRow: React.FC<{
  label: string;
  checked: boolean;
  isMuted: boolean;
  onChange: (checked: boolean) => void;
  onReset: () => void;
}> = ({ label, checked, isMuted, onChange, onReset }) => (
  <div className="flex items-center gap-1.5 px-1.5 py-0.5 hover:bg-white/5 rounded group">
    {/* Spacer for alignment (no stopwatch) */}
    <div className="w-3 h-3 flex-none shrink-0" />

    <span className="text-[9px] text-muted-foreground flex-1 truncate">
      {label}
    </span>

    <input
      type="checkbox"
      checked={checked}
      onChange={(e) => !isMuted && onChange(e.target.checked)}
      disabled={isMuted}
      className="w-3 h-3 rounded border-border/40 accent-white cursor-pointer disabled:opacity-50"
    />

    {/* Reset */}
    <button
      onClick={onReset}
      className="opacity-0 group-hover:opacity-100 transition-opacity text-muted-foreground/50 hover:text-white w-3 h-3 flex items-center justify-center shrink-0"
      title={`Reset ${label}`}
    >
      <RotateCcw className="w-2 h-2" />
    </button>
  </div>
);

// ---------------------------------------------------------------------------
// Main ExtractPanel
// ---------------------------------------------------------------------------

const ExtractPanel: React.FC<ExtractPanelProps> = ({
  effect,
  clipId,
  onRemove,
}) => {
  const engineDispatch = useEngineDispatch();
  const canvasSize = useEngineSelector(selectCanvasSize);
  const { hasKeyframes, addKeyframe } = useKeyframeStore();
  const kf = useEffectParamKeyframes(clipId, effect);

  const effectDef = getEffectDef(effect.kind);
  const isMuted = !!effect.params?.__muted;

  // Current values (matching Premiere Pro defaults: full range, no softness)
  const blackInput: number =
    (effect.params?.blackInput as number) ?? 0;
  const whiteInput: number =
    (effect.params?.whiteInput as number) ?? 255;
  const softness: number =
    (effect.params?.softness as number) ?? 0;
  const invert: boolean =
    (effect.params?.invert as boolean) ?? false;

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

  if (!effectDef) return null;

  return (
    <div
      className={cn(
        "border-b border-border/20 last:border-b-0",
        isMuted && "opacity-50"
      )}
    >
      {/* --- Header Row --- */}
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
          title={isMuted ? "Enable Extract" : "Disable Extract"}
        >
          FX
        </button>

        {/* Effect name */}
        <span className="text-[9px] font-medium flex-1 text-muted-foreground/90 truncate">
          {effectDef.name}
        </span>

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
                onClick={() => {
                  handleResetAll();
                  setMenuOpen(false);
                }}
                className="flex items-center gap-1.5 w-full px-2 py-1 text-[9px] text-muted-foreground hover:text-white hover:bg-white/10 transition-colors"
              >
                <RotateCcw className="w-2.5 h-2.5" />
                Reset
              </button>
              <button
                onClick={() => {
                  onRemove();
                  setMenuOpen(false);
                }}
                className="flex items-center gap-1.5 w-full px-2 py-1 text-[9px] text-red-400 hover:text-red-300 hover:bg-white/10 transition-colors"
              >
                <Trash2 className="w-2.5 h-2.5" />
                Remove
              </button>
            </div>
          )}
        </div>
      </div>

      {/* --- Parameters --- */}
      {!collapsed && (
        <div className="pb-1 space-y-0.5">
          {/* Black Input Level */}
          <SliderRow
            label="Black Input Level"
            value={shownNum("blackInput", blackInput)}
            min={0}
            max={255}
            step={1}
            isMuted={isMuted}
            onChange={(v) => updateParam("blackInput", v)}
            onReset={() => updateParam("blackInput", 0)}
            animated={isAnimated("blackInput")}
            atPlayhead={atPlayhead("blackInput")}
            onAddKeyframe={() =>
              kf.addAtPlayhead("blackInput", shownNum("blackInput", blackInput))
            }
            onRemoveKeyframe={() => kf.removeAtPlayhead("blackInput")}
          />

          {/* White Input Level */}
          <SliderRow
            label="White Input Level"
            value={shownNum("whiteInput", whiteInput)}
            min={0}
            max={255}
            step={1}
            isMuted={isMuted}
            onChange={(v) => updateParam("whiteInput", v)}
            onReset={() => updateParam("whiteInput", 255)}
            animated={isAnimated("whiteInput")}
            atPlayhead={atPlayhead("whiteInput")}
            onAddKeyframe={() =>
              kf.addAtPlayhead("whiteInput", shownNum("whiteInput", whiteInput))
            }
            onRemoveKeyframe={() => kf.removeAtPlayhead("whiteInput")}
          />

          {/* Softness */}
          <SliderRow
            label="Softness"
            value={shownNum("softness", softness)}
            min={0}
            max={100}
            step={1}
            isMuted={isMuted}
            onChange={(v) => updateParam("softness", v)}
            onReset={() => updateParam("softness", 0)}
            animated={isAnimated("softness")}
            atPlayhead={atPlayhead("softness")}
            onAddKeyframe={() =>
              kf.addAtPlayhead("softness", shownNum("softness", softness))
            }
            onRemoveKeyframe={() => kf.removeAtPlayhead("softness")}
          />

          {/* Invert */}
          <CheckboxRow
            label="Invert"
            checked={invert}
            isMuted={isMuted}
            onChange={(checked) => updateParam("invert", checked)}
            onReset={() => updateParam("invert", false)}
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

export default ExtractPanel;
