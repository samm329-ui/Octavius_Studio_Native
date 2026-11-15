/**
 * eq-curves.ts — RBJ biquad math mirrored from the native engine
 * (`rust/export/crates/audio/src/dsp.rs` §RBJ cookbook, and
 * `probe.rs` composite EQ responses).
 *
 * Response curves are computed for the graph displays; the native DSP is the
 * authority for the audio itself. The two implementations are written from
 * the same cookbook formulas, so displayed curves match what the engine
 * computes (the native probe tests hold the response-domain tolerance).
 */

export type BiquadType =
  | "lowpass"
  | "highpass"
  | "bandpass"
  | "lowshelf"
  | "highshelf"
  | "peaking"
  | "notch"
  | "allpass";

export interface BiquadCoeffs {
  b0: number; b1: number; b2: number; a1: number; a2: number;
}

export function biquadCoeffs(
  ty: BiquadType,
  freq: number,
  q: number,
  gainDb: number,
  sampleRate = 48000,
): BiquadCoeffs {
  const f0 = Math.min(Math.max(freq, 10), sampleRate * 0.45);
  const w0 = (2 * Math.PI * f0) / sampleRate;
  const cw = Math.cos(w0);
  const sw = Math.sin(w0);
  const a = Math.pow(10, gainDb / 40);
  const qq = Math.max(q, 1e-4);

  let b: number[], aa: number[];
  switch (ty) {
    case "lowpass": {
      const al = sw / (2 * qq);
      b = [(1 - cw) / 2, 1 - cw, (1 - cw) / 2];
      aa = [1 + al, -2 * cw, 1 - al];
      break;
    }
    case "highpass": {
      const al = sw / (2 * qq);
      b = [(1 + cw) / 2, -(1 + cw), (1 + cw) / 2];
      aa = [1 + al, -2 * cw, 1 - al];
      break;
    }
    case "bandpass": {
      const al = sw / (2 * qq);
      b = [al, 0, -al];
      aa = [1 + al, -2 * cw, 1 - al];
      break;
    }
    case "notch": {
      const al = sw / (2 * qq);
      b = [1, -2 * cw, 1];
      aa = [1 + al, -2 * cw, 1 - al];
      break;
    }
    case "allpass": {
      const al = sw / (2 * qq);
      b = [1 - al, -2 * cw, 1 + al];
      aa = [1 + al, -2 * cw, 1 - al];
      break;
    }
    case "lowshelf": {
      const twoSqA = 2 * Math.sqrt(a) * sw;
      b = [
        a * ((a + 1) - (a - 1) * cw + twoSqA),
        2 * a * ((a - 1) - (a + 1) * cw),
        a * ((a + 1) - (a - 1) * cw - twoSqA),
      ];
      aa = [
        a + 1 + (a - 1) * cw + twoSqA,
        -2 * ((a - 1) + (a + 1) * cw),
        a + 1 + (a - 1) * cw - twoSqA,
      ];
      break;
    }
    case "highshelf": {
      const twoSqA = 2 * Math.sqrt(a) * sw;
      b = [
        a * ((a + 1) + (a - 1) * cw + twoSqA),
        -2 * a * ((a - 1) + (a + 1) * cw),
        a * ((a + 1) + (a - 1) * cw - twoSqA),
      ];
      aa = [
        a + 1 - (a - 1) * cw + twoSqA,
        2 * ((a - 1) - (a + 1) * cw),
        a + 1 - (a - 1) * cw - twoSqA,
      ];
      break;
    }
    case "peaking": {
      const al = sw / (2 * qq);
      b = [1 + al * a, -2 * cw, 1 - al * a];
      aa = [1 + al / a, -2 * cw, 1 - al / a];
      break;
    }
  }
  const a0 = aa[0];
  return { b0: b[0] / a0, b1: b[1] / a0, b2: b[2] / a0, a1: aa[1] / a0, a2: aa[2] / a0 };
}

