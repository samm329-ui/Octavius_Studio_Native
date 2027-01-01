/**
 * clip-spectrogram.tsx — offline spectrogram view for timeline audio clips.
 *
 * Renders an STFT texture of the clip's VISIBLE window (post-trim, downmixed)
 * into a canvas. Frequency axis is logarithmic, 20 Hz → Nyquist (capped at
 * 16 kHz). Pointer drags on the canvas produce a time-frequency selection:
 * time bounds become the clip-local range selection, frequency bounds are
 * stored in the audio editor store as `spectralSelection` for compatible
 * spectral processors (noise reduction, FFT filter).
 *
 * Decodes once per (clipId, src/nativePath, trim) via audio-data-loader.
 */

import React, { useEffect, useRef } from "react";
import { useEngineSelector } from "../../engine/engine-provider";
import { fftRadix2, hannWindow, magnitudeDb } from "../spectrogram-fft";
import { loadClipAudioData } from "../audio-data-loader";
import { isNativeShell } from "../../bridge/native-event-bridge";
import { invokeNative } from "../../bridge/native-invoke";
import { audioEditorStore } from "../../panels/audio-workspace/audio-editor-store";
import { engineStore } from "../../engine/engine-core";
import { setSelection } from "../../engine/commands";

const FMIN = 20;
const FMAX = 16000;

