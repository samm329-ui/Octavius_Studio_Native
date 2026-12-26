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

import { useState, useEffect, useMemo, memo, useRef } from "react";
import {
  getAudioData,
  getWaveformPortion,
  AudioData,
} from "@remotion/media-utils";
import { useEngineSelector } from "../../engine/engine-provider";
import { isNativeShell } from "../../bridge/native-event-bridge";
import {
  nativeWaveformClient,
  NativeWaveformPeaks,
} from "../../bridge/native-waveform-client";
import {
  MAX_SOURCE_TILES,
  WAVEFORM_TILE_SEC,
  sampleWaveformTiles,
  type WaveformBucket,
  type WaveformTile,
} from "./waveform-envelope";
import { mdsRecordPoint } from "../../bridge/mds-client";
import { clipIsReversed } from "../../engine/trim-logic";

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

/** Bounded cache of native envelopes, keyed by asset + window + resolution.
 * Generated asynchronously in Rust; a zoom/scroll window is a few KiB. */
const nativePeaksCache = new Map<string, NativeWaveformPeaks>();
const NATIVE_PEAKS_CACHE_MAX = 384;
const nativePeaksLoading = new Map<string, Promise<NativeWaveformPeaks | null>>();

/** Wait for a genuine idle slice, with a bounded fallback for webviews that
 * do not expose requestIdleCallback. Long audio work happens in Rust, so this
 * only governs when the small IPC request is issued. */
function whenIdle(): Promise<void> {
  return new Promise((resolve) => {
    const host = window as unknown as {
      requestIdleCallback?: (
        callback: () => void,
        options?: { timeout: number },
      ) => number;
    };
    if (typeof host.requestIdleCallback === "function") {
      host.requestIdleCallback(() => resolve(), { timeout: 4_000 });
      return;
    }
    window.setTimeout(resolve, 250);
  });
}

function loadNativeWaveformPeaks(
  nativePath: string,
  startSec: number,
  durationSec: number,
  buckets: number,
  assetId: string | undefined,
): Promise<NativeWaveformPeaks | null> {
  const key = `${nativePath}|${startSec.toFixed(3)}|${durationSec.toFixed(3)}|${buckets}`;
  const cached = nativePeaksCache.get(key);
  if (cached) return Promise.resolve(cached);

  const existing = nativePeaksLoading.get(key);
  if (existing) return existing;

  const p = nativeWaveformClient
    .readWaveformPeaks({
      nativePath,
      startSec,
      durationSec,
      buckets,
      ...(assetId ? { assetId } : {}),
    })
    .then((view) => {
      if (view) {
        if (nativePeaksCache.size >= NATIVE_PEAKS_CACHE_MAX) {
          const oldest = nativePeaksCache.keys().next().value;
          if (oldest !== undefined) nativePeaksCache.delete(oldest);
        }
        nativePeaksCache.set(key, view);
      }
      return view;
    })
    .catch((err) => {
      console.warn(
        "[AudioWaveform] failed to read native waveform peaks:",
        nativePath,
        err,
      );
      return null;
    })
    .finally(() => {
      nativePeaksLoading.delete(key);
    });

  nativePeaksLoading.set(key, p);
  return p;
}

