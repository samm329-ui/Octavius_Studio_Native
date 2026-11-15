/**
 * eq-response-curve.tsx — shared frequency-response curve for EQ UIs.
 *
 * Canvas-based; log frequency axis 20 Hz–20 kHz, dB axis ±range.
 * Interactive nodes in `interactive` mode: drag x = frequency (log),
 * y = gain. HPF nodes move frequency only.
 */

import React, { useCallback, useEffect, useMemo, useRef } from "react";
import {
  biquadCoeffs,
  biquadResponseDb,
  cascadeResponseDb,
  type BandSpec,
} from "./eq-curves";

export interface CurveBand {
  prefix: string;
  ty: BandSpec["ty"];
  freq: number;
  gainDb: number;
  q: number;
  enabled: boolean;
  hasGain: boolean;
}

export interface EqResponseCurveProps {
  bands: CurveBand[];
  midGainDb?: number;
  height?: number;
  /** ±dB shown on the vertical axis. */
  rangeDb?: number;
  /** Fill the parent's height (ResizeObserver-driven) instead of `height`. */
  fill?: boolean;
  /** When set, nodes become draggable and call back here. */
  onBandPatch?: (prefix: string, patch: { freq?: number; gainDb?: number }) => void;
  className?: string;
}

const FMIN = 20;
const FMAX = 20000;

function freqToX(f: number, w: number): number {
  const t = (Math.log10(f) - Math.log10(FMIN)) / (Math.log10(FMAX) - Math.log10(FMIN));
  return Math.max(0, Math.min(1, t)) * w;
}
function xToFreq(x: number, w: number): number {
  const t = Math.max(0, Math.min(1, x / w));
  return Math.pow(10, Math.log10(FMIN) + t * (Math.log10(FMAX) - Math.log10(FMIN)));
}
function dbToY(db: number, h: number, rangeDb: number): number {
  const t = 0.5 - db / (2 * rangeDb);
  return Math.max(0, Math.min(1, t)) * h;
}
function yToDb(y: number, h: number, rangeDb: number): number {
  const t = Math.max(0, Math.min(1, y / h));
  return (0.5 - t) * 2 * rangeDb;
}

