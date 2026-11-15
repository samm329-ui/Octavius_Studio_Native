"use client";

/**
 * panels/components/audio-effect-graph.tsx
 * ─────────────────────────────────────────────────────────────────────────────
 * Effect visualizations: the per-effect mapping lives in effect-visualization.ts
 * (the frozen table).
 *
 * The primary curves (EQ response, dynamics transfer, waveshaper, de-hum/
 * de-esser) are computed by the NATIVE ENGINE through the `effect_curve`
 * probe — the same RBJ cookbook coefficients the processors build from. The
 * UI receives points only; it owns layout, never DSP math.
 *
 * MEASURED context is layered where it exists, clearly labeled: measured
 * spectra/waveforms from the native tap (post-rack MIX — there is no dry
 * branch), and rack-level deltas. The native tap is a MIX measurement: the
 * wet path is always labeled as such, and nothing here is derived from
 * effect parameters while presented as a measurement.
 */

import React from "react";
import { fnv1a32 } from "../../render/preview-cache/hash";
import { audioAnalysisEngine, AudioAnalysisFrame } from "../audio-analysis-engine";
import { nativeAudioTransport } from "../../bridge/native-audio-transport";
import {
  isNativeAudioUnsupported,
  NativeAudioUnsupportedError,
} from "../../bridge/native-audio-errors";
import { isNativeShell } from "../../bridge/native-event-bridge";
import { effectVisualization, hasEffectVisualization } from "./effect-visualization";
import {
  peaksFromColumns,
  exactValueLinesFromNative,
  normalizeSpecToWave,
  dbToColor,
} from "./audio-effect-graph-calc";
import { isEffectDragGestureActive } from "../../player/native-preview-revision";
import { VectorscopeGraph, PhaseScopeGraph, RoomResponseRadar } from "./audio-graphs";

// The primary curves (EQ response, dynamics transfer, waveshaper, de-hum/
// de-esser) come from the NATIVE engine via the effect_curve probe — the
// SAME RBJ cookbook coefficients the processors build from. The canvas owns
// layout; it never recomputes DSP. Measured signal (spectrum overlay, tap
// frames) is layered on top, clearly labeled.

// ─── Shared visual constants (audio-fx design tokens — spec §4-7, §13-15) ────

import { FX_GRAPH, FX_GRAPH_CANVAS_CLASS } from "./audio-fx/tokens";

const GRID_COLOR = FX_GRAPH.gridMajor; // major grid — 1px, never bright
const LABEL_COLOR = FX_GRAPH.label;
const WET_COLOR = FX_GRAPH.output; // restrained violet — output tap
const WET_FILL = FX_GRAPH.fill;
const MARK_COLOR = FX_GRAPH.mark; // reference annotations (threshold/harmonics)

const BG = FX_GRAPH.bg;

// ─── Canvas setup hook (single engine subscription per graph) ────────────────

function useFrameSubscription(
  clipId: string | undefined,
  onFrame: (ctx: CanvasRenderingContext2D, w: number, h: number, frame: AudioAnalysisFrame) => void,
  frozen?: boolean
) {
  const ref = React.useRef<HTMLCanvasElement>(null);
  const cbRef = React.useRef(onFrame);
  cbRef.current = onFrame;
  const frozenRef = React.useRef(!!frozen);
  frozenRef.current = !!frozen;
  // Per-canvas paint throttle during effect drag gestures. (The old global
  // `window.__lastGraphRender` starved every other visible graph: N canvases
  // shared one 15 fps budget during slider drags.)
  const lastPaintRef = React.useRef(0);

  React.useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    let dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
    let cssW = 0;
    let cssH = 0;
    let ro: ResizeObserver | null = null;

    const resize = () => {
      const r = canvas.getBoundingClientRect();
      cssW = Math.max(1, Math.floor(r.width));
      cssH = Math.max(1, Math.floor(r.height));
      dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
      canvas.width = Math.floor(cssW * dpr);
      canvas.height = Math.floor(cssH * dpr);
    };
    resize();
    if (typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(resize);
      ro.observe(canvas);
    } else {
      window.addEventListener("resize", resize);
    }

    const render = (frame: AudioAnalysisFrame) => {
      if (frozenRef.current) return; // freeze/hold: keep the last painted frame
      if (isEffectDragGestureActive()) {
        const now = performance.now();
        if (now - lastPaintRef.current < 66.6) return;
        lastPaintRef.current = now;
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      cbRef.current(ctx, cssW, cssH, frame);
    };

    const unsub = clipId ? audioAnalysisEngine.subscribe(clipId, render) : undefined;
    return () => {
      unsub?.();
      if (ro) ro.disconnect();
      else window.removeEventListener("resize", resize);
    };
  }, [clipId, frozen]);

  return ref;
}

// ─── Self-contained paint loop for parameter-derived (MODEL) graphs ─────────
// These canvases do NOT subscribe to the signal tap: the curve IS the data.
// Repaint on any deps change and on canvas resize.

