/**
 * console-stereo.tsx — Stereo module of the Core Console.
 *
 * Everything binds to the track chain's `stereo-tools` slot (pan, M/S
 * width, swap, mono fold, L/R phase invert) — the same instance the mixer
 * strip and the Channel inspector write. Correlation/L-R come from the
 * per-track tap. No balancer control exists in this engine — pan is the
 * supported control.
 */

import React from "react";
import { cn } from "@/lib/utils";
import { useEngineSelector } from "../../engine/engine-provider";
import { ProfessionalRotaryControl } from "../components/audio-fx/rotary-control";
import { beginEffectDrag, endEffectDrag } from "../../player/effect-drag";
import { ensureTrackSlot, setTrackEffectParam, toggleTrackEffect } from "../../engine/audio-track-ops";
import { useTrackTap } from "./use-track-tap";

function MeterTrack({ value, label, min = -60, max = 0 }: { value: number | null; label: string; min?: number; max?: number }) {
  const v = value == null || !Number.isFinite(value) ? min : Math.max(min, Math.min(max, value));
  const pct = ((v - min) / (max - min)) * 100;
  return (
    <div className="flex items-center gap-1">
      <span className="text-[6.5px] uppercase tracking-wider text-muted-foreground/60 w-3 flex-none">{label}</span>
      <div className="h-1.5 flex-1 rounded-sm bg-white/5 overflow-hidden">
        <div
          className={cn(
            "h-full rounded-sm",
            pct > 92 ? "bg-red-400" : pct > 75 ? "bg-amber-400" : "bg-emerald-400/80",
          )}
          style={{ width: `${pct}%` }}
        />
      </div>
      <span className="text-[6.5px] font-mono text-foreground/60 w-7 text-right tabular-nums">
        {value == null || !Number.isFinite(value) ? "−∞" : value.toFixed(1)}
      </span>
    </div>
  );
}

export function ConsoleStereo({ trackId }: { trackId: string | null }) {
  const state = useEngineSelector((s) => s);
  const track = trackId ? state.tracks[trackId] : null;
  const chain = React.useMemo(
    () => ((track?.appliedEffects ?? []) as Array<{ id: string; kind: string; enabled: boolean; params: Record<string, unknown> }>),
    [track],
  );
  const slot = chain.find((e) => e.kind === "stereo-tools") ?? null;
  const params = (slot?.params ?? {}) as Record<string, unknown>;
  const widthPct = Number(params.widthPct ?? 100);
  const pan = Number(params.pan ?? 0);
  const enabled = slot ? slot.enabled : true;
  const swap = params.swapChannels === true;
  const mono = params.monoFold === true;
  const invL = params.invertPhaseL === true;
  const invR = params.invertPhaseR === true;
  const tap = useTrackTap(trackId, true);

  if (!trackId || !track) {
    return (
      <div className="min-w-0 h-full border-r border-white/5 flex items-center justify-center text-center p-3">
        <p className="text-[9px] text-muted-foreground/60">Select a track.</p>
      </div>
    );
  }

  const setP = (key: string, value: number | boolean) => {
    const s = ensureTrackSlot(trackId, "stereo-tools");
    setTrackEffectParam(trackId, s.effect.id, key, value);
  };
  const toggle = () => {
    const s = ensureTrackSlot(trackId, "stereo-tools");
    toggleTrackEffect(trackId, s.effect.id, !enabled);
  };

  const corr = tap?.correlation ?? null;
  const corrPct = corr == null ? 50 : ((corr + 1) / 2) * 100;

  const utilBtn = (
    label: string,
    on: boolean,
    onClick: () => void,
    title: string,
  ) => (
    <button
      key={label}
      type="button"
      onClick={onClick}
      title={title}
      aria-pressed={on}
      className={cn(
        "h-5 rounded-sm border text-[7px] font-bold uppercase tracking-wider transition-colors",
        on
          ? "border-[#A78BFA]/50 text-[#C4B5FD] bg-[#A78BFA]/15"
          : "border-white/10 text-muted-foreground/60 hover:text-foreground",
      )}
    >
      {label}
    </button>
  );

  return (
    <div className="min-w-0 h-full flex flex-col border-r border-white/5 bg-[#0F1116]">
      <div className="h-9 flex-none flex items-center gap-1.5 px-2 border-b border-white/5">
        <button
          type="button"
          onClick={toggle}
          title={enabled ? "Bypass stereo tools" : "Enable stereo tools"}
          aria-pressed={enabled}
          className={cn("text-[13px] leading-none", enabled ? "text-[#C06CFF]" : "text-muted-foreground/40")}
        >
          ◉
        </button>
        <span className="text-[10px] font-bold text-foreground/90 truncate">Stereo</span>
        <span className="ml-auto text-[6.5px] text-muted-foreground/50 uppercase">{(track.format ?? "stereo")}</span>
      </div>

      <div className="flex-1 min-h-0 p-1.5 flex flex-col gap-1.5">
        <div className="flex items-start gap-1.5">
          <ProfessionalRotaryControl
            label="Pan" value={Math.max(-100, Math.min(100, pan))} defaultValue={0}
            min={-100} max={100} step={1} bipolar size="compact" disabled={!enabled}
            onChange={(v) => setP("pan", Math.max(-100, Math.min(100, Math.round(v))))}
            onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Track pan")}
            formatValue={(v) => (Math.abs(v) < 1 ? "C" : v < 0 ? `L${Math.round(-v)}` : `R${Math.round(v)}`)}
          />
          <ProfessionalRotaryControl
            label="Width" value={widthPct} defaultValue={100}
            min={0} max={200} step={1} unit="%" size="compact" disabled={!enabled}
            onChange={(v) => setP("widthPct", Math.round(v))}
            onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Stereo width")}
          />
        </div>

        <div className="space-y-0.5">
          <MeterTrack value={tap?.leftRmsDb ?? null} label="L" />
          <MeterTrack value={tap?.rightRmsDb ?? null} label="R" />
        </div>

        {/* Correlation — bipolar, from the tap */}
        <div>
          <div className="flex items-center justify-between mb-0.5">
            <span className="text-[6px] uppercase tracking-widest text-muted-foreground/60">Corr</span>
            <span className="text-[7px] font-mono text-foreground/70 tabular-nums">
              {corr == null ? "—" : corr >= 0 ? `+${corr.toFixed(2)}` : corr.toFixed(2)}
            </span>
          </div>
          <div className="relative h-2.5 rounded-sm bg-white/5 overflow-hidden">
            <div className="absolute left-1/2 top-0 bottom-0 w-px bg-white/20" />
            <div
              className={cn(
                "absolute top-[2px] bottom-[2px] w-2 rounded-sm",
                corr != null && corr < -0.15 ? "bg-red-400" : corr != null && corr < 0.15 ? "bg-amber-400" : "bg-emerald-400/80",
              )}
              style={corr == null ? { left: "50%" } : { left: `calc(${corrPct}% - 4px)` }}
            />
          </div>
        </div>

        {/* Channel operations — every one real */}
        <div className="grid grid-cols-2 gap-1 mt-auto">
          {utilBtn("Ø L", invL, () => setP("invertPhaseL", !invL), "Invert left channel phase")}
          {utilBtn("Ø R", invR, () => setP("invertPhaseR", !invR), "Invert right channel phase")}
          {utilBtn("Mono", mono, () => setP("monoFold", !mono), "Fold down to mono")}
          {utilBtn("Swap", swap, () => setP("swapChannels", !swap), "Swap L/R channels")}
        </div>
      </div>
    </div>
  );
}
