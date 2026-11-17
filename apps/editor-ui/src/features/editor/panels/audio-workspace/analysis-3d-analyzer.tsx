"use client";

/**
 * analysis-3d-analyzer.tsx — 3D Analyzer module (bottom analysis grid).
 *
 * A genuine frequency-energy surface of the selected clip: offline STFT of
 * the real PCM (log-frequency rows × time columns, magnitude in dB),
 * painted quad-by-quad with a painter's algorithm — X = log frequency
 * (20 Hz…16 kHz), Z = time across the trim window, Y = magnitude (dB).
 * Drag rotates the camera (yaw/pitch), the wheel zooms. No synthetic data,
 * no "simulated" motion; an idle selection renders a flat floor.
 *
 * The live session tap is a 16-column min/max abstraction and cannot feed
 * a surface like this — the offline path is the honest source, labeled as
 * such. Rendering is Canvas2D with devicePixelRatio scaling; a full REDRAW
 * happens only on data/size/interaction changes, never per frame.
 */

import React, { useEffect, useRef, useState } from "react";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectSelection, selectAllClips } from "../../engine/selectors";
import {
  decodeClipWindow,
  computeLogStft,
  fitCanvasToWrapper,
  type StftMatrix,
} from "./analysis-stft";
import { isAudioClip } from "./use-workspace-track";

const STOPS: Array<[number, [number, number, number]]> = [
  [-100, [10, 10, 18]],
  [-80, [32, 25, 58]],
  [-65, [68, 47, 116]],
  [-50, [128, 76, 200]],
  [-35, [171, 141, 252]],
  [-20, [199, 183, 252]],
  [0, [221, 212, 254]],
];

function colorForDb(db: number, heightFactor: number, fog: number): string {
  let r = 255, g = 255, b = 255;
  if (db <= STOPS[0][0]) {
    [r, g, b] = STOPS[0][1];
  } else {
    for (let i = 1; i < STOPS.length; i++) {
      const [db1, c1] = STOPS[i];
      if (db <= db1) {
        const [db0, c0] = STOPS[i - 1];
        const t = (db - db0) / (db1 - db0);
        r = c0[0] + (c1[0] - c0[0]) * t;
        g = c0[1] + (c1[1] - c0[1]) * t;
        b = c0[2] + (c1[2] - c0[2]) * t;
        break;
      }
    }
  }
  const bright = 0.35 + 0.75 * Math.pow(Math.max(0, Math.min(1, heightFactor)), 0.85);
  const f = bright * (1 - fog * 0.55);
  return `rgb(${Math.round(r * f)},${Math.round(g * f)},${Math.round(b * f)})`;
}

