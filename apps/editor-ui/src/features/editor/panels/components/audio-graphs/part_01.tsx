"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import React from "react";
import { audioAnalysisEngine } from "../../audio-analysis-engine";
import type { AudioAnalysisFrame } from "../../audio-analysis-engine";

// ─── Shared canvas subscription helper ───────────────────────────────────────

export function useTapSubscription(
  clipId: string | null | undefined,
  draw: (ctx: CanvasRenderingContext2D, w: number, h: number, frame: AudioAnalysisFrame) => void,
) {
  const ref = React.useRef<HTMLCanvasElement>(null);
  const drawRef = React.useRef(draw);
  drawRef.current = draw;
  const [status, setStatus] = React.useState<"idle" | "live" | "unavailable">("idle");

  React.useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    let dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
    let cssW = 0;
    let cssH = 0;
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
    ro?.observe(canvas);

    let gotFrame = false;
    const unavailableTimer = window.setTimeout(() => {
      if (!gotFrame) setStatus("unavailable");
    }, 2000);

    const render = (frame: AudioAnalysisFrame) => {
      gotFrame = true;
      window.clearTimeout(unavailableTimer);
      setStatus((s) => (s === "live" ? s : "live"));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      drawRef.current(ctx, cssW, cssH, frame);
    };

    let unsub: (() => void) | undefined;
    if (clipId) {
      unsub = audioAnalysisEngine.subscribe(clipId, render);
    } else {
      setStatus("unavailable");
    }
    return () => {
      window.clearTimeout(unavailableTimer);
      unsub?.();
      ro?.disconnect();
    };
  }, [clipId]);

  return { ref, status };
}

export function idleOrUnavailableNote(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  note: "HOLD" | "TAP UNAVAILABLE" | null,
) {
  if (!note) return;
  ctx.font = "8px ui-monospace, monospace";
  ctx.textAlign = "center";
  ctx.fillStyle = note === "HOLD" ? "rgba(133,132,154,0.75)" : "rgba(133,132,154,0.95)";
  ctx.fillText(note, w / 2, h - 7);
}

/** Corner tag (top-left title, top-right tag), matching the FX graph chrome. */
export function cornerTag(
  ctx: CanvasRenderingContext2D,
  w: number,
  title: string,
  tag: string,
) {
  ctx.font = "7px ui-monospace, monospace";
  ctx.textAlign = "left";
  ctx.fillStyle = "rgba(133,132,154,0.9)";
  ctx.fillText(title, 5, 10);
  ctx.textAlign = "right";
  ctx.fillStyle = tag === "MODEL" ? "rgba(197,160,255,0.95)" : tag === "HOLD" ? "rgba(133,132,154,0.8)" : "rgba(168,139,250,0.85)";
  ctx.fillText(tag, w - 5, 10);
}

// ─── Vectorscope (circular stereo field) — measured [LIVE] ──────────────────

