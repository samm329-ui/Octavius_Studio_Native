"use client";

/**
 * analysis-canvas.tsx — small canvases for the Analysis dock:
 * SpectrumBars (log-axis, violet ramp), LiveTrace (post-rack trace), Badge.
 */

import React, { useEffect, useRef } from "react";
import { cn } from "@/lib/utils";

const SPECTRUM_BARS = 72;
const SPECTRUM_MIN_DB = -90;
const SPECTRUM_MAX_DB = -25;
const SPECTRUM_FMIN = 20; // Hz — display window, matches every log axis here
const SPECTRUM_FMAX = 20000; // Hz

export function SpectrumBars({
  values,
  binHz,
  placeholder,
}: {
  values: ArrayLike<number> | null;
  /** Hz per bin (spectrum bin 1 frequency). Required for the shared
   *  log-frequency axis; callers have it from either the live tap or the
   *  native analyzer. */
  binHz?: number | null;
  placeholder: string;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
    const r = canvas.getBoundingClientRect();
    const w = Math.max(1, Math.floor(r.width));
    const h = Math.max(1, Math.floor(r.height));
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = "#07080B";
    ctx.fillRect(0, 0, w, h);

    if (!values || values.length === 0) {
      ctx.fillStyle = "rgba(255,255,255,0.30)";
      ctx.font = "10px ui-monospace, monospace";
      ctx.textAlign = "center";
      ctx.fillText(placeholder, w / 2, h / 2);
      return;
    }
    const barW = w / SPECTRUM_BARS;
    const nyquistBins = values.length;
    const logSpan = Math.log(SPECTRUM_FMAX / SPECTRUM_FMIN);
    for (let i = 0; i < SPECTRUM_BARS; i++) {
      const t0 = i / SPECTRUM_BARS;
      const t1 = (i + 1) / SPECTRUM_BARS;
      const f0 = SPECTRUM_FMIN * Math.exp(logSpan * t0);
      const f1 = SPECTRUM_FMIN * Math.exp(logSpan * t1);
      let db = SPECTRUM_MIN_DB;
      if (Number.isFinite(binHz) && (binHz as number) > 0) {
        // Shared log-frequency axis: every column aggregates the bins whose
        // frequencies fall inside [f0, f1), taking the peak — identical for
        // live (1024-pt) and offline (4096-pt) spectra.
        const binHzNow = binHz as number;
        const b0 = Math.max(0, Math.floor(f0 / binHzNow));
        const b1 = Math.min(nyquistBins - 1, Math.floor((f1 - Number.EPSILON) / binHzNow));
        for (let b = b0; b <= b1; b++) {
          const v = Number(values[b]);
          if (Number.isFinite(v) && v > db) db = v;
        }
      } else {
        // Fallback: approximate the same log axis on unknown bin width.
        const bin = Math.floor(Math.pow((t0 + t1) / 2, 1.6) * (nyquistBins - 1));
        const v = Number(values[bin]);
        if (Number.isFinite(v)) db = v;
      }
      const norm = Math.max(0, Math.min(1, (db - SPECTRUM_MIN_DB) / (SPECTRUM_MAX_DB - SPECTRUM_MIN_DB)));
      const barH = norm * (h - 8);
      const hue = t0 < 0.66 ? "#A78BFA" : t0 < 0.9 ? "#C4B5FD" : "#EDE9FE";
      ctx.fillStyle = hue;
      ctx.fillRect(i * barW + 0.5, h - barH, Math.max(1, barW - 1.5), barH);
    }
  }, [values, binHz, placeholder]);
  return <canvas ref={canvasRef} className="w-full h-full block" />;
}

export function LiveTrace({
  wave,
  hasSignal,
}: {
  wave: Float32Array | null;
  hasSignal: boolean;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const lastDraw = useRef(0);
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const now = performance.now();
    if (now - lastDraw.current < 33) return; // ~30 fps is plenty for a trace
    lastDraw.current = now;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
    const r = canvas.getBoundingClientRect();
    const w = Math.max(1, Math.floor(r.width));
    const h = Math.max(1, Math.floor(r.height));
    canvas.width = w * dpr;
    canvas.height = h * dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = "#07080B";
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = "rgba(255,255,255,0.08)";
    ctx.beginPath();
    ctx.moveTo(0, h / 2);
    ctx.lineTo(w, h / 2);
    ctx.stroke();
    if (!wave || wave.length === 0 || !hasSignal) {
      ctx.fillStyle = "rgba(255,255,255,0.28)";
      ctx.font = "10px ui-monospace, monospace";
      ctx.textAlign = "center";
      ctx.fillText("LIVE TAP · WAITING FOR PLAYBACK", w / 2, h / 2 + 4);
      return;
    }
    ctx.strokeStyle = "#C084FC";
    ctx.lineWidth = 1.3;
    ctx.beginPath();
    for (let x = 0; x < w; x++) {
      const idx = Math.floor((x / w) * (wave.length - 1));
      const amp = wave[idx] ?? 0;
      const y = h / 2 - amp * (h * 0.42);
      if (x === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
  }, [wave, hasSignal]);
  return <canvas ref={canvasRef} className="w-full h-full block" />;
}

export function Badge({ live }: { live: boolean }) {
  return (
    <span
      className={cn(
        "px-1 rounded-sm text-[6.5px] font-bold uppercase tracking-widest border",
        live
          ? "text-violet-300 border-violet-400/40 bg-violet-400/10"
          : "text-[#7DD3FC] border-[#7DD3FC]/30 bg-[#7DD3FC]/10",
      )}
    >
      {live ? "Live" : "Offline"}
    </span>
  );
}
