// Part 2 of the split module (mechanical; logic unchanged).
import type { EasingPresetRef, InterpolationType, KeyValue, Keyframe, KeyframeHandle, KeyframeTrack } from "./part_01";
import { EASE_PRESETS, addKeyframe, cubicBezier, ensureSorted, evaluatePresetProgress, lerp, segmentInterpolation, resolveOutgoingHandle, resolveIncomingHandle } from "./part_01";
import { cubicSegmentControls, cubicProgressIntegral } from "../../curves/cubic-integral";


/**
 * Set a preset-based easing on one keyframe's OUTGOING segment.
 * Pass `preset === null` to clear the preset and fall back to the
 * track's previous interpolation.
 */
export function updateKeyframePreset(
  track: KeyframeTrack,
  id: string,
  preset: EasingPresetRef | null,
): KeyframeTrack {
  return {
    ...track,
    keyframes: track.keyframes.map((k) => {
      if (k.id !== id) return k;
      if (preset === null) {
        const { presetRef: _dropped, ...rest } = k;
        // If this keyframe was in "preset" mode, revert to linear
        const nextInterp: InterpolationType =
          k.outgoingInterpolation === "preset" || k.interpolation === "preset"
            ? "linear"
            : k.interpolation;
        return {
          ...rest,
          interpolation: nextInterp,
          ...(k.outgoingInterpolation === "preset"
            ? { outgoingInterpolation: "linear" as InterpolationType }
            : k.outgoingInterpolation
              ? { outgoingInterpolation: k.outgoingInterpolation }
              : {}),
        };
      }
      return {
        ...k,
        presetRef: { ...preset },
        outgoingInterpolation: "preset",
      };
    }),
  };
}

// â”€â”€â”€ Copy/Paste + Snapping â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

/** One copied keyframe; times are RELATIVE to the first copied keyframe. */
export interface CopiedKeyframe {
  /** Offset from the first keyframe in the copy set (ms). First is always 0. */
  relTime: number;
  value: KeyValue;
  interpolation: InterpolationType;
  handles?: KeyframeHandle;
  outgoingInterpolation?: InterpolationType;
  incomingInterpolation?: InterpolationType;
  outHandle?: [number, number];
  inHandle?: [number, number];
  presetRef?: EasingPresetRef;
}

/**
 * Extract keyframes (by id) as a relative-time copy set preserving values,
 * interpolation and handles (spec Â§28). Returns null when nothing matches.
 */
export function copyKeyframes(track: KeyframeTrack, ids: string[]): CopiedKeyframe[] | null {
  const picked = track.keyframes.filter((k) => ids.includes(k.id));
  if (picked.length === 0) return null;
  const sorted = ensureSorted(picked);
  const base = sorted[0].time;
  return sorted.map((k) => ({
    relTime: k.time - base,
    value: k.value,
    interpolation: k.interpolation,
    ...(k.handles ? { handles: k.handles } : {}),
    ...(k.outgoingInterpolation ? { outgoingInterpolation: k.outgoingInterpolation } : {}),
    ...(k.incomingInterpolation ? { incomingInterpolation: k.incomingInterpolation } : {}),
    ...(k.outHandle ? { outHandle: k.outHandle } : {}),
    ...(k.inHandle ? { inHandle: k.inHandle } : {}),
    ...(k.presetRef ? { presetRef: k.presetRef } : {}),
  }));
}

/**
 * Paste a copy set into a track starting at `atTimeMs`. Existing keyframes at
 * identical timestamps are replaced (canonical "one timestamp = one keyframe"
 * rule). Mutates nothing â€” returns the new track.
 */
export function pasteKeyframes(
  track: KeyframeTrack,
  copied: CopiedKeyframe[],
  atTimeMs: number
): KeyframeTrack {
  let next = track;
  for (const c of copied) {
    next = addKeyframe(next, {
      time: Math.max(0, Math.round(atTimeMs + c.relTime)),
      value: c.value,
      interpolation: c.interpolation,
      ...(c.handles ? { handles: c.handles } : {}),
      ...(c.outgoingInterpolation ? { outgoingInterpolation: c.outgoingInterpolation } : {}),
      ...(c.incomingInterpolation ? { incomingInterpolation: c.incomingInterpolation } : {}),
      ...(c.outHandle ? { outHandle: c.outHandle } : {}),
      ...(c.inHandle ? { inHandle: c.inHandle } : {}),
      ...(c.presetRef ? { presetRef: c.presetRef } : {}),
    });
  }
  return next;
}

export interface SnapOptions {
  /** Frame grid (fps). Snap to nearest frame boundary. */
  fps?: number;
  /** Additional absolute candidate times (other keyframes, playheadâ€¦). */
  candidates?: number[];
  /** Tolerance for candidate snaps (ms). Default 100. */
  toleranceMs?: number;
}

/**
 * Snap a keyframe time (spec Â§29): first to any nearby candidate within
 * tolerance, else to the frame grid. Operates purely in clip-local ms.
 */