export const VectorscopeGraph: React.FC<{
  clipId?: string | null;
  height?: number;
  className?: string;
}> = ({ clipId, height = 150, className }) => {
  const draw = React.useCallback(
    (ctx: CanvasRenderingContext2D, w: number, h: number, frame: AudioAnalysisFrame) => {
      // Deep-space background with subtle radial glow.
      ctx.fillStyle = "#080911";
      ctx.fillRect(0, 0, w, h);

      const cx = w / 2;
      const cy = h / 2;
      const R = Math.min(w, h) * 0.4;

      // Ring guides: outer solid, 2 dashed.
      ctx.lineWidth = 1.2;
      ctx.strokeStyle = "#4b485c";
      ctx.beginPath();
      ctx.arc(cx, cy, R, 0, Math.PI * 2);
      ctx.stroke();
      ctx.lineWidth = 1;
      ctx.strokeStyle = "#343347";
      ctx.setLineDash([2, 5]);
      for (const f of [0.66, 0.33]) {
        ctx.beginPath();
        ctx.arc(cx, cy, R * f, 0, Math.PI * 2);
        ctx.stroke();
      }
      ctx.setLineDash([]);

      // Spokes: diagonal hairlines + stronger cardinal cross.
      const d = Math.SQRT1_2 * R;
      ctx.strokeStyle = "#343347";
      ctx.lineWidth = 0.8;
      ctx.beginPath();
      ctx.moveTo(cx - d, cy - d);
      ctx.lineTo(cx + d, cy + d);
      ctx.moveTo(cx - d, cy + d);
      ctx.lineTo(cx + d, cy - d);
      ctx.stroke();
      ctx.strokeStyle = "#666078";
      ctx.globalAlpha = 0.8;
      ctx.beginPath();
      ctx.moveTo(cx, cy - R);
      ctx.lineTo(cx, cy + R);
      ctx.moveTo(cx - R, cy);
      ctx.lineTo(cx + R, cy);
      ctx.stroke();
      ctx.globalAlpha = 1;

      // Cardinal labels (L top, R bottom, L left, R right — per design).
      ctx.font = "9px ui-monospace, monospace";
      ctx.fillStyle = "#aaa5bd";
      ctx.textAlign = "center";
      ctx.fillText("L", cx, cy - R - 3);
      ctx.fillText("R", cx, cy + R + 11);
      ctx.textAlign = "left";
      ctx.fillText("L", cx - R - 11, cy + 3);
      ctx.textAlign = "right";
      ctx.fillText("R", cx + R + 11, cy + 3);

      // Measured stereo cloud (M/S projection). Uses the interleaved min/max
      // column arrays from the tap — spread = side energy, vertical = mid.
      const l = frame?.wetLWave;
      const r = frame?.wetRWave;
      const hasSignal = !!frame?.hasSignal && l && r && l.length > 1 && r.length > 1;

      // Center glow ellipse.
      const glow = ctx.createRadialGradient(cx, cy, 1, cx, cy, Math.max(10, R * 0.24));
      glow.addColorStop(0, "rgba(232,202,255,0.9)");
      glow.addColorStop(0.35, "rgba(189,120,255,0.45)");
      glow.addColorStop(1, "rgba(155,82,255,0)");
      ctx.fillStyle = glow;
      ctx.beginPath();
      ctx.ellipse(cx, cy, R * 0.24, R * 0.17, 0, 0, Math.PI * 2);
      ctx.fill();

      if (hasSignal) {
        ctx.save();
        ctx.globalCompositeOperation = "lighter";
        const n = Math.min(l!.length, r!.length, 128);
        let sumMid = 0;
        let sumSide = 0;
        let count = 0;
        for (let i = 0; i < n; i += 2) {
          const mid = ((l![i] ?? 0) + (r![i] ?? 0)) * 0.5;
          const side = ((l![i] ?? 0) - (r![i] ?? 0)) * 0.5;
          sumMid += mid * mid;
          sumSide += side * side;
          count += 1;
          const sv = side * R * 0.95; // side
          const mv = mid * R * 0.95; // mid
          const x = cx + sv;
          const y = cy - mv;
          const a = 0.35 + 0.4 * (1 - Math.min(1, Math.hypot(sv, mv) / R));
          ctx.fillStyle = `rgba(215,161,255,${a.toFixed(3)})`;
          ctx.beginPath();
          ctx.arc(x, y, 1.6, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.restore();

        // Fitted spread ellipse — second-moment radii straight from the
        // measured columns (rx = side RMS, ry = mid RMS). Not decorative.
        const midRms = count > 0 ? Math.sqrt(sumMid / count) : 0;
        const sideRms = count > 0 ? Math.sqrt(sumSide / count) : 0;
        const rx = Math.min(R, Math.max(4, sideRms * R * 1.6));
        const ry = Math.min(R, Math.max(4, midRms * R * 1.6));
        ctx.strokeStyle = "rgba(199,138,255,0.55)";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.ellipse(cx, cy, rx, ry, 0, 0, Math.PI * 2);
        ctx.stroke();
      }

      const tag = frame?.playing ? "LIVE" : "HOLD";
      cornerTag(ctx, w, "VECTORSCOPE", tag);
      idleOrUnavailableNote(ctx, w, h, frame?.playing ? null : "HOLD");
    },
    [],
  );

  const { ref, status } = useTapSubscription(clipId, draw);
  return (
    <div className="flex flex-col items-center gap-1">
      <canvas
        ref={ref}
        className={className ?? "w-full block rounded-[6px] bg-[#080910] ring-1 ring-white/[0.045]"}
        style={{ height }}
        aria-label="Circular stereo vectorscope"
      />
      <div className="flex w-full items-center justify-between px-0.5 text-[9px] ui-monospace text-[#85849a]">
        <span><span className="inline-block h-1.5 w-1.5 rounded-full bg-[#b66cff] shadow-[0_0_6px_rgba(167,139,250,0.7)] align-middle mr-1" />Mid / Side</span>
        {status === "unavailable" ? <span className="text-white/40">TAP UNAVAILABLE</span> : <span>Correlation <b className="text-[#e7d8ff] tabular-nums">live</b></span>}
      </div>
    </div>
  );
};

// ─── Phase Scope (Lissajous) — measured [LIVE] ──────────────────────────────

export const PhaseScopeGraph: React.FC<{
  clipId?: string | null;
  height?: number;
  className?: string;
}> = ({ clipId, height = 84, className }) => {
  const draw = React.useCallback(
    (ctx: CanvasRenderingContext2D, w: number, h: number, frame: AudioAnalysisFrame) => {
      ctx.fillStyle = "#0C0E14";
      ctx.fillRect(0, 0, w, h);

      const cx = w / 2;
      const cy = h / 2;
      const corr =
        typeof frame?.correlation === "number" && Number.isFinite(frame.correlation)
          ? Math.max(-1, Math.min(1, frame.correlation))
          : null;
      // Plot extents (pure geometry — the trace carries only measured data).
      const rx = w * 0.38;
      const ry = h * 0.32;

      // Dashed mid/side axes (x = side, y = mid — the trace's frame).
      ctx.strokeStyle = "#393448";
      ctx.lineWidth = 0.8;
      ctx.setLineDash([3, 4]);
      ctx.beginPath();
      ctx.moveTo(4, cy);
      ctx.lineTo(w - 4, cy);
      ctx.moveTo(cx, 4);
      ctx.lineTo(cx, h - 4);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.font = "7px ui-monospace, monospace";
      ctx.fillStyle = "#5b5870";
      ctx.textAlign = "right";
      ctx.fillText("SIDE →", w - 5, cy - 3);
      ctx.textAlign = "left";
      ctx.fillText("MID ↑", cx + 4, 9);

      // Live trace: x = side, y = mid. In-phase hugs the vertical axis,
      // anti-phase the horizontal one, uncorrelated spreads — a measured
      // figure, not a parameterized envelope.
      const l = frame?.wetLWave;
      const r = frame?.wetRWave;
      if (frame?.hasSignal && l && r && l.length > 2) {
        ctx.save();
        ctx.strokeStyle = "rgba(216,180,254,0.85)";
        ctx.lineWidth = 1.3;
        ctx.shadowColor = "rgba(189,120,255,0.6)";
        ctx.shadowBlur = 4;
        ctx.beginPath();
        const n = Math.min(l.length, r.length, 96);
        for (let i = 0; i < n; i += 2) {
          const m = (((l[i] ?? 0) + (r[i] ?? 0)) * 0.5) * ry * 0.9;
          const s = (((l[i] ?? 0) - (r[i] ?? 0)) * 0.5) * rx * 0.9;
          if (i === 0) ctx.moveTo(cx + s, cy - m);
          else ctx.lineTo(cx + s, cy - m);
        }
        ctx.stroke();
        ctx.restore();
      }

      // Center node.
      ctx.fillStyle = "#e3c8ff";
      ctx.beginPath();
      ctx.arc(cx, cy, 2.2, 0, Math.PI * 2);
      ctx.fill();

      const tag = frame?.playing ? "LIVE" : "HOLD";
      cornerTag(ctx, w, "PHASE · MID/SIDE", tag);
      ctx.font = "8px ui-monospace, monospace";
      ctx.textAlign = "right";
      ctx.fillStyle = "#e7d8ff";
      ctx.fillText(corr === null ? "corr —" : `${corr >= 0 ? "+" : ""}${corr.toFixed(2)}`, w - 5, h - 6);
      if (!frame?.playing) idleOrUnavailableNote(ctx, w, h, "HOLD");
    },
    [],
  );

  const { ref, status } = useTapSubscription(clipId, draw);
  return (
    <div className="flex flex-col items-stretch gap-1 w-full">
      <canvas
        ref={ref}
        className={className ?? "w-full block rounded bg-[#0C0E14] ring-1 ring-white/5"}
        style={{ height }}
        aria-label="Stereo phase scope (Lissajous)"
      />
      <div className="flex items-center justify-between px-0.5 text-[8px] ui-monospace text-[#85849a]">
        <span>Stereo phase correlation</span>
        <span className="tabular-nums text-[#C5A0FF]">
          {status === "unavailable" ? "—" : "live"}
        </span>
      </div>
    </div>
  );
};

// ─── Room Response radar — six reverb parameters (parameter-derived) [MODEL] ─

export const ROOM_SIZE_NORM: Record<string, number> = {
  room: 0.18,
  studio: 0.32,
  chamber: 0.45,
  plate: 0.55,
  hall: 0.68,
  cathedral: 0.92,
};
export const clamp01 = (v: number) => Math.max(0, Math.min(1, Number.isFinite(v) ? v : 0));
export const num = (v: unknown, fallback: number): number =>
  typeof v === "number" && Number.isFinite(v) ? v : fallback;
