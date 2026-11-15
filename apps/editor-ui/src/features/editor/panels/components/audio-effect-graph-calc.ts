/**
 * panels/components/audio-effect-graph-calc.ts
 *
 * Small data-reshaping helpers for the graph renderers. NO DSP math lives
 * here: curve/transfer computation is the NATIVE engine (`effect_curve` probe,
 * see audio-effect-graph.tsx) — this module only reshapes native DTO numbers
 * for drawing and readouts.
 */

import type {
  NativeClipPreview,
  NativeWaveColumn,
} from "../../bridge/native-audio-transport";

/**
 * Exact numeric readouts for the post-effect waveform card, measured by the
 * NATIVE engine (`session_clip_preview`). The UI never invents a number:
 * silence/unknown renders as "—".
 */
function exactValueLinesFromNative(
  kind: string,
  params: Record<string, any>,
  preview: NativeClipPreview
): string[] {
  const fmt = (d: number | null, unit: string, signed = false) =>
    d == null || !Number.isFinite(d)
      ? `— ${unit}`
      : `${signed && d >= 0 ? "+" : ""}${d.toFixed(1)} ${unit}`;
  const finite = (v: number | null | undefined): number | null =>
    typeof v === "number" && Number.isFinite(v) ? v : null;

  const outPeak = finite(preview.outputPeakDb);
  if (kind === "loudness-normalize") {
    const target = typeof params.targetLufs === "number" ? params.targetLufs : null;
    return [
      `TGT ${fmt(target, "LUFS")}`,
      `OUT ${fmt(finite(preview.outputLufs), "LUFS")}`,
      `PEAK ${fmt(outPeak, "dBFS")}`,
    ];
  }
  // normalize (peak)
  const target = typeof params.targetPeakDb === "number" ? params.targetPeakDb : null;
  const srcPeak = finite(preview.sourcePeakDb);
  const gain = srcPeak != null && outPeak != null ? outPeak - srcPeak : null;
  return [
    `TGT ${fmt(target, "dBFS")}`,
    `PEAK ${fmt(outPeak, "dBFS")}`,
    `Δ ${fmt(gain, "dB", true)}`,
  ];
}

/** Interleave native `[min,max]` columns into the graph's peak buffer. */
function peaksFromColumns(columns: NativeWaveColumn[] | null | undefined): Float32Array {
  if (!columns || columns.length === 0) return new Float32Array(0);
  const out = new Float32Array(columns.length * 2);
  for (let i = 0; i < columns.length; i++) {
    out[i * 2] = columns[i][0];
    out[i * 2 + 1] = columns[i][1];
  }
  return out;
}

/** 256-entry perceptual ramp for the spectrogram: deep indigo → violet →
 *  magenta → soft ivory at hot levels. Boosts quiet structure perceptually. */
const SPECTRUM_LUT: string[] = (() => {
  const stops: Array<[number, [number, number, number]]> = [
    [0.0, [10, 8, 24]],
    [0.22, [52, 31, 112]],
    [0.45, [114, 58, 185]],
    [0.68, [176, 89, 225]],
    [0.85, [226, 148, 240]],
    [1.0, [255, 236, 246]],
  ];
  const lut: string[] = [];
  for (let i = 0; i < 256; i++) {
    const v = i / 255;
    let s = 0;
    while (s < stops.length - 2 && v > stops[s + 1][0]) s++;
    const [t0, c0] = stops[s];
    const [t1, c1] = stops[s + 1];
    const u = Math.min(1, Math.max(0, (v - t0) / (t1 - t0)));
    const r = Math.round(c0[0] + (c1[0] - c0[0]) * u);
    const g = Math.round(c0[1] + (c1[1] - c0[1]) * u);
    const b = Math.round(c0[2] + (c1[2] - c0[2]) * u);
    lut.push(`rgb(${r},${g},${b})`);
  }
  return lut;
})();

function dbToColor(db: number, minDb: number, maxDb: number): string {
  const v = Math.max(0, Math.min(1, (db - minDb) / (maxDb - minDb)));
  // Perceptual gamma: boost quiet structure within the fixed display window.
  const idx = Math.round(Math.pow(v, 0.75) * 255);
  return SPECTRUM_LUT[idx];
}

function normalizeSpecToWave(spec: Float32Array): Float32Array {
  const out = new Float32Array(spec.length);
  let min = Infinity;
  let max = -Infinity;
  for (let i = 0; i < spec.length; i++) {
    if (spec[i] < min) min = spec[i];
    if (spec[i] > max) max = spec[i];
  }
  const span = Math.max(1e-6, max - min);
  for (let i = 0; i < spec.length; i++) {
    out[i] = ((spec[i] - min) / span) * 2 - 1;
  }
  return out;
}

export {
  peaksFromColumns,
  exactValueLinesFromNative,
  dbToColor,
  normalizeSpecToWave,
};
