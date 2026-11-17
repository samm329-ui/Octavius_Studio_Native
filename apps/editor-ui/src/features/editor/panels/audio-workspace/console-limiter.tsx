/**
 * console-limiter.tsx — Limiter module of the Core Console.
 *
 * Binds to the track insert chain's `limiter` slot (created on first touch,
 * never on view). Real native processor: a true brickwall lookahead
 * limiter — Ceiling, Threshold, Release, Lookahead, Output Gain. There
 * is no "mode" control in this engine and none is shown.
 *
 * Layout per the correction spec: gain-reduction + ceiling clip indication
 * at the TOP of the module (header row), parameters in a fixed 2×2 grid,
 * Out Gain full-width below — nothing squeezed, nothing scrolled.
 */

import React from "react";
import { cn } from "@/lib/utils";
import { useEngineSelector } from "../../engine/engine-provider";
import { ProfessionalRotaryControl } from "../components/audio-fx/rotary-control";
import { beginEffectDrag, endEffectDrag } from "../../player/effect-drag";
import {
  ensureTrackSlot,
  setTrackEffectParam,
  toggleTrackEffect,
} from "../../engine/audio-track-ops";
import { useTrackTap } from "./use-track-tap";
import { ModuleHeader } from "./ws-module-header";

export function ConsoleLimiter({ trackId }: { trackId: string | null }) {
  const state = useEngineSelector((s) => s);
  const track = trackId ? state.tracks[trackId] : null;
  const chain = React.useMemo(
    () =>
      ((track?.appliedEffects ?? []) as Array<{
        id: string;
        kind: string;
        enabled: boolean;
        params: Record<string, unknown>;
      }>),
    [track],
  );
  const slot = chain.find((e) => e.kind === "limiter") ?? null;
  const tap = useTrackTap(trackId, true);

  const params = (slot?.params ?? {}) as Record<string, unknown>;
  const ceilingDb = Number(params.ceilingDb ?? -1);
  const thresholdDb = Number(params.thresholdDb ?? -1.5);
  const releaseMs = Number(params.releaseMs ?? 100);
  const lookaheadMs = Number(params.lookaheadMs ?? 5);
  const outputGainDb = Number(params.outputGainDb ?? 0);

  const enabled = slot ? slot.enabled : true;
  const setP = (key: string, value: number) => {
    const s = ensureTrackSlot(trackId!, "limiter");
    setTrackEffectParam(trackId!, s.effect.id, key, value);
  };
  const toggle = () => {
    if (!trackId) return;
    const s = ensureTrackSlot(trackId, "limiter");
    toggleTrackEffect(trackId, s.effect.id, !enabled);
  };

  const grDb = tap?.gr.find(([id]) => id === slot?.id)?.[1] ?? 0;
  const grMag = Math.min(24, Math.max(0, -grDb));
  const grPct = (grMag / 24) * 100;
  const peakL = tap?.leftPeakDb ?? null;
  const peakR = tap?.rightPeakDb ?? null;
  const peakMax = peakL == null || peakR == null ? null : Math.max(peakL, peakR);
  const clipping = peakMax != null && peakMax > -0.1;

  if (!trackId || !track) {
    return (
      <div className="min-w-0 h-full border-r border-[#20222D] flex flex-col items-center justify-center text-center p-2">
        <p className="text-[10px] text-[#858A99]">Select a track.</p>
      </div>
    );
  }

  return (
    <div className="min-w-0 h-full flex flex-col border-r border-[#20222D] bg-[#151720]">
      {/* ── Header: power · name · GR meter (top) ───────────────────── */}
      <ModuleHeader
        title="Limiter"
        enabled={enabled}
        onToggle={toggle}
        onToggleTitle={{ on: "Enable limiter", off: "Bypass limiter" }}
      >
        <div className="flex-none flex items-center gap-1" title={`Gain reduction ${grMag.toFixed(1)} dB`}>
          <span className="text-[8px] font-medium text-[#858A99]">GR</span>
          <div className="w-9 h-1.5 rounded-sm bg-[#1B1E28] overflow-hidden">
            <div
              className={cn(
                "h-full transition-[width] duration-75",
                grMag > 0.5 ? "bg-[#E9B45B]" : "bg-[#55D6A0]",
              )}
              style={{ width: `${grPct}%` }}
            />
          </div>
          <span className="text-[9px] font-mono text-[#E7E8EF] w-6 text-right" style={{ fontVariantNumeric: "tabular-nums" }}>
            {grMag.toFixed(1)}
          </span>
        </div>
      </ModuleHeader>

      {/* ── Body: peak/clip readout, then fixed 2×2 grid + full-width Out Gain ── */}
      <div className="flex-1 min-h-0 flex flex-col p-1.5 gap-1.5 overflow-y-auto custom-scrollbar">
        {/* Output peak + ceiling clip lamp */}
        <div className="flex-none flex items-center justify-between gap-2 rounded-md border border-[#20222D] bg-[#1B1E28] px-2 py-1.5">
          <span className="text-[8px] font-medium text-[#858A99]">Peak</span>
          <span
            className={cn(
              "text-[10px] font-mono",
              clipping ? "text-[#F06C72]" : "text-[#E7E8EF]",
            )}
            style={{ fontVariantNumeric: "tabular-nums" }}
          >
            {peakMax == null || !Number.isFinite(peakMax) ? "−∞" : peakMax.toFixed(1)} dBFS
          </span>
          <div
            className={cn(
              "flex-none h-4 px-2 rounded-sm flex items-center justify-center text-[8px] font-semibold",
              clipping ? "bg-[#F06C72] text-[#1A0D0F]" : "bg-[#23252F] text-[#5C606E]",
            )}
            role="status"
            aria-label={clipping ? "Output clipping" : "No output clipping"}
          >
            {clipping ? "CLIP" : "Clean"}
          </div>
        </div>

        {/* 2×2 parameter grid */}
        <div className="flex-none grid grid-cols-2 gap-y-2 gap-x-1 place-items-center">
          <ProfessionalRotaryControl
            label="Thresh" value={thresholdDb} defaultValue={-1.5}
            min={-24} max={0} step={0.1} unit="dB" size="compact"
            disabled={!enabled}
            onChange={(v) => setP("thresholdDb", v)}
            onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Limiter threshold")}
          />
          <ProfessionalRotaryControl
            label="Ceiling" value={ceilingDb} defaultValue={-1}
            min={-12} max={0} step={0.1} unit="dBFS" size="compact"
            disabled={!enabled}
            onChange={(v) => setP("ceilingDb", v)}
            onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Limiter ceiling")}
          />
          <ProfessionalRotaryControl
            label="Release" value={releaseMs} defaultValue={100}
            min={10} max={1000} step={1} unit="ms" size="compact"
            disabled={!enabled}
            onChange={(v) => setP("releaseMs", v)}
            onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Limiter release")}
          />
          <ProfessionalRotaryControl
            label="Lookahead" value={lookaheadMs} defaultValue={5}
            min={0.5} max={20} step={0.5} unit="ms" size="compact"
            disabled={!enabled}
            onChange={(v) => setP("lookaheadMs", v)}
            onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Limiter lookahead")}
          />
        </div>

        {/* Full-width Out Gain */}
        <div className="flex-none flex justify-center border-t border-[#20222D] pt-1.5">
          <ProfessionalRotaryControl
            label="Out Gain" value={outputGainDb} defaultValue={0}
            min={-12} max={6} step={0.1} unit="dB" size="compact" bipolar
            disabled={!enabled}
            onChange={(v) => setP("outputGainDb", v)}
            onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Limiter output gain")}
          />
        </div>
      </div>
    </div>
  );
}