/** Web fallback: Remotion yields mean |amplitude| per block, not min/max. */
function webEnvelope(
  data: AudioData | null,
  startSec: number,
  durationSec: number,
  buckets: number,
): WaveformBucket[] {
  if (!data?.channelWaveforms?.[0] || durationSec <= 0 || buckets <= 0) return [];
  try {
    const rawSamples = getWaveformPortion({
      audioData: data,
      startTimeInSeconds: startSec,
      durationInSeconds: durationSec,
      numberOfSamples: buckets,
      normalize: false,
    });
    return rawSamples.map((s) => {
      const a = Math.min(1, Math.abs(s.amplitude || 0));
      return { min: -a, max: a, peak: a, rms: a };
    });
  } catch (err) {
    console.warn("[AudioWaveform] waveform portion calculation failed:", err);
    return [];
  }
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
  const [tiles, setTiles] = useState<WaveformTile[]>([]);
  const firstPaintRecorded = useRef<string | null>(null);

  const src = (clip?.details?.src as string) || "";
  const nativePath = (clip?.details?.nativePath as string) || "";
  const assetId = (clip?.assetId as string) || undefined;
  const trimStartSec = (clip?.trim.from ?? 0) / 1000;
  const trimEndSec = (clip?.trim.to ?? 0) / 1000;
  // The waveform is indexed in MEDIA time. Display length differs from this
  // span whenever playback rate/timeRemap is not 1x, so it must not be used to
  // select source tiles.
  const sourceDurationSec = Math.max(0, trimEndSec - trimStartSec);
  const displayDurationSec =
    ((clip?.display.to ?? 0) - (clip?.display.from ?? 0)) / 1000;
  const reversed = clip ? clipIsReversed(clip) : false;
  // Full source length, not just the current trim: after the visible tiles
  // are painted, the rest can be prepared at idle so later reveals are hits.
  const assetDurationSec = Math.max(
    clip?.sourceDuration ?? 0,
    (clip?.trim.to ?? 0) / 1000,
  );
  const bucketCount = Math.min(
    MAX_SAMPLES,
    Math.max(MIN_SAMPLES, Math.floor(width || 0)),
  );

  useEffect(() => {
    let cancelled = false;
    setTiles([]);
    if (!clipId || sourceDurationSec <= 0 || displayDurationSec <= 0) return;

    // Native progressive path: request fixed source tiles one after another.
    // Each tile paints immediately, and every tile is an independent cache
    // entry keyed on the asset rather than the clip's current trim split.
    if (nativePath && isNativeShell()) {
      const tileSec = Math.max(
        WAVEFORM_TILE_SEC,
        sourceDurationSec / MAX_SOURCE_TILES,
      );
      const firstTile = Math.floor(trimStartSec / tileSec) * tileSec;
      const tileCount = Math.max(
        1,
        Math.ceil((trimEndSec - firstTile) / tileSec),
      );
      const tilesPerSecond = bucketCount / sourceDurationSec;
      const tileBuckets = Math.max(1, Math.ceil(tileSec * tilesPerSecond));
      let next = 0;
      const pump = async () => {
        while (!cancelled && next < tileCount) {
          const startSec = firstTile + next * tileSec;
          next += 1;
          const view = await loadNativeWaveformPeaks(
            nativePath,
            startSec,
            tileSec,
            tileBuckets,
            assetId,
          );
          if (cancelled || !view?.level?.buckets?.length) continue;
          const tile: WaveformTile = {
            startSec: view.startSec,
            endSec: view.endSec,
            buckets: view.level.buckets,
          };
          setTiles((previous) => {
            if (previous.some((entry) => Math.abs(entry.startSec - tile.startSec) < 1e-6)) {
              return previous;
            }
            return [...previous, tile];
          });
        }
      };
      if (assetDurationSec > displayDurationSec + 1) {
        // Priority: visible tiles above always issue first. Only after they
        // settle does the whole source get prepared, and only while this
        // component is still mounted on the same clip.
        void pump()
          .then(async () => {
            if (cancelled) return;
            await whenIdle();
            if (cancelled) return;
            await nativeWaveformClient.prepareWaveform({
              nativePath,
              durationSec: assetDurationSec,
              ...(assetId ? { assetId } : {}),
            });
          })
          .catch((err) => {
            console.warn(
              "[AudioWaveform] native waveform precompute failed:",
              nativePath,
              err,
            );
          });
      } else {
        void pump();
      }
      return () => {
        cancelled = true;
      };
    }

    if (!src) return;
    loadAudioData(src).then((data) => {
      if (cancelled || !data) return;
      const envelope = webEnvelope(data, trimStartSec, sourceDurationSec, bucketCount);
      if (envelope.length > 0) {
        setTiles([
          {
            startSec: trimStartSec,
            endSec: trimEndSec,
            buckets: envelope,
          },
        ]);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [
    clipId,
    nativePath,
    src,
    assetId,
    trimStartSec,
    trimEndSec,
    sourceDurationSec,
    displayDurationSec,
    reversed,
    assetDurationSec,
    bucketCount,
  ]);

  const samples = useMemo(() => {
    if (width <= 0 || tiles.length === 0) return [];
    return sampleWaveformTiles(
      tiles,
      trimStartSec,
      sourceDurationSec,
      bucketCount,
      reversed,
    ).map((amplitude, index) => ({ index, amplitude }));
  }, [tiles, width, bucketCount, trimStartSec, sourceDurationSec, reversed]);

  // One point per clip, after the browser has had a frame to paint the first
  // visible samples. This reuses the existing MDS timeline path and gives the
  // runtime gate an insertion-to-first-pixel timestamp without adding another
  // diagnostics channel. The effect only observes rendering; it never gates it.
  useEffect(() => {
    if (samples.length === 0 || firstPaintRecorded.current === clipId) return;
    let secondFrame = 0;
    const firstFrame = window.requestAnimationFrame(() => {
      secondFrame = window.requestAnimationFrame(() => {
        firstPaintRecorded.current = clipId;
        mdsRecordPoint("ui-timeline", "waveform_first_paint", {
          detail: [
            "source=audio_waveform",
            `clip=${clipId}`,
            `asset=${assetId ?? "none"}`,
            `native=${nativePath ? 1 : 0}`,
            `visible_buckets=${samples.length}`,
            `tiles=${tiles.length}`,
            `trim_start_ms=${(trimStartSec * 1_000).toFixed(1)}`,
            `display_ms=${(displayDurationSec * 1_000).toFixed(1)}`,
          ].join(" "),
        });
      });
    });
    return () => {
      window.cancelAnimationFrame(firstFrame);
      if (secondFrame) window.cancelAnimationFrame(secondFrame);
    };
  }, [assetId, clipId, displayDurationSec, nativePath, samples.length, tiles.length, trimStartSec]);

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
