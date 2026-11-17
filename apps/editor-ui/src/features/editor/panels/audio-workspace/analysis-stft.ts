/**
 * analysis-stft.ts — shared decode + STFT for the analysis modules.
 *
 * Waveform modules decode the selected clip's VISIBLE trim window with the
 * timeline's own decode path; the spectrogram and 3D analyzer render an
 * offline log-frequency STFT of that window. Everything here is derived
 * from PCM data — nothing is synthesized for show.
 */

import { loadClipAudioData } from "../../timeline/audio-data-loader";
import { fftRadix2, hannWindow, magnitudeDb } from "../../timeline/spectrogram-fft";
import type { Clip } from "../../engine/engine-core";

export interface DecodedWindow {
  /** Per-channel trimmed PCM (post-trim, original channel count). */
  channels: Float32Array[];
  /** Mono downmix of the window (for FFT work). */
  mono: Float32Array;
  sampleRate: number;
  windowSecs: number;
}

export async function decodeClipWindow(clip: Clip | null): Promise<DecodedWindow | null> {
  if (!clip) return null;
  const src = String(clip.details?.src ?? "");
  const nativePath = String(clip.details?.nativePath ?? "");
  if (!src && !nativePath) return null;
  const data = (await loadClipAudioData(src, nativePath)) as {
    channelWaveforms: Float32Array[];
    duration: number; // seconds
    sampleRate: number;
  } | null;
  if (!data || !data.channelWaveforms?.length) return null;
  const sr = data.sampleRate;
  const trimFrom = Math.max(0, Math.floor(((clip.trim?.from ?? 0) / 1000) * sr));
  const trimToRaw = Math.floor(((clip.trim?.to ?? data.duration * 1000) / 1000) * sr);
  const total = Math.min(data.channelWaveforms[0].length, Math.max(0, trimToRaw - trimFrom));
  if (total <= 0) return null;
  const channels: Float32Array[] = [];
  for (const ch of data.channelWaveforms) {
    channels.push(ch.slice(trimFrom, trimFrom + total));
  }
  const mono = new Float32Array(total);
  for (let c = 0; c < channels.length; c++) {
    const ch = channels[c];
    for (let i = 0; i < total; i++) mono[i] += ch[i] / channels.length;
  }
  return { channels, mono, sampleRate: sr, windowSecs: total / sr };
}

export interface StftMatrix {
  /** log-frequency bins, rows: fmin..fmax */
  rows: number;
  /** time columns across the window */
  cols: number;
  /** dB values, row-major (row * cols + col), range roughly −100…0 */
  data: Float32Array;
  fmin: number;
  fmax: number;
  floorDb: number;
}

const FMIN = 20;
const FMAX_CAP = 16000;

/** Time columns that keep the spectrogram sharp at a given CSS width
 *  (≈2 columns per px, clamped). One FFT per column — still one-shot. */
export function stftColsForWidth(widthPx: number): number {
  return Math.max(96, Math.min(512, Math.floor(widthPx * 2)));
}

/** Offline log-frequency STFT. Deterministic for a given (buffer, size).
 *  `cols` should scale with the viewport width — each column costs one FFT,
 *  and a 1024-column matrix is still one-shot cheap while doubling the
 *  time resolution of the spectrogram. */
export function computeLogStft(
  mono: Float32Array,
  sampleRate: number,
  rows = 48,
  cols = 160,
): StftMatrix {
  const total = mono.length;
  const fftSize = 2048;
  const win = hannWindow(fftSize);
  const real = new Float32Array(fftSize);
  const imag = new Float32Array(fftSize);
  const bins = fftSize >> 1;
  const nyquist = sampleRate / 2;
  const fmax = Math.min(FMAX_CAP, nyquist);
  const binHz = nyquist / bins;
  const data = new Float32Array(rows * cols);
  const hop = Math.max(1, Math.floor((total - fftSize) / Math.max(1, cols - 1)));

  for (let col = 0; col < cols; col++) {
    const start = Math.min(Math.max(0, total - fftSize), Math.floor(col * hop));
    if (start >= total) break;
    real.fill(0);
    imag.fill(0);
    const n = Math.min(fftSize, total - start);
    for (let i = 0; i < n; i++) real[i] = mono[start + i] * win[i];
    fftRadix2(real, imag);
    // Pre-compute dB per FFT bin once.
    const binDb = new Float32Array(bins);
    for (let b = 0; b < bins; b++) binDb[b] = magnitudeDb(real[b], imag[b], -100);
    for (let row = 0; row < rows; row++) {
      const t0 = row / rows;
      const t1 = (row + 1) / rows;
      const f0 = FMIN * Math.pow(fmax / FMIN, t0);
      const f1 = FMIN * Math.pow(fmax / FMIN, t1);
      const b0 = Math.max(1, Math.floor(f0 / binHz));
      const b1 = Math.min(bins - 1, Math.max(b0, Math.floor(f1 / binHz)));
      let acc = 0;
      for (let b = b0; b <= b1; b++) acc += binDb[b];
      data[row * cols + col] = acc / (b1 - b0 + 1);
    }
  }
  return { rows, cols, data, fmin: FMIN, fmax, floorDb: -100 };
}

/** Waveform peaks (min/max) per column for canvas drawing. */
export function bucketMinMax(ch: Float32Array, buckets: number): { min: Float32Array; max: Float32Array } {
  const min = new Float32Array(buckets);
  const max = new Float32Array(buckets);
  const step = ch.length / buckets;
  for (let b = 0; b < buckets; b++) {
    const from = Math.floor(b * step);
    const to = Math.min(ch.length, Math.floor((b + 1) * step));
    let mn = Infinity, mx = -Infinity;
    for (let i = from; i < to; i++) {
      const v = ch[i];
      if (v < mn) mn = v;
      if (v > mx) mx = v;
    }
    min[b] = Number.isFinite(mn) ? mn : 0;
    max[b] = Number.isFinite(mx) ? mx : 0;
  }
  return { min, max };
}

/** Shared canvas-size helper: DPR-aware, returns CSS pixel size. */
export function fitCanvasToWrapper(
  canvas: HTMLCanvasElement,
  wrapper: HTMLElement,
): { w: number; h: number; dpr: number } {
  const dpr = Math.max(1, Math.min(2, window.devicePixelRatio || 1));
  const w = Math.max(1, wrapper.clientWidth);
  const h = Math.max(1, wrapper.clientHeight);
  if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
    canvas.width = Math.floor(w * dpr);
    canvas.height = Math.floor(h * dpr);
  }
  const ctx = canvas.getContext("2d");
  if (ctx) ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return { w, h, dpr };
}