export function biquadResponseDb(c: BiquadCoeffs, freq: number, sampleRate = 48000): number {
  const w = (2 * Math.PI * freq) / sampleRate;
  const c1 = Math.cos(w), s1 = Math.sin(w);
  const c2 = Math.cos(2 * w), s2 = Math.sin(2 * w);
  const numR = c.b0 + c.b1 * c1 + c.b2 * c2;
  const numI = -(c.b1 * s1 + c.b2 * s2);
  const denR = 1 + c.a1 * c1 + c.a2 * c2;
  const denI = -(c.a1 * s1 + c.a2 * s2);
  const num = numR * numR + numI * numI;
  const den = denR * denR + denI * denI;
  return 10 * Math.log10(Math.max(num, 1e-12) / Math.max(den, 1e-12));
}

export interface BandSpec {
  ty: BiquadType;
  freq: number;
  gainDb: number;
  q: number;
}

export function cascadeResponseDb(bands: BandSpec[], freq: number, sampleRate = 48000): number {
  let total = 0;
  for (const b of bands) {
    total += biquadResponseDb(biquadCoeffs(b.ty, b.freq, b.q, b.gainDb, sampleRate), freq, sampleRate);
  }
  return total;
}

/** ISO third-octave centers for the 31-band Graphic EQ (Hz). */
export const GEQ31_FREQS = [
  20, 25, 31.5, 40, 50, 63, 80, 100, 125, 160, 200, 250, 315, 400, 500, 630, 800,
  1000, 1250, 1600, 2000, 2500, 3150, 4000, 5000, 6300, 8000, 10000, 12500,
  16000, 20000,
] as const;
export const GEQ31_LABELS = [
  "20", "25", "31.5", "40", "50", "63", "80", "100", "125", "160", "200", "250", "315",
  "400", "500", "630", "800", "1k", "1.25k", "1.6k", "2k", "2.5k", "3.15k", "4k", "5k",
  "6.3k", "8k", "10k", "12.5k", "16k", "20k",
] as const;
// Constant-Q third-octave: p = 2^(1/3), Q = sqrt(p)/(p-1)
const GEQ_P = Math.pow(2, 1 / 3);
export const GEQ_Q = Math.sqrt(GEQ_P) / (GEQ_P - 1);

/** 31-band composite response (mirror of `graphic_eq_response_db`). */
export function graphicEqResponseDb(bands: number[], freq: number, sampleRate = 48000): number {
  let total = 0;
  for (let i = 0; i < GEQ31_FREQS.length; i++) {
    const gain = bands[i] ?? 0;
    if (Math.abs(gain) < 0.01) continue;
    total += biquadResponseDb(
      biquadCoeffs("peaking", GEQ31_FREQS[i], GEQ_Q, gain, sampleRate),
      freq,
      sampleRate,
    );
  }
  return total;
}

// ─── Parametric EQ model (mirrors the native builder's topology) ────────────

export interface ParametricEqParams extends Record<string, unknown> {
  hpfEnable?: boolean; hpfFreq?: number; hpfQ?: number;
}

export interface ParametricBand {
  /** Stable identity for the UI: "lowShelf" | "band1"… | "highShelf" */
  prefix: string;
  label: string;
  ty: BiquadType;
  freq: number;
  gainDb: number;
  q: number;
  enabled: boolean;
  /** True when the shelf band supports gain; false for HPF. */
  hasGain: boolean;
  freqKey: string;
  gainKey: string;
  qKey: string;
  typeKey: string;
  enableKey: string;
}

