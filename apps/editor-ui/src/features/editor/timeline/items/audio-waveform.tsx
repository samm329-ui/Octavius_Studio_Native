"use client";

import { useState, useEffect, useMemo, memo, useRef } from "react";
import { getAudioData, type AudioData } from "@remotion/media-utils";
import { useEngineSelector } from "../../engine/engine-provider";
import { isNativeShell } from "../../bridge/native-event-bridge";
import {
  nativeWaveformClient,
  NativeWaveformPeaks,
} from "../../bridge/native-waveform-client";
import {
  WAVEFORM_TILE_SEC,
  sampleWaveformEnvelopes,
  pcmWaveformTileAsync,
  type WaveformBucket,
  type WaveformTile,
} from "./waveform-envelope";
import { mdsRecordPoint } from "../../bridge/mds-client";
import { clipIsReversed } from "../../engine/clip-source-time";
import { getNativeTransport } from "../../player/native-transport";

const MIN_SAMPLES = 1;
// One column per visible pixel, with a bound for very wide displays.
const MAX_SAMPLES = 8192;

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
    if (bytes > this.maxBytes) return;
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

/** Coalesce in-flight requests. Completed envelopes belong to the native
 * cache, which validates source size and modification time on each request.
 * A bounded module-level LRU tile cache shares source-time tiles across
 * split clip instances so cutting a clip never blanks or refetches its wave. */
const nativePeaksLoading = new Map<string, Promise<NativeWaveformPeaks | null>>();
const MAX_SHARED_WAVEFORM_TILES = 512;
const sharedTileCache = new Map<string, WaveformTile>();

function sharedTileKey(assetScopeKey: string, startSec: number): string {
  return `${assetScopeKey}|${startSec.toFixed(3)}`;
}

function getSharedTile(assetScopeKey: string, startSec: number): WaveformTile | undefined {
  const key = sharedTileKey(assetScopeKey, startSec);
  const hit = sharedTileCache.get(key);
  if (!hit) return undefined;
  sharedTileCache.delete(key);
  sharedTileCache.set(key, hit);
  return hit;
}

function setSharedTile(assetScopeKey: string, startSec: number, tile: WaveformTile): void {
  const key = sharedTileKey(assetScopeKey, startSec);
  if (sharedTileCache.has(key)) sharedTileCache.delete(key);
  while (sharedTileCache.size >= MAX_SHARED_WAVEFORM_TILES) {
    const oldest = sharedTileCache.keys().next().value;
    if (oldest === undefined) break;
    sharedTileCache.delete(oldest);
  }
  sharedTileCache.set(key, tile);
}

