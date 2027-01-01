"use client";

import React, { useCallback, useState } from "react";
import { Slider } from "@/components/ui/slider";
import { Input } from "@/components/ui/input";
import { Checkbox } from "@/components/ui/checkbox";
import { RotateCcw, ChevronDown, ChevronRight, Trash2, MoreHorizontal } from "@/components/shared/premium-lucide";
import { cn } from "@/lib/utils";
import type { AppliedEffect } from "../../data/video-effects";
import { useEngineDispatch } from "../../engine/engine-provider";
import { engineStore } from "../../engine/engine-core";
import EffectMaskEditor from "./effect-mask-editor";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectCanvasSize } from "../../engine/selectors";
import { useEffectParamKeyframes } from "./effect-keyframe-control";
import {
  beginEffectDrag,
  endEffectDrag,
  tickEffectDrag,
} from "../../player/effect-drag";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

interface ColorBalancePanelProps {
  effect: AppliedEffect;
  clipId: string;
  onRemove: () => void;
}

interface ColorBalanceRowProps {
  label: string;
  value: number;
  onChange: (value: number) => void;
  onReset: () => void;
}

const ColorBalanceRow: React.FC<ColorBalanceRowProps> = ({
  label,
  value,
  onChange,
  onReset,
}) => {
  const [localValue, setLocalValue] = React.useState(value);
  const isDraggingRef = React.useRef(false);

  React.useEffect(() => {
    if (!isDraggingRef.current) {
      setLocalValue(value);
    }
  }, [value]);

  // Unmount mid-drag must not leak the gesture (batch + flag).
  React.useEffect(() => {
    return () => {
      endEffectDrag("color balance unmounted mid-drag");
    };
  }, []);

  const handleChange = (newValue: number) => {
    isDraggingRef.current = true;
    setLocalValue(newValue);
    onChange(newValue);
    // Preview follow for the gesture (batch holds the native revision
    // flat, so this rev-less tick moves the image with the slider).
    tickEffectDrag();
  };

  const handleDragEnd = () => {
    isDraggingRef.current = false;
    endEffectDrag("color balance");
  };

  return (
    <div className="flex items-center group">
      <span className="text-[8px] text-muted-foreground/70 w-4 shrink-0">{label}</span>
      <div className="flex-1">
        <Slider
          value={[localValue]}
          min={-100}
          max={100}
          step={1}
          onValueChange={([v]) => handleChange(v)}
          onValueCommit={handleDragEnd}
          // Batch opens on pointer-down, closes on commit above: one drag
          // = one undo entry on both stacks.
          onPointerDown={() => beginEffectDrag()}
          className="h-1"
        />
      </div>
      <Input
        type="number"
        value={localValue}
        onChange={(e) => {
          const val = parseInt(e.target.value) || 0;
          setLocalValue(val);
          onChange(val);
        }}
        className="w-8 h-4 text-[9px] px-1 py-0 bg-transparent border-border/30 ml-1"
      />
      <button
        onClick={onReset}
        className="text-muted-foreground/50 hover:text-white opacity-0 group-hover:opacity-100 transition-opacity w-4 ml-0.5"
        title="Reset"
      >
        <RotateCcw className="w-2.5 h-2.5" />
      </button>
    </div>
  );
};

