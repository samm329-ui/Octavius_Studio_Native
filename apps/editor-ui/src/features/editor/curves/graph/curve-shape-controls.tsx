"use client";

/**
 * curve-shape-controls — direct curve-shape sliders (user request: velocity /
 * speed / position controls for the curve itself, independent of presets)
 *
 * Four sliders map 1:1 onto the bezier handles via staging.stageHandle:
 *   Exit · Time   = out handle x (when the fast part begins)
 *   Exit · Speed  = out handle y (departure steepness / overshoot)
 *   Enter · Time  = in handle x
 *   Enter · Speed = in handle y (approach steepness / overshoot)
 * Every drag live-previews the staged curve (§58); Apply commits.
 */

import React, { useCallback } from "react";
import { StudioSlider } from "@/components/ui/studio";
import { Input } from "@/components/ui/input";
import type { Keyframe } from "../../engine/keyframe-engine";
import { resolveOutgoingHandle, resolveIncomingHandle } from "../../engine/keyframe-engine";

export interface CurveShapeControlsProps {
  k0: Keyframe;
  k1: Keyframe;
  onHandleDrag: (keyframeId: string, side: "in" | "out", dx: number, dy: number) => void;
  disabled?: boolean;
}

type HandleKey = "outX" | "outY" | "inX" | "inY";

const ShapeRow: React.FC<{
  label: string;
  hint: string;
  min: number;
  max: number;
  value: number;
  onChange: (v: number) => void;
  disabled?: boolean;
}> = ({ label, hint, min, max, value, onChange, disabled }) => {
  const handleInput = useCallback(
    (e: React.ChangeEvent<HTMLInputElement>) => {
      const n = Number(e.target.value);
      if (!Number.isFinite(n)) return;
      onChange(Math.max(min, Math.min(max, n)));
    },
    [min, max, onChange],
  );

  return (
    <div className="flex items-center gap-2 @[760px]:gap-3 h-5 @[760px]:h-6 min-w-0">
      <span className="w-[70px] @[760px]:w-[86px] shrink-0 text-[10px] @[760px]:text-[11px] tracking-wide text-white/50 truncate" title={hint}>
        {label}
      </span>
      <StudioSlider
        min={min}
        max={max}
        step={0.01}
        value={[value]}
        onValueChange={(v) => onChange(v[0])}
        disabled={disabled}
        className="h-6 flex-1"
      />
      <Input
        type="number"
        min={min}
        max={max}
        step={0.01}
        value={Math.round(value * 100) / 100}
        onChange={handleInput}
        disabled={disabled}
        className="w-[46px] @[760px]:w-[56px] shrink-0 h-5 @[760px]:h-6 text-[10px] @[760px]:text-[11px] tabular-nums px-1 @[760px]:px-1.5 text-right bg-[#0E0E12] border-white/[0.06] rounded-[6px] text-white/80 focus-visible:border-[#A78BFA]/30 focus-visible:ring-0"
      />
    </div>
  );
};

export const CurveShapeControls: React.FC<CurveShapeControlsProps> = ({ k0, k1, onHandleDrag, disabled }) => {
  const outH = resolveOutgoingHandle(k0);
  const inH = resolveIncomingHandle(k1);

  const set = useCallback(
    (key: HandleKey, v: number) => {
      if (disabled) return;
      if (key === "outX") onHandleDrag(k0.id, "out", Math.max(0, Math.min(1, v)), outH[1]);
      else if (key === "outY") onHandleDrag(k0.id, "out", outH[0], v);
      else if (key === "inX") onHandleDrag(k1.id, "in", Math.max(0, Math.min(1, v)), inH[1]);
      else onHandleDrag(k1.id, "in", inH[0], v);
    },
    [disabled, k0, k1, onHandleDrag, outH, inH],
  );

  return (
    <div className="rounded-[7px] border border-white/[0.06] bg-[#0E0E12]/50 px-3 py-2 min-w-0">
      <div className="flex items-center justify-between mb-1.5">
        <span className="text-[10px] tracking-[0.08em] font-medium text-white/30 uppercase">Curve shape</span>
        <span className="text-[9px] tracking-wide text-white/20">time · speed</span>
      </div>
      <div className="grid grid-cols-1 @[760px]:grid-cols-2 gap-x-5 gap-y-0.5">
        <ShapeRow label="Exit · Time" hint="Where the outgoing acceleration begins (out-handle x)" min={0} max={1} value={outH[0]} onChange={(v) => set("outX", v)} disabled={disabled} />
        <ShapeRow label="Exit · Speed" hint="Departure steepness / overshoot (out-handle y)" min={-0.5} max={1.5} value={outH[1]} onChange={(v) => set("outY", v)} disabled={disabled} />
        <ShapeRow label="Enter · Time" hint="Where the incoming deceleration ends (in-handle x)" min={0} max={1} value={inH[0]} onChange={(v) => set("inX", v)} disabled={disabled} />
        <ShapeRow label="Enter · Speed" hint="Approach steepness / overshoot (in-handle y)" min={-0.5} max={1.5} value={inH[1]} onChange={(v) => set("inY", v)} disabled={disabled} />
      </div>
    </div>
  );
};

export default CurveShapeControls;
