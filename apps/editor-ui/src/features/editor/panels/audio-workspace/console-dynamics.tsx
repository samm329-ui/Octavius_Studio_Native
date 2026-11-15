/**
 * console-dynamics.tsx — Dynamics module of the Core Console.
 *
 * ONE selected dynamics processor at a time — selected via the compact
 * selector in the module header; its actual parameters render below in a
 * fixed grid. The Effect Chain / Inspector remain the access path to every
 * other dynamics instance; nothing is registered twice and no second
 * processor is created — every control binds to the track's canonical slot
 * of that kind.
 *
 * Compressor keeps its live transfer curve + GR meter. All processors show
 * their gain reduction from the native tap (per-stage telemetry — exactly
 * zero when the slot is absent or bypassed).
 */

import React, { useEffect, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { ChevronDown } from "lucide-react";
import { useEngineSelector } from "../../engine/engine-provider";
import { ProfessionalRotaryControl } from "../components/audio-fx/rotary-control";
import { beginEffectDrag, endEffectDrag } from "../../player/effect-drag";
import {
  ensureTrackSlot,
  setTrackEffectParam,
  toggleTrackEffect,
} from "../../engine/audio-track-ops";
import {
  compressorTransferDb,
} from "../components/audio-fx/eq-curves";
import { useTrackTap } from "./use-track-tap";

type DynKind =
  | "compressor"
  | "noise-gate"
  | "expander"
  | "de-esser"
  | "tube-compressor"
  | "multiband-compressor";

const DYN_META: Record<DynKind, { label: string }> = {
  compressor: { label: "Compressor" },
  "noise-gate": { label: "Gate" },
  expander: { label: "Expander" },
  "de-esser": { label: "De-Esser" },
  "tube-compressor": { label: "Tube" },
  "multiband-compressor": { label: "Multiband" },
};
const DYN_ORDER: DynKind[] = [
  "compressor",
  "noise-gate",
  "expander",
  "de-esser",
  "tube-compressor",
  "multiband-compressor",
];

type DynParam = {
  key: string;
  label: string;
  min: number;
  max: number;
  step: number;
  unit: string;
  log?: boolean;
  bipolar?: boolean;
  def: number;
};

/** Params shown inline per processor. Full parameter surface always lives in
 *  the Inspector (same instance). */
const DYN_PARAMS: Record<Exclude<DynKind, "compressor">, DynParam[]> = {
  "noise-gate": [
    { key: "thresholdDb", label: "Thresh", min: -80, max: 0, step: 0.5, unit: "dB", def: -45 },
    { key: "attackMs", label: "Attack", min: 0.1, max: 100, step: 0.1, unit: "ms", log: true, def: 5 },
    { key: "holdMs", label: "Hold", min: 0, max: 500, step: 1, unit: "ms", def: 50 },
    { key: "releaseMs", label: "Release", min: 5, max: 2000, step: 1, unit: "ms", def: 150 },
    { key: "rangeDb", label: "Range", min: -80, max: 0, step: 1, unit: "dB", def: -60 },
    { key: "hysteresisDb", label: "Hyst", min: 0, max: 12, step: 0.5, unit: "dB", def: 3 },
  ],
  expander: [
    { key: "thresholdDb", label: "Thresh", min: -80, max: 0, step: 0.5, unit: "dB", def: -40 },
    { key: "attackMs", label: "Attack", min: 0.1, max: 100, step: 0.1, unit: "ms", log: true, def: 5 },
    { key: "releaseMs", label: "Release", min: 5, max: 1000, step: 1, unit: "ms", def: 100 },
    { key: "rangeDb", label: "Range", min: -60, max: 0, step: 1, unit: "dB", def: -24 },
  ],
  "de-esser": [
    { key: "freqHz", label: "Freq", min: 3000, max: 10000, step: 10, unit: "Hz", def: 6500 },
    { key: "thresholdDb", label: "Thresh", min: -60, max: 0, step: 0.5, unit: "dB", def: -30 },
    { key: "reductionDb", label: "Max Red", min: -24, max: 0, step: 0.5, unit: "dB", def: -8 },
    { key: "attackMs", label: "Attack", min: 0.1, max: 20, step: 0.1, unit: "ms", log: true, def: 1 },
    { key: "releaseMs", label: "Release", min: 10, max: 500, step: 1, unit: "ms", def: 60 },
  ],
  "tube-compressor": [
    { key: "thresholdDb", label: "Thresh", min: -60, max: 0, step: 0.1, unit: "dB", def: -20 },
    { key: "ratio", label: "Ratio", min: 1, max: 30, step: 0.1, unit: ":1", def: 4 },
    { key: "attackMs", label: "Attack", min: 0.1, max: 500, step: 0.1, unit: "ms", log: true, def: 10 },
    { key: "releaseMs", label: "Release", min: 1, max: 5000, step: 1, unit: "ms", def: 100 },
    { key: "outputDb", label: "Output", min: -30, max: 30, step: 0.1, unit: "dB", bipolar: true, def: 0 },
  ],
  "multiband-compressor": [
    { key: "crossoverLowHz", label: "Low X", min: 40, max: 1000, step: 10, unit: "Hz", def: 120 },
    { key: "crossoverMidLowHz", label: "Lo-Mid X", min: 100, max: 8000, step: 50, unit: "Hz", def: 1500 },
    { key: "crossoverMidHighHz", label: "Hi-Mid X", min: 1000, max: 18000, step: 100, unit: "Hz", def: 5000 },
    { key: "lowThresholdDb", label: "Low Thr", min: -60, max: 0, step: 0.5, unit: "dB", def: -18 },
    { key: "midLowThresholdDb", label: "Lo-Mid Thr", min: -60, max: 0, step: 0.5, unit: "dB", def: -18 },
    { key: "midHighThresholdDb", label: "Hi-Mid Thr", min: -60, max: 0, step: 0.5, unit: "dB", def: -18 },
    { key: "highThresholdDb", label: "High Thr", min: -60, max: 0, step: 0.5, unit: "dB", def: -18 },
    { key: "lowRatio", label: "Low R", min: 1, max: 30, step: 0.1, unit: ":1", def: 3 },
    { key: "midLowRatio", label: "Lo-Mid R", min: 1, max: 30, step: 0.1, unit: ":1", def: 3 },
    { key: "midHighRatio", label: "Hi-Mid R", min: 1, max: 30, step: 0.1, unit: ":1", def: 3 },
    { key: "highRatio", label: "High R", min: 1, max: 30, step: 0.1, unit: ":1", def: 3 },
    { key: "outputGainDb", label: "Output", min: -18, max: 18, step: 0.5, unit: "dB", bipolar: true, def: 0 },
  ],
};

function rotaryProps(p: DynParam) {
  return {
    min: p.min,
    max: p.max,
    step: p.step,
    unit: p.unit,
    scaling: (p.log ? "log" : "linear") as "log" | "linear",
    bipolar: p.bipolar ?? false,
  };
}

export function ConsoleDynamics({ trackId }: { trackId: string | null }) {
  const [selected, setSelected] = useState<DynKind>("compressor");
  const [selectorOpen, setSelectorOpen] = useState(false);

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
  const slot = chain.find((e) => e.kind === selected) ?? null;
  const enabled = slot ? slot.enabled : true;
  const tap = useTrackTap(trackId, true);

  // Compressor curve canvas (only mounted for the compressor view).
  const compSlot = chain.find((e) => e.kind === "compressor") ?? null;
  const compParams = (compSlot?.params ?? {}) as Record<string, unknown>;
  const threshold = Number(compParams.thresholdDb ?? -18);
  const ratio = Number(compParams.ratio ?? 4);
  const kneeDb = Number(compParams.kneeDb ?? 6);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    if (selected !== "compressor") return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const parent = canvas.parentElement;
    const w = Math.max(120, parent?.clientWidth ?? 160);
    const h = Math.max(64, parent?.clientHeight ?? 96);
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    canvas.style.width = `${w}px`;
    canvas.style.height = `${h}px`;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const x = (db: number) => ((db + 60) / 60) * (w - 12) + 6;
    const y = (db: number) => (1 - (db + 60) / 60) * (h - 10) + 5;

    // Knee region shading
    const kneeStart = threshold - kneeDb / 2;
    const kneeEnd = threshold + kneeDb / 2;
    ctx.fillStyle = "rgba(167,139,250,0.08)";
    ctx.fillRect(x(kneeStart), 0, Math.max(0, x(kneeEnd) - x(kneeStart)), h);

    // Unity diagonal (dashed)
    ctx.strokeStyle = "rgba(255,255,255,0.10)";
    ctx.setLineDash([3, 4]);
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(x(-60), y(-60));
    ctx.lineTo(x(0), y(0));
    ctx.stroke();
    ctx.setLineDash([]);

    // Transfer curve
    ctx.strokeStyle = "#A78BFA";
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    for (let db = -60; db <= 0; db += 0.5) {
      const out = compressorTransferDb(db, threshold, ratio, kneeDb);
      const px = x(db), py = y(out);
      if (db === -60) ctx.moveTo(px, py);
      else ctx.lineTo(px, py);
    }
    ctx.stroke();

    // Threshold marker
    ctx.strokeStyle = "rgba(167,139,250,0.35)";
    ctx.beginPath();
    ctx.moveTo(x(threshold), 2);
    ctx.lineTo(x(threshold), h - 2);
    ctx.stroke();
  });

  if (!trackId || !track) {
    return (
      <div className="min-w-0 h-full border-r border-white/5 flex flex-col items-center justify-center text-center p-4">
        <p className="text-[10px] text-muted-foreground/60">Select a track to see dynamics.</p>
      </div>
    );
  }

  const grDb = tap?.gr.find(([id]) => id === slot?.id)?.[1] ?? 0;
  const grMag = Math.min(24, Math.max(0, -grDb));
  const grPct = (grMag / 24) * 100;

  const setParam = (key: string, value: number) => {
    const s = ensureTrackSlot(trackId, selected);
    setTrackEffectParam(trackId, s.effect.id, key, value);
  };
  const toggleSelected = () => {
    const s = ensureTrackSlot(trackId, selected);
    toggleTrackEffect(trackId, s.effect.id, !enabled);
  };

  const compEnabled = compSlot ? compSlot.enabled : true;
  const setComp = (key: string, value: number) => setParam(key, value); // selected === compressor here

  return (
    <div className="min-w-0 h-full flex flex-col border-r border-white/5 bg-[#0F1116] relative">
      {/* ── Module header: power · name + selector · GR ──────────────── */}
      <div className="h-9 flex-none flex items-center gap-1.5 px-2 border-b border-white/5">
        <button
          type="button"
          onClick={toggleSelected}
          title={enabled ? `Bypass ${DYN_META[selected].label}` : `Enable ${DYN_META[selected].label}`}
          aria-pressed={enabled}
          className={cn(
            "text-[13px] leading-none",
            enabled ? "text-[#C06CFF]" : "text-muted-foreground/40",
          )}
        >
          ◉
        </button>

        {/* Processor selector — one at a time, compact */}
        <div className="relative min-w-0 flex-1">
          <button
            type="button"
            onClick={() => setSelectorOpen((v) => !v)}
            aria-expanded={selectorOpen}
            aria-haspopup="listbox"
            className="flex w-full min-w-0 items-center gap-1 h-6 px-1.5 rounded border border-white/10 bg-[#171920] hover:border-[#A78BFA]/40 transition-colors"
          >
            <span className="text-[9.5px] font-bold text-foreground/90 truncate">
              {DYN_META[selected].label}
            </span>
            <ChevronDown className="w-3 h-3 flex-none text-muted-foreground/70" />
          </button>
          {selectorOpen && (
            <div
              role="listbox"
              aria-label="Dynamics processor"
              className="absolute left-0 top-7 z-30 w-44 rounded-md border border-[#38394D] bg-[#141522] shadow-xl shadow-black/50 py-0.5"
            >
              {DYN_ORDER.map((kind) => (
                <button
                  key={kind}
                  role="option"
                  aria-selected={selected === kind}
                  onClick={() => {
                    setSelected(kind);
                    setSelectorOpen(false);
                  }}
                  className={cn(
                    "w-full h-6 px-2 flex items-center text-[8.5px] font-medium text-left transition-colors",
                    selected === kind
                      ? "bg-[#351456] text-[#F4EAFF]"
                      : "text-muted-foreground hover:text-foreground hover:bg-white/5",
                  )}
                >
                  {DYN_META[kind].label}
                  {chain.find((e) => e.kind === kind) && (
                    <span className="ml-auto w-1.5 h-1.5 rounded-full bg-violet-400/80" title="Instance exists in this chain" />
                  )}
                </button>
              ))}
            </div>
          )}
        </div>

        {/* Gain-reduction meter — real tap telemetry */}
        <div className="flex-none flex items-center gap-1" title={`Gain reduction ${grMag.toFixed(1)} dB`}>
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

      {/* ── Selected processor body ──────────────────────────────────── */}
      {selected === "compressor" ? (
        <div className="flex-1 min-h-0 flex flex-col p-2 gap-1.5 overflow-hidden">
          {/* Transfer curve */}
          <div className="flex-[1.15] min-h-[64px] rounded border border-white/8 bg-[#0A0B14] overflow-hidden relative">
            <canvas ref={canvasRef} className="block w-full h-full" />
          </div>
          {/* Primary row */}
          <div className="flex-none grid grid-cols-4 gap-1 place-items-center">
            <ProfessionalRotaryControl
              label="Thresh" value={threshold} defaultValue={-18}
              min={-60} max={0} step={0.1} unit="dB" size="compact" disabled={!compEnabled}
              onChange={(v) => setComp("thresholdDb", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor threshold")}
            />
            <ProfessionalRotaryControl
              label="Ratio" value={ratio} defaultValue={4}
              min={1} max={20} step={0.1} unit=":1" size="compact" disabled={!compEnabled}
              onChange={(v) => setComp("ratio", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor ratio")}
            />
            <ProfessionalRotaryControl
              label="Attack" value={Number(compParams.attackMs ?? 10)} defaultValue={10}
              min={0} max={500} step={0.1} unit="ms" scaling="log" size="compact" disabled={!compEnabled}
              onChange={(v) => setComp("attackMs", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor attack")}
            />
            <ProfessionalRotaryControl
              label="Release" value={Number(compParams.releaseMs ?? 100)} defaultValue={100}
              min={10} max={2000} step={1} unit="ms" size="compact" disabled={!compEnabled}
              onChange={(v) => setComp("releaseMs", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor release")}
            />
          </div>
          {/* Secondary row */}
          <div className="flex-none grid grid-cols-4 gap-1 place-items-center border-t border-white/5 pt-1.5">
            <ProfessionalRotaryControl
              label="Knee" value={kneeDb} defaultValue={6}
              min={0} max={40} step={0.1} unit="dB" size="compact" disabled={!compEnabled}
              onChange={(v) => setComp("kneeDb", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor knee")}
            />
            <ProfessionalRotaryControl
              label="In Gain" value={Number(compParams.inputGainDb ?? 0)} defaultValue={0}
              min={-12} max={12} step={0.1} unit="dB" size="compact" bipolar disabled={!compEnabled}
              onChange={(v) => setComp("inputGainDb", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor input trim")}
            />
            <ProfessionalRotaryControl
              label="Makeup" value={Number(compParams.makeupGainDb ?? 0)} defaultValue={0}
              min={-12} max={24} step={0.1} unit="dB" size="compact" bipolar disabled={!compEnabled}
              onChange={(v) => setComp("makeupGainDb", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor makeup")}
            />
            <ProfessionalRotaryControl
              label="Mix" value={Number(compParams.mix ?? 100)} defaultValue={100}
              min={0} max={100} step={1} unit="%" size="compact" disabled={!compEnabled}
              onChange={(v) => setComp("mix", v)}
              onGestureBegin={beginEffectDrag} onGestureEnd={() => endEffectDrag("Compressor dry/wet")}
            />
          </div>
        </div>
      ) : (
        <div className="flex-1 min-h-0 overflow-y-auto custom-scrollbar p-2">
          <div className="grid grid-cols-4 gap-y-2 gap-x-1 place-items-center content-start">
            {DYN_PARAMS[selected].map((p) => {
              const raw = (slot?.params as Record<string, unknown> | undefined)?.[p.key];
              const value = typeof raw === "number" && Number.isFinite(raw) ? raw : p.def;
              return (
                <ProfessionalRotaryControl
                  key={p.key}
                  label={p.label}
                  value={value}
                  defaultValue={p.def}
                  {...rotaryProps(p)}
                  size="compact"
                  disabled={!enabled}
                  onChange={(v) => setParam(p.key, v)}
                  onGestureBegin={beginEffectDrag}
                  onGestureEnd={() => endEffectDrag(`${DYN_META[selected].label} ${p.label}`)}
                />
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