export function parametricEqBands(params: Record<string, unknown>): ParametricBand[] {
  const bool = (v: unknown, fb: boolean) => (typeof v === "boolean" ? v : fb);
  const num = (v: unknown, fb: number) => (typeof v === "number" ? v : fb);
  const str = (v: unknown, fb: string) => (typeof v === "string" ? v : fb);

  const bands: ParametricBand[] = [];
  if (bool(params.hpfEnable, true)) {
    bands.push({
      prefix: "hpf", label: "HPF", ty: "highpass",
      freq: num(params.hpfFreq, 80), gainDb: 0, q: num(params.hpfQ, 0.7),
      enabled: true, hasGain: false,
      freqKey: "hpfFreq", gainKey: "", qKey: "hpfQ", typeKey: "", enableKey: "hpfEnable",
    });
  }
  const table: Array<[string, string, number, string[]]> = [
    ["lowShelf", "Low Shelf", 120, ["lowshelf", "peaking"]],
    ["band1", "Band 1", 500, ["peaking", "notch", "bandpass"]],
    ["band2", "Band 2", 1500, ["peaking", "notch"]],
    ["band3", "Band 3", 4000, ["peaking", "notch"]],
    ["band4", "Band 4", 9000, ["peaking", "bandpass"]],
    ["highShelf", "High Shelf", 12000, ["highshelf", "lowpass"]],
  ];
  for (const [prefix, label, defaultFreq, types] of table) {
    if (!bool(params[`${prefix}Enable`], false)) continue;
    const rawTy = str(params[`${prefix}Type`], prefix === "highShelf" ? "highshelf" : prefix === "lowShelf" ? "lowshelf" : "peaking");
    const ty: BiquadType = (["lowshelf", "highshelf", "peaking", "notch", "bandpass", "lowpass", "highpass"] as const).find((t) => t === rawTy) ?? "peaking";
    const isPeakingLike = ty === "peaking" || ty === "notch" || ty === "bandpass" || ty === "lowpass" || ty === "highpass";
    bands.push({
      prefix, label, ty,
      freq: num(params[`${prefix}Freq`], defaultFreq),
      gainDb: num(params[`${prefix}Gain`], 0),
      q: isPeakingLike ? num(params[`${prefix}Q`], 1.0) : 0.707,
      enabled: true,
      hasGain: ty === "lowshelf" || ty === "highshelf" || ty === "peaking",
      freqKey: `${prefix}Freq`,
      gainKey: `${prefix}Gain`,
      qKey: `${prefix}Q`,
      typeKey: `${prefix}Type`,
      enableKey: `${prefix}Enable`,
    });
    void types;
  }
  return bands;
}

export function parametricEqResponseDb(params: Record<string, unknown>, freq: number, sampleRate = 48000): number {
  return cascadeResponseDb(
    parametricEqBands(params).map((b) => ({ ty: b.ty, freq: b.freq, gainDb: b.gainDb, q: b.q })),
    freq,
    sampleRate,
  );
}

/** Soft-knee compressor transfer (dB in → dB out) — mirrors `compressor_transfer_db`. */
export function compressorTransferDb(inDb: number, thresholdDb: number, ratio: number, kneeDb: number): number {
  const r = Math.max(ratio, 1.0);
  if (r <= 1.0) return inDb;
  const kneeStart = thresholdDb - kneeDb / 2;
  const kneeEnd = thresholdDb + kneeDb / 2;
  if (inDb < kneeStart) return inDb;
  if (inDb >= kneeEnd) return kneeEnd + (inDb - kneeEnd) / r;
  if (kneeDb <= 1e-6) {
    return inDb > thresholdDb ? thresholdDb + (inDb - thresholdDb) / r : inDb;
  }
  const t = (inDb - kneeStart) / Math.max(kneeEnd - kneeStart, 1e-9);
  const blended = 1.0 + (1.0 / r - 1.0) * t;
  return kneeStart + (inDb - kneeStart) * blended;
}

/** Gain reduction (dB, negative) of the soft-knee compressor — mirrors the native `gain_reduction`. */
export function gainReductionDb(levelDb: number, thresholdDb: number, kneeDb: number, ratio: number): number {
  const t = thresholdDb;
  const w = kneeDb;
  const oneMinus = 1 - 1 / Math.max(ratio, 1.0);
  if (w <= 1e-6) {
    return levelDb > t ? -oneMinus * (levelDb - t) : 0;
  }
  if (levelDb <= t - w / 2) return 0;
  if (levelDb >= t + w / 2) return -oneMinus * (levelDb - t);
  return -oneMinus * Math.pow(levelDb - t + w / 2, 2) / (2 * w);
}