/** Deep-navy → violet → hot-white ramp, log-interpolated stops. */
const STOPS: Array<[number, [number, number, number]]> = [
  [-95, [8, 9, 14]],
  [-75, [30, 24, 54]],
  [-60, [64, 44, 110]],
  [-45, [124, 74, 196]],
  [-30, [139, 120, 214]],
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

const LEVEL_COLORS = Array.from({ length: 256 }, (_, level) =>
  dbToColor(level * (95 / 255) - 95),
);

const freqAtY = (y: number, height: number): number => {
  const t = 1 - Math.max(0, Math.min(1, y / height));
  return FMIN * Math.pow(FMAX / FMIN, t);
};
const yAtFreq = (f: number, height: number): number => {
  const t = Math.log(f / FMIN) / Math.log(FMAX / FMIN);
  return (1 - t) * height;
};

interface ClipSpectrogramProps {
  clipId: string;
  width: number;
  height: number;
}

export default function ClipSpectrogram({ clipId, width, height }: ClipSpectrogramProps) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const clip = useEngineSelector((s: any) => s.clips[clipId]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !clip) return;
    const src = String(clip.details?.src ?? "");
    const nativePath = String(clip.details?.nativePath ?? "");
    let cancelled = false;

    if (nativePath && isNativeShell()) {
      const showUnavailable = () => {
        const ctx = canvas.getContext("2d");
        if (!ctx) return;
        ctx.fillStyle = "#08090C";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
      };
      showUnavailable();
      // Resize gestures can fire rapidly. Analyze the latest dimensions once
      // the gesture settles, and discard responses for obsolete ranges.
      const timer = window.setTimeout(() => {
        const cols = Math.max(1, Math.min(768, Math.floor(width)));
        const rows = Math.max(1, Math.min(256, Math.floor(height)));
        const stream = clip.details?.audioStreamOrdinal;
        const pending = invokeNative<ArrayBuffer>("octavius_timeline_spectrogram", {
          nativePath, startMs: clip.trim?.from ?? 0,
          endMs: clip.trim?.to ?? Math.max(0, clip.display.to - clip.display.from), cols, rows,
          audioStream: typeof stream === "number" && Number.isSafeInteger(stream) && stream >= 0 ? stream : null,
        });
        void pending?.then((buffer) => {
          const levels = new Uint8Array(buffer);
          if (cancelled || levels.length !== cols * rows) return;
          const tile = document.createElement("canvas");
          tile.width = cols;
          tile.height = rows;
          const tileCtx = tile.getContext("2d");
          const ctx = canvas.getContext("2d");
          if (!tileCtx || !ctx) return;
          const image = tileCtx.createImageData(cols, rows);
          for (let x = 0; x < cols; x++) {
            for (let y = 0; y < rows; y++) {
              const [r, g, b] = LEVEL_COLORS[levels[x * rows + y]];
              const i = (y * cols + x) * 4;
              image.data[i] = r;
              image.data[i + 1] = g;
              image.data[i + 2] = b;
              image.data[i + 3] = 255;
            }
          }
          tileCtx.putImageData(image, 0, 0);
          const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
          canvas.width = Math.max(1, Math.floor(width * dpr));
          canvas.height = Math.max(1, Math.floor(height * dpr));
          ctx.drawImage(tile, 0, 0, canvas.width, canvas.height);
        }).catch((error: unknown) => {
          if (!cancelled) {
            showUnavailable();
            const ctx = canvas.getContext("2d");
            if (ctx) {
              ctx.fillStyle = "rgba(255,255,255,0.35)";
              ctx.font = "10px ui-monospace, monospace";
              ctx.textAlign = "center";
              ctx.fillText("Spectrogram unavailable", canvas.width / 2, canvas.height / 2);
            }
            console.warn("Native timeline spectrogram unavailable", error);
          }
        });
      }, 200);
      return () => {
        cancelled = true;
        window.clearTimeout(timer);
      };
    }

    loadClipAudioData(src).then((data: any) => {
      if (cancelled) return;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
      const w = Math.max(1, Math.floor(width));
      const h = Math.max(1, Math.floor(height));
      canvas.width = Math.floor(w * dpr);
      canvas.height = Math.floor(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.fillStyle = "#08090C";
      ctx.fillRect(0, 0, w, h);
      if (!data || data.channelWaveforms.length === 0) {
        ctx.fillStyle = "rgba(255,255,255,0.35)";
        ctx.font = "10px ui-monospace, monospace";
        ctx.textAlign = "center";
        ctx.fillText("No PCM data", w / 2, h / 2);
        return;
      }

      const sr = data.sampleRate;
      const trimFrom = Math.max(0, Math.floor(((clip.trim?.from ?? 0) / 1000) * sr));
      const trimToRaw = Math.floor(((clip.trim?.to ?? data.duration * 1000) / 1000) * sr);
      const total = Math.min(data.channelWaveforms[0].length, Math.max(0, trimToRaw - trimFrom));
      if (total <= 0) return;

      // Downmix visible window to mono
      const mono = new Float32Array(total);
      const channels = data.channelWaveforms;
      for (let c = 0; c < channels.length; c++) {
        const ch = channels[c] as Float32Array;
        for (let i = 0; i < total; i++) mono[i] += ch[trimFrom + i] / channels.length;
      }

      const hop = Math.max(1, Math.floor(total / w));
      let fftSize = 1024;
      while (fftSize < Math.min(8192, hop * 2)) fftSize <<= 1;
      const win = hannWindow(fftSize);
      const real = new Float32Array(fftSize);
      const imag = new Float32Array(fftSize);
      const bins = fftSize >> 1;
      const nyquist = sr / 2;
      const fMaxEff = Math.min(FMAX, nyquist);

      for (let col = 0; col < w; col++) {
        const start = col * hop;
        if (start >= total) break;
        real.fill(0);
        imag.fill(0);
        const n = Math.min(fftSize, total - start);
        for (let i = 0; i < n; i++) real[i] = mono[start + i] * win[i];
        fftRadix2(real, imag);
        for (let y = 0; y < h; y++) {
          const f = freqAtY(y, h);
          if (f > fMaxEff) {
            ctx.fillStyle = "#08090C";
            ctx.fillRect(col, y, 1, 1);
            continue;
          }
          const bin = Math.min(bins - 1, Math.floor((f * fftSize) / sr));
          const db = magnitudeDb(real[bin], imag[bin], -95);
          const [r, g, b] = dbToColor(db);
          ctx.fillStyle = `rgb(${r},${g},${b})`;
          ctx.fillRect(col, y, 1, 1);
        }
      }
    });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [clipId, clip?.trim?.from, clip?.trim?.to, clip?.display?.from, clip?.display?.to,
    clip?.details?.nativePath, clip?.details?.src, clip?.details?.audioStreamOrdinal, width, height]);

  const dragRef = useRef<{ x0: number; y0: number } | null>(null);
  const dragToSelection = (e: React.PointerEvent | React.MouseEvent) => {
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const y = Math.max(0, Math.min(rect.height, e.clientY - rect.top));
    return { x, y, rect };
  };

  const applySpectralDrag = (x0: number, y0: number, x1: number, y1: number, rect: DOMRect) => {
    const state = audioEditorStore.getState();
    const visible = clip ? Math.max(1, clip.display.to - clip.display.from) : 1;
    const t0 = (Math.min(x0, x1) / rect.width) * visible;
    const t1 = (Math.max(x0, x1) / rect.width) * visible;
    const fHi = freqAtY(Math.min(y0, y1), rect.height);
    const fLo = freqAtY(Math.max(y0, y1), rect.height);
    audioEditorStore.setRangeSelection(
      clip ? { clipId, startMs: t0, endMs: Math.max(t0 + 1, t1) } : null,
    );
    if (state.tool !== "envelope") {
      audioEditorStore.setSpectralSelection({
        lowHz: Math.max(FMIN, Math.floor(fLo)),
        highHz: Math.min(FMAX, Math.ceil(fHi)),
      });
    }
  };

  const handlePointerDown = (e: React.PointerEvent) => {
    e.preventDefault();
    e.stopPropagation();
    engineStore.dispatch(setSelection([clipId]));
    const { x, y, rect } = dragToSelection(e);
    dragRef.current = { x0: x, y0: y };
    (e.target as HTMLElement).setPointerCapture?.(e.pointerId);
    applySpectralDrag(x, y, x, y, rect);
  };

  return (
    <canvas
      ref={canvasRef}
      className="absolute inset-0 w-full h-full cursor-crosshair touch-none"
      style={{ width, height }}
      onPointerDown={handlePointerDown}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onPointerMove={(e) => {
        const start = dragRef.current;
        if (!start) return;
        const { x, y, rect } = dragToSelection(e);
        applySpectralDrag(start.x0, start.y0, x, y, rect);
      }}
      onPointerUp={() => {
        dragRef.current = null;
      }}
      onPointerCancel={() => {
        dragRef.current = null;
      }}
    />
  );
}