function usePaint(
  draw: (ctx: CanvasRenderingContext2D, w: number, h: number) => void,
  deps: React.DependencyList
) {
  const ref = React.useRef<HTMLCanvasElement>(null);
  const drawRef = React.useRef(draw);
  drawRef.current = draw;

  React.useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const render = () => {
      const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
      const r = canvas.getBoundingClientRect();
      const cssW = Math.max(1, Math.floor(r.width));
      const cssH = Math.max(1, Math.floor(r.height));
      if (canvas.width !== Math.floor(cssW * dpr) || canvas.height !== Math.floor(cssH * dpr)) {
        canvas.width = Math.floor(cssW * dpr);
        canvas.height = Math.floor(cssH * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      drawRef.current(ctx, cssW, cssH);
    };
    render();
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(render) : null;
    ro?.observe(canvas);
    return () => ro?.disconnect();
    // deps-driven: repaint whenever the caller's key changes
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps);

  return ref;
}

/** Deterministic stringify with sorted keys (params are plain JSON values). */
const stableStringify = (value: unknown): string => {
  if (value === null || value === undefined) return "null";
  if (typeof value === "number") return (Math.round(value * 10000) / 10000).toString();
  if (Array.isArray(value)) return `[${value.map(stableStringify).join(",")}]`;
  if (typeof value === "object") {
    const obj = value as Record<string, unknown>;
    const keys = Object.keys(obj).sort();
    return `{${keys.map((k) => `${JSON.stringify(k)}:${stableStringify(obj[k])}`).join(",")}}`;
  }
  return JSON.stringify(value);
};

/** Cheap hash of the params object — re-request the native curve only when
 *  params actually change, not on every render. */
const hashParams = (params: unknown): string => fnv1a32(stableStringify(params));

type NativeCurve = [number, number][] | null;

/** x position for a frequency in the 20 Hz..20 kHz log response plot. */
const freqToCurveX = (f: number, w: number) =>
  PAD_X + (Math.log(Math.max(20, f) / 20) / Math.log(1000)) * (w - PAD_X * 2);

/** Honest empty state when the native probe cannot answer. */
function drawCurveUnavailable(ctx: CanvasRenderingContext2D, w: number, h: number) {
  ctx.fillStyle = LABEL_COLOR;
  ctx.font = "9px ui-monospace, monospace";
  ctx.textAlign = "center";
  ctx.fillText("Curve probe unavailable (native engine)", w / 2, h / 2);
}

/** Fetch a parameter-derived curve from the NATIVE engine (`effect_curve`) —
 *  the single authority for curve math. Cached per (kind, x-range, points,
 *  params-hash); returns the cached curve or null while loading / on failure. */
const useNativeCurve = (
  kind: string | null,
  params: Record<string, any>,
  xMin: number,
  xMax: number,
  points = 160
): NativeCurve => {
  // params identity changes per render — hash keeps the effect stable
  const paramsHash = hashParams(params);
  const [curve, setCurve] = React.useState<NativeCurve>(null);
  React.useEffect(() => {
    if (!kind) {
      setCurve(null);
      return;
    }
    let cancelled = false;
    nativeAudioTransport
      .effectCurve(kind, params as Record<string, unknown>, xMin, xMax, points)
      .then((c) => {
        if (!cancelled) setCurve(c ?? null);
      })
      .catch((error) => {
        if (!cancelled) {
          console.warn(`[audio-graph] native curve probe failed for ${kind}:`, error);
          setCurve(null);
        }
      });
    return () => {
      cancelled = true;
    };
    // params are read through the hash; identity changes are intentionally ignored
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [kind, xMin, xMax, points, paramsHash]);
  return curve;
};

// ─── Geometry helpers ────────────────────────────────────────────────────────

const FMIN = 20;
const FMAX = 20000;
/** Plot inset (px): data is drawn inside this padding so curves never touch
 *  or clip against the graph frame edge — hairline border and rounded corners
 *  stay clean, and the full curve remains visible (spec: "no curves get cut
 *  from sides"). Grid + axis labels stay full-bleed. */
const PAD_X = 6;
const PAD_Y = 3;
const freqAtX = (x: number, w: number) => FMIN * Math.pow(FMAX / FMIN, x / w);
const xAtFreq = (hz: number, w: number) =>
  Math.max(0, Math.min(w, (Math.log(Math.max(FMIN, hz) / FMIN) / Math.log(FMAX / FMIN)) * w));

function drawGrid(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  xFrac: number[],
  yFrac: number[],
  xLabels?: { frac: number; text: string }[]
) {
  ctx.lineWidth = 1;
  ctx.font = "9px ui-monospace, monospace";
  for (const f of xFrac) {
    const x = Math.round(f * w) + 0.5;
    ctx.strokeStyle = GRID_COLOR;
    ctx.beginPath();
    ctx.moveTo(x, 0);
    ctx.lineTo(x, h);
    ctx.stroke();
  }
  for (const f of yFrac) {
    const y = Math.round(f * h) + 0.5;
    ctx.strokeStyle = GRID_COLOR;
    ctx.beginPath();
    ctx.moveTo(0, y);
    ctx.lineTo(w, y);
    ctx.stroke();
  }
  if (xLabels) {
    ctx.fillStyle = LABEL_COLOR;
    ctx.textAlign = "center";
    for (const l of xLabels) {
      // Clamp edge labels inward so "20" / "20k" never clip against the
      // frame or collide with the y-axis labels at the corners.
      const lx = Math.max(11, Math.min(w - 11, l.frac * w));
      ctx.fillText(l.text, lx, h - 2);
    }
  }
}

const LOG_FREQ_LABELS = [
  { f: 20, t: "20" },
  { f: 100, t: "100" },
  { f: 1000, t: "1k" },
  { f: 10000, t: "10k" },
  { f: 20000, t: "20k" },
];

/**
 * Top corner labels — collision-safe: the sub is DROPPED (never squeezed)
 * when the two strings would overlap on a narrow canvas (spec §54: no
 * duplicate labels, no oversized graph titles).
 */
function labelCorners(ctx: CanvasRenderingContext2D, w: number, h: number, title: string, sub?: string) {
  ctx.fillStyle = LABEL_COLOR;
  ctx.font = "9px ui-monospace, monospace";
  ctx.textAlign = "left";
  const titleW = ctx.measureText(title).width;
  ctx.fillText(title, 4, 10);
  if (sub) {
    const subW = ctx.measureText(sub).width;
    if (4 + titleW + 12 + subW <= w - 4) {
      ctx.textAlign = "right";
      ctx.fillText(sub, w - 4, 10);
    }
  }
}

/**
 * Bottom row — short left + right labels with a collision guard: the left
 * label is skipped when the two would meet on a narrow canvas.
 */
function drawBottomLabels(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  left: string,
  right?: string
) {
  ctx.font = "9px ui-monospace, monospace";
  const leftW = ctx.measureText(left).width;
  const rightW = right ? ctx.measureText(right).width : 0;
  ctx.textAlign = "left";
  ctx.fillStyle = LABEL_COLOR;
  if (!right || 4 + leftW + 12 + rightW <= w - 4) {
    ctx.fillText(left, 4, h - 12);
  }
  if (right) {
    ctx.textAlign = "right";
    ctx.fillStyle = WET_COLOR;
    ctx.fillText(right, w - 4, h - 12);
  }
}

function drawEmpty(ctx: CanvasRenderingContext2D, w: number, h: number, msg = "Play clip to see live signal") {
  ctx.fillStyle = BG;
  ctx.fillRect(0, 0, w, h);
  drawGrid(ctx, w, h, LOG_FREQ_LABELS.map((l) => xAtFreq(l.f, w) / w), [0.25, 0.5, 0.75]);
  ctx.fillStyle = LABEL_COLOR;
  ctx.font = "9px ui-monospace, monospace";
  ctx.textAlign = "center";
  ctx.fillText(msg, w / 2, h / 2);
}

// ─── Measured-signal plotters (the REAL signal) ──────────────────────────────

function plotSpectrum(
  ctx: CanvasRenderingContext2D,
  data: Float32Array | null,
  binCount: number,
  fftSize: number,
  sr: number,
  w: number,
  h: number,
  minDb: number,
  maxDb: number,
) {
  if (!data) return;
  const dbToY = (db: number) => {
    const v = (db - minDb) / (maxDb - minDb);
    return h - Math.max(0, Math.min(1, v)) * h;
  };
  const iw = w - PAD_X * 2;
  const pts: { x: number; y: number }[] = [];
  for (let px = 0; px <= iw; px++) {
    const f = freqAtX(px, iw);
    const b0 = Math.max(0, Math.min(binCount - 1, Math.floor((f * fftSize) / sr)));
    const b1 = Math.max(0, Math.min(binCount - 1, Math.floor((freqAtX(px + 1, iw) * fftSize) / sr)));
    let max = minDb;
    for (let b = b0; b <= b1; b++) if (data[b] > max) max = data[b];
    pts.push({ x: PAD_X + px, y: dbToY(max) });
  }
  // Filled wet spectrum (deeper, present shape)
  ctx.beginPath();
  ctx.moveTo(PAD_X, h);
  pts.forEach((p) => ctx.lineTo(p.x, p.y));
  ctx.lineTo(w - PAD_X, h);
  ctx.closePath();
  ctx.fillStyle = WET_FILL;
  ctx.fill();
  // Glowing contour line — the "live" edge of the data
  ctx.save();
  ctx.shadowColor = "rgba(198,167,255,0.85)";
  ctx.shadowBlur = 7;
  ctx.beginPath();
  pts.forEach((p, i) => (i === 0 ? ctx.moveTo(p.x, p.y) : ctx.lineTo(p.x, p.y)));
  ctx.strokeStyle = "rgba(222,201,255,0.95)";
  ctx.lineWidth = 1.4;
  ctx.stroke();
  ctx.restore();
}

function plotWaveform(
  ctx: CanvasRenderingContext2D,
  data: Float32Array | null,
  w: number,
  top: number,
  height: number,
  color: string,
  lineWidth = 1
) {
  if (!data) return;
  const n = data.length;
  const mid = top + height / 2;
  // Vertical inset keeps ±full-scale peaks fully inside the frame.
  const amp = Math.max(1, height / 2 - PAD_Y);
  const iw = w - PAD_X * 2;
  ctx.save();
  ctx.shadowColor = "rgba(198,167,255,0.55)";
  ctx.shadowBlur = 5;
  ctx.beginPath();
  for (let px = 0; px <= iw; px++) {
    const i = Math.min(n - 1, Math.floor((px / iw) * (n - 1)));
    const y = mid - data[i] * amp;
    if (px === 0) ctx.moveTo(PAD_X, y);
    else ctx.lineTo(PAD_X + px, y);
  }
  ctx.strokeStyle = color;
  ctx.lineWidth = lineWidth;
  ctx.stroke();
  ctx.restore();
}

// ─── Theoretical / model overlays (curve rendering lives in the canvas draws) ──

const MEAS_COLOR = FX_GRAPH.measured; // measured from signal (top-right exact values)

// ─── Effect graph renderers (compose the primitives) ─────────────────────────

// Graph heights (spec §11): waveform ~90px, spectrum ~92px, transfer ~104px,
// EQ full 156px (the one effect whose graph dominates), compact tone 104px.
const SPEC_HEIGHT = 92;
const WAVE_HEIGHT = 90;

interface RendererProps {
  clipId: string;
  effectId: string | undefined;
  kind: string;
  params: Record<string, any>;
  frozen?: boolean;
}

/** Spectrum-based live graph — used for noise-reduction (collapsed spectral
 *  view). The native tap is the post-rack MIX: wet fill only (there is no dry
 *  branch). */
export const SpectrumGraph: React.FC<RendererProps> = ({ clipId }) => {
  const canvasRef = useFrameSubscription(clipId, (ctx, w, h, frame) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    const binCount = frame.wetSpec?.length ?? 1024;
    const fftSize = binCount * 2;
    const sr = frame.sampleRate ?? 48000;
    const minDb = frame.minDb;
    const maxDb = frame.maxDb;

    drawGrid(ctx, w, h, LOG_FREQ_LABELS.map((l) => xAtFreq(l.f, w) / w), [0.25, 0.5, 0.75],
      LOG_FREQ_LABELS.map((l) => ({ frac: xAtFreq(l.f, w) / w, text: l.t })));

    if (!frame.hasSignal) {
      drawEmpty(ctx, w, h);
      return;
    }

    // Measured signal (solid fill): the post-rack mix spectrum.
    plotSpectrum(ctx, frame.wetSpec, binCount, fftSize, sr, w, h, minDb, maxDb);

    // Collision-safe corner + bottom labels.
    labelCorners(ctx, w, h, "SPECTRUM");
    drawBottomLabels(ctx, w, h, "MIX", "post-rack");
  });

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: SPEC_HEIGHT }} />
    </div>
  );
};

