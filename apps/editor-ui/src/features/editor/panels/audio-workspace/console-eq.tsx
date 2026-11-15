/**
 * console-eq.tsx — Equalizer section of the Core Console.
 *
 * Two views over the SAME track insert chain instances — the rack shows
 * them as TRACK FX cards; there is one set of DSP per track.
 *   Parametric — interactive response curve (drag band nodes), per-band
 *                Freq / Gain / Q controls.
 *   Graphic    — 31 ISO third-octave band faders + response curve.
 *
 * Both views read/write the track chain's parametric-eq / graphic-eq slots;
 * slots are created on first touch, never on view.
 */

import React, { useMemo, useState } from "react";
import { cn } from "@/lib/utils";
import { ChevronDown, RotateCcw } from "lucide-react";
import { useEngineSelector } from "../../engine/engine-provider";
import { Slider } from "@/components/ui/slider";
import { ProfessionalRotaryControl } from "../components/audio-fx/rotary-control";
import { beginEffectDrag, endEffectDrag } from "../../player/effect-drag";
import {
  ensureTrackSlot,
  setTrackEffectParam,
  setTrackEffectParams,
  toggleTrackEffect,
} from "../../engine/audio-track-ops";
import {
  parametricEqBands,
  GEQ31_FREQS,
  GEQ31_LABELS,
  GEQ_Q,
} from "../components/audio-fx/eq-curves";
import { EqResponseCurve, type CurveBand } from "../components/audio-fx/eq-response-curve";

/** Select dropdown for filter shape (small, native, no popover machinery). */
function TypeSelect({
  value,
  options,
  onChange,
  disabled,
}: {
  value: string;
  options: { label: string; value: string }[];
  onChange: (v: string) => void;
  disabled?: boolean;
}) {
  return (
    <div className="relative h-5 min-w-0 max-w-[86px]">
      <select
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
        className="appearance-none h-5 w-full bg-[#171920] border border-white/10 rounded pl-1 pr-4 text-[8px] text-foreground/85 focus:outline-none focus:border-[#A78BFA]/50 disabled:opacity-40"
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>{o.label}</option>
        ))}
      </select>
      <ChevronDown className="pointer-events-none absolute right-1 top-1/2 -translate-y-1/2 w-2.5 h-2.5 text-muted-foreground/70" />
    </div>
  );
}

const PEQ_TYPE_OPTIONS = [
  { label: "Peak", value: "peaking" },
  { label: "Notch", value: "notch" },
  { label: "Band", value: "bandpass" },
];
const LOWSHELF_TYPE_OPTIONS = [
  { label: "Low shelf", value: "lowshelf" },
  { label: "Peak", value: "peaking" },
];
const HIGHSHELF_TYPE_OPTIONS = [
  { label: "High shelf", value: "highshelf" },
  { label: "Low pass", value: "lowpass" },
];

function bandOptions(prefix: string) {
  if (prefix === "lowShelf") return LOWSHELF_TYPE_OPTIONS;
  if (prefix === "highShelf") return HIGHSHELF_TYPE_OPTIONS;
  return PEQ_TYPE_OPTIONS;
}

