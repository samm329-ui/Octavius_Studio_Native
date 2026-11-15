"use client";

/**
 * track-view — multi-point stitching helpers (Phase 4)
 *
 * Renders a full KeyframeTrack as a stitched piecewise curve for the graph's
 * multi-point mode. Each segment samples via segmentProgress, mapped to value
 * then to graph Y. Interior nodes are real keyframes.
 */

import type { Keyframe, KeyframeTrack } from "../../engine/keyframe-engine";
import { segmentProgress, sampleKeyValue } from "../../engine/keyframe-engine";

export interface StitchedSample {
  t: number; // clip-local time (ms)
  u: number; // normalized across whole track 0..1
  y: number; // normalized value 0..1 within track value range
  segmentIndex: number;
}

const valueRangeCache = new WeakMap<KeyframeTrack, { min: number; max: number }>();

export function valueRangeForTrack(track: KeyframeTrack): { min: number; max: number } {
  const hit = valueRangeCache.get(track);
  if (hit) return hit;
  const vals = track.keyframes.map((k) => (typeof k.value === "number" ? k.value : Number(k.value) || 0));
  if (vals.length === 0) {
    const empty = { min: 0, max: 1 };
    valueRangeCache.set(track, empty);
    return empty;
  }
  const min = Math.min(...vals, track.defaultValue);
  const max = Math.max(...vals, track.defaultValue);
  const span = max - min;
  let range: { min: number; max: number };
  if (span === 0) {
    range = { min: min - 0.5, max: max + 0.5 };
  } else {
    const pad = span * 0.08;
    range = { min: min - pad, max: max + pad };
  }
  valueRangeCache.set(track, range);
  return range;
}

// Stitch cache: keyed on track object identity (tracks are immutable value
// objects in the engine) + samplesPerSegment → stale entries are dropped by
// the WeakMap automatically.
const stitchCache = new WeakMap<KeyframeTrack, Map<number, StitchedSample[]>>();

export function sampleStitchedTrack(
  track: KeyframeTrack,
  sorted: Keyframe[],
  samplesPerSegment: number,
): StitchedSample[] {
  if (sorted.length < 2) return [];
  let byRes = stitchCache.get(track);
  const cached = byRes?.get(samplesPerSegment);
  if (cached) return cached;
  const t0 = sorted[0].time;
  const t1 = sorted[sorted.length - 1].time;
  const span = Math.max(1, t1 - t0);
  const range = valueRangeForTrack(track);
  const ySpan = range.max - range.min;

  const out: StitchedSample[] = [];
  for (let seg = 0; seg < sorted.length - 1; seg++) {
    const k0 = sorted[seg];
    const k1 = sorted[seg + 1];
    const segDuration = k1.time - k0.time;
    if (segDuration <= 0) continue;
    for (let i = 0; i <= samplesPerSegment; i++) {
      const localU = i / samplesPerSegment;
      const yRaw = segmentProgress(k0, k1, localU);
      const y = Number.isFinite(yRaw) ? yRaw : localU;
      const v0 = typeof k0.value === "number" ? k0.value : Number(k0.value) || 0;
      const v1 = typeof k1.value === "number" ? k1.value : Number(k1.value) || 0;
      const value = v0 + (v1 - v0) * y;
      const t = k0.time + localU * segDuration;
      const u = (t - t0) / span;
      const yNorm = (value - range.min) / ySpan;
      out.push({ t, u, y: yNorm, segmentIndex: seg });
    }
  }
  if (!byRes) {
    byRes = new Map();
    stitchCache.set(track, byRes);
  }
  byRes.set(samplesPerSegment, out);
  return out;
}

export function nodePositions(
  track: KeyframeTrack,
  sorted: Keyframe[],
): { kf: Keyframe; u: number; y: number }[] {
  if (sorted.length === 0) return [];
  const t0 = sorted[0].time;
  const t1 = sorted[sorted.length - 1].time;
  const span = Math.max(1, t1 - t0);
  const range = valueRangeForTrack(track);
  const ySpan = range.max - range.min;
  return sorted.map((kf) => {
    const v = typeof kf.value === "number" ? kf.value : Number(kf.value) || 0;
    return {
      kf,
      u: (kf.time - t0) / span,
      y: (v - range.min) / ySpan,
    };
  });
}

/** Sample a value at clip-local time via the track (used for double-click add). */
export function sampleValueAt(track: KeyframeTrack, timeMs: number): number {
  const v = sampleKeyValue(track, timeMs);
  return typeof v === "number" ? v : Number(v) || 0;
}