/** Waveform-based live graph — used for de-click. Shows the post-rack MIX
 *  waveform; the native tap has no dry branch, so there is no "IN" trace. */
export const WaveformGraph: React.FC<RendererProps> = ({ clipId }) => {
  const canvasRef = useFrameSubscription(clipId, (ctx, w, h, frame) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(ctx, w, h, [0.25, 0.5, 0.75], [0.5]);
    if (!frame.hasSignal) {
      drawEmpty(ctx, w, h);
      return;
    }
    plotWaveform(ctx, frame.wetWave, w, 0, h, WET_COLOR, 1.4);

    labelCorners(ctx, w, h, "WAVEFORM");
    drawBottomLabels(ctx, w, h, "MIX", "post-rack");
  });
  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: WAVE_HEIGHT }} />
    </div>
  );
};

// ─── MeterGraph: amplify-gain live dB meter (Mono | Stereo) ─────────────────
// The user's amplify/gain measurement: post-effect (complete-rack WET) peak
// and RMS bars with a dB scale. Mono = combined; Stereo = separate L/R bars
// so channel separation is VISIBLE, not just audible. No dry clutter — the
// sliders + values above are the control surface, this is the measurement.

const METER_HEIGHT = 84;

const MeterGraph: React.FC<RendererProps> = ({ clipId }) => {
  const [mode, setMode] = React.useState<"mono" | "stereo">("stereo");
  // Peak hold decays slowly so fast transients stay readable.
  const holdRef = React.useRef<{ peak: number | null; rms: number | null }>({ peak: null, rms: null });
  const holdLRef = React.useRef<{ peak: number | null; rms: number | null }>({ peak: null, rms: null });
  const holdRRef = React.useRef<{ peak: number | null; rms: number | null }>({ peak: null, rms: null });

  const canvasRef = useFrameSubscription(clipId, (ctx, w, h, frame) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(ctx, w, h, [], [0, 0.25, 0.5, 0.75, 1]);

    const MIN_DB = -60;
    const frac = (db: number | null) =>
      db == null || !Number.isFinite(db) ? 0 : Math.max(0, Math.min(1, (db - MIN_DB) / -MIN_DB));
    const step = (hold: { peak: number | null; rms: number | null }, v: number | null, isPeak: boolean) => {
      const key = isPeak ? "peak" : "rms";
      if (v != null && Number.isFinite(v)) {
        hold[key] = hold[key] == null ? v : Math.max(v, (hold[key] as number) - 0.25);
      }
      return hold[key];
    };

    const bar = (y: number, barH: number, peakDb: number | null, rmsDb: number | null, label: string) => {
      const x0 = 26, x1 = w - 44;
      const bw = x1 - x0;
      // dB scale marks (−60 → 0).
      ctx.strokeStyle = GRID_COLOR;
      ctx.fillStyle = LABEL_COLOR;
      ctx.font = "8px ui-monospace, monospace";
      ctx.textAlign = "right";
      for (const db of [-60, -48, -36, -24, -12, -6, 0]) {
        const fx = x0 + bw * frac(db);
        ctx.beginPath();
        ctx.moveTo(fx, y - 1);
        ctx.lineTo(fx, y + barH + 1);
        ctx.stroke();
        if (db === 0 || db === -24 || db === -48) ctx.fillText(`${db}`, x0 - 3, y + barH - 2);
      }
      // RMS bar (solid) + peak bar (thin) + peak value.
      const rF = frac(rmsDb);
      const pF = frac(peakDb);
      ctx.fillStyle = "rgba(255,255,255,0.07)";
      ctx.fillRect(x0, y, bw, barH);
      ctx.fillStyle = "rgba(180,148,255,0.55)";
      ctx.fillRect(x0, y, bw * rF, barH);
      ctx.fillStyle = "rgba(180,148,255,0.95)";
      ctx.fillRect(x0 + bw * Math.max(0, pF - 0.006), y, Math.max(2, bw * 0.006), barH);
      ctx.fillStyle = LABEL_COLOR;
      ctx.font = "8px ui-monospace, monospace";
      ctx.textAlign = "left";
      ctx.fillText(label, 4, y + barH - 2);
      ctx.textAlign = "left";
      ctx.fillStyle = "rgba(180,148,255,0.9)";
      ctx.fillText(peakDb == null ? "—" : `${peakDb.toFixed(1)}`, x1 + 4, y + barH - 2);
    };

    if (mode === "stereo") {
      // True per-channel peaks from the native tap (falls back to the mix peak).
      const lp = step(holdLRef.current, frame.wetLPeakDb ?? frame.wetPeakDb, true);
      const lr = step(holdLRef.current, frame.wetLRmsDb, false);
      const rp = step(holdRRef.current, frame.wetRPeakDb ?? frame.wetPeakDb, true);
      const rr = step(holdRRef.current, frame.wetRRmsDb, false);
      bar(8, 22, lp, lr, "L");
      bar(40, 22, rp, rr, "R");
      labelCorners(ctx, w, h, "dB · STEREO");
    } else {
      const p = step(holdRef.current, frame.wetPeakDb, true);
      const r = step(holdRef.current, frame.wetRmsDb, false);
      bar(16, 26, p, r, "MONO");
      labelCorners(ctx, w, h, "dB · MONO");
    }
    if (!frame.hasSignal) drawEmpty(ctx, w, h);
  });

  return (
    <div className="pb-1">
      <div className="flex items-center gap-1 pb-1">
        <button
          type="button"
          onClick={() => setMode("mono")}
          className={`px-1.5 py-0.5 text-[8px] rounded border ui-monospace ${mode === "mono" ? "border-[rgba(167,139,250,0.45)] text-[#A78BFA] bg-[rgba(167,139,250,0.12)]" : "border-white/10 text-white/45"}`}
        >
          Mono
        </button>
        <button
          type="button"
          onClick={() => setMode("stereo")}
          className={`px-1.5 py-0.5 text-[8px] rounded border ui-monospace ${mode === "stereo" ? "border-[rgba(167,139,250,0.45)] text-[#A78BFA] bg-[rgba(167,139,250,0.12)]" : "border-white/10 text-white/45"}`}
        >
          Stereo
        </button>
      </div>
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: METER_HEIGHT }} />
    </div>
  );
};

// ─── StaticWaveformGraph: the whole-clip POST-EFFECT waveform ────────────────
// User directive: "show the real static waveform of the audio — and on moving
// sliders how it's changing... always show what it looks like AFTER the added
// effect." The NATIVE engine renders the clip's rack (`session_clip_preview`)
// and returns the measured output peaks and levels; TypeScript only draws
// them. No OfflineAudioContext, decode, or effect re-render happens here.

const STATIC_WAVEFORM_HEIGHT = 72;
const STATIC_WF_COLUMNS = 240;

