/**
 * panels/components/effect-visualization.ts
 * ─────────────────────────────────────────────────────────────────────────────
 * Phase 6 (Audacity model, reviewer-approved): the effect-level visualization
 * contract is NARROWED to four shared graph components plus numeric states.
 * Only FOUR graphs exist:
 *
 *   A. eqCurve        — Parametric EQ (full), Bass & Treble (compact)
 *   B. dynamicsCurve  — Compressor / Limiter / Gate / Expander
 *   C. localWaveform  — De-Click (contextual zoomed region)
 *   D. spectralPreview— Noise Reduction (collapsed), spectrum-analyzer
 *
 * Everything else is `numeric` (parameter/measurement readouts, no canvas) or
 * `null` (controls only — Reverb, Delay, etc.). `numeric` and `null` are
 * visualization STATES, not graph components.
 *
 * Graphs compute their curves through the NATIVE ENGINE's `effect_curve` probe
 * (the UI never owns DSP math).
 */

import type { AudioAnalysisFrame } from "../audio-analysis-engine";

export type EffectVisualization =
  | { type: "eqCurve"; variant: "full" | "compact" | "graphic" | "scientific" | "filter" | "fft" }
  | { type: "dynamicsCurve"; withWaveform?: boolean; variant?: "standard" | "tube" | "multiband" | "gate" | "expander" | "limiter" }
  | { type: "deEsserCurve" }
  | { type: "deHumCurve" }
  | { type: "localWaveform" }
  | { type: "spectralPreview"; collapsed: boolean }
  | { type: "levelMeter" }
  | { type: "reverbSpatial" }
  | { type: "reverbDecay" }
  | { type: "delayTaps" }
  | { type: "modulationGraph"; mode: "chorus" | "flanger" | "phaser" }
  | { type: "waveshaperCurve" }
  | { type: "channelMatrix" }
  | { type: "stereoScope" }
  | { type: "dereverbGraph" }
  /**
   * Whole-clip POST-EFFECT waveform, re-rendered as params change.
   * `chain: "full"` renders the clip's ENTIRE live rack (e.g. Gain → Normalize)
   * so the graph shows the true current status of the audio (user directive for
   * normalize / loudness-normalize); absent → single-effect render (compressor).
   */
  | { type: "staticWaveform"; chain?: "single" | "full" }
  | { type: "numeric"; rows: NumericRowSpec[] }
  | null;

/** A numeric readout row. `frameKey` selects a MEASURED value from the live
 *  analysis frame; `paramKey` selects a parameter value; `harmonics` derives
 *  the de-hum notch list (baseFreq × 1..N, the ACTUAL notches in the chain);
 *  `requiredGain` derives target − measured (the gain Normalize WANTS to
 *  apply, before boost/cut clamping — honest UI: Applied may differ);
 *  text rows are static. */
export interface NumericRowSpec {
  label: string;
  source:
    | { kind: "param"; key: string; unit?: string; transform?: "db" | "pct" | "raw" }
    | { kind: "frame"; key: "dryPeakDb" | "wetPeakDb" | "dryWetDeltaDb" | "wetRmsDb" }
    | { kind: "requiredGain" }
    | { kind: "harmonics" }
    | { kind: "text"; value: string };
  /** Optional formatting hint. */
  format?: "db" | "dbfs" | "lufs" | "dbtp" | "hz" | "pct" | "raw" | "hzList";
}

const V = <T,>(v: T): EffectVisualization => v as unknown as EffectVisualization;

/**
 * The per-effect visualization mapping (frozen table, reviewer §17).
 */