export function Analyzer3DModule({ clipId }: { clipId: string | null }) {
  const rawClip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector(selectAllClips);
  const clip =
    (clipId ? allClips.find((c) => c.id === clipId) : null) ??
    rawClip ??
    (selection.length > 0 ? allClips.find((c) => c.id === selection[0]) ?? null : null);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const matrixRef = useRef<StftMatrix | null>(null);
  const [decodeState, setDecodeState] = useState<"idle" | "loading" | "ready" | "error">("idle");
  const camRef = useRef({ yaw: -0.65, pitch: 0.92, zoom: 1 });
  const dragRef = useRef<{ x: number; y: number; yaw: number; pitch: number } | null>(null);

  const decodeKey = clip
    ? `${clip.id}:${clip.trim?.from ?? 0}:${clip.trim?.to ?? 0}:${clip.details?.nativePath ?? clip.details?.src ?? ""}`
    : null;

  useEffect(() => {
    let cancelled = false;
    if (!clip || !isAudioClip(clip)) {
      matrixRef.current = null;
      setDecodeState("idle");
      return;
    }
    setDecodeState("loading");
    decodeClipWindow(clip).then((decoded) => {
      if (cancelled) return;
      if (!decoded) {
        matrixRef.current = null;
        setDecodeState("error");
        return;
      }
      matrixRef.current = computeLogStft(decoded.mono, decoded.sampleRate, 48, 120);
      setDecodeState("ready");
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [decodeKey]);

  const renderRef = useRef<() => void>(() => {});

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrap = wrapRef.current;
    if (!canvas || !wrap) return;

    const render = () => {
      const { w, h } = fitCanvasToWrapper(canvas, wrap);
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      const { yaw, pitch, zoom } = camRef.current;
      // Background
      const grad = ctx.createLinearGradient(0, 0, 0, h);
      grad.addColorStop(0, "#0B0C16");
      grad.addColorStop(1, "#090A13");
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, w, h);

      const m = matrixRef.current;
      const cx = w / 2;
      const cy = h * 0.62;
      const scale = Math.min(w, h) * 0.42 * zoom;
      const cosY = Math.cos(yaw), sinY = Math.sin(yaw);
      const cosP = Math.cos(pitch), sinP = Math.sin(pitch);

      const project = (x: number, y: number, z: number) => {
        const x1 = x * cosY - z * sinY;
        const z1 = x * sinY + z * cosY;
        const y1 = y * cosP - z1 * sinP;
        const z2 = y * sinP + z1 * cosP;
        return { sx: cx + x1 * scale, sy: cy - y1 * scale, depth: z2 };
      };

      // Floor grid (the stage the surface sits on)
      ctx.strokeStyle = "rgba(167,139,250,0.10)";
      ctx.lineWidth = 1;
      const span = 2.15;
      for (const t of [-1, -0.5, 0, 0.5, 1]) {
        const a = project(t * span * 0.55, 0, -span * 0.55);
        const b = project(t * span * 0.55, 0, span * 0.55);
        ctx.beginPath(); ctx.moveTo(a.sx, a.sy); ctx.lineTo(b.sx, b.sy); ctx.stroke();
        const c0 = project(-span * 0.55, 0, t * span * 0.55);
        const d0 = project(span * 0.55, 0, t * span * 0.55);
        ctx.beginPath(); ctx.moveTo(c0.sx, c0.sy); ctx.lineTo(d0.sx, d0.sy); ctx.stroke();
      }

      if (!m) {
        ctx.fillStyle = "rgba(255,255,255,0.35)";
        ctx.font = "10px ui-monospace, monospace";
        ctx.textAlign = "center";
        ctx.fillText(
          decodeState === "loading" ? "Computing STFT…" : decodeState === "error" ? "No PCM data (off-shell?)" : "Select an audio clip",
          w / 2,
          h / 2,
        );
        return;
      }

      const rows = m.rows, cols = m.cols;
      const SPAN_X = 2.15, SPAN_Z = 2.15, Y_SCALE = 1.35;
      // Peak-referenced heights: this buffer's spectral maximum sits at the
      // top of the surface; 72 dB below it is the floor. No fabricated
      // ranges, no clipped whites.
      let peak = -Infinity;
      for (let i = 0; i < m.data.length; i++) {
        if (m.data[i] > peak) peak = m.data[i];
      }
      const floor = peak === -Infinity ? -100 : peak - 72;
      const norm = (db: number) => Math.max(0, Math.min(1, (db - floor) / 72));

      // Vertex projections
      const sx = new Float32Array(rows * cols);
      const sy = new Float32Array(rows * cols);
      const dep = new Float32Array(rows * cols);
      const yn = new Float32Array(rows * cols);
      for (let r = 0; r < rows; r++) {
        const x = ((r / (rows - 1)) - 0.5) * SPAN_X;
        for (let c = 0; c < cols; c++) {
          const z = ((c / (cols - 1)) - 0.5) * SPAN_Z;
          const hgt = norm(m.data[r * cols + c]);
          const p = project(x, hgt * Y_SCALE, z);
          const i = r * cols + c;
          sx[i] = p.sx; sy[i] = p.sy; dep[i] = p.depth; yn[i] = hgt;
        }
      }

      // Cells sorted far → near
      const cells: Array<{ i00: number; i10: number; i11: number; i01: number; d: number; avgDb: number; avgY: number }> = [];
      for (let r = 0; r < rows - 1; r++) {
        for (let c = 0; c < cols - 1; c++) {
          const i00 = r * cols + c, i10 = r * cols + c + 1, i11 = (r + 1) * cols + c + 1, i01 = (r + 1) * cols + c;
          const d = (dep[i00] + dep[i10] + dep[i11] + dep[i01]) / 4;
          const avgY = (yn[i00] + yn[i10] + yn[i11] + yn[i01]) / 4;
          // Color tracks height (mapped through the same normalization) so
          // quiet and loud buffers both show proportional structure.
          const avgDb = -100 + avgY * 100;
          cells.push({ i00, i10, i11, i01, d, avgDb, avgY });
        }
      }
      cells.sort((a, b) => b.d - a.d);
      let dMin = Infinity, dMax = -Infinity;
      for (let i = 0; i < dep.length; i++) {
        if (dep[i] < dMin) dMin = dep[i];
        if (dep[i] > dMax) dMax = dep[i];
      }
      const dSpan = Math.max(1e-6, dMax - dMin);
      for (const cell of cells) {
        const fog = (cell.d - dMin) / dSpan;
        const fill = colorForDb(cell.avgDb, cell.avgY, fog);
        ctx.fillStyle = fill;
        ctx.beginPath();
        ctx.moveTo(sx[cell.i00], sy[cell.i00]);
        ctx.lineTo(sx[cell.i10], sy[cell.i10]);
        ctx.lineTo(sx[cell.i11], sy[cell.i11]);
        ctx.lineTo(sx[cell.i01], sy[cell.i01]);
        ctx.closePath();
        ctx.fill();
        // Stroke the same path in the fill color — kills the hairline seams
        // between quads on high-DPR displays without changing the shading.
        ctx.strokeStyle = fill;
        ctx.lineWidth = 0.75;
        ctx.stroke();
        ctx.lineWidth = 1;
      }
      // Wireframe crest lines (sparse, for legibility)
      ctx.strokeStyle = "rgba(255,255,255,0.10)";
      ctx.lineWidth = 0.5;
      for (let r = 0; r < rows; r += 4) {
        ctx.beginPath();
        for (let c = 0; c < cols; c++) {
          const i = r * cols + c;
          if (c === 0) ctx.moveTo(sx[i], sy[i]);
          else ctx.lineTo(sx[i], sy[i]);
        }
        ctx.stroke();
      }

      // Axis labels
      ctx.fillStyle = "rgba(255,255,255,0.45)";
      ctx.font = "8px ui-monospace, monospace";
      const pLo = project(-SPAN_X / 2, 0, SPAN_Z / 2 + 0.22);
      const pHi = project(SPAN_X / 2, 0, SPAN_Z / 2 + 0.22);
      ctx.textAlign = "left";
      ctx.fillText("20 Hz", pLo.sx - 4, pLo.sy + 10);
      ctx.textAlign = "right";
      ctx.fillText("16 kHz", pHi.sx + 4, pHi.sy + 10);
      const pT = project(SPAN_X / 2 + 0.22, 0, -SPAN_Z / 2);
      ctx.textAlign = "left";
      ctx.fillText("time →", pT.sx + 2, pT.sy);
      ctx.fillText("dB ↑", 4, 10);
    };

    renderRef.current = render;
    render();
    const ro = new ResizeObserver(render);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [decodeState]);

  // Interaction: drag = rotate, wheel = zoom. The wheel is registered
  // non-passive so the page doesn't scroll while zooming the analyzer.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const cam = camRef.current;
      cam.zoom = Math.max(0.6, Math.min(1.9, cam.zoom * (e.deltaY > 0 ? 0.92 : 1.09)));
      renderRef.current?.();
    };
    canvas.addEventListener("wheel", onWheel, { passive: false });
    return () => canvas.removeEventListener("wheel", onWheel);
  }, []);

  const onPointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    dragRef.current = { x: e.clientX, y: e.clientY, yaw: camRef.current.yaw, pitch: camRef.current.pitch };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const drag = dragRef.current;
    if (!drag) return;
    const cam = camRef.current;
    cam.yaw = drag.yaw + (e.clientX - drag.x) * 0.0085;
    cam.pitch = Math.max(0.35, Math.min(1.35, drag.pitch + (e.clientY - drag.y) * 0.006));
    renderRef.current?.();
  };
  const onPointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    dragRef.current = null;
    e.currentTarget.releasePointerCapture(e.pointerId);
  };

  return (
    <div className="h-full min-h-0 flex flex-col bg-[#090A13] select-none">
      <div ref={wrapRef} className="flex-1 min-h-0 relative">
        <canvas
          ref={canvasRef}
          className="block w-full h-full cursor-grab active:cursor-grabbing touch-none"
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerCancel={onPointerUp}
        />
      </div>
      <div className="flex-none h-5 flex items-center justify-between gap-2 px-2 border-t border-[#20222D] text-[8px] text-[#858A99]">
        <span className="truncate" title={clip?.name}>
          {clip?.name ?? "no clip"} · offline STFT surface
        </span>
        <span className="flex-none font-mono hidden xs:inline">drag = rotate · wheel = zoom</span>
      </div>
    </div>
  );
}