const StaticWaveformGraph: React.FC<RendererProps & { chain?: "single" | "full" }> = ({ clipId, effectId, kind, params, chain }) => {
  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const effectIdRef = React.useRef(effectId);
  effectIdRef.current = effectId;
  const chainRef = React.useRef<"single" | "full">(chain ?? "single");
  chainRef.current = chain ?? "single";
  const [renderTick, setRenderTick] = React.useState(0);
  const peaksRef = React.useRef<Float32Array | null>(null);
  // Exact values MEASURED natively from the source + rendered rack — never
  // derived from sliders. E.g. normalize: TGT −1.0 dBFS · PEAK −1.0 dBFS · Δ +11.0 dB.
  const metaRef = React.useRef<{ lines: string[] }>({ lines: [] });
  const [status, setStatus] = React.useState<"idle" | "rendering" | "ready" | "error">("idle");
  const [message, setMessage] = React.useState("");

  React.useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const run = async () => {
      if (!clipId) return;
      setStatus("rendering");
      setMessage("");
      if (!isNativeShell()) {
        peaksRef.current = null;
        metaRef.current = { lines: [] };
        setStatus("error");
        setMessage("Native clip preview requires the desktop app.");
        return;
      }
      try {
        const effect =
          chainRef.current === "full"
            ? null
            : {
                id: effectIdRef.current ?? `wf-${kind}`,
                kind,
                params: paramsRef.current as Record<string, unknown>,
                enabled: true,
              };
        const preview = await nativeAudioTransport.sessionClipPreview(
          clipId,
          effect,
          STATIC_WF_COLUMNS
        );
        if (cancelled) return;
        if (!preview) {
          peaksRef.current = null;
          metaRef.current = { lines: [] };
          setStatus("error");
          setMessage("No native audio session is active for clip preview.");
          return;
        }
        peaksRef.current = peaksFromColumns(preview.peaks);
        metaRef.current = {
          lines: exactValueLinesFromNative(kind, paramsRef.current, preview),
        };
        setStatus("ready");
        setRenderTick((t) => t + 1);
      } catch (error) {
        if (cancelled) return;
        peaksRef.current = null;
        metaRef.current = { lines: [] };
        const raw = error instanceof Error ? error.message : String(error);
        if (isNativeAudioUnsupported(error)) {
          setStatus("error");
          setMessage(raw);
        } else if (/no native audio session/i.test(raw)) {
          setStatus("error");
          setMessage(
            new NativeAudioUnsupportedError("no-session", raw).message
          );
        } else {
          setStatus("error");
          setMessage(`Native clip preview failed: ${raw}`);
        }
      }
    };
    // Debounce slider drags: re-render ~150ms after the last param change.
    timer = setTimeout(run, 150);
    return () => {
      cancelled = true;
      if (timer) clearTimeout(timer);
    };
  }, [clipId, kind, params, chain]);

  const canvasRef = React.useRef<HTMLCanvasElement>(null);
  React.useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const draw = () => {
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
      const r = canvas.getBoundingClientRect();
      const w = Math.max(1, Math.floor(r.width));
      const h = Math.max(1, Math.floor(r.height));
      if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
        canvas.width = Math.floor(w * dpr);
        canvas.height = Math.floor(h * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.fillStyle = BG;
      ctx.fillRect(0, 0, w, h);
      drawGrid(ctx, w, h, [0.25, 0.5, 0.75], [0.5]);
      const peaks = peaksRef.current;
      if (!peaks || peaks.length === 0) {
        ctx.fillStyle = LABEL_COLOR;
        ctx.font = "9px ui-monospace, monospace";
        ctx.textAlign = "center";
        ctx.fillText(
          status === "rendering"
            ? "Rendering post-effect waveform (native)..."
            : message || "No native preview",
          w / 2,
          h / 2
        );
        return;
      }
      const cols = peaks.length / 2;
      const half = h / 2;
      ctx.fillStyle = WET_COLOR;
      for (let c = 0; c < cols; c++) {
        const min = peaks[c * 2], max = peaks[c * 2 + 1];
        const y0 = half - max * (half - 4);
        const y1 = half - min * (half - 4);
        ctx.fillRect((c / cols) * w, y0, Math.max(1, w / cols - 0.5), Math.max(1, y1 - y0));
      }
      // Exact measured values, top-right (MEAS provenance color).
      const lines = metaRef.current.lines;
      if (lines.length) {
        ctx.font = "9px ui-monospace, monospace";
        ctx.textAlign = "right";
        ctx.fillStyle = MEAS_COLOR;
        ctx.fillText(lines.join("  ·  "), w - 6, 11);
      }
      labelCorners(ctx, w, h, "AFTER EFFECT");
    };
    draw();
    void renderTick;
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(draw) : null;
    if (ro) ro.observe(canvas);
    return () => ro?.disconnect();
  }, [renderTick, status, message]);

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: STATIC_WAVEFORM_HEIGHT }} />
    </div>
  );
};

/**
 * The clip's FULL live rack (the "current status"): enabled, chainable,
 * production effects in applied order — with the edited effect's LATEST params
 * swapped in so slider drags re-render immediately (other effects read store
 * params). A Gain applied before Normalize therefore visibly shapes the graph.
 */
const SPEC_COLS = 160;
const SPECTROGRAM_HEIGHT = 120;

export const SpectrogramGraph: React.FC<RendererProps> = ({ clipId, kind, frozen }) => {
  const canvasRef = React.useRef<HTMLCanvasElement>(null);
  const historyRef = React.useRef<Float32Array[]>([]);
  const frozenRef = React.useRef(!!frozen);
  frozenRef.current = !!frozen;
  const [zoom, setZoom] = React.useState(1);

  React.useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    let dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
    let cssW = 0, cssH = 0;
    let sr = 48000, minDb = -100, maxDb = -30;
    const resize = () => {
      const r = canvas.getBoundingClientRect();
      cssW = Math.max(1, Math.floor(r.width));
      cssH = Math.max(1, Math.floor(r.height));
      dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
      canvas.width = Math.floor(cssW * dpr);
      canvas.height = Math.floor(cssH * dpr);
    };
    resize();
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(resize) : null;
    if (ro) ro.observe(canvas); else window.addEventListener("resize", resize);

    const draw = () => {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      const w = cssW, h = cssH;
      ctx.fillStyle = FX_GRAPH.bg;
      ctx.fillRect(0, 0, w, h);
      const hist = historyRef.current;
      const cols = Math.max(1, Math.floor(SPEC_COLS / zoom));
      const start = Math.max(0, hist.length - cols);
      const colW = w / cols;
      for (let c = start; c < hist.length; c++) {
        const col = hist[c];
        const binCount = col.length;
        const fftSize = binCount * 2;
        const x = (c - start) * colW;
        for (let y = 0; y < h; y++) {
          const fpos = 1 - y / h;
          const f = FMIN * Math.pow(FMAX / FMIN, fpos);
          const bin = Math.max(0, Math.min(binCount - 1, Math.floor((f * fftSize) / sr)));
          ctx.fillStyle = dbToColor(col[bin], minDb, maxDb);
          ctx.fillRect(x, y, Math.ceil(colW), 1);
        }
      }
      labelCorners(ctx, w, h, kind.toUpperCase(), frozenRef.current ? "⏸ FROZEN" : "● LIVE");
    };

    const unsub = clipId ? audioAnalysisEngine.subscribe(clipId, (frame) => {
      if (frame.sampleRate) sr = frame.sampleRate;
      minDb = frame.minDb; maxDb = frame.maxDb;
      if (!frame.wetSpec) return;
      if (frozenRef.current) { draw(); return; }
      historyRef.current.push(frame.wetSpec.slice());
      const maxCols = SPEC_COLS;
      while (historyRef.current.length > maxCols) historyRef.current.shift();
      draw();
    }) : undefined;

    return () => {
      unsub?.();
      if (ro) ro.disconnect(); else window.removeEventListener("resize", resize);
    };
  }, [clipId, zoom, frozen]);

  return (
    <div className="pb-1">
      <div className="flex gap-2 px-1 pb-1 text-[9px] ui-monospace items-center">
        <span className="text-white/40">Zoom</span>
        {[1, 2, 4].map((z) => (
          <button
            key={z}
            type="button"
            onClick={() => setZoom(z)}
            className={`px-1.5 py-0.5 rounded-[5px] border transition-colors ${zoom === z ? "border-[rgba(167,139,250,0.45)] text-[#A78BFA] bg-[rgba(167,139,250,0.12)]" : "border-white/10 text-white/45 hover:text-white/70"}`}
          >
            {z}×
          </button>
        ))}
      </div>
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: SPECTROGRAM_HEIGHT }} />
    </div>
  );
};

