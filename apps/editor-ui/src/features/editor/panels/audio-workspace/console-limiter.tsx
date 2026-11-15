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
      <div className="min-w-0 h-full border-r border-white/5 flex flex-col items-center justify-center text-center p-2">
        <p className="text-[9px] text-muted-foreground/60">Select a track.</p>
      </div>
    );
  }

  return (
    <div className="min-w-0 h-full flex flex-col border-r border-white/5 bg-[#0F1116]">
      {/* ── Header: power · name · GR meter (top) ───────────────────── */}
      <div className="h-9 flex-none flex items-center gap-1.5 px-2 border-b border-white/5">
        <button
          type="button"
          onClick={toggle}
          title={enabled ? "Bypass limiter" : "Enable limiter"}
          aria-pressed={enabled}
          className={cn(
            "text-[13px] leading-none",
            enabled ? "text-[#C06CFF]" : "text-muted-foreground/40",
          )}
        >
          ◉
        </button>
        <span className="text-[10px] font-bold text-foreground/90 truncate">Limiter</span>
        <div className="ml-auto flex-none flex items-center gap-1" title={`Gain reduction ${grMag.toFixed(1)} dB`}>
          <span className="text-[6.5px] uppercase tracking-wider text-muted-foreground/60">GR</span>
          <div className="w-12 h-2 rounded-sm bg-white/5 overflow-hidden">
            <div
              className={cn(
                "h-full transition-[width] duration-75",
                grMag > 0.5 ? "bg-amber-400" : "bg-emerald-400/70",
              )}
              style={{ width: `${grPct}%` }}
            />
          </div>
          <span className="text-[7px] font-mono text-foreground/75 w-7 text-right tabular-nums">
            {grMag.toFixed(1)}
          </span>
        </div>
      </div>

      {/* ── Body: peak/clip readout, then fixed 2×2 grid + full-width Out Gain ── */}
      <div className="flex-1 min-h-0 flex flex-col p-1.5 gap-1.5 overflow-y-auto custom-scrollbar">
        {/* Output peak + ceiling clip lamp */}
        <div className="flex-none flex items-center justify-between gap-2 rounded border border-white/8 bg-[#121419] px-1.5 py-1">
          <span className="text-[6px] uppercase tracking-widest text-muted-foreground/55">Peak</span>
          <span
            className={cn(
              "text-[9px] font-mono tabular-nums",
              clipping ? "text-red-400" : "text-foreground/80",
            )}
          >
            {peakMax == null || !Number.isFinite(peakMax) ? "−∞" : peakMax.toFixed(1)} dBFS
          </span>
          <div
            className={cn(
              "flex-none h-3.5 px-1.5 rounded-sm flex items-center justify-center text-[6px] font-black uppercase tracking-[0.2em]",
              clipping ? "bg-red-500/85 text-black" : "bg-white/[0.04] text-muted-foreground/40",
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
        <div className="flex-none flex justify-center border-t border-white/5 pt-1.5">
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