const ColorBalancePanel: React.FC<ColorBalancePanelProps> = ({
  effect,
  clipId,
  onRemove,
}) => {
  const engineDispatch = useEngineDispatch();
  const kf = useEffectParamKeyframes(clipId, effect);
  const canvasSize = useEngineSelector(selectCanvasSize);
  const [collapsed, setCollapsed] = useState(false);
  const isMuted = !!effect.params?.__muted;
  const [menuOpen, setMenuOpen] = useState(false);
  const menuRef = React.useRef<HTMLDivElement>(null);

  React.useEffect(() => {
    if (!menuOpen) return;
    const handler = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [menuOpen]);

  const getParam = useCallback(<T,>(key: string, defaultValue: T): T => {
    const currentClip = engineStore.getState().clips[clipId];
    const currentEffect = currentClip?.appliedEffects.find(e => e.id === effect.id);
    return (currentEffect?.params?.[key] as T | undefined) ?? defaultValue;
  }, [clipId, effect.id]);

  const updateParam = useCallback((key: string, value: string | number | boolean) => {
    kf.updateEffectParam(key, value);
  }, [kf]);

  const handleChange = useCallback((key: string, value: string | number | boolean) => {
    updateParam(key, value);
    // Preview follow for slider gestures (throttled inside; discrete
    // Select/reset callers share it harmlessly).
    tickEffectDrag();
  }, [updateParam]);

  const handleResetAll = useCallback(() => {
    const keys = [
      'shadowRed', 'shadowGreen', 'shadowBlue',
      'midtoneRed', 'midtoneGreen', 'midtoneBlue',
      'highlightRed', 'highlightGreen', 'highlightBlue'
    ];
    const currentClip = engineStore.getState().clips[clipId];
    const currentEffect = currentClip?.appliedEffects.find(e => e.id === effect.id);
    const currentParams = currentEffect?.params ?? {};
    
    const newParams = { ...currentParams };
    keys.forEach(key => {
      newParams[key] = 0;
    });
    
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: {
        clipId,
        effectId: effect.id,
        params: newParams,
      },
    });
  }, [clipId, effect.id, engineDispatch]);

  // --- FX toggle ---
  const handleToggleMute = useCallback(() => {
    updateParam("__muted", !isMuted);
  }, [isMuted, updateParam]);

  return (
    <div className={cn("border-b border-border/20 last:border-b-0", isMuted && "opacity-50")}>
      {/* Header */}
      <div className="flex items-center gap-1 px-1.5 py-1">
        <button
          onClick={() => setCollapsed(!collapsed)}
          title={collapsed ? "Expand effect" : "Collapse effect"}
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
          title={isMuted ? "Enable Color Balance" : "Disable Color Balance"}
        >
          FX
        </button>

        <span className="text-[9px] font-medium flex-1 text-muted-foreground/90">Color Balance</span>

        {/* Menu (Remove) */}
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
                onClick={() => { onRemove(); setMenuOpen(false); }}
                className="flex items-center gap-1.5 w-full px-2 py-1 text-[9px] text-red-400 hover:text-red-300 hover:bg-white/10 transition-colors"
              >
                <Trash2 className="w-2.5 h-2.5" /> Remove
              </button>
            </div>
          )}
        </div>
      </div>

      {!collapsed && (
      <>
      {/* View Mode Dropdown - visualization modes */}
      <div className="mb-2">
        <Select value={getParam("viewMode", "color") as string} onValueChange={(v) => handleChange("viewMode", v)}>
          <SelectTrigger className="w-full text-[9px] bg-background border border-border/40 rounded px-1 py-0.5 h-auto">
            <SelectValue />
          </SelectTrigger>
          <SelectContent className="bg-background border-border/40">
            <SelectItem value="color" className="text-[9px] focus:bg-gray-500/20 focus:text-foreground py-1">Color</SelectItem>
            <SelectItem value="monochrome" className="text-[9px] focus:bg-gray-500/20 focus:text-foreground py-1">Monochrome Preview</SelectItem>
            <SelectItem value="highContrast" className="text-[9px] focus:bg-gray-500/20 focus:text-foreground py-1">High Contrast Preview</SelectItem>
          </SelectContent>
        </Select>
      </div>

      {/* High Contrast Settings - only show when highContrast mode selected */}
      {getParam<string>("viewMode", "color") === "highContrast" && (
        <div className="mb-2 px-2 py-1.5 bg-muted/20 rounded border border-border/20">
          <div className="text-[7px] font-semibold text-muted-foreground/70 uppercase tracking-wider mb-1.5">
            High Contrast Settings
          </div>
          <div className="space-y-1">
            <div className="flex items-center gap-1">
              <span className="text-[7px] text-muted-foreground/60 w-14">Threshold</span>
              <Slider
                value={[getParam("highContrastThreshold", 50)]}
                min={0}
                max={100}
                step={1}
                onValueChange={([v]) => handleChange("highContrastThreshold", v)}
                onPointerDown={() => beginEffectDrag()}
                onValueCommit={() => endEffectDrag("high contrast threshold")}
                className="flex-1 h-1"
              />
              <Input
                type="number"
                value={getParam("highContrastThreshold", 50)}
                onChange={(e) => handleChange("highContrastThreshold", parseInt(e.target.value) || 50)}
                className="w-8 h-4 text-[8px] px-1 py-0 bg-transparent border-border/30"
              />
            </div>
            <div className="flex items-center gap-1">
              <span className="text-[7px] text-muted-foreground/60 w-14">Softness</span>
              <Slider
                value={[getParam("highContrastSoftness", 20)]}
                min={0}
                max={100}
                step={1}
                onValueChange={([v]) => handleChange("highContrastSoftness", v)}
                onPointerDown={() => beginEffectDrag()}
                onValueCommit={() => endEffectDrag("high contrast softness")}
                className="flex-1 h-1"
              />
              <Input
                type="number"
                value={getParam("highContrastSoftness", 20)}
                onChange={(e) => handleChange("highContrastSoftness", parseInt(e.target.value) || 20)}
                className="w-8 h-4 text-[8px] px-1 py-0 bg-transparent border-border/30"
              />
            </div>
          </div>
        </div>
      )}

      {/* Shadows Section */}
      <div className="text-[7px] font-semibold text-muted-foreground/70 uppercase tracking-wider pb-1">Shadows</div>
      <div className="space-y-0.5">
        <ColorBalanceRow label="R" value={getParam("shadowRed", 0)} onChange={(v) => handleChange("shadowRed", v)} onReset={() => handleChange("shadowRed", 0)} />
        <ColorBalanceRow label="G" value={getParam("shadowGreen", 0)} onChange={(v) => handleChange("shadowGreen", v)} onReset={() => handleChange("shadowGreen", 0)} />
        <ColorBalanceRow label="B" value={getParam("shadowBlue", 0)} onChange={(v) => handleChange("shadowBlue", v)} onReset={() => handleChange("shadowBlue", 0)} />
      </div>

      {/* Midtones Section */}
      <div className="text-[7px] font-semibold text-muted-foreground/70 uppercase tracking-wider pt-3 pb-1">Midtones</div>
      <div className="space-y-0.5">
        <ColorBalanceRow label="R" value={getParam("midtoneRed", 0)} onChange={(v) => handleChange("midtoneRed", v)} onReset={() => handleChange("midtoneRed", 0)} />
        <ColorBalanceRow label="G" value={getParam("midtoneGreen", 0)} onChange={(v) => handleChange("midtoneGreen", v)} onReset={() => handleChange("midtoneGreen", 0)} />
        <ColorBalanceRow label="B" value={getParam("midtoneBlue", 0)} onChange={(v) => handleChange("midtoneBlue", v)} onReset={() => handleChange("midtoneBlue", 0)} />
      </div>

      {/* Highlights Section */}
      <div className="text-[7px] font-semibold text-muted-foreground/70 uppercase tracking-wider pt-3 pb-1">Highlights</div>
      <div className="space-y-0.5">
        <ColorBalanceRow label="R" value={getParam("highlightRed", 0)} onChange={(v) => handleChange("highlightRed", v)} onReset={() => handleChange("highlightRed", 0)} />
        <ColorBalanceRow label="G" value={getParam("highlightGreen", 0)} onChange={(v) => handleChange("highlightGreen", v)} onReset={() => handleChange("highlightGreen", 0)} />
        <ColorBalanceRow label="B" value={getParam("highlightBlue", 0)} onChange={(v) => handleChange("highlightBlue", v)} onReset={() => handleChange("highlightBlue", 0)} />
      </div>

      {/* Divider */}
      <div className="border-t border-border/30 my-3"></div>

      {/* Preserve Luminosity */}
      <div className="flex items-center gap-1.5 px-1">
        <Checkbox
          id="preserveLuminosity"
          checked={getParam("preserveLuminosity", true)}
          onCheckedChange={(checked) => handleChange("preserveLuminosity", !!checked)}
          className="w-3 h-3"
        />
        <label htmlFor="preserveLuminosity" className="text-[8px] text-muted-foreground cursor-pointer">
          Preserve Luminosity
        </label>
      </div>

      {/* Reset All */}
      <div className="flex justify-end mt-2 pr-1">
        <button
          onClick={handleResetAll}
          className="text-[7px] text-muted-foreground/60 hover:text-white/80 bg-muted/20 hover:bg-muted/40 px-2 py-0.5 rounded transition-colors"
        >
          Reset All
        </button>
      </div>

      {/* Mask Section */}
          <EffectMaskEditor
            effect={effect}
            clipId={clipId}
            canvasWidth={canvasSize?.width ?? 1920}
            canvasHeight={canvasSize?.height ?? 1080}
            onUpdate={(key, value) => updateParam(key, value as string | number | boolean)}
            disabled={isMuted}
          />
      </>
      )}
    </div>
  );
};

export default ColorBalancePanel;