// ─── Dispatcher ──────────────────────────────────────────────────────────────

// ═══ Phase 6 shared graph components (the only four) ════════════════════════

const EQ_FULL_HEIGHT = 156;
const EQ_EXPANDED_HEIGHT = 312;
const EQ_COMPACT_HEIGHT = 104;
const DYN_V2_HEIGHT = 104;

const EqCurveGraphV2: React.FC<RendererProps & { variant: "full" | "compact" | "graphic" | "scientific" | "filter" | "fft" }> = ({ clipId, kind, params, variant }) => {
  const [expanded, setExpanded] = React.useState(false);
  const [overlay, setOverlay] = React.useState(false);
  const height = variant === "compact" ? EQ_COMPACT_HEIGHT : expanded ? EQ_EXPANDED_HEIGHT : EQ_FULL_HEIGHT;

  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);

  // The response curve — computed by the NATIVE probe (RBJ cookbook math from
  // the engine, single authority). Points only; the canvas owns the layout.
  const curve = useNativeCurve(kind, params, 20, 20000, 200);

  // Live measured spectrum for the optional underlay (post-rack mix only).
  const [overlayTick, setOverlayTick] = React.useState(0);
  const frameRef = React.useRef<AudioAnalysisFrame | null>(null);
  React.useEffect(() => {
    frameRef.current = null;
    if (!overlay || !clipId) return;
    return audioAnalysisEngine.subscribe(clipId, (f) => {
      frameRef.current = f;
      setOverlayTick((t) => t + 1);
    });
  }, [overlay, clipId]);

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);

    if (overlay && frameRef.current?.hasSignal) {
      const f = frameRef.current;
      const specTop = h * 0.45;
      ctx.save();
      ctx.globalAlpha = 0.55;
      plotWaveform(
        ctx,
        f.wetSpec ? normalizeSpecToWave(f.wetSpec) : null,
        w,
        specTop,
        h - specTop,
        "rgba(170,139,255,0.30)",
        1,
      );
      ctx.restore();
    }

    drawGrid(
      ctx,
      w,
      h,
      LOG_FREQ_LABELS.map((l) => xAtFreq(l.f, w) / w),
      [0, 0.25, 0.5, 0.75, 1],
      LOG_FREQ_LABELS.map((l) => ({ frac: xAtFreq(l.f, w) / w, text: l.t }))
    );

    ctx.fillStyle = LABEL_COLOR;
    ctx.font = "9px ui-monospace, monospace";
    ctx.textAlign = "left";
    ctx.fillText("+18", 2, 10);
    ctx.fillText("0", 2, h / 2 - 2);
    ctx.fillText("-18", 2, h - 13);

    ctx.strokeStyle = "rgba(255,255,255,0.18)";
    ctx.beginPath();
    ctx.moveTo(0, h / 2 + 0.5);
    ctx.lineTo(w, h / 2 + 0.5);
    ctx.stroke();

    // Response curve from the native probe.
    if (!curve || curve.length < 2) {
      drawCurveUnavailable(ctx, w, h);
    } else {
      const pts = curve.map(([f, db]) => ({
        x: freqToCurveX(f, w),
        y: h / 2 - (db / 18) * (h / 2 - PAD_Y),
      }));
      // Filled polygon under curve
      ctx.beginPath();
      ctx.moveTo(pts[0].x, h / 2);
      for (const pt of pts) ctx.lineTo(pt.x, pt.y);
      ctx.lineTo(pts[pts.length - 1].x, h / 2);
      ctx.closePath();
      ctx.fillStyle = "rgba(168,139,250,0.14)";
      ctx.fill();

      // Primary curve — glow stroke for presence
      ctx.save();
      ctx.shadowColor = "rgba(198,167,255,0.6)";
      ctx.shadowBlur = 9;
      ctx.beginPath();
      pts.forEach((pt, i) => {
        if (i === 0) ctx.moveTo(pt.x, pt.y);
        else ctx.lineTo(pt.x, pt.y);
      });
      ctx.strokeStyle = "rgba(178,143,255,0.95)";
      ctx.lineWidth = 1.6;
      ctx.stroke();
      ctx.restore();
    }

    const p = paramsRef.current;
    // Interactive control node handles for Parametric EQ
    if (variant === "full") {
      const nodes: { id: string; f: number; g: number }[] = [
        { id: "HPF", f: Number(p.hpfFreq ?? 80), g: 0 },
        { id: "Low", f: Number(p.lowShelfFreq ?? 120), g: Number(p.lowShelfGain ?? 0) },
        { id: "1", f: Number(p.band1Freq ?? 500), g: Number(p.band1Gain ?? 0) },
        { id: "2", f: Number(p.band2Freq ?? 1500), g: Number(p.band2Gain ?? 0) },
        { id: "3", f: Number(p.band3Freq ?? 2500), g: Number(p.band3Gain ?? 4.9) },
        { id: "4", f: Number(p.band4Freq ?? 9000), g: Number(p.band4Gain ?? 0) },
        { id: "High", f: Number(p.highShelfFreq ?? 12000), g: Number(p.highShelfGain ?? 0) },
      ];

      for (const node of nodes) {
        const nx = xAtFreq(node.f, w);
        const ny = h / 2 - (node.g / 18) * (h / 2 - PAD_Y);
        // Outer halo
        ctx.beginPath();
        ctx.arc(nx, ny, 5, 0, Math.PI * 2);
        ctx.fillStyle = "rgba(168,139,250,0.35)";
        ctx.fill();
        ctx.strokeStyle = "#D8B4FE";
        ctx.lineWidth = 1.5;
        ctx.stroke();
        // Inner center
        ctx.beginPath();
        ctx.arc(nx, ny, 2, 0, Math.PI * 2);
        ctx.fillStyle = "#FFFFFF";
        ctx.fill();
      }
    }
  }, [kind, variant, curve, paramsHash, height, overlay, overlayTick]);

  const p = params ?? {};
  const activeBandFreq = Number(p.band3Freq ?? 2500);
  const activeBandGain = Number(p.band3Gain ?? 4.9);
  const activeBandQ = Number(p.band3Q ?? 1.20);

  return (
    <div className="pb-1">
      {variant === "full" && (
        <div className="flex items-center gap-1.5 pb-1 text-[9px] ui-monospace">
          <button
            type="button"
            onClick={() => setOverlay((o) => !o)}
            className={`px-1.5 py-0.5 rounded-[5px] border transition-colors ${overlay ? "border-[rgba(167,139,250,0.45)] text-[#A78BFA] bg-[rgba(167,139,250,0.12)]" : "border-white/10 text-white/45 hover:text-white/70"}`}
            title="Overlay the live measured spectrum (signal context, not the response)"
          >
            {overlay ? "◉ Spectrum" : "○ Spectrum"}
          </button>
          <button
            type="button"
            onClick={() => setExpanded((e) => !e)}
            className={`px-1.5 py-0.5 rounded-[5px] border transition-colors ${expanded ? "border-[rgba(167,139,250,0.45)] text-[#A78BFA] bg-[rgba(167,139,250,0.12)]" : "border-white/10 text-white/45 hover:text-white/70"}`}
          >
            {expanded ? "▾ Shrink" : "▴ Expand"}
          </button>
          <span className="text-[#D8B4FE] font-medium">
            Band 3 · {activeBandFreq >= 1000 ? (activeBandFreq / 1000).toFixed(2) + " kHz" : activeBandFreq.toFixed(0) + " Hz"} · {activeBandGain >= 0 ? "+" : ""}{activeBandGain.toFixed(1)} dB · Q {activeBandQ.toFixed(2)}
          </span>
          <span className="text-white/25 ml-auto">curve from native probe</span>
        </div>
      )}
      <canvas
        ref={canvasRef}
        className={FX_GRAPH_CANVAS_CLASS}
        style={{ height }}
      />
    </div>
  );
};

/** Dynamics transfer curves + the multiband crossover view. The transfer curve
 *  comes from the NATIVE probe (effect_curve); the multiband view draws the
 *  crossover band layout from params (no signal math). */
