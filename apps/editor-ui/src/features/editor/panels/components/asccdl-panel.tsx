"use client";

import React, { useCallback } from "react";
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

interface ASCCDLPanelProps {
  effect: AppliedEffect;
  clipId: string;
  onRemove: () => void;
}

interface CDLControlRowProps {
  label: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  onChange: (value: number) => void;
  onReset?: () => void;
}

const CDLControlRow: React.FC<CDLControlRowProps> = ({
  label,
  value,
  min = 0,
  max = 1,
  step = 0.01,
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
      endEffectDrag("asc-cdl unmounted mid-drag");
    };
  }, []);

  return (
    <div className="flex items-center gap-1.5 group"
      onPointerUp={() => { isDraggingRef.current = false; endEffectDrag("asc-cdl"); }}
      onPointerLeave={() => { isDraggingRef.current = false; endEffectDrag("asc-cdl"); }}
    >
      <span className="text-[9px] text-muted-foreground w-5">{label}</span>
      <div className="flex-1 min-w-0">
        <Slider
          value={[localValue]}
          min={min}
          max={max}
          step={step}
          onValueChange={([v]) => {
            isDraggingRef.current = true;
            setLocalValue(v);
            onChange(v);
            // Preview follow for the gesture (batch holds the native
            // revision flat, so this rev-less tick moves the image).
            tickEffectDrag();
          }}
          onPointerDown={() => beginEffectDrag()}
          className="h-1"
        />
      </div>
      <Input
        type="number"
        value={Number(localValue).toFixed(2)}
        min={min}
        max={max}
        step={step}
        onChange={(e) => {
          const v = parseFloat(e.target.value) || 0;
          setLocalValue(v);
          onChange(v);
        }}
        className="w-14 h-5 text-[9px] px-1"
      />
      {onReset && (
        <button
          onClick={onReset}
          className="text-muted-foreground hover:text-white opacity-60 hover:opacity-100"
          title="Reset to default"
        >
          <RotateCcw className="w-2.5 h-2.5" />
        </button>
      )}
    </div>
  );
};

interface CDLSectionProps {
  title: string;
  enabled: boolean;
  onEnabledChange: (enabled: boolean) => void;
  onReset: () => void;
  children: React.ReactNode;
}

const CDLSection: React.FC<CDLSectionProps> = ({
  title,
  enabled,
  onEnabledChange,
  onReset,
  children,
}) => {
  return (
    <div className={cn("border-b border-border/20 py-1.5", !enabled && "opacity-40")}>
      <div className="flex items-center gap-2 mb-1.5">
        <Checkbox
          checked={enabled}
          onCheckedChange={(c) => onEnabledChange(!!c)}
          className="w-3 h-3"
        />
        <span className="text-[10px] font-medium flex-1">{title}</span>
        <button
          onClick={onReset}
          className="text-muted-foreground hover:text-white opacity-60 hover:opacity-100"
          title={`Reset ${title}`}
        >
          <RotateCcw className="w-3 h-3" />
        </button>
      </div>
      {enabled && <div className="space-y-1 ml-1">{children}</div>}
    </div>
  );
};

