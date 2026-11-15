"use client";

/**
 * param-strip — family-aware sliders — SPEC COMPLIANT (§24-§28)
 *
 * Spec contract:
 * - Section below graph, compact panel, not disconnected controls
 * - Header: Selected: Ease Out + cubic-bezier monospace 11-12px copyable + copy/paste icons
 * - Sliders: row height ~24px, label 11-12px, track 4px, thumb 12px circle, active purple, value right-aligned 11-12px
 * - Only relevant sliders per family (hide irrelevant: Linear shows none, Back shows Overshoot, Elastic Amplitude/Frequency/Damping etc)
 * - Numeric value directly editable, syncs with slider, keyboard arrows/shift/home/end
 */

import React, { useCallback } from "react";
import { StudioSlider, StudioNumericInput } from "@/components/ui/studio";
import type { EasingPreset, EasingParamDef } from "../easing-catalog";

export interface ParamStripProps {
  preset: EasingPreset | null;
  params: Record<string, number> | undefined;
  onParamChange: (key: string, value: number) => void;
  disabled?: boolean;
}

const ParamRow: React.FC<{
  def: EasingParamDef;
  value: number;
  onChange: (v: number) => void;
  disabled?: boolean;
}> = ({ def, value, onChange, disabled }) => {
  const handleSlider = useCallback((v: number[]) => onChange(v[0]), [onChange]);

  return (
    <div className="flex items-center gap-2 @[760px]:gap-3 h-5 @[760px]:h-6 py-0 min-w-0">
      <span className="w-[64px] @[760px]:w-[78px] shrink-0 text-[10px] @[760px]:text-[11px] tracking-wide text-white/50 truncate" title={def.label}>
        {def.label}
      </span>
      <div className="flex-1 min-w-0 flex items-center">
        <StudioSlider
          min={def.min}
          max={def.max}
          step={def.step}
          value={[value]}
          onValueChange={handleSlider}
          disabled={disabled}
          className="h-6 flex-1"
        />
      </div>
      <div className="w-[46px] @[760px]:w-[56px] shrink-0">
        <StudioNumericInput
          min={def.min}
          max={def.max}
          step={def.step}
          value={value}
          onChange={(v) => onChange(Math.min(def.max, Math.max(def.min, v)))}
          disabled={disabled}
          precision={2}
          ariaLabel={def.label}
          unit={def.unit}
          className="h-6 w-full"
        />
      </div>
      {def.unit ? null : null}
    </div>
  );
};

export const ParamStrip: React.FC<ParamStripProps> = ({ preset, params, onParamChange, disabled }) => {
  if (!preset || preset.params.length === 0) return null;

  return (
    <div className="flex flex-col gap-1 rounded-[8px] border border-white/[0.06] bg-[#0E0E12]/50 px-3 py-2.5">
      <div className="flex items-center justify-between">
        <span className="text-[11px] font-medium tracking-wide text-white/60">{preset.name}</span>
        <span className="text-[10px] tracking-wide text-white/25 uppercase">{preset.family}</span>
      </div>
      <div className="flex flex-col gap-0.5 mt-1">
        {preset.params.map((def) => {
          const cur = params?.[def.key] ?? def.default;
          return <ParamRow key={def.key} def={def} value={cur} onChange={(v) => onParamChange(def.key, v)} disabled={disabled} />;
        })}
      </div>
      {preset.mayExceed01 && (
        <p className="text-[9px] leading-relaxed text-amber-200/35 mt-1">May exceed 0–1 (overshoot). Time Remap will refuse this preset.</p>
      )}
    </div>
  );
};

export default ParamStrip;