const DynamicsCurveGraphV2: React.FC<RendererProps & { variant?: string }> = ({ clipId, kind, params, variant }) => {
  const isMultiband = variant === "multiband" || kind === "multiband-compressor";
  // Transfer kinds with a native probe curve. x = input dB, y = output dB.
  const PROBE_KINDS = ["compressor", "tube-compressor", "limiter", "noise-gate", "expander", "gate-expander"];
  const probeKind = isMultiband ? null : PROBE_KINDS.includes(kind) ? kind : null;
  const curve = useNativeCurve(probeKind, params, -60, 0, 160);

  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);

    const p = paramsRef.current;
    const num = (k: string, fb: number) => (typeof p[k] === "number" ? (p[k] as number) : fb);

    if (isMultiband) {
      // 4-band frequency crossover view (layout of the crossover params)
      drawGrid(
        ctx,
        w,
        h,
        LOG_FREQ_LABELS.map((l) => xAtFreq(l.f, w) / w),
        [0.25, 0.5, 0.75],
        LOG_FREQ_LABELS.map((l) => ({ frac: xAtFreq(l.f, w) / w, text: l.t }))
      );

      const xo1 = num("crossoverLowHz", 120);
      const xo2 = num("crossoverMidLowHz", 1500);
      const xo3 = num("crossoverMidHighHz", 5000);

      const x1 = xAtFreq(xo1, w);
      const x2 = xAtFreq(xo2, w);
      const x3 = xAtFreq(xo3, w);

      // 4 band shaded fills
      ctx.fillStyle = "rgba(168,139,250,0.06)";
      ctx.fillRect(0, 0, x1, h);
      ctx.fillStyle = "rgba(139,92,246,0.12)";
      ctx.fillRect(x1, 0, x2 - x1, h);
      ctx.fillStyle = "rgba(168,139,250,0.18)";
      ctx.fillRect(x2, 0, x3 - x2, h);
      ctx.fillStyle = "rgba(192,132,252,0.10)";
      ctx.fillRect(x3, 0, w - x3, h);

      // Crossover divider lines
      ctx.strokeStyle = "rgba(216,180,254,0.65)";
      ctx.lineWidth = 1;
      ctx.setLineDash([3, 3]);
      [x1, x2, x3].forEach((x) => {
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, h);
        ctx.stroke();
      });
      ctx.setLineDash([]);

      // Band labels
      ctx.font = "8px ui-monospace, monospace";
      ctx.fillStyle = "rgba(255,255,255,0.45)";
      ctx.textAlign = "center";
      ctx.fillText("LOW", x1 / 2, 12);
      ctx.fillText("LOW-MID", (x1 + x2) / 2, 12);
      ctx.fillText("HIGH-MID", (x2 + x3) / 2, 12);
      ctx.fillText("HIGH", (x3 + w) / 2, 12);
      return;
    }

    drawGrid(ctx, w, h, [0.25, 0.5, 0.75], [0.25, 0.5, 0.75]);

    const RANGE = 60;
    const toX = (db: number) => (db + RANGE) / RANGE;
    const dbToY = (db: number) => 1 - (db + RANGE) / RANGE;

    ctx.fillStyle = LABEL_COLOR;
    ctx.font = "9px ui-monospace, monospace";
    ctx.textAlign = "left";
    ctx.fillText("OUT", 2, 10);
    ctx.textAlign = "right";
    ctx.fillText("IN", w - 2, h - 4);

    // Identity reference (dashed)
    ctx.setLineDash([3, 3]);
    ctx.strokeStyle = "rgba(255,255,255,0.14)";
    ctx.beginPath();
    ctx.moveTo(PAD_X, h);
    ctx.lineTo(w - PAD_X, 0);
    ctx.stroke();
    ctx.setLineDash([]);

    // Threshold / ceiling reference line (parameter-derived marker)
    const markDb =
      kind === "limiter"
        ? num("ceilingDb", -1)
        : kind === "noise-gate" || kind === "expander"
          ? num("thresholdDb", -18)
          : num("thresholdDb", -18);
    const tx = PAD_X + toX(markDb) * (w - PAD_X * 2);
    if (tx >= 0 && tx <= w) {
      ctx.strokeStyle = MARK_COLOR;
      ctx.setLineDash([4, 3]);
      ctx.beginPath();
      ctx.moveTo(tx + 0.5, 0);
      ctx.lineTo(tx + 0.5, h);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    // The transfer curve — computed by the NATIVE probe (points only).
    if (!curve || curve.length < 2) {
      drawCurveUnavailable(ctx, w, h);
      return;
    }
    const pts = curve.map(([inDb, outDb]) => ({
      x: PAD_X + toX(inDb) * (w - PAD_X * 2),
      y: dbToY(outDb) * h,
    }));

    // Fill under transfer curve
    ctx.beginPath();
    ctx.moveTo(pts[0].x, h);
    pts.forEach((pt) => ctx.lineTo(pt.x, pt.y));
    ctx.lineTo(pts[pts.length - 1].x, h);
    ctx.closePath();
    ctx.fillStyle = "rgba(168,139,250,0.12)";
    ctx.fill();

    // Line — glow stroke for presence
    ctx.save();
    ctx.shadowColor = "rgba(198,167,255,0.6)";
    ctx.shadowBlur = 9;
    ctx.beginPath();
    pts.forEach((pt, i) => {
      if (i === 0) ctx.moveTo(pt.x, pt.y);
      else ctx.lineTo(pt.x, pt.y);
    });
    ctx.strokeStyle = "rgba(178,143,255,0.95)";
    ctx.lineWidth = 1.6;
    ctx.stroke();
    ctx.restore();
  }, [isMultiband, probeKind, curve, kind, paramsHash]);

  return (
    <div className="pb-1">
      <div className="flex items-center gap-2 pb-1 text-[9px] ui-monospace">
        <span className="text-white/25 ml-auto">curve from native probe</span>
      </div>
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: DYN_V2_HEIGHT }} />
    </div>
  );
};

// ═══ Router ═════════════════════════════════════════════════════════════════


// ─── Reverb Spatial Hexagonal Graph (matches concept screenshot) ─────────────

export const ReverbSpatialGraph: React.FC<RendererProps> = ({ params }) => {
  // Room Response radar — six axes, each mapped 1:1 to the native reverb's
  // six parameters (decaySec, roomSize, damping, preDelayMs, wetPct, dryPct),
  // normalized against the defs' ranges. Parameter-derived, so the card is
  // tagged MODEL (not a measured impulse response) and carries the raw
  // parameter readouts below the radar. Subscribes to no audio tap.
  return (
    <div className="pb-1">
      <RoomResponseRadar params={params} height={150} />
    </div>
  );
};

// ─── De-Hum Harmonics Notch Response Graph ────────────────────────────────────

export const DeHumGraph: React.FC<RendererProps> = ({ params }) => {
  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);
  const curve = useNativeCurve("de-hum", params, 20, 20000, 200);

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(
      ctx,
      w,
      h,
      LOG_FREQ_LABELS.map((l) => xAtFreq(l.f, w) / w),
      [0, 0.25, 0.5, 0.75, 1],
      LOG_FREQ_LABELS.map((l) => ({ frac: xAtFreq(l.f, w) / w, text: l.t }))
    );

    const p = paramsRef.current;
    const baseFreq = Number(p.baseFreq ?? 60);
    const harmonics = Number(p.harmonics ?? 4);

    if (!curve || curve.length < 2) {
      drawCurveUnavailable(ctx, w, h);
    } else {
      ctx.beginPath();
      let first = true;
      for (const [f, db] of curve) {
        const y = h / 2 - (db / 18) * (h / 2 - PAD_Y);
        const x = freqToCurveX(f, w);
        if (first) {
          ctx.moveTo(x, y);
          first = false;
        } else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = "rgba(168,139,250,0.95)";
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }

    // Harmonics markers (layout from params — the notches themselves are the curve)
    ctx.fillStyle = "rgba(216,180,254,0.7)";
    ctx.font = "8px ui-monospace, monospace";
    for (let k = 1; k <= harmonics; k++) {
      const hf = baseFreq * k;
      if (hf > 18000) break;
      const hx = xAtFreq(hf, w);
      ctx.beginPath();
      ctx.arc(hx, h / 2 + 0.5, 2, 0, Math.PI * 2);
      ctx.fill();
    }
  }, [curve, paramsHash]);

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: EQ_FULL_HEIGHT }} />
    </div>
  );
};

