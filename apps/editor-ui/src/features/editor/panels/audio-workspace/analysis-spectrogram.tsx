"use client";

/**
 * analysis-spectrogram.tsx — Spectrogram module (bottom analysis grid).
 *
 * Offline STFT of the selected clip's visible trim window: time ×
 * log-frequency (20 Hz – 16 kHz), magnitude in dB rendered as a heat ramp.
 * Real PCM data, deterministic for a given buffer — an instrument, not an
 * animation.
 */

import React, { useEffect, useRef, useState } from "react";
import { useEngineSelector } from "../../engine/engine-provider";
import { selectActiveClip, selectSelection, selectAllClips } from "../../engine/selectors";
import { decodeClipWindow, computeLogStft, fitCanvasToWrapper, stftColsForWidth, type StftMatrix } from "./analysis-stft";
import { isAudioClip } from "./use-workspace-track";

const STOPS: Array<[number, [number, number, number]]> = [
  [-95, [8, 9, 14]],
  [-75, [30, 24, 54]],
  [-60, [64, 44, 110]],
  [-45, [124, 74, 196]],
  [-30, [167, 139, 250]],
  [-18, [221, 214, 254]],
  [0, [255, 255, 255]],
];

function dbToColor(db: number): [number, number, number] {
  if (db <= STOPS[0][0]) return STOPS[0][1];
  for (let i = 1; i < STOPS.length; i++) {
    const [db1, c1] = STOPS[i];
    if (db <= db1) {
      const [db0, c0] = STOPS[i - 1];
      const t = (db - db0) / (db1 - db0);
      return [
        Math.round(c0[0] + (c1[0] - c0[0]) * t),
        Math.round(c0[1] + (c1[1] - c0[1]) * t),
        Math.round(c0[2] + (c1[2] - c0[2]) * t),
      ];
    }
  }
  return STOPS[STOPS.length - 1][1];
}

export function SpectrogramModule({ clipId }: { clipId: string | null }) {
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
      // One column per ~0.5 CSS px — the time axis scales with the viewport.
      const cols = stftColsForWidth(wrapRef.current?.clientWidth ?? 320);
      matrixRef.current = computeLogStft(decoded.mono, decoded.sampleRate, 64, cols);
      setDecodeState("ready");
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [decodeKey]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrap = wrapRef.current;
    if (!canvas || !wrap) return;
    const render = () => {
      const { w, h } = fitCanvasToWrapper(canvas, wrap);
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.fillStyle = "#08090C";
      ctx.fillRect(0, 0, w, h);
      const m = matrixRef.current;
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
      // Peak-referenced display: find this buffer's spectral maximum, map
      // [max − 66 dB, max] onto the ramp. Keeps the background dark and the
      // hot content hot — no artificial brightening.
      let peakDb = -Infinity;
      for (let i = 0; i < m.data.length; i++) {
        if (m.data[i] > peakDb) peakDb = m.data[i];
      }
      const floor = peakDb - 66;

      // Paint at native resolution into an offscreen bitmap, then upscale
      // with smoothing — blocky nearest-neighbor cells disappear and the
      // log axis stays honest (one column per analysis frame).
      const off = document.createElement("canvas");
      off.width = m.cols;
      off.height = m.rows;
      const offCtx = off.getContext("2d");
      if (!offCtx) return;
      const img = offCtx.createImageData(m.cols, m.rows);
      const px = img.data;
      for (let row = 0; row < m.rows; row++) {
        for (let col = 0; col < m.cols; col++) {
          const db = m.data[row * m.cols + col];
          const norm = peakDb === -Infinity ? 0 : (db - floor) / (peakDb - floor);
          const mapped = -95 + Math.max(0, Math.min(1, norm)) * 95;
          const [r, g, b] = dbToColor(mapped);
          // Row 0 = lowest frequency → bottom of the bitmap.
          const y = m.rows - 1 - row;
          const o = (y * m.cols + col) * 4;
          px[o] = r;
          px[o + 1] = g;
          px[o + 2] = b;
          px[o + 3] = 255;
        }
      }
      offCtx.putImageData(img, 0, 0);
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(off, 0, 0, w, h);
      // Axis labels
      ctx.fillStyle = "rgba(255,255,255,0.38)";
      ctx.font = "8px ui-monospace, monospace";
      ctx.textAlign = "left";
      ctx.fillText("16k", 3, 9);
      ctx.fillText("2k", 3, Math.round(h * 0.58));
      ctx.fillText("200", 3, h - 3);
    };
    render();
    const ro = new ResizeObserver(render);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [decodeState]);

  return (
    <div className="h-full min-h-0 flex flex-col bg-[#090A13] select-none">
      <div ref={wrapRef} className="flex-1 min-h-0 relative">
        <canvas ref={canvasRef} className="block w-full h-full" />
      </div>
      <div className="flex-none h-5 flex items-center justify-between gap-2 px-2 border-t border-[#20222D] text-[8px] text-[#858A99]">
        <span className="truncate" title={clip?.name}>{clip?.name ?? "no clip"}</span>
        <span className="flex-none font-mono">20 Hz – 16 kHz · log</span>
      </div>
    </div>
  );
}