function loadNativeWaveformPeaks(
  nativePath: string,
  startSec: number,
  durationSec: number,
  buckets: number,
  assetId: string | undefined,
  audioStream: number | undefined,
): Promise<NativeWaveformPeaks | null> {
  const key = JSON.stringify([nativePath, assetId ?? null, audioStream ?? null, startSec.toFixed(3), durationSec.toFixed(3), buckets]);
  const existing = nativePeaksLoading.get(key);
  if (existing) return existing;

  const p = nativeWaveformClient
    .readWaveformPeaks({
      nativePath,
      startSec,
      durationSec,
      buckets,
      ...(assetId ? { assetId } : {}),
      ...(audioStream !== undefined ? { audioStream } : {}),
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

interface AudioWaveformProps {
  clipId: string;
  width: number;
  height: number;
  viewStart: number;
  viewEnd: number;
}

const AudioWaveform = memo(function AudioWaveform({
  clipId,
  width: clipWidth,
  height,
  viewStart,
  viewEnd,
}: AudioWaveformProps) {
  const clip = useEngineSelector((s) => s.clips[clipId]);
  const [tiles, setTiles] = useState<WaveformTile[]>([]);
  const firstPaintRecorded = useRef<string | null>(null);

  const src = (clip?.details?.src as string) || "";
  const nativePath = (clip?.details?.nativePath as string) || "";
  const assetId = (clip?.assetId as string) || undefined;
  const streamValue = clip?.details?.audioStreamOrdinal;
  const audioStream = typeof streamValue === "number" && Number.isSafeInteger(streamValue) && streamValue >= 0
    ? streamValue : undefined;
  const clipStartSec = (clip?.trim.from ?? 0) / 1000;
  const clipEndSec = (clip?.trim.to ?? 0) / 1000;
  const clipSourceDuration = Math.max(0, clipEndSec - clipStartSec);
  const reversed = clip ? clipIsReversed(clip) : false;
  const width = Math.max(0, viewEnd - viewStart);
  const fromFraction = clipWidth > 0 ? Math.max(0, Math.min(1, viewStart / clipWidth)) : 0;
  const toFraction = clipWidth > 0 ? Math.max(fromFraction, Math.min(1, viewEnd / clipWidth)) : 0;
  const trimStartSec = reversed
    ? clipEndSec - toFraction * clipSourceDuration
    : clipStartSec + fromFraction * clipSourceDuration;
  const trimEndSec = reversed
    ? clipEndSec - fromFraction * clipSourceDuration
    : clipStartSec + toFraction * clipSourceDuration;
  const sourceDurationSec = Math.max(0, trimEndSec - trimStartSec);
  const displayDurationSec = Math.max(0, (clip?.display.to ?? 0) - (clip?.display.from ?? 0))
    / 1000 * (toFraction - fromFraction);
  const bucketCount = Math.min(MAX_SAMPLES, Math.max(MIN_SAMPLES, Math.floor(width || 0)));

  // Tile geometry is anchored to source time and quantized by zoom, so a
  // split at the same zoom requests the same measurements.
  const pixelsPerSecond = clipSourceDuration > 0 ? clipWidth / clipSourceDuration : 1;
  const bucketRate = Math.min(256, Math.max(1, 2 ** Math.ceil(Math.log2(Math.max(1, pixelsPerSecond)) - 1e-7)));
  const tileSec = Math.min(30, Math.max(WAVEFORM_TILE_SEC, Math.floor(128 / bucketRate)));
  const tileBuckets = Math.max(1, Math.ceil(tileSec * bucketRate));
  const firstTile = Math.floor(trimStartSec / tileSec) * tileSec;
  const tileCount = width > 0 && sourceDurationSec > 0 && displayDurationSec > 0
    ? Math.max(0, Math.ceil((trimEndSec - firstTile) / tileSec)) : 0;
  const native = !!nativePath && isNativeShell();
  // Keep only the tiles belonging to this viewport. Native owns the cache.
  const activeTiles = useRef<{ key: string; tiles: Map<number, WaveformTile> }>({
    key: "", tiles: new Map(),
  });

  useEffect(() => {
    if (!native) return;
    let cancelled = false;
    const key = JSON.stringify([nativePath, assetId, audioStream, tileSec, tileBuckets]);
    if (activeTiles.current.key !== key) {
      activeTiles.current = { key, tiles: new Map() };
    }
    const retained = activeTiles.current.tiles;
    const needed = new Set(Array.from({ length: tileCount }, (_, i) => firstTile + i * tileSec));
    for (const start of retained.keys()) {
      if (!needed.has(start)) retained.delete(start);
    }
    // Seed immediately from the shared source-time tile cache so splitting a
    // clip mounts both halves with measured waveforms and zero blank flash.
    for (const startSec of needed) {
      if (!retained.has(startSec)) {
        const cached = getSharedTile(key, startSec);
        if (cached) retained.set(startSec, cached);
      }
    }
    setTiles(Array.from(retained.values()));

    const pump = async () => {
      for (const startSec of needed) {
        if (cancelled) return;
        if (retained.has(startSec)) continue;
        const view = await loadNativeWaveformPeaks(
          nativePath, startSec, tileSec, tileBuckets, assetId, audioStream,
        );
        if (cancelled || !view?.level?.buckets?.length) continue;
        const channelLevel = view.channelLevel;
        let tile: WaveformTile = {
          startSec: view.startSec, endSec: view.endSec, buckets: view.level.buckets,
        };
        if (channelLevel?.buckets.length && channelLevel.sampleRate > 0) {
          const channelBuckets = Array.from({ length: channelLevel.channels }, () => [] as WaveformBucket[]);
          const combined: WaveformBucket[] = [];
          let frames = 0;
          for (const channels of channelLevel.buckets) {
            let min = Infinity, max = -Infinity, energy = 0, count = 0;
            for (let ch = 0; ch < channels.length; ch++) {
              const c = channels[ch];
              channelBuckets[ch].push({ min: c.min, max: c.max,
                peak: Math.max(Math.abs(c.min), Math.abs(c.max)),
                rms: c.sampleFrames ? Math.sqrt(c.sumSquares / c.sampleFrames) : 0 });
              min = Math.min(min, c.min); max = Math.max(max, c.max);
              energy += c.sumSquares; count += c.sampleFrames;
            }
            frames += channels[0]?.sampleFrames ?? 0;
            combined.push({ min, max, peak: Math.max(Math.abs(min), Math.abs(max)),
              rms: count ? Math.sqrt(energy / count) : 0 });
          }
          const start = channelLevel.sourceStartFrame / channelLevel.sampleRate;
          tile = { startSec: start, endSec: start + frames / channelLevel.sampleRate,
            secondsPerBucket: channelLevel.framesPerBucket / channelLevel.sampleRate,
            buckets: combined, channelBuckets };
        }
        setSharedTile(key, startSec, tile);
        retained.set(startSec, tile);
        setTiles(Array.from(retained.values()));
        // Leave room for playback and input between background tile requests.
        await new Promise<void>((resolve) => setTimeout(resolve, getNativeTransport()?.playing ? 50 : 0));
      }
    };
    void pump();
    return () => { cancelled = true; };
  }, [native, nativePath, assetId, audioStream, firstTile, tileCount, tileSec, tileBuckets]);

  useEffect(() => {
    if (native) return;
    let cancelled = false;
    setTiles([]);
    if (!src || sourceDurationSec <= 0 || displayDurationSec <= 0) return;
    void loadAudioData(src).then(async (data) => {
      if (cancelled || !data) return;
      const tile = await pcmWaveformTileAsync(data.channelWaveforms, data.sampleRate,
        trimStartSec, sourceDurationSec, bucketCount, () => cancelled);
      if (!cancelled && tile) setTiles([tile]);
    }).catch((error: unknown) => {
      if (!cancelled) console.warn("[AudioWaveform] waveform analysis failed", error);
    });
    return () => { cancelled = true; };
  }, [native, src, trimStartSec, sourceDurationSec, displayDurationSec, bucketCount]);

  const lanes = useMemo(() => {
    if (width <= 0 || tiles.length === 0) return [];
    const channelCount = tiles.find((tile) => tile.channelBuckets?.length)?.channelBuckets?.length ?? 0;
    const separate = channelCount === 2 && height >= 40;
    return Array.from({ length: separate ? 2 : 1 }, (_, channel) =>
      sampleWaveformEnvelopes(tiles, trimStartSec, sourceDurationSec,
        bucketCount, reversed, separate ? channel : undefined));
  }, [tiles, width, height, bucketCount, trimStartSec, sourceDurationSec, reversed]);
  const visibleColumns = lanes[0]?.filter((sample) => sample !== null).length ?? 0;

  // One point per clip, after the browser has had a frame to paint the first
  // visible samples. This reuses the existing MDS timeline path and gives the
  // runtime gate an insertion-to-first-pixel timestamp without adding another
  // diagnostics channel. The effect only observes rendering; it never gates it.
  useEffect(() => {
    if (visibleColumns === 0 || firstPaintRecorded.current === clipId) return;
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
            `visible_buckets=${visibleColumns}`,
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
  }, [assetId, clipId, displayDurationSec, nativePath, visibleColumns, tiles.length, trimStartSec]);

  // Draw measured signed extrema as a filled envelope. A gap in the
  // source data starts a new path, so pending tiles never become fake audio.
  const paths = useMemo(() => {
    if (!lanes.length) return [];
    const laneHeight = height / lanes.length;
    return lanes.map((samples, lane) => {
      const center = (lane + 0.5) * laneHeight;
      const scale = laneHeight * 0.42;
      const columnWidth = width / samples.length;
      const paths: string[] = [];
      let i = 0;
      while (i < samples.length) {
        if (!samples[i]) { i++; continue; }
        const first = i;
        while (i < samples.length && samples[i]) i++;
        const end = i;
        const y = (value: number) => center - Math.max(-1, Math.min(1, value)) * scale;
        let path = `M${first * columnWidth},${y(samples[first]!.max)}`;
        for (let j = first; j < end; j++) {
          path += ` L${(j + 1) * columnWidth},${y(samples[j]!.max)}`;
        }
        for (let j = end - 1; j >= first; j--) {
          path += ` L${(j + 1) * columnWidth},${y(samples[j]!.min)} L${j * columnWidth},${y(samples[j]!.min)}`;
        }
        paths.push(path + " Z");
      }
      return paths.join(" ");
    });
  }, [lanes, width, height]);

  if (!visibleColumns) return null;

  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      className="absolute top-0 pointer-events-none"
      style={{ left: viewStart }}
      preserveAspectRatio="none"
    >
      {paths.map((path, index) => (
        <path key={index} d={path} fill="rgba(169, 188, 207, 0.8)"
          stroke="rgba(169, 188, 207, 0.8)" strokeWidth="0.5" />
      ))}
    </svg>
  );
});

export default AudioWaveform;