// ─── De-Esser Sibilance Reduction Graph ───────────────────────────────────────

export const DeEsserGraph: React.FC<RendererProps> = ({ params }) => {
  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);
  const curve = useNativeCurve("de-esser", params, 20, 20000, 200);

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(
      ctx,
      w,
      h,
      LOG_FREQ_LABELS.map((l) => xAtFreq(l.f, w) / w),
      [0, 0.25, 0.5, 0.75, 1],
      LOG_FREQ_LABELS.map((l) => ({ frac: xAtFreq(l.f, w) / w, text: l.t }))
    );

    const p = paramsRef.current;
    const freqHz = Number(p.freqHz ?? 6500);
    const reductionDb = Number(p.reductionDb ?? -8);

    if (!curve || curve.length < 2) {
      drawCurveUnavailable(ctx, w, h);
    } else {
      ctx.beginPath();
      let first = true;
      for (const [f, db] of curve) {
        const y = h / 2 - (db / 18) * (h / 2 - PAD_Y);
        const x = freqToCurveX(f, w);
        if (first) {
          ctx.moveTo(x, y);
          first = false;
        } else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = "rgba(168,139,250,0.95)";
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }

    // Sibilance frequency marker
    const fx = xAtFreq(freqHz, w);
    ctx.strokeStyle = "rgba(216,180,254,0.5)";
    ctx.setLineDash([3, 3]);
    ctx.beginPath();
    ctx.moveTo(fx, 0);
    ctx.lineTo(fx, h);
    ctx.stroke();
    ctx.setLineDash([]);

    ctx.fillStyle = LABEL_COLOR;
    ctx.font = "9px ui-monospace, monospace";
    ctx.textAlign = "left";
    ctx.fillText(`Sibilance: ${(freqHz / 1000).toFixed(1)} kHz`, 6, 12);
    ctx.textAlign = "right";
    ctx.fillStyle = WET_COLOR;
    ctx.fillText(`Max Cut: ${reductionDb.toFixed(1)} dB`, w - 6, 12);
  }, [curve, paramsHash]);

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: EQ_FULL_HEIGHT }} />
    </div>
  );
};

// ─── Delay Taps / Echo Graph ─────────────────────────────────────────────────

export const DelayTapGraph: React.FC<RendererProps> = ({ params }) => {
  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(ctx, w, h, [0.25, 0.5, 0.75], [0.5]);

    const p = paramsRef.current;
    const timeMs = Number(p.timeMs ?? 250);
    const feedback = Number(p.feedbackPct ?? 35) / 100;
    const pingPong = Boolean(p.pingPong ?? false);

    // Initial impulse
    ctx.strokeStyle = "rgba(255,255,255,0.7)";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(10, h - 8);
    ctx.lineTo(10, 10);
    ctx.stroke();

    // Decaying delay echo taps
    const maxTaps = 8;
    let amp = feedback;
    for (let t = 1; t <= maxTaps; t++) {
      if (amp < 0.02) break;
      const x = 10 + (t / maxTaps) * (w - 24);
      const tapH = (h - 20) * amp;
      const isRight = pingPong && t % 2 === 1;

      ctx.strokeStyle = isRight ? "#818CF8" : "#A78BFA";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(x, h - 8);
      ctx.lineTo(x, h - 8 - tapH);
      ctx.stroke();

      // Top dot
      ctx.fillStyle = isRight ? "#C7D2FE" : "#DDD6FE";
      ctx.beginPath();
      ctx.arc(x, h - 8 - tapH, 2, 0, Math.PI * 2);
      ctx.fill();

      amp *= feedback;
    }

    ctx.font = "9px ui-monospace, monospace";
    ctx.fillStyle = LABEL_COLOR;
    ctx.textAlign = "left";
    ctx.fillText(`Delay: ${timeMs.toFixed(0)} ms`, 6, 12);
    ctx.textAlign = "right";
    ctx.fillStyle = WET_COLOR;
    ctx.fillText(`Feedback: ${(feedback * 100).toFixed(0)}%`, w - 6, 12);
  }, [paramsHash]);

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: DYN_V2_HEIGHT }} />
    </div>
  );
};

// ─── Modulation / Waveshaper Graphs ──────────────────────────────────────────

export const ModulationGraph: React.FC<RendererProps & { mode: "chorus" | "flanger" | "phaser" }> = ({
  mode,
  params,
}) => {
  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(ctx, w, h, [0.25, 0.5, 0.75], [0.5]);

    const p = paramsRef.current;
    const num = (k: string, fb: number) => (typeof p[k] === "number" ? (p[k] as number) : fb);
    const str = (k: string, fb: string) => (typeof p[k] === "string" ? (p[k] as string) : fb);
    const rateHz = Math.min(8, Math.max(0.05, num("rateHz", mode === "chorus" ? 1.5 : mode === "flanger" ? 0.5 : 0.8)));
    const depth = Math.min(1, Math.max(0, num("depthPct", mode === "chorus" ? 30 : mode === "flanger" ? 50 : 60) / 100));
    const waveform = str("waveform", "sine");
    const stages = str("stages", "");

    // Fixed 2.5 s window so Rate visibly widens/narrows the cycles; Depth is
    // the trace amplitude. Wave shape honors the Waveform select.
    const WINDOW_SEC = 2.5;
    const mid = h / 2;
    const amp = depth * h * 0.38;
    const lfo = (t: number): number => {
      const ph = 2 * Math.PI * rateHz * t;
      switch (waveform) {
        case "triangle":
          return (2 / Math.PI) * Math.asin(Math.sin(ph));
        case "square":
          return Math.sign(Math.sin(ph));
        default:
          return Math.sin(ph);
      }
    };

    // Filled area between the LFO and the mid line — reads as modulation depth.
    ctx.beginPath();
    ctx.moveTo(PAD_X, mid);
    for (let x = 0; x <= w - PAD_X; x++) {
      const t = (x / (w - PAD_X)) * WINDOW_SEC;
      ctx.lineTo(PAD_X + x, mid - lfo(t) * amp);
    }
    ctx.lineTo(w - PAD_X, mid);
    ctx.closePath();
    ctx.fillStyle = "rgba(168,139,250,0.13)";
    ctx.fill();

    ctx.beginPath();
    for (let x = 0; x <= w - PAD_X; x++) {
      const t = (x / (w - PAD_X)) * WINDOW_SEC;
      const y = mid - lfo(t) * amp;
      if (x === 0) ctx.moveTo(PAD_X + x, y);
      else ctx.lineTo(PAD_X + x, y);
    }
    ctx.strokeStyle = "rgba(190,150,255,0.95)";
    ctx.lineWidth = 1.5;
    ctx.stroke();

    ctx.font = "9px ui-monospace, monospace";
    ctx.fillStyle = LABEL_COLOR;
    ctx.textAlign = "left";
    ctx.fillText(`${mode.toUpperCase()} LFO · ${rateHz.toFixed(2)} Hz · ${Math.round(depth * 100)}% depth`, 6, 12);
    ctx.textAlign = "right";
    ctx.fillStyle = WET_COLOR;
    ctx.fillText(
      stages ? `${waveform.toUpperCase()} · ${stages} STAGES` : waveform.toUpperCase(),
      w - 6,
      12,
    );
  }, [paramsHash, mode]);

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: DYN_V2_HEIGHT }} />
    </div>
  );
};

export const WaveshaperGraph: React.FC<RendererProps> = ({ params }) => {
  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);
  const curve = useNativeCurve("audio-saturation", params, -1, 1, 200);

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(ctx, w, h, [0.5], [0.5]);

    // 45-deg reference
    ctx.strokeStyle = "rgba(255,255,255,0.14)";
    ctx.setLineDash([3, 3]);
    ctx.beginPath();
    ctx.moveTo(PAD_X, h - PAD_Y);
    ctx.lineTo(w - PAD_X, PAD_Y);
    ctx.stroke();
    ctx.setLineDash([]);

    const p = paramsRef.current;
    const drive = Number(p.drive ?? 20) / 10;

    if (!curve || curve.length < 2) {
      drawCurveUnavailable(ctx, w, h);
    } else {
      ctx.beginPath();
      let first = true;
      for (const [x, y] of curve) {
        const px = PAD_X + ((x + 1) / 2) * (w - PAD_X * 2);
        const py = (1 - (y + 1) / 2) * h;
        if (first) {
          ctx.moveTo(px, py);
          first = false;
        } else ctx.lineTo(px, py);
      }
      ctx.strokeStyle = "rgba(168,139,250,0.95)";
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }

    ctx.font = "9px ui-monospace, monospace";
    ctx.fillStyle = LABEL_COLOR;
    ctx.textAlign = "left";
    ctx.fillText("Saturation Curve", 6, 12);
    ctx.textAlign = "right";
    ctx.fillStyle = WET_COLOR;
    ctx.fillText(`DRIVE ${drive.toFixed(1)}×`, w - 6, 12);
  }, [curve, paramsHash]);

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: DYN_V2_HEIGHT }} />
    </div>
  );
};