export function ConsoleEq({ trackId }: { trackId: string | null }) {
  const [view, setView] = useState<"parametric" | "graphic">("parametric");
  const [selectedBand, setSelectedBand] = useState<string>("band1");

  const state = useEngineSelector((s) => s);
  const track = trackId ? state.tracks[trackId] : null;
  const chain = useMemo(
    () => ((track?.appliedEffects ?? []) as Array<{ id: string; kind: string; enabled: boolean; params: Record<string, unknown> }>),
    [track],
  );
  const pSlot = chain.find((e) => e.kind === "parametric-eq") ?? null;
  const gSlot = chain.find((e) => e.kind === "graphic-eq") ?? null;
  const pParams = (pSlot?.params ?? {}) as Record<string, unknown>;
  const gParams = (gSlot?.params ?? {}) as Record<string, unknown>;
  const bands = useMemo(() => parametricEqBands(pParams), [pParams]);
  const selected = bands.find((b) => b.prefix === selectedBand) ?? bands[0] ?? null;

  const curveBands: CurveBand[] = bands.map((b) => ({
    prefix: b.prefix,
    ty: b.ty,
    freq: b.freq,
    gainDb: b.gainDb,
    q: b.q,
    enabled: b.enabled,
    hasGain: b.hasGain,
  }));

  if (!trackId || !track) {
    return (
      <div className="min-w-0 h-full border-r border-white/5 flex flex-col items-center justify-center text-center p-4">
        <p className="text-[10px] text-muted-foreground/60">Select a track to see its equalizer.</p>
      </div>
    );
  }

  const setParam = (key: string, value: number | string | boolean) => {
    const s = ensureTrackSlot(trackId, view === "parametric" ? "parametric-eq" : "graphic-eq");
    setTrackEffectParam(trackId, s.effect.id, key, value);
  };

  const setEqParam = (key: string, value: number | string | boolean) => {
    const s = ensureTrackSlot(trackId, "parametric-eq");
    setTrackEffectParam(trackId, s.effect.id, key, value);
  };

  const setBandPatch = (prefix: string, patch: { freq?: number; gainDb?: number }) => {
    const s = ensureTrackSlot(trackId, "parametric-eq");
    if (patch.freq !== undefined) setTrackEffectParam(trackId, s.effect.id, `${prefix}Freq`, patch.freq);
    if (patch.gainDb !== undefined && prefix !== "hpf") {
      setTrackEffectParam(trackId, s.effect.id, `${prefix}Gain`, patch.gainDb);
    }
  };

  const toggleEqSlot = () => {
    const s = ensureTrackSlot(trackId, "parametric-eq");
    toggleTrackEffect(trackId, s.effect.id, !s.effect.enabled);
  };

  const toggleGeqSlot = () => {
    const s = ensureTrackSlot(trackId, "graphic-eq");
    toggleTrackEffect(trackId, s.effect.id, !s.effect.enabled);
  };

  const eqEnabled = pSlot ? pSlot.enabled : true;
  const geqEnabled = gSlot ? gSlot.enabled : true;

  const resetGeq = () => {
    const s = ensureTrackSlot(trackId, "graphic-eq");
    const zeros: Record<string, number> = {};
    for (let i = 0; i < 31; i++) zeros[`b${i}`] = 0;
    zeros.masterGainDb = 0;
    setTrackEffectParams(trackId, s.effect.id, zeros);
  };

  const fader = (key: string, value: number, label: string) => (
    <div key={key} className="flex flex-col items-center gap-0.5 flex-none h-full">
      <Slider
        orientation="vertical"
        min={-24}
        max={24}
        step={0.5}
        value={[value]}
        aria-label={`${label} Hz`}
        title={`${label} Hz — ${value >= 0 ? "+" : ""}${value.toFixed(1)} dB`}
        onValueChange={([v]) => setTrackEffectParam(trackId, ensureTrackSlot(trackId, "graphic-eq").effect.id, key, v)}
        onDoubleClick={() => setTrackEffectParam(trackId, ensureTrackSlot(trackId, "graphic-eq").effect.id, key, 0)}
        className="h-full min-h-[72px] w-[10px]"
      />
      <span className="text-[6px] text-muted-foreground/55 font-mono leading-none">{label}</span>
    </div>
  );

  return (
    <div className="min-w-0 h-full flex flex-col border-r border-white/5 bg-[#0F1116]">
      {/* Module header — power = real slot bypass */}
      <div className="h-9 flex-none flex items-center gap-1.5 px-2 border-b border-white/5">
        <button
          type="button"
          onClick={view === "parametric" ? toggleEqSlot : toggleGeqSlot}
          title={(view === "parametric" ? eqEnabled : geqEnabled) ? "Bypass equalizer" : "Enable equalizer"}
          aria-pressed={view === "parametric" ? eqEnabled : geqEnabled}
          className={cn(
            "text-[13px] leading-none",
            (view === "parametric" ? eqEnabled : geqEnabled)
              ? "text-[#C06CFF]"
              : "text-muted-foreground/40",
          )}
        >
          ◉
        </button>
        <span className="text-[10px] font-bold text-foreground/90 truncate">
          {view === "parametric" ? "Parametric EQ" : "Graphic EQ"}
        </span>
        <div className="ml-auto flex items-center rounded border border-white/10 overflow-hidden">
          {(["parametric", "graphic"] as const).map((v) => (
            <button
              key={v}
              type="button"
              onClick={() => setView(v)}
              className={cn(
                "px-1.5 py-0.5 text-[7.5px] font-semibold uppercase tracking-wider",
                view === v ? "bg-[#A78BFA]/20 text-[#A78BFA]" : "text-muted-foreground/60 hover:text-foreground",
              )}
            >
              {v === "parametric" ? "Parametric" : "Graphic"}
            </button>
          ))}
        </div>
      </div>

      <div className="flex-1 min-h-0 overflow-hidden flex flex-col p-2 gap-1.5">
        {view === "parametric" ? (
          <>
            {/* Response curve — ~56% of the module body */}
            <div className="flex-none h-[56%] min-h-[88px] rounded border border-white/8 bg-[#0A0B14] overflow-hidden">
              <EqResponseCurve
                bands={curveBands}
                fill
                className="w-full h-full"
                rangeDb={18}
                onBandPatch={(prefix, patch) => setBandPatch(prefix, patch)}
              />
            </div>
            {/* Band selector chips */}
            <div className="flex items-center gap-0.5 flex-none">
              {bands.map((b) => (
                <button
                  key={b.prefix}
                  type="button"
                  onClick={() => setSelectedBand(b.prefix)}
                  className={cn(
                    "h-4 px-1 rounded-sm text-[7px] font-semibold border transition-colors",
                    selectedBand === b.prefix
                      ? "border-[#A78BFA]/60 text-[#C4B5FD] bg-[#A78BFA]/15"
                      : "border-white/10 text-muted-foreground/60 hover:text-foreground",
                  )}
                  title={b.label}
                >
                  {b.prefix === "hpf" ? "HP" : b.prefix === "lowShelf" ? "LS" : b.prefix === "highShelf" ? "HS" : b.prefix.replace("band", "B")}
                </button>
              ))}
              <button
                type="button"
                onClick={() => selected && setEqParam(`${selected.prefix}Enable`, !selected.enabled)}
                title={selected?.enabled ? "Bypass band" : "Enable band"}
                className={cn(
                  "ml-auto h-4 px-1.5 rounded-sm border text-[7px] font-bold uppercase tracking-wider",
                  selected?.enabled
                    ? "border-violet-400/40 text-violet-300"
                    : "border-white/15 text-muted-foreground/60",
                )}
              >
                {selected?.enabled ? "Band on" : "Band off"}
              </button>
            </div>
            {/* Selected band controls */}
            {selected && (
              <div className="flex items-center justify-around gap-1 flex-none pt-0.5 border-t border-white/5">
                <ProfessionalRotaryControl
                  label="Freq"
                  value={selected.freq}
                  defaultValue={selected.prefix === "hpf" ? 80 : selected.prefix === "lowShelf" ? 120 : selected.prefix === "highShelf" ? 12000 : selected.prefix === "band1" ? 500 : selected.prefix === "band2" ? 1500 : selected.prefix === "band3" ? 4000 : 9000}
                  min={20}
                  max={20000}
                  step={1}
                  scaling="log"
                  unit="Hz"
                  size="compact"
                  disabled={!eqEnabled}
                  onChange={(v) => setEqParam(`${selected.prefix}Freq`, Math.round(v))}
                  onGestureBegin={beginEffectDrag}
                  onGestureEnd={() => endEffectDrag("EQ frequency")}
                />
                {selected.hasGain && (
                  <ProfessionalRotaryControl
                    label="Gain"
                    value={selected.gainDb}
                    defaultValue={0}
                    min={-18}
                    max={18}
                    step={0.1}
                    unit="dB"
                    bipolar
                    size="compact"
                    disabled={!eqEnabled}
                    onChange={(v) => setEqParam(`${selected.prefix}Gain`, v)}
                    onGestureBegin={beginEffectDrag}
                    onGestureEnd={() => endEffectDrag("EQ gain")}
                  />
                )}
                <ProfessionalRotaryControl
                  label="Q"
                  value={selected.q}
                  defaultValue={selected.prefix === "hpf" ? 0.7 : 1.0}
                  min={0.1}
                  max={12}
                  step={0.01}
                  size="compact"
                  disabled={!eqEnabled}
                  onChange={(v) => setEqParam(`${selected.prefix}Q`, v)}
                  onGestureBegin={beginEffectDrag}
                  onGestureEnd={() => endEffectDrag("EQ Q")}
                />
                {selected.prefix !== "hpf" && (
                  <TypeSelect
                    value={String(pParams[selected.typeKey] ?? selected.ty)}
                    options={bandOptions(selected.prefix)}
                    onChange={(v) => setEqParam(selected.typeKey, v)}
                    disabled={!eqEnabled}
                  />
                )}
              </div>
            )}
          </>
        ) : (
          <>
            <EqResponseCurve
              bands={GEQ31_FREQS.map((f, i) => ({
                prefix: `b${i}`,
                ty: "peaking" as const,
                freq: f,
                gainDb: Number(gParams[`b${i}`] ?? 0),
                q: GEQ_Q,
                enabled: true,
                hasGain: true,
              }))}
              fill
              className="flex-[2] min-h-[80px]"
              rangeDb={24}
            />
            <div
              className="flex-1 min-h-0 flex items-end gap-[1px] overflow-x-auto custom-scrollbar pb-0.5"
              onPointerDown={() => beginEffectDrag()}
              onPointerUp={() => endEffectDrag("Graphic EQ")}
            >
              {GEQ31_FREQS.map((f, i) =>
                fader(`b${i}`, Number(gParams[`b${i}`] ?? 0), GEQ31_LABELS[i]),
              )}
            </div>
            <div className="flex-none flex items-center justify-between pt-0.5 border-t border-white/5">
              <span className="text-[7px] text-muted-foreground/55">31 × ISO ⅓-oct · master {Number(gParams.masterGainDb ?? 0).toFixed(1)} dB</span>
              <button
                type="button"
                onClick={resetGeq}
                className="flex items-center gap-1 px-1.5 py-0.5 rounded text-[7.5px] font-semibold text-muted-foreground/70 hover:text-foreground hover:bg-white/5"
              >
                <RotateCcw className="w-2.5 h-2.5" /> Reset all
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
