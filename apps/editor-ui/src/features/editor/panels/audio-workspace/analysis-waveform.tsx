"use client";

/**
 * analysis-waveform.tsx — Waveform module (bottom analysis grid).
 *
 * The selected clip's visible trim window, decoded from the real source,
 * min/max-bucketed per column into two lanes (L / R). Playhead cursor is
 * the live transport position clamped to the window; click anywhere seeks
 * the native transport (display-ms mapping, same as the ruler).
 * Canvas-rendered, DPR-aware, redraws on data/size/playhead — no React
 * re-render per animation frame.
 */

import React, { useEffect, useRef, useState } from "react";
import { useEngineDispatch, useEnginePlayhead, useEngineSelector } from "../../engine";
import { selectActiveClip, selectSelection, selectAllClips } from "../../engine/selectors";
import { setPlayhead } from "../../engine/commands";
import { decodeClipWindow, bucketMinMax, fitCanvasToWrapper, type DecodedWindow } from "./analysis-stft";
import { isAudioClip } from "./use-workspace-track";

export function WaveformModule({ clipId }: { clipId: string | null }) {
  const dispatch = useEngineDispatch();
  const playhead = useEnginePlayhead();
  const rawClip = useEngineSelector(selectActiveClip);
  const selection = useEngineSelector(selectSelection);
  const allClips = useEngineSelector(selectAllClips);

  const clip =
    (clipId ? allClips.find((c) => c.id === clipId) : null) ??
    rawClip ??
    (selection.length > 0 ? allClips.find((c) => c.id === selection[0]) ?? null : null);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const dataRef = useRef<DecodedWindow | null>(null);
  const [decodeState, setDecodeState] = useState<"idle" | "loading" | "ready" | "error">("idle");

  // Decode on clip identity change only.
  const decodeKey = clip ? `${clip.id}:${clip.trim?.from ?? 0}:${clip.trim?.to ?? 0}:${clip.details?.nativePath ?? clip.details?.src ?? ""}` : null;
  useEffect(() => {
    let cancelled = false;
    if (!clip || !isAudioClip(clip)) {
      dataRef.current = null;
      setDecodeState("idle");
      return;
    }
    setDecodeState("loading");
    decodeClipWindow(clip).then((decoded) => {
      if (cancelled) return;
      dataRef.current = decoded;
      setDecodeState(decoded ? "ready" : "error");
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [decodeKey]);

  // Draw: on data/size change AND on playhead (cheap — buckets are precomputed per size).
  useEffect(() => {
    const canvas = canvasRef.current;
    const wrap = wrapRef.current;
    if (!canvas || !wrap) return;
    const render = () => {
      const { w, h } = fitCanvasToWrapper(canvas, wrap);
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.fillStyle = "#090A13";
      ctx.fillRect(0, 0, w, h);
      const decoded = dataRef.current;
      const clipNow = clip;
      // Window-peak normalization: a −30 dBFS clip fills the lane just like
      // a hot one (transients stay intact). Labeled in the footer.
      let windowPeak = 0;
      if (decoded) {
        for (const ch of decoded.channels) {
          if (!ch) continue;
          for (let i = 0; i < ch.length; i++) {
            const a = Math.abs(ch[i]);
            if (a > windowPeak) windowPeak = a;
          }
        }
      }
      const gain = windowPeak > 0.001 ? 1 / windowPeak : 1;
      if (!decoded || !clipNow) {
        ctx.fillStyle = "rgba(255,255,255,0.35)";
        ctx.font = "10px ui-monospace, monospace";
        ctx.textAlign = "center";
        ctx.fillText(
          decodeState === "loading" ? "Decoding…" : decodeState === "error" ? "Decode failed (off-shell?)" : "Select an audio clip",
          w / 2,
          h / 2,
        );
        return;
      }
      const laneH = h / 2;
      const drawLane = (ch: Float32Array | undefined, top: number, color: string, edge: string, label: string) => {
        const cy = top + laneH / 2;
        ctx.strokeStyle = "rgba(255,255,255,0.08)";
        ctx.beginPath();
        ctx.moveTo(0, cy);
        ctx.lineTo(w, cy);
        ctx.stroke();
        if (!ch) return;
        const buckets = Math.max(1, Math.floor(w * 2)); // 2 buckets per CSS px
        const { min, max } = bucketMinMax(ch, buckets);
        const pxPerBucket = w / buckets;
        const half = laneH / 2 - 1;
        // Filled silhouette: max across, min back — a real waveform shape,
        // not sparse dots. Fill + two edge strokes.
        ctx.beginPath();
        ctx.moveTo(0, cy + Math.max(-1, Math.min(1, max[0] * gain)) * half);
        for (let x = 1; x < buckets; x++) ctx.lineTo(x * pxPerBucket, cy + Math.max(-1, Math.min(1, max[x] * gain)) * half);
        for (let x = buckets - 1; x >= 0; x--) ctx.lineTo(x * pxPerBucket, cy + Math.max(-1, Math.min(1, min[x] * gain)) * half);
        ctx.closePath();
        ctx.fillStyle = color;
        ctx.fill();
        ctx.strokeStyle = edge;
        ctx.lineWidth = 1;
        for (const series of [max, min] as const) {
          ctx.beginPath();
          for (let x = 0; x < buckets; x++) {
            const y = cy + Math.max(-1, Math.min(1, series[x] * gain)) * half;
            if (x === 0) ctx.moveTo(x * pxPerBucket, y);
            else ctx.lineTo(x * pxPerBucket, y);
          }
          ctx.stroke();
        }
        ctx.fillStyle = "rgba(255,255,255,0.28)";
        ctx.font = "8px ui-monospace, monospace";
        ctx.textAlign = "left";
        ctx.fillText(label, 4, top + 9);
      };
      drawLane(decoded.channels[0], 0, "rgba(189,91,255,0.45)", "#D19DFF", "L");
      drawLane(decoded.channels[1] ?? decoded.channels[0], laneH, "rgba(139,61,255,0.40)", "#A87DFF", decoded.channels[1] ? "R" : "M");

      // Playhead cursor (clamped into the window)
      const from = clipNow.display.from;
      const visible = Math.max(1, clipNow.display.to - clipNow.display.from);
      const frac = (playhead - from) / visible;
      if (frac >= 0 && frac <= 1) {
        const x = frac * w;
        ctx.strokeStyle = "#FF414E";
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, h);
        ctx.stroke();
        ctx.lineWidth = 1;
      }
    };
    render();
    const ro = new ResizeObserver(render);
    ro.observe(wrap);
    return () => ro.disconnect();
  }, [decodeState, playhead, clip]);

  const onClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    if (!clip) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const frac = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const target = clip.display.from + frac * (clip.display.to - clip.display.from);
    dispatch(setPlayhead(target));
  };

  const decodedNote = dataRef.current
    ? `${dataRef.current.channels.length > 1 ? "stereo" : "mono"} · ${(dataRef.current.sampleRate / 1000).toFixed(1)} kHz · ${dataRef.current.windowSecs.toFixed(1)}s window`
    : "clip window";

  return (
    <div className="h-full min-h-0 flex flex-col bg-[#090A13] select-none">
      <div ref={wrapRef} className="flex-1 min-h-0 relative">
        <canvas ref={canvasRef} className="block w-full h-full cursor-crosshair" onClick={onClick} />
      </div>
      <div className="flex-none h-5 flex items-center justify-between gap-2 px-2 border-t border-[#20222D] text-[8px] text-[#858A99]">
        <span className="truncate" title={clip?.name}>
          {clip?.name ?? "no clip"} · {decodedNote}{decodedNote !== "clip window" ? " · normalized to window peak" : ""}
        </span>
        <span className="flex-none font-mono">click = seek</span>
      </div>
    </div>
  );
}