export function EqResponseCurve({
  bands,
  height = 116,
  rangeDb = 18,
  fill = false,
  onBandPatch,
  className,
}: EqResponseCurveProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<{ prefix: string; pointerId: number } | null>(null);
  // Fill mode: measured CSS height, kept in a ref so canvas math always
  // sees the current value without re-running the parent's render.
  const fillHeightRef = useRef(height);
  const resolvedHeight = () =>
    fill ? Math.max(72, fillHeightRef.current) : height;

  const activeBands = useMemo(
    () => bands.filter((b) => b.enabled).map((b) => ({ ty: b.ty, freq: b.freq, gainDb: b.gainDb, q: b.q })),
    [bands],
  );

  const redraw = useCallback(() => {
    const canvas = canvasRef.current;
    const wrap = wrapRef.current;
    if (!canvas || !wrap) return;
    const dpr = window.devicePixelRatio || 1;
    const w = wrap.clientWidth;
    const h = resolvedHeight();
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      canvas.style.width = `${w}px`;
      canvas.style.height = `${h}px`;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    // Grid: 0 dB center line + ±half range lines
    ctx.strokeStyle = "rgba(255,255,255,0.07)";
    ctx.lineWidth = 1;
    for (const db of [-rangeDb / 2, 0, rangeDb / 2]) {
      const y = dbToY(db, h, rangeDb);
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
      ctx.stroke();
    }
    // Vertical decade lines
    for (const f of [100, 1000, 10000]) {
      const x = freqToX(f, w);
      ctx.strokeStyle = "rgba(255,255,255,0.05)";
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, h);
      ctx.stroke();
    }

    // Filled response area
    if (activeBands.length > 0) {
      const step = Math.max(1, Math.floor(w / 160));
      const grad = ctx.createLinearGradient(0, 0, 0, h);
      grad.addColorStop(0, "rgba(167,139,250,0.30)");
      grad.addColorStop(0.5, "rgba(167,139,250,0.10)");
      grad.addColorStop(1, "rgba(167,139,250,0.30)");
      ctx.beginPath();
      ctx.moveTo(0, dbToY(0, h, rangeDb));
      for (let x = 0; x <= w; x += step) {
        const f = xToFreq(x, w);
        const db = cascadeResponseDb(activeBands, f);
        ctx.lineTo(x, dbToY(Math.max(-rangeDb, Math.min(rangeDb, db)), h, rangeDb));
      }
      ctx.lineTo(w, dbToY(0, h, rangeDb));
      ctx.closePath();
      ctx.fillStyle = grad;
      ctx.fill();

      ctx.beginPath();
      for (let x = 0; x <= w; x += step) {
        const f = xToFreq(x, w);
        const db = cascadeResponseDb(activeBands, f);
        const y = dbToY(Math.max(-rangeDb, Math.min(rangeDb, db)), h, rangeDb);
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = "#A78BFA";
      ctx.lineWidth = 1.5;
      ctx.stroke();
    } else {
      // Honest idle state: flat 0 dB reference line
      ctx.strokeStyle = "rgba(255,255,255,0.18)";
      ctx.setLineDash([3, 4]);
      ctx.beginPath();
      ctx.moveTo(0, dbToY(0, h, rangeDb));
      ctx.lineTo(w, dbToY(0, h, rangeDb));
      ctx.stroke();
      ctx.setLineDash([]);
    }

    // Nodes
    for (const b of bands) {
      if (!b.enabled) continue;
      const x = freqToX(b.freq, w);
      const y = b.hasGain ? dbToY(b.gainDb, h, rangeDb) : dbToY(rangeDb - 2, h, rangeDb);
      ctx.beginPath();
      ctx.arc(x, y, 4.5, 0, Math.PI * 2);
      ctx.fillStyle = "#0B0C10";
      ctx.fill();
      ctx.strokeStyle = "#A78BFA";
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }
  }, [activeBands, bands, height, rangeDb, fill]);

  useEffect(() => {
    redraw();
  }, [redraw]);

  useEffect(() => {
    const wrap = wrapRef.current;
    if (!wrap) return;
    const measure = () => {
      if (fill) {
        fillHeightRef.current = wrap.clientHeight;
      }
    };
    measure();
    const ro = new ResizeObserver(() => {
      measure();
      redraw();
    });
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [redraw, fill]);

  const hitTest = useCallback(
    (x: number, y: number): CurveBand | null => {
      const wrap = wrapRef.current;
      if (!wrap) return null;
      const w = wrap.clientWidth;
      let best: CurveBand | null = null;
      let bestDist = 14;
      for (const b of bands) {
        if (!b.enabled) continue;
        const hh = resolvedHeight();
        const bx = freqToX(b.freq, w);
        const by = b.hasGain ? dbToY(b.gainDb, hh, rangeDb) : dbToY(rangeDb - 2, hh, rangeDb);
        const d = Math.hypot(bx - x, by - y);
        if (d < bestDist) {
          bestDist = d;
          best = b;
        }
      }
      return best;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [bands, height, rangeDb, fill],
  );

  const onPointerDown = useCallback(
    (e: React.PointerEvent<HTMLCanvasElement>) => {
      if (!onBandPatch) return;
      const canvas = canvasRef.current;
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      const hit = hitTest(e.clientX - rect.left, e.clientY - rect.top);
      if (hit) {
        dragRef.current = { prefix: hit.prefix, pointerId: e.pointerId };
        canvas.setPointerCapture(e.pointerId);
        e.preventDefault();
      }
    },
    [hitTest, onBandPatch],
  );

  const onPointerMove = useCallback(
    (e: React.PointerEvent<HTMLCanvasElement>) => {
      const drag = dragRef.current;
      if (!drag || !onBandPatch) return;
      const canvas = canvasRef.current;
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      const w = rect.width;
      const band = bands.find((b) => b.prefix === drag.prefix);
      if (!band) return;
      const patch: { freq?: number; gainDb?: number } = {};
      patch.freq = xToFreq(e.clientX - rect.left, w);
      if (band.hasGain) patch.gainDb = Math.max(-18, Math.min(18, yToDb(e.clientY - rect.top, resolvedHeight(), rangeDb)));
      onBandPatch(drag.prefix, patch);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [bands, height, rangeDb, onBandPatch, fill],
  );

  const onPointerUp = useCallback((e: React.PointerEvent<HTMLCanvasElement>) => {
    if (dragRef.current?.pointerId === e.pointerId) {
      dragRef.current = null;
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  }, []);

  return (
    <div
      ref={wrapRef}
      className={className}
      style={fill ? { height: "100%", minHeight: 72 } : { height }}
    >
      <canvas
        ref={canvasRef}
        className="block w-full touch-none select-none"
        style={fill ? { width: "100%", height: "100%" } : { height }}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
      />
    </div>
  );
}
