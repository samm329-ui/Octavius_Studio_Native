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
import { ModuleHeader } from "./ws-module-header";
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
        className="appearance-none h-5 w-full bg-[#1B1E28] border border-[#292C37] rounded pl-1.5 pr-5 text-[9px] text-[#E7E8EF] focus:outline-none focus:border-[#A78BFA]/50 disabled:opacity-40"
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>{o.label}</option>
        ))}
      </select>
      <ChevronDown className="pointer-events-none absolute right-1 top-1/2 -translate-y-1/2 w-2.5 h-2.5 text-[#858A99]" />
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
      <div className="min-w-0 h-full border-r border-[#20222D] flex flex-col items-center justify-center text-center p-4">
        <p className="text-[10px] text-[#858A99]">Select a track to see its equalizer.</p>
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
      <span className="text-[8px] font-mono text-[#858A99] leading-none">{label}</span>
    </div>
  );

  return (
    <div className="min-w-0 h-full flex flex-col border-r border-[#20222D] bg-[#151720]">
      {/* Module header — power = real slot bypass */}
      <ModuleHeader
        title={view === "parametric" ? "Parametric EQ" : "Graphic EQ"}
        enabled={view === "parametric" ? eqEnabled : geqEnabled}
        onToggle={view === "parametric" ? toggleEqSlot : toggleGeqSlot}
        onToggleTitle={{ on: "Enable equalizer", off: "Bypass equalizer" }}
      >
        <div className="flex items-center rounded-md bg-[#1B1E28] border border-[#292C37] p-0.5">
          {(["parametric", "graphic"] as const).map((v) => (
            <button
              key={v}
              type="button"
              onClick={() => setView(v)}
              aria-pressed={view === v}
              className={cn(
                "px-2 py-1 rounded text-[9px] font-medium transition-colors",
                view === v
                  ? "bg-[rgba(167,139,250,0.18)] text-[#C4B5FD]"
                  : "text-[#858A99] hover:text-[#E7E8EF]",
              )}
            >
              {v === "parametric" ? "Parametric" : "Graphic"}
            </button>
          ))}
        </div>
      </ModuleHeader>

      <div className="flex-1 min-h-0 overflow-hidden flex flex-col p-2 gap-1.5">
        {view === "parametric" ? (
          <>
            {/* Response curve — the module's instrument */}
            <div className="flex-none h-[56%] min-h-[96px] rounded-md border border-[#20222D] bg-[#0D0E14] overflow-hidden">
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
                  aria-pressed={selectedBand === b.prefix}
                  className={cn(
                    "h-5 min-w-[22px] px-1.5 rounded text-[9px] font-medium border transition-colors",
                    selectedBand === b.prefix
                      ? "border-[rgba(167,139,250,0.45)] text-[#C4B5FD] bg-[rgba(167,139,250,0.16)]"
                      : "border-[#292C37] text-[#858A99] hover:text-[#E7E8EF] hover:border-[#383C4A]",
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
                  "ml-auto h-5 px-2 rounded border text-[9px] font-medium transition-colors",
                  selected?.enabled
                    ? "border-[rgba(167,139,250,0.4)] text-[#A78BFA] bg-[rgba(167,139,250,0.1)]"
                    : "border-[#292C37] text-[#858A99]",
                )}
              >
                {selected?.enabled ? "Band on" : "Band off"}
              </button>
            </div>
            {/* Selected band controls */}
            {selected && (
              <div className="flex items-center justify-around gap-1 flex-none pt-0.5 border-t border-[#20222D]">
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
            <div className="flex-none flex items-center justify-between pt-0.5 border-t border-[#20222D]">
              <span className="text-[9px] text-[#858A99]">31 × ISO ⅓-oct · master {Number(gParams.masterGainDb ?? 0).toFixed(1)} dB</span>
              <button
                type="button"
                onClick={resetGeq}
                className="flex items-center gap-1 px-1.5 py-0.5 rounded text-[9px] font-medium text-[#858A99] hover:text-[#E7E8EF] hover:bg-white/[0.04]"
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