export function effectVisualization(kind: string): EffectVisualization {
  switch (kind) {
    // A. EQ & filter curves
    case "parametric-eq":
      return V({ type: "eqCurve", variant: "full" });
    case "bass-treble":
      return V({ type: "eqCurve", variant: "compact" });
    case "graphic-eq":
      return V({ type: "eqCurve", variant: "graphic" });
    case "scientific-filter":
      return V({ type: "eqCurve", variant: "scientific" });
    case "standalone-filter":
      return V({ type: "eqCurve", variant: "filter" });
    case "fft-filter":
      return V({ type: "eqCurve", variant: "fft" });

    // B. Dynamics transfer curves
    case "compressor":
      return V({ type: "dynamicsCurve", withWaveform: true, variant: "standard" });
    case "tube-compressor":
      return V({ type: "dynamicsCurve", variant: "tube" });
    case "limiter":
      return V({ type: "dynamicsCurve", variant: "limiter" });
    case "noise-gate":
      return V({ type: "dynamicsCurve", variant: "gate" });
    case "expander":
    case "gate-expander":
      return V({ type: "dynamicsCurve", variant: "expander" });
    case "multiband-compressor":
      return V({ type: "dynamicsCurve", variant: "multiband" });

    // C. Specialized response curves
    case "de-esser":
      return V({ type: "deEsserCurve" });
    case "de-hum":
      return V({ type: "deHumCurve" });

    // D. Waveforms & transient visuals
    case "de-click":
      return V({ type: "localWaveform" });

    // E. Spectral preview
    case "noise-reduction":
      return V({ type: "spectralPreview", collapsed: true });
    case "spectrum-analyzer":
      return V({ type: "spectralPreview", collapsed: false });

    // F. Reverb & Spatial
    case "reverb":
      return V({ type: "reverbSpatial" });
    case "stereo-tools":
      return V({ type: "stereoScope" });
    case "channel-mixer":
      return V({ type: "channelMatrix" });
    case "dereverb":
      return V({ type: "dereverbGraph" });

    // G. Time & Modulation
    case "delay":
    case "multitap-delay":
    case "analog-delay":
      return V({ type: "delayTaps" });
    case "chorus":
      return V({ type: "modulationGraph", mode: "chorus" });
    case "flanger":
      return V({ type: "modulationGraph", mode: "flanger" });
    case "phaser":
      return V({ type: "modulationGraph", mode: "phaser" });
    case "audio-saturation":
      return V({ type: "waveshaperCurve" });

    // H. Meters & Static Waveforms
    case "amplify-gain":
      return V({ type: "levelMeter" });
    case "normalize":
    case "loudness-normalize":
      return V({ type: "staticWaveform", chain: "full" });

    case "speech-focus":
    case "pitch-shift":
    case "time-stretch":
    case "loudness-meter":
    default:
      return null;
  }
}

/** True when the effect card should render ANY visualization surface. */
export function hasEffectVisualization(kind: string): boolean {
  return effectVisualization(kind) !== null;
}

// ─── Formatting for numeric rows ────────────────────────────────────────────

export function formatNumericRow(
  row: NumericRowSpec,
  params: Record<string, any>,
  frame: AudioAnalysisFrame | null
): string {
  let value: number | null = null;
  let text: string | null = null;
  if (row.source.kind === "param") {
    const v = params[row.source.key];
    if (typeof v === "number") value = v;
    else if (typeof v === "string" && row.format === "hz") {
      const n = Number(v);
      if (Number.isFinite(n)) value = n;
    }
  } else if (row.source.kind === "requiredGain") {
    // Required gain = targetPeakDb − measuredPeakDb, computed from the SAME
    // whole-clip measurement the chain builder consumes (__measuredPeakDb,
    // injected at compile time). NOT the live per-frame dry level — normalize
    // is a whole-clip measurement. "—" until a measurement exists: the UI
    // never invents a number.
    const target = params.targetPeakDb;
    const measured = params.__measuredPeakDb;
    if (typeof target === "number" && typeof measured === "number" && Number.isFinite(measured)) {
      value = target - measured;
    }
  } else if (row.source.kind === "frame" && frame) {
    switch (row.source.key) {
      case "dryPeakDb": value = frame.dryPeakDb ?? null; break;
      case "wetPeakDb": value = frame.wetPeakDb ?? null; break;
      case "dryWetDeltaDb": value = frame.dryWetLevelDeltaDb ?? null; break;
      case "wetRmsDb": value = frame.wetRmsDb ?? null; break;
    }
  } else if (row.source.kind === "harmonics") {
    // The ACTUAL notch list the chain builds (baseFreq × 1..N ≤ 18 kHz —
    // same cap as the de-hum builder). Informational, not a measurement.
    const base = Number(params.baseFreq ?? 60);
    const count = Math.max(0, Math.round(Number(params.harmonics ?? 4)));
    const list: number[] = [];
    for (let h = 1; h <= count; h++) {
      const f = base * h;
      if (f > 18000) break;
      list.push(f);
    }
    text = list.length ? list.map((f) => `${Math.round(f)}`).join(" · ") + " Hz" : "—";
  } else if (row.source.kind === "text") {
    text = row.source.value;
  }
  if (text !== null) return text;
  if (value == null || !Number.isFinite(value)) return "—";
  switch (row.format) {
    case "db": return `${value >= 0 ? "+" : ""}${value.toFixed(1)} dB`;
    case "dbfs": return `${value.toFixed(1)} dBFS`;
    case "lufs": return `${value.toFixed(1)} LUFS`;
    case "dbtp": return `${value.toFixed(1)} dBTP`;
    case "hz": return value >= 1000 ? `${(value / 1000).toFixed(1)} kHz` : `${Math.round(value)} Hz`;
    case "pct": return `${Math.round(value)}%`;
    case "hzList": return text ?? "—";
    default: return value.toFixed(1);
  }
}
