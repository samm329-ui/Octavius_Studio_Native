/**
 * timeline/items/audio-waveform.tsx
 *
 * Renders a smooth sine wave from audio amplitude data.
 * Each sample is drawn as a sine wave cycle whose amplitude scales with
 * the audio volume at that point — the classic audio waveform look.
 *
 * Sample density: 2 samples per pixel.
 * Rendering: single smooth path through sine wave peaks, stroke-only.
 */

"use client";

import { useState, useEffect, useMemo, memo } from "react";
import {
  getAudioData,
  getWaveformPortion,
  AudioData,
} from "@remotion/media-utils";
import { useEngineSelector } from "../../engine/engine-provider";
import { isNativeShell } from "../../bridge/native-event-bridge";
import { nativeWaveformClient } from "../../bridge/native-waveform-client";

const SAMPLES_PER_PX = 1;
const MIN_SAMPLES = 32;
const MAX_SAMPLES = 800;
const POINTS_PER_CYCLE = 4;

class WaveformLruCache {
  private readonly maxEntries = 256;
  private readonly maxBytes = 64 * 1024 * 1024;
  private currentBytes = 0;
  private readonly map = new Map<string, { data: AudioData; bytes: number }>();

  get(key: string): AudioData | undefined {
    const entry = this.map.get(key);
    if (!entry) return undefined;
    this.map.delete(key);
    this.map.set(key, entry);
    return entry.data;
  }

  set(key: string, data: AudioData): void {
    if (this.map.has(key)) {
      this.currentBytes -= this.map.get(key)!.bytes;
      this.map.delete(key);
    }
    let bytes = 1024;
    if (data?.channelWaveforms) {
      for (const ch of data.channelWaveforms) {
        if (ch?.byteLength) bytes += ch.byteLength;
      }
    }
    while (
      (this.map.size >= this.maxEntries || this.currentBytes + bytes > this.maxBytes) &&
      this.map.size > 0
    ) {
      const oldestKey = this.map.keys().next().value;
      if (oldestKey !== undefined) {
        this.currentBytes -= this.map.get(oldestKey)!.bytes;
        this.map.delete(oldestKey);
      }
    }
    this.map.set(key, { data, bytes });
    this.currentBytes += bytes;
  }
}

const audioDataCache = new WaveformLruCache();
const loadingPromises = new Map<string, Promise<AudioData | null>>();

function loadAudioData(src: string): Promise<AudioData | null> {
  const cached = audioDataCache.get(src);
  if (cached) return Promise.resolve(cached);

  const existing = loadingPromises.get(src);
  if (existing) return existing;

  const p = getAudioData(src)
    .then((data) => {
      audioDataCache.set(src, data);
      return data;
    })
    .catch((err) => {
      console.warn("[AudioWaveform] failed to load audio data:", src, err);
      return null;
    })
    .finally(() => {
      loadingPromises.delete(src);
    });

  loadingPromises.set(src, p);
  return p;
}

const nativeAudioDataCache = new WaveformLruCache();
const nativeLoadingPromises = new Map<string, Promise<AudioData | null>>();

function base64ToBlob(base64: string, mimeType: string): Blob {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    bytes[i] = binary.charCodeAt(i);
  }
  return new Blob([bytes.buffer], { type: mimeType });
}

/**
 * Native waveform route: the stored file (the same one the mixer opens) is
 * read over IPC and decoded exactly like a fetched URL. The asset-protocol
 * `src` for the same file may 403 in the webview, so a valid WAV must never
 * depend on it. Rejections degrade to null — the caller falls back to `src`.
 */
function loadNativeAudioData(nativePath: string): Promise<AudioData | null> {
  const key = `native:${nativePath}`;
  const cached = nativeAudioDataCache.get(key);
  if (cached) return Promise.resolve(cached);

  const existing = nativeLoadingPromises.get(key);
  if (existing) return existing;

  const p = nativeWaveformClient
    .readAudioBytes(nativePath)
    .then((view) => {
      if (!view) return null;
      const url = URL.createObjectURL(
        base64ToBlob(view.base64, view.mimeType),
      );
      return getAudioData(url).then(
        (data) => {
          URL.revokeObjectURL(url);
          nativeAudioDataCache.set(key, data);
          return data;
        },
        (err) => {
          URL.revokeObjectURL(url);
          console.warn(
            "[AudioWaveform] failed to decode native audio bytes:",
            nativePath,
            err,
          );
          return null;
        },
      );
    })
    .catch((err) => {
      console.warn(
        "[AudioWaveform] failed to read native audio bytes:",
        nativePath,
        err,
      );
      return null;
    })
    .finally(() => {
      nativeLoadingPromises.delete(key);
    });

  nativeLoadingPromises.set(key, p);
  return p;
}

interface AudioWaveformProps {
  clipId: string;
  width: number;
  height: number;
}