export function snapKeyframeTime(timeMs: number, opts: SnapOptions): number {
  const { fps, candidates, toleranceMs = 100 } = opts;

  let best = timeMs;
  let bestDist = Number.POSITIVE_INFINITY;
  if (candidates && candidates.length > 0) {
    for (const t of candidates) {
      const d = Math.abs(t - timeMs);
      if (d <= toleranceMs && d < bestDist) {
        best = t;
        bestDist = d;
      }
    }
    if (bestDist <= toleranceMs) return best;
  }

  if (fps && fps > 0) {
    const frameMs = 1000 / fps;
    return Math.round(timeMs / frameMs) * frameMs;
  }
  return timeMs;
}

// â”€â”€â”€ Speed Curve Integration (Time Remapping) â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

/** Numeric coercion for speed math (speed tracks are always numeric). */
export function num(v: KeyValue): number {
  return typeof v === "number" ? v : Number(v) || 0;
}

/**
 * Compute cumulative source time by integrating the speed curve.
 *
 * speed values are percentages (100 = 1x). The integral is:
 *   sourceTime(t) = integral from 0 to t of (speed(tau) / 100) d(tau)
 *
 * Uses trapezoidal numerical integration over keyframe segments.
 * For linear interpolation, the integral is exact.
 * For bezier/ease, we subdivide each segment into steps.
 */
export function computeSourceTimeAtFrame(
  track: KeyframeTrack,
  outputTimeMs: number,
  stepsPerSegment: number = 16
): number {
  const { keyframes, defaultValue } = track;

  // No keyframes: constant speed
  if (!keyframes || keyframes.length === 0) {
    return outputTimeMs * (defaultValue / 100);
  }

  const sorted = ensureSorted(keyframes);

  // Before first keyframe: constant speed at first keyframe value
  if (outputTimeMs <= sorted[0].time) {
    return outputTimeMs * (num(sorted[0].value) / 100);
  }

  // After last keyframe: constant speed at last keyframe value
  if (outputTimeMs >= sorted[sorted.length - 1].time) {
    // Integrate up to last keyframe, then constant speed beyond
    let accumulated = integrateUpTo(sorted, sorted[sorted.length - 1].time, defaultValue, stepsPerSegment);
    const remaining = outputTimeMs - sorted[sorted.length - 1].time;
    accumulated += remaining * (num(sorted[sorted.length - 1].value) / 100);
    return accumulated;
  }

  return integrateUpTo(sorted, outputTimeMs, defaultValue, stepsPerSegment);
}

/** Integrate speed curve from 0 to targetTimeMs */
export function integrateUpTo(
  sorted: Keyframe[],
  targetTimeMs: number,
  defaultValue: number,
  stepsPerSegment: number
): number {
  let accumulated = 0;

  // Before first keyframe
  if (targetTimeMs <= sorted[0].time) {
    return targetTimeMs * (num(sorted[0].value) / 100);
  }

  // Integrate segment before first keyframe (constant speed)
  accumulated += sorted[0].time * (num(sorted[0].value) / 100);

  for (let i = 0; i < sorted.length - 1; i++) {
    const k0 = sorted[i];
    const k1 = sorted[i + 1];

    if (k0.time >= targetTimeMs) break;

    const segmentEnd = Math.min(k1.time, targetTimeMs);
    const segmentDuration = segmentEnd - k0.time;
    if (segmentDuration <= 0) continue;

    const interp = segmentInterpolation(k0);

    if (interp === "hold") {
      // Hold: constant speed at k0 value
      accumulated += segmentDuration * (num(k0.value) / 100);
    } else if (interp === "linear") {
      // Linear: integral of lerp is exact (trapezoid)
      const speed0 = num(k0.value) / 100;
      const speed1 = lerp(num(k0.value), num(k1.value), (segmentEnd - k0.time) / (k1.time - k0.time)) / 100;
      accumulated += segmentDuration * (speed0 + speed1) / 2;
    } else if (cubicSegmentControls(k0, k1)) {
      const [out, input] = cubicSegmentControls(k0, k1)!;
      const span = k1.time - k0.time;
      accumulated += (segmentDuration*num(k0.value) +
        span*(num(k1.value)-num(k0.value))*cubicProgressIntegral(out, input, segmentDuration/span))/100;
    } else {
      // Bezier/ease: subdivide into steps
      const steps = Number.isFinite(stepsPerSegment) ? Math.max(1, Math.floor(stepsPerSegment)) : 1;
      const dt = segmentDuration / steps;
      const authoredProgress = segmentDuration / (k1.time - k0.time);
      let prevSpeed = num(k0.value) / 100;

      for (let s = 1; s <= steps; s++) {
        const t = authoredProgress * s / steps;
        // Sample the interpolation curve
        let y: number;
        if (interp === "bezier") {
          const outH = resolveOutgoingHandle(k0);
          const inH = resolveIncomingHandle(k1);
          y = cubicBezier(t, outH[0], outH[1], inH[0], inH[1]);
        } else if (interp === "preset") {
          y = evaluatePresetProgress(k0.presetRef?.id ?? "linear", k0.presetRef?.params, t);
        } else {
          const preset = EASE_PRESETS[interp] || EASE_PRESETS["linear"];
          y = cubicBezier(t, preset[0], preset[1], preset[2], preset[3]);
        }
        const curSpeed = lerp(num(k0.value), num(k1.value), y) / 100;
        accumulated += dt * (prevSpeed + curSpeed) / 2;
        prevSpeed = curSpeed;
      }
    }
  }

  return accumulated;
}