export const ChannelMatrixGraph: React.FC<RendererProps> = ({ params }) => {
  // Live values from the effect's params (not a static placeholder):
  // left/right output = mix of L/R inputs with optional output inversion.
  const p = params ?? {};
  const num = (k: string, fb: number) => (typeof p[k] === "number" ? (p[k] as number) : fb);
  const invL = Boolean(p.invertLeft);
  const invR = Boolean(p.invertRight);
  const cells = [
    { label: "L → L out", value: num("leftFromLeftPct", 100), out: invL },
    { label: "R → L out", value: num("leftFromRightPct", 0), out: invL },
    { label: "L → R out", value: num("rightFromLeftPct", 0), out: invR },
    { label: "R → R out", value: num("rightFromRightPct", 100), out: invR },
  ];
  const fmtPct = (v: number) => `${v > 0 ? "+" : ""}${v.toFixed(0)}%`;
  return (
    <div className="pb-1">
      <div className="grid grid-cols-2 gap-1 rounded bg-black/40 border border-white/5 p-1.5 text-[9px] ui-monospace">
        {cells.map(({ label, value, out }) => {
          const zero = Math.abs(value) < 0.5;
          return (
            <div
              key={label}
              className={`p-1 rounded flex items-center justify-between gap-1 ${zero ? "bg-white/[0.03] text-white/25" : "bg-[rgba(167,139,250,0.10)] text-[#D8B4FE]"}`}
              title={out ? "Output polarity inverted" : undefined}
            >
              <span className="text-[8px] text-white/35">{label}{out ? " Ø" : ""}</span>
              <span className="tabular-nums">{zero ? "0%" : fmtPct(value)}</span>
            </div>
          );
        })}
      </div>
    </div>
  );
};

export const StereoScopeGraph: React.FC<RendererProps> = ({ clipId }) => {
  // Stereo Tools card: Vectorscope (top) + Phase Scope (below) — both live,
  // both driven by the native tap and by the card's own Pan/Width/Phase params
  // (they flow through the same post-rack mix).
  return (
    <div className="pb-1 flex flex-col gap-1">
      <VectorscopeGraph clipId={clipId} height={132} />
      <PhaseScopeGraph clipId={clipId} height={64} />
    </div>
  );
};

export const DeReverbGraph: React.FC<RendererProps> = ({ params }) => {
  const paramsRef = React.useRef(params);
  paramsRef.current = params;
  const paramsHash = hashParams(params);

  // Model the acoustic decay the stage targets and the suppression depth —
  // from the actual params, not fixed artwork. Late energy decays at
  // RT60 (−60 dB at t = rt60); the suppressed tail scales by 10^(−red/20).
  const WINDOW_SEC = 3.0; // seconds of reverb tail shown

  const canvasRef = usePaint((ctx, w, h) => {
    ctx.fillStyle = BG;
    ctx.fillRect(0, 0, w, h);
    drawGrid(ctx, w, h, [0.25, 0.5, 0.75], [0.5]);

    const p = paramsRef.current;
    const num = (k: string, fb: number) => (typeof p[k] === "number" ? (p[k] as number) : fb);
    const rt60 = Math.max(0.1, num("rt60", 1.2));
    const reductionDb = Math.max(0, num("reductionDb", 6));
    const att = Math.pow(10, -reductionDb / 20); // late-energy scale after suppression

    const decay = (t: number) => Math.exp((-6.9078 * t) / rt60);
    const xAt = (t: number) => PAD_X + (t / WINDOW_SEC) * (w - PAD_X * 2);
    const yAt = (amp: number) => h - 8 - amp * (h - 20);

    // Original reverberant tail (dashed gray)
    ctx.strokeStyle = "rgba(255,255,255,0.28)";
    ctx.setLineDash([3, 3]);
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let t = 0; t <= WINDOW_SEC; t += WINDOW_SEC / 90) {
      const x = xAt(t);
      const y = yAt(decay(t));
      if (t === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
    ctx.setLineDash([]);

    // Suppressed tail (purple)
    ctx.strokeStyle = "#A78BFA";
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    for (let t = 0; t <= WINDOW_SEC; t += WINDOW_SEC / 90) {
      const x = xAt(t);
      const y = yAt(decay(t) * att);
      if (t === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();

    ctx.font = "9px ui-monospace, monospace";
    ctx.fillStyle = LABEL_COLOR;
    ctx.textAlign = "left";
    ctx.fillText("Dereverberation tail", 6, 12);
    ctx.textAlign = "right";
    ctx.fillStyle = WET_COLOR;
    ctx.fillText(`RT60 ${rt60.toFixed(1)} s · −${reductionDb.toFixed(1)} dB`, w - 6, 12);
  }, [paramsHash]);

  return (
    <div className="pb-1">
      <canvas ref={canvasRef} className={FX_GRAPH_CANVAS_CLASS} style={{ height: DYN_V2_HEIGHT }} />
    </div>
  );
};


export const AudioEffectGraph: React.FC<{
  clipId: string;
  effectId: string | undefined;
  kind: string;
  params: Record<string, any>;
}> = ({ clipId, effectId, kind, params }) => {
  // No mode buttons, no headings, no chrome — ONE graph, straight from the
  // frozen visualization table. (User directive: "There will be a graph,
  // that's it." The old Effect/Boundary toggle rendered a before/after
  // boundary view nobody asked for and hid the actual effect graph.)
  const viz = effectVisualization(kind);
  switch (viz?.type) {
    case "eqCurve":
      return <EqCurveGraphV2 clipId={clipId} effectId={effectId} kind={kind} params={params} variant={viz.variant} />;
    case "dynamicsCurve":
      return (
        <>
          <DynamicsCurveGraphV2 clipId={clipId} effectId={effectId} kind={kind} params={params} variant={viz.variant} />
          {viz.withWaveform && (
            <StaticWaveformGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />
          )}
        </>
      );
    case "localWaveform":
      return <WaveformGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "levelMeter":
      return <MeterGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "staticWaveform":
      return <StaticWaveformGraph clipId={clipId} effectId={effectId} kind={kind} params={params} chain={viz.chain ?? "single"} />;
    case "spectralPreview":
      return viz.collapsed ? (
        <details className="pb-1">
          <summary className="cursor-pointer text-[8px] text-white/40 ui-monospace select-none">Spectral view</summary>
          <SpectrumGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />
        </details>
      ) : (
        <SpectrogramGraph clipId={clipId} effectId={effectId} kind={kind} params={params} frozen={false} />
      );
    case "deHumCurve":
      return <DeHumGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "deEsserCurve":
      return <DeEsserGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "reverbSpatial":
      return <ReverbSpatialGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "delayTaps":
      return <DelayTapGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "modulationGraph":
      return <ModulationGraph clipId={clipId} effectId={effectId} kind={kind} params={params} mode={viz.mode} />;
    case "waveshaperCurve":
      return <WaveshaperGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "channelMatrix":
      return <ChannelMatrixGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "stereoScope":
      return <StereoScopeGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case "dereverbGraph":
      return <DeReverbGraph clipId={clipId} effectId={effectId} kind={kind} params={params} />;
    case null:
    default:
      return null;
  }
};

/**
 * Phase 6: a card gets a visualization slot only when the frozen table grants
 * one. Reverb, Delay, Saturation, etc. render controls only — no empty canvas,
 * no decorative graph (Audacity model: graph only when it explains).
 */
export function hasAudioEffectGraph(kind: string): boolean {
  return hasEffectVisualization(kind);
}