const AudioWaveform = memo(function AudioWaveform({
  clipId,
  width,
  height,
}: AudioWaveformProps) {
  const clip = useEngineSelector((s) => s.clips[clipId]);
  const [audioData, setAudioData] = useState<AudioData | null>(null);

  const src = (clip?.details?.src as string) || "";
  const nativePath = (clip?.details?.nativePath as string) || "";

  useEffect(() => {
    let cancelled = false;
    // Native authority first: the stored file is what the mixer opens, and
    // the asset-protocol `src` for it may 403. Fall back to `src` when there
    // is no native path, off-shell, or the native read fails — an empty
    // waveform must mean missing audio, never a 403.
    if (nativePath && isNativeShell()) {
      loadNativeAudioData(nativePath).then((data) => {
        if (cancelled) return;
        if (data) {
          setAudioData(data);
          return;
        }
        if (!src) {
          setAudioData(null);
          return;
        }
        loadAudioData(src).then((fallback) => {
          if (!cancelled) setAudioData(fallback);
        });
      });
      return () => {
        cancelled = true;
      };
    }
    if (!src) {
      setAudioData(null);
      return;
    }
    loadAudioData(src).then((data) => {
      if (!cancelled) setAudioData(data);
    });
    return () => {
      cancelled = true;
    };
  }, [nativePath, src]);

  const samples = useMemo(() => {
    if (!audioData?.channelWaveforms?.[0] || !clip || width <= 0) return [];

    const durationMs = clip.display.to - clip.display.from;
    const durationSec = durationMs / 1000;
    const startTimeSec = clip.trim.from / 1000;
    const numberOfSamples = Math.min(
      MAX_SAMPLES,
      Math.max(MIN_SAMPLES, Math.floor(width * SAMPLES_PER_PX)),
    );

    if (durationSec <= 0 || numberOfSamples <= 0) return [];

    try {
      // Remotion's internal normalizeData uses Math.max(...array) which blows the V8 call
      // stack for large sample counts. Pass normalize: false and normalize safely in a loop.
      const rawSamples = getWaveformPortion({
        audioData,
        startTimeInSeconds: startTimeSec,
        durationInSeconds: durationSec,
        numberOfSamples,
        normalize: false,
      });

      let max = 0;
      for (let i = 0; i < rawSamples.length; i++) {
        const a = Math.abs(rawSamples[i].amplitude || 0);
        if (a > max) max = a;
      }
      const mult = max > 0 ? 1 / max : 0;
      return rawSamples.map((s) => ({
        index: s.index,
        amplitude: (s.amplitude || 0) * mult,
      }));
    } catch (err) {
      console.warn("[AudioWaveform] waveform portion calculation failed:", err);
      return [];
    }
  }, [audioData, clip, width]);

  const maxH = height * 0.42;
  const cy = height / 2;

  // Build a single smooth path: each sample becomes a sine wave cycle.
  // Memoized — the O(samples×POINTS_PER_CYCLE×4) bezier build must not
  // rerun on every parent render.
  const d = useMemo(() => {
    if (samples.length === 0) return "";
    const sampleWidth = width / samples.length;
    const pts: [number, number][] = [];
    for (let i = 0; i < samples.length; i++) {
      const amp = Math.max(0.5, (samples[i].amplitude || 0) * maxH);
      const x0 = i * sampleWidth;
      for (let j = 0; j < POINTS_PER_CYCLE; j++) {
        const t = j / POINTS_PER_CYCLE;
        const x = x0 + t * sampleWidth;
        const y = cy + Math.sin(t * Math.PI * 2) * amp;
        pts.push([x, y]);
      }
    }
    // Catmull-Rom to cubic bezier for smooth curves between sine peaks
    let path = `M${pts[0][0]},${pts[0][1]}`;
    for (let i = 0; i < pts.length - 1; i++) {
      const p0 = pts[Math.max(0, i - 1)];
      const p1 = pts[i];
      const p2 = pts[i + 1];
      const p3 = pts[Math.min(pts.length - 1, i + 2)];
      const cp1x = p1[0] + (p2[0] - p0[0]) / 6;
      const cp1y = p1[1] + (p2[1] - p0[1]) / 6;
      const cp2x = p2[0] - (p3[0] - p1[0]) / 6;
      const cp2y = p2[1] - (p3[1] - p1[1]) / 6;
      path += ` C${cp1x},${cp1y} ${cp2x},${cp2y} ${p2[0]},${p2[1]}`;
    }
    return path;
  }, [samples, width, maxH, cy]);

  if (samples.length === 0) return null;

  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      className="absolute inset-0 pointer-events-none"
      preserveAspectRatio="none"
    >
      <path
        d={d}
        fill="none"
        stroke="rgba(169, 188, 207, 0.8)"
        strokeWidth="1"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
});

export default AudioWaveform;