const ASCCDLPanel: React.FC<ASCCDLPanelProps> = ({
  effect,
  clipId,
  onRemove,
}) => {
  const engineDispatch = useEngineDispatch();
  const kf = useEffectParamKeyframes(clipId, effect);
  const canvasSize = useEngineSelector(selectCanvasSize);
  const [, forceUpdate] = React.useReducer((x) => x + 1, 0);
  const [collapsed, setCollapsed] = React.useState(false);
  const params = effect.params as Record<string, any>;
  const isMuted = !!effect.params?.__muted;
  const [menuOpen, setMenuOpen] = React.useState(false);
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

  const dispatchEdit = useCallback((key: string, value: any) => {
    engineDispatch({
      type: "UPDATE_CLIP",
      payload: {
        clipId,
        details: { [key]: value },
      },
    });
  }, [clipId, engineDispatch]);

  const updateParam = useCallback((key: string, value: number | boolean) => {
    kf.updateEffectParam(key, value, { userModified: true });
  }, [kf]);

  const getParam = <T,>(key: string, fallback: T): T => {
    const currentClip = engineStore.getState().clips[clipId];
    const currentEffect = currentClip?.appliedEffects.find(e => e.id === effect.id);
    return (currentEffect?.params[key] as T | undefined) ?? fallback;
  };

  const slopeEnabled = getParam("slopeEnabled", true);
  const offsetEnabled = getParam("offsetEnabled", true);
  const powerEnabled = getParam("powerEnabled", true);
  const saturationEnabled = getParam("saturationEnabled", true);

  const resetSlope = () => {
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: {
        clipId,
        effectId: effect.id,
        params: { slopeR: 1.0, slopeG: 1.0, slopeB: 1.0 },
      },
    });
    forceUpdate();
  };

  const resetOffset = () => {
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: {
        clipId,
        effectId: effect.id,
        params: { offsetR: 0, offsetG: 0, offsetB: 0 },
      },
    });
    forceUpdate();
  };

  const resetPower = () => {
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: {
        clipId,
        effectId: effect.id,
        params: { powerR: 1.0, powerG: 1.0, powerB: 1.0 },
      },
    });
    forceUpdate();
  };

  const resetSaturation = () => {
    engineDispatch({
      type: "UPDATE_EFFECT",
      payload: {
        clipId,
        effectId: effect.id,
        params: { saturation: 1.0 },
      },
    });
    forceUpdate();
  };

  // --- FX toggle ---
  const handleToggleMute = useCallback(() => {
    updateParam("__muted", !isMuted);
  }, [isMuted, updateParam]);

  return (
    <div className={cn("border-b border-border/20 last:border-b-0", isMuted && "opacity-50")}>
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
          title={isMuted ? "Enable ASC CDL" : "Disable ASC CDL"}
        >
          FX
        </button>

        <span className="text-[9px] font-medium flex-1 text-muted-foreground/90">ASC CDL</span>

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
        <div className="px-1.5 space-y-0">
          <CDLSection
          title="Slope"
          enabled={slopeEnabled}
          onEnabledChange={(v) => updateParam("slopeEnabled", v)}
          onReset={resetSlope}
        >
          <CDLControlRow
            label="R"
            value={getParam("slopeR", 1.0)}
            min={0}
            max={4}
            step={0.01}
            onChange={(v) => updateParam("slopeR", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { slopeR: 1.0 },
                },
              });
              forceUpdate();
            }}
          />
          <CDLControlRow
            label="G"
            value={getParam("slopeG", 1.0)}
            min={0}
            max={4}
            step={0.01}
            onChange={(v) => updateParam("slopeG", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { slopeG: 1.0 },
                },
              });
              forceUpdate();
            }}
          />
          <CDLControlRow
            label="B"
            value={getParam("slopeB", 1.0)}
            min={0}
            max={4}
            step={0.01}
            onChange={(v) => updateParam("slopeB", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { slopeB: 1.0 },
                },
              });
              forceUpdate();
            }}
          />
        </CDLSection>

        <CDLSection
          title="Offset"
          enabled={offsetEnabled}
          onEnabledChange={(v) => updateParam("offsetEnabled", v)}
          onReset={resetOffset}
        >
          <CDLControlRow
            label="R"
            value={getParam("offsetR", 0)}
            min={-0.25}
            max={0.25}
            step={0.01}
            onChange={(v) => updateParam("offsetR", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { offsetR: 0 },
                },
              });
              forceUpdate();
            }}
          />
          <CDLControlRow
            label="G"
            value={getParam("offsetG", 0)}
            min={-0.25}
            max={0.25}
            step={0.01}
            onChange={(v) => updateParam("offsetG", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { offsetG: 0 },
                },
              });
              forceUpdate();
            }}
          />
          <CDLControlRow
            label="B"
            value={getParam("offsetB", 0)}
            min={-0.25}
            max={0.25}
            step={0.01}
            onChange={(v) => updateParam("offsetB", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { offsetB: 0 },
                },
              });
              forceUpdate();
            }}
          />
        </CDLSection>

        <CDLSection
          title="Power"
          enabled={powerEnabled}
          onEnabledChange={(v) => updateParam("powerEnabled", v)}
          onReset={resetPower}
        >
          <CDLControlRow
            label="R"
            value={getParam("powerR", 1.0)}
            min={0.1}
            max={4}
            step={0.01}
            onChange={(v) => updateParam("powerR", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { powerR: 1.0 },
                },
              });
              forceUpdate();
            }}
          />
          <CDLControlRow
            label="G"
            value={getParam("powerG", 1.0)}
            min={0.1}
            max={4}
            step={0.01}
            onChange={(v) => updateParam("powerG", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { powerG: 1.0 },
                },
              });
              forceUpdate();
            }}
          />
          <CDLControlRow
            label="B"
            value={getParam("powerB", 1.0)}
            min={0.1}
            max={4}
            step={0.01}
            onChange={(v) => updateParam("powerB", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { powerB: 1.0 },
                },
              });
              forceUpdate();
            }}
          />
        </CDLSection>

        <CDLSection
          title="Saturation"
          enabled={saturationEnabled}
          onEnabledChange={(v) => updateParam("saturationEnabled", v)}
          onReset={resetSaturation}
        >
          <CDLControlRow
            label=""
            value={getParam("saturation", 1.0)}
            min={0}
            max={4}
            step={0.01}
            onChange={(v) => updateParam("saturation", v)}
            onReset={() => {
              engineDispatch({
                type: "UPDATE_EFFECT",
                payload: {
                  clipId,
                  effectId: effect.id,
                  params: { saturation: 1.0 },
                },
              });
              forceUpdate();
            }}
          />
</CDLSection>

        {/* Mask Section */}
          <EffectMaskEditor
            effect={effect}
            clipId={clipId}
            canvasWidth={canvasSize?.width ?? 1920}
            canvasHeight={canvasSize?.height ?? 1080}
            onUpdate={(key, value) => updateParam(key, value as number | boolean)}
            disabled={isMuted}
          />
      </div>
      )}
    </div>
  );
};

export default ASCCDLPanel;
